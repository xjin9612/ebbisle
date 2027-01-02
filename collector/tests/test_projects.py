import contextlib
import json
import os
import subprocess
import sys
from pathlib import Path
from unittest import mock

from ebbisle import launch, projects, sessions, store
from ebbisle.ask import answer
from support import ROOT, SessionBox


class ProjectTest(SessionBox):
    def setUp(self):
        super().setUp()
        self.app = self.home / "work/app"
        (self.app / "src").mkdir(parents=True)

    def turn(self, session, folder, at, event="UserPromptSubmit"):
        # 測試的家目錄在 /tmp 底下，平常那裡的資料夾不記
        with mock.patch("ebbisle.projects.TEMPORARY", "/nowhere/"):
            sessions.handle("claude", {"session_id": session, "cwd": str(folder), "hook_event_name": event}, at)

    def test_lists_projects_with_their_last_session(self):
        other = self.home / "play/app"
        other.mkdir(parents=True)
        self.turn("one", self.app, 100)
        self.turn("two", other, 200)
        sessions.rename("claude", "one", "開發1號")
        self.turn("one", self.app / "src", 300, "Stop")
        reply = answer({"do": "projects"})
        self.assertEqual([(p["name"], p["session"], p["said"], p["at"], p["open"]) for p in reply["projects"]],
                         [("work/app", "one", "開發1號", 300, None), ("play/app", "two", None, 200, None)])
        self.assertTrue(Path(reply["launcher"]).is_file())
        other.rmdir()
        self.assertEqual([p["name"] for p in projects.recent()], ["app"], "搬走的不列")

    def test_same_names_are_told_apart(self):
        paths = [Path(p) for p in ("/home/me/code/app", "/mnt/d/code/app", "/home/me/old/web", "/srv/old/web", "/x/one")]
        self.assertEqual(list(projects._names(paths).values()), ["code/app", "app（D:）", "/home/me/old/web", "/srv/old/web", "one"])

    def test_an_open_session_can_be_switched_to(self):
        with mock.patch("ebbisle.terminals.find", return_value={"kind": "tab", "tty": "/dev/pts/1", "pid": 7}):
            self.turn("one", self.app, 100)
        with mock.patch("ebbisle.terminals.tab._stat", return_value=(1, "/dev/pts/1")):
            self.assertEqual(projects.recent()[0]["open"], "claude:one")
        with mock.patch("ebbisle.terminals.tab._stat", side_effect=OSError):
            self.assertIsNone(projects.recent()[0]["open"])

    def test_starts_with_what_claude_remembers(self):
        folder = self.home / ".claude/projects/x"
        folder.mkdir(parents=True)

        def write(name, *rows):
            (folder / name).write_text("\n".join(json.dumps(row, separators=(",", ":")) for row in rows))
        start = {"type": "user", "cwd": str(self.app), "entrypoint": "cli"}
        made, given = {"type": "ai-title", "aiTitle": "自動"}, {"type": "custom-title", "customTitle": "自己取的"}
        write("s1.jsonl", start, made, given, made)
        write("s2.jsonl", {**start, "cwd": "/w/headless", "entrypoint": "sdk-cli"})
        write("s3.jsonl", {"type": "?"})
        with mock.patch("ebbisle.projects.TEMPORARY", "/nowhere/"):
            self.assertEqual([(p["name"], p["session"], p["said"]) for p in projects.recent()], [("app", "s1", "自己取的")])

    def test_looks_for_projects_even_when_a_hook_came_first(self):
        self.turn("new", self.home, 100)
        old = {str(self.app): {"at": 50, "last": {"tool": "claude", "account": "claude", "session": "old", "name": None}}}
        gone = {f"/gone/{n}": {**old[str(self.app)], "at": 999} for n in range(projects.KEEP)}
        with mock.patch("ebbisle.projects._from_claude", return_value={**gone, **old}) as search:
            self.assertEqual([one["session"] for one in projects.recent()], ["new", "old"])
            self.turn("newer", self.home, 200)
            self.assertEqual([one["session"] for one in projects.recent()], ["newer", "old"])
        search.assert_called_once()

    def test_a_folder_that_cannot_be_opened_does_not_stop_the_rest(self):
        one = {"at": 50, "last": {"tool": "claude", "account": "claude", "session": "old", "name": None}}
        real, lock, held = Path.is_dir, projects.locked, []

        @contextlib.contextmanager
        def holding(name):
            with lock(name):
                held.append(name)
                yield
                held.pop()

        def is_dir(path):
            if str(path) in found:
                self.assertEqual(held, [], "hook 會等這個鎖，不能在裡面等磁碟")
            if path.name == "locked":
                raise PermissionError(13, "no")
            return real(path)

        found = {"/x/locked": one, str(self.app): one}
        with (
            mock.patch("ebbisle.projects._from_claude", return_value=found),
            mock.patch("ebbisle.projects.locked", holding),
            mock.patch.object(Path, "is_dir", is_dir),
        ):
            self.assertEqual([one["name"] for one in projects.recent()], [self.app.name])
            self.turn("new", self.home / "x/locked", 100)
            self.assertEqual([one["name"] for one in projects.recent()], [self.app.name])

    def test_looking_for_projects_does_not_lose_a_new_one(self):
        def slow():
            self.turn("new", self.home, 100)
            return {}
        with mock.patch("ebbisle.projects._from_claude", slow):
            self.assertEqual([one["session"] for one in projects.recent()], ["new"])

    def test_opens_the_tool_in_the_project_and_leaves_a_shell(self):
        self.turn("one", self.app, 100)
        self.script("claude", "import os, sys\nprint('AI', os.getcwd(), *sys.argv[1:])")
        self.script("fakesh", """import os, subprocess, sys
print('shell', *sys.argv[1:], flush=True)
if sys.argv[1] == '-lic': subprocess.run(['sh', '-c', sys.argv[2]])""")
        id = projects.recent()[0]["id"]
        run = [sys.executable, str(ROOT / "ebbisle/launch.py")]
        env = {**os.environ, "SHELL": str(self.bin / "fakesh")}
        done = subprocess.run([*run, id, "claude", "one"], env=env, capture_output=True, text=True, cwd="/")
        self.assertEqual(done.stdout.splitlines(), ["shell -lic claude --resume one", f"AI {self.app} --resume one", "shell -l"], done.stderr)
        done = subprocess.run([*run, "gone", "claude"], env=env, capture_output=True, text=True, cwd="/")
        self.assertIn("找不到這個專案", done.stdout)
        done = subprocess.run([*run, id, "claude-9", "one"], env=env, capture_output=True, text=True, cwd="/")
        self.assertEqual((done.stdout.splitlines(), done.stderr), (["沒有 claude-9 這個帳號", "shell -l"], ""))

    def test_each_account_keeps_its_own_settings_folder(self):
        entry = {"tool": "claude", "name": "x", "where": "wsl"}
        second, third = {"id": "claude-2", "folder": "/w/my claude"}, {"id": "agy-2", "tool": "agy", "folder": "/w/a/.gemini"}
        accounts = [{**entry, **one} for one in ({"id": "claude"}, second, third)]
        store.accounts_file().write_text(json.dumps({"accounts": accounts}))
        self.assertEqual(launch.command("claude").rpartition("; ")[2], "claude")
        self.assertEqual(launch.command("claude-2", "s"), "CLAUDE_CONFIG_DIR='/w/my claude' claude --resume s")
        self.assertEqual(launch.command("agy-2", "s"), "HOME=/w/a agy --conversation s")
        self.script("real", "import os, sys\nprint(os.environ['CLAUDE_CONFIG_DIR'], *sys.argv[1:])")
        for given in ("alias claude=real", 'claude() { real "$@"; }'):
            (self.home / ".bashrc").write_text(given)
            done = subprocess.run(["bash", "-ic", launch.command("claude-2", "s")], capture_output=True, text=True, start_new_session=True)
            self.assertEqual(done.stdout.splitlines()[-1:], ["/w/my claude --resume s"], given)

    def test_runs_a_shortcut_where_it_belongs(self):
        shortcut = json.dumps({"run": "pwd; mine; exit 3", "folder": "~/work/app"})
        self.script("mine", "print('找得到')")
        done = subprocess.run([sys.executable, str(ROOT / "ebbisle/launch.py"), "--run"], input=shortcut, capture_output=True, text=True)
        self.assertEqual((done.stdout.split(), done.returncode), ([str(self.app), "找得到"], 3))

    def windows(self, *accounts):
        """D:\\ 換成測試的資料夾。"""
        entries = [{"id": "claude", "tool": "claude", "name": "Claude", "where": "wsl"}, *accounts]
        store.accounts_file().write_text(json.dumps({"accounts": entries}))
        patch = mock.patch("ebbisle.accounts.to_linux", lambda folder: Path(folder.replace("D:\\", f"{self.home}/work/").replace("\\", "/")))
        patch.start()
        self.addCleanup(patch.stop)

    def test_a_project_on_windows_opens_with_its_own_tool(self):
        self.windows({"id": "claude-2", "tool": "claude", "name": "Win", "where": "windows", "folder": "D:\\set"})
        event = {"session_id": "w1", "cwd": "D:\\app", "hook_event_name": "UserPromptSubmit"}
        with mock.patch("ebbisle.projects.TEMPORARY", "/nowhere/"):
            sessions.handle("claude", event, 100, "claude-2")
        [one] = projects.recent()
        self.assertEqual((one["name"], one["account"], one["session"]), ("app", "claude-2", "w1"))
        self.assertEqual(projects.folder(one["id"]), str(self.app))
        self.assertIsNone(launch.on_windows("claude"))
        self.script("cmd", "import os, sys\nif sys.argv[3] != 'where':\n"
                           "    print(os.getcwd(), *sys.argv[1:], os.environ['CLAUDE_CONFIG_DIR'], os.environ['WSLENV'])")
        self.script("fakesh", "import sys\nprint('shell', *sys.argv[1:], flush=True)")
        cmd = mock.patch.dict(os.environ, {"EBBISLE_CMD": str(self.bin / "cmd")})
        cmd.start()
        self.addCleanup(cmd.stop)
        words, env = launch.on_windows("claude-2", "w1")
        self.assertEqual(words[1:], ["/d", "/c", "claude", "--resume", "w1"])
        done = subprocess.run(words, cwd=self.app, env=env, capture_output=True, text=True, check=True).stdout.split()
        self.assertEqual((done[0], done[-2]), (str(self.app), f"{self.home}/work/set"))
        self.assertIn("CLAUDE_CONFIG_DIR/p", done[-1].split(":"))
        ran = []
        self.addCleanup(os.chdir, os.getcwd())
        fake = mock.Mock(run=lambda words, env=None: ran.append((os.getcwd(), words)))
        with mock.patch("ebbisle.launch.subprocess", fake), mock.patch.dict(os.environ, SHELL="sh"), mock.patch("os.execvp") as left:
            launch.main([one["id"], "claude-2"])
        self.assertEqual((ran[0][0], ran[0][1][1:]), (str(self.app), ["/d", "/c", "claude"]))
        self.assertEqual(left.call_args[0], ("sh", ["sh", "-l"]))

    def test_starts_with_what_claude_on_windows_remembers_too(self):
        self.windows({"id": "claude-2", "tool": "claude", "name": "Win", "where": "windows", "folder": "D:\\set"})
        folder = self.home / "work/set/projects/x"
        folder.mkdir(parents=True)
        (folder / "s9.jsonl").write_text(json.dumps({"type": "user", "cwd": "D:\\app", "entrypoint": "cli"}, separators=(",", ":")))
        with mock.patch("ebbisle.projects.TEMPORARY", "/nowhere/"):
            self.assertEqual([(p["name"], p["account"], p["session"]) for p in projects.recent()], [("app", "claude-2", "s9")])
