import contextlib
import json
import os
import pty
import shutil
import subprocess
import sys
import threading
import time
import unittest
from unittest import mock

from ebbisle import accounts, providers, sessions, store
from ebbisle.ask import answer, from_windows
from support import ROOT, AccountBox


class AskTest(AccountBox):
    def test_renames_the_tab_a_session_runs_in(self):
        hook = json.dumps({"session_id": "s", "cwd": "/w/app", "hook_event_name": "UserPromptSubmit"})
        # 和 Claude Code 一樣，hook 在另一個 session 執行，自己沒有終端機
        command = f"echo '{hook}' | setsid -w {sys.executable} -m ebbisle hook claude > /dev/null; echo ready; read line"
        pid, tab = pty.fork()
        if pid == 0:
            os.chdir(ROOT)
            os.execv("/bin/sh", ["sh", "-c", command])
        try:
            seen = b""
            while b"ready" not in seen:
                seen += os.read(tab, 4096)
            request = {"do": "title", "session": "claude:s", "title": "ebbisle 1\033]\n中文"}
            self.assertEqual(self.place()["kind"], "tab")
            reply = self.run_cli("ask", input=json.dumps(request))
            self.assertEqual(json.loads(reply.stdout), {"error": None})
            time.sleep(0.1)
            self.assertIn("\033]0;ebbisle 1]中文\007".encode(), os.read(tab, 4096))
        finally:
            os.write(tab, b"\n")
            os.waitpid(pid, 0)
            os.close(tab)
        self.assertIn("已經關了", answer(request)["error"])
        self.assertIn("不知道", answer({**request, "session": "nobody"})["error"])

    def place(self):
        return store.load_json(store.data_dir() / "sessions.json")["sessions"]["claude:s"]["terminal"]

    def test_tmux_switches_to_the_pane_first(self):
        self.script("tmux", """import os, sys
assert sys.argv[1:3] == ['-S', '/tmp/sock']
print(*sys.argv[3:], file=open(os.environ['EBBISLE_HOME'] + '/seen', 'a'))
if sys.argv[3] == 'list-clients': print('5 /old\\n9 ' + os.environ['EBBISLE_HOME'] + '/client')""")
        with mock.patch.dict(os.environ, {"TMUX": "/tmp/sock,123,0", "TMUX_PANE": "%7"}):
            sessions.handle("claude", {"session_id": "s", "hook_event_name": "UserPromptSubmit"})
        self.assertEqual(self.place(), {"kind": "tmux", "socket": "/tmp/sock", "pane": "%7"})
        client = store.data_dir() / "client"
        client.touch()
        self.assertEqual(answer({"do": "title", "session": "claude:s", "title": "x"}), {"error": None})
        self.assertEqual(client.read_text(), "\033]0;x\007")
        self.assertIn(f"switch-client -c {client} -t %7", (store.data_dir() / "seen").read_text())
        self.script("tmux", "raise SystemExit(1)")
        self.assertIn("已經關了", answer({"do": "title", "session": "claude:s", "title": "x"})["error"])

    @unittest.skipUnless(shutil.which("screen"), "沒有安裝 screen")
    def test_a_real_screen_switches_to_its_window(self):
        name = f"ebbisle-{os.getpid()}"
        screen = ["screen", "-S", name]
        hook = json.dumps({"session_id": "s", "cwd": "/w/app", "hook_event_name": "UserPromptSubmit"})
        inside = f"cd {ROOT}; echo '{hook}' | {sys.executable} -m ebbisle hook claude; read line"
        pid, tab = pty.fork()
        if pid == 0:
            os.environ.update(TERM="xterm", SCREENRC="/dev/null", SCREENDIR=str(self.home))
            os.environ.pop("TMUX", None)
            os.execvp("screen", [*screen, "sh", "-c", inside])
        seen = bytearray()

        def read():
            with contextlib.suppress(OSError):
                while data := os.read(tab, 4096):
                    seen.extend(data)

        self.home.chmod(0o700)
        reader = threading.Thread(target=read)
        reader.start()
        with mock.patch.dict(os.environ, {"SCREENDIR": str(self.home)}):
            try:
                for _ in range(100):
                    if store.load_json(store.data_dir() / "sessions.json").get("sessions"):
                        break
                    time.sleep(0.05)
                self.assertEqual(self.place()["kind"], "screen")
                subprocess.run([*screen, "-X", "screen", "sleep", "60"], check=True)
                self.assertEqual(answer({"do": "title", "session": "claude:s", "title": "切換中…"}), {"error": None})
                for _ in range(40):
                    if "\033]0;切換中…\007".encode() in seen:
                        break
                    time.sleep(0.05)
                self.assertIn("\033]0;切換中…\007".encode(), bytes(seen))
                now = subprocess.run([*screen, "-Q", "number"], capture_output=True, text=True, check=True).stdout
                self.assertTrue(now.startswith("0"), now)
            finally:
                subprocess.run([*screen, "-X", "quit"], check=False)
                os.waitpid(pid, 0)
                reader.join(5)
                os.close(tab)
        self.assertIn("已經關了", answer({"do": "title", "session": "claude:s", "title": "x"})["error"])

    def test_runs_the_notify_command(self):
        self.script("tell", "import sys\nopen(__file__ + '.out', 'w').write(sys.stdin.read())")
        self.assertEqual(answer({"do": "notify", "command": "tell x", "text": "做完了"}), {"error": None})
        self.assertEqual((self.bin / "tell.out").read_text(), "做完了")
        self.assertIn("壞了", answer({"do": "notify", "command": "echo 壞了 >&2; exit 3", "text": ""})["error"])
        self.assertTrue(store.log_tail().endswith("notify: exit 3\n"), "原因只顯示，不寫進日誌")

    def test_adds_and_removes_an_account(self):
        folder = self.home / ".claude-work"
        folder.mkdir()
        with mock.patch.dict(os.environ, {"WSL_DISTRO_NAME": "Ubuntu"}):
            share = "\\\\wsl.localhost\\Ubuntu" + str(folder).replace("/", "\\")
            reply = answer({"do": "add", "tool": "claude", "folder": share})
        self.assertEqual((reply["error"], reply["accounts"][-1]["name"], reply["accounts"][-1]["where"]), (None, "Claude work", "wsl"))
        self.assertFalse(reply["partly"])
        self.assertIn("hook claude --account claude-2", (folder / "settings.json").read_text())
        reply = answer({"do": "remove", "id": "claude-2"})
        self.assertEqual([a["id"] for a in reply["accounts"]], ["agy", "claude", "codex"])
        self.assertEqual(json.loads((folder / "settings.json").read_text()), {})
        self.assertIn("沒有 x", answer({"do": "remove", "id": "x"})["error"])
        reply = answer({"do": "add", "tool": "agy", "folder": str(self.home / "work/.gemini").replace("/", "\\")})
        self.assertIn("找不到", reply["error"])

    def test_says_when_a_new_account_could_not_be_set_up(self):
        (self.second / "settings.json").write_text("{ // 註解")
        with mock.patch("ebbisle.ask.from_windows", return_value=(str(self.second), "wsl")):
            reply = answer({"do": "add", "tool": "claude", "folder": "x"})
        self.assertEqual((reply["error"], reply["partly"], len(reply["accounts"])), (None, True, 4), "帳號加了，hook 沒有")
        self.assertIn("沒有修改", reply["said"])

    def test_says_which_tools_can_be_started(self):
        def ready():
            return [a["id"] for a in answer({"do": "accounts"})["accounts"] if a["ready"]]
        self.island()
        accounts.add(providers.tools(), "codex", "Windows", "windows", str(self.home / "work/.codex"))
        shell = self.bin / "myshell"
        shell.write_text("""#!/bin/sh
printf 歡迎; echo x >> "$0.ran"
command() { case "$2" in agy) echo /opt/agy;; claude) echo /mnt/c/npm/claude;; *) return 1;; esac; }
sleep 30 &
eval "$2"
""")
        shell.chmod(0o755)
        nowhere = {"PATH": f"{self.bin}:/usr/bin:/bin", "SHELL": str(shell)}
        with mock.patch.multiple("ebbisle.shell", _more_places=lambda: "", SHELL_TIMEOUT=1), mock.patch.dict(os.environ, nowhere):
            self.assertEqual([ready(), ready()], [["agy", "codex-2"]] * 2, "claude 是 Windows 那一份")
            self.assertEqual((self.bin / "myshell.ran").read_text(), "x\n", "不必每次都問")
            os.environ["SHELL"] = "/nowhere"
            cache = store.data_dir() / "startable.json"
            store.save_json(cache, {**store.load_json(cache), "asked": ["agy", "codex"]})
            self.assertEqual(ready(), ["codex-2"], "還沒問過 claude；問不到就看這裡找得到哪些")
            self.script("codex", "")
            self.assertEqual(ready(), ["codex", "codex-2"])
            os.environ["SHELL"] = str(shell)
            cache.unlink()
            self.assertEqual(ready(), ["agy", "codex-2"], "這裡找得到，分頁裡找不到")

    def test_folders_picked_in_explorer(self):
        self.assertEqual(from_windows(r"C:\Users\me\.codex"), (r"C:\Users\me\.codex", "windows"))
        with mock.patch.dict(os.environ, {"WSL_DISTRO_NAME": "Ubuntu"}):
            self.assertEqual(from_windows("\\\\wsl$\\Ubuntu\\home\\me"), ("/home/me", "wsl"))
        with mock.patch.dict(os.environ, {"WSL_DISTRO_NAME": "Debian"}), self.assertRaises(accounts.BadAccounts):
            from_windows("\\\\wsl$\\Ubuntu\\home\\me")
