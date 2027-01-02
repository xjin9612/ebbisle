import json
import os
import shlex
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path
from unittest import mock

from ebbisle import accounts, install, sessions, setup
from support import ROOT, Sandbox, told

EVERY_FILE = (".claude/settings.json", ".codex/hooks.json", ".gemini/config/hooks.json")


def with_path(_, arguments, original=""):
    """以前的寫法，一樣要認得是自己加的。"""
    then = f" --then {shlex.quote(original)}" if original else ""
    return f"PYTHONPATH={shlex.quote(str(ROOT))} python3 -m ebbisle {arguments}{then}"


def unguarded(_, arguments, original=""):
    """也是以前的寫法：檔案不在時沒有處理。"""
    then = f" --then {shlex.quote(original)}" if original else ""
    return f"python3 -E {shlex.quote(str(ROOT / 'ebbisle/run.py'))} {arguments}{then}"


def commands(value):
    """設定檔裡所有的指令。"""
    if isinstance(value, list):
        return [found for one in value for found in commands(one)]
    if isinstance(value, dict):
        return [found for key, one in value.items() for found in ([one] if key == "command" else commands(one))]
    return []


class SetupTest(Sandbox):
    def test_adds_and_removes_only_its_own(self):
        mine = {"matcher": "Bash", "hooks": [{"type": "command", "command": "lint"}]}
        claude_file = self.home / ".claude/settings.json"
        agy_file = self.home / ".gemini/config/hooks.json"
        for folder in (".claude", ".codex", ".gemini/config"):
            (self.home / folder).mkdir(parents=True)
        original = {"model": "opus", "statusLine": {"type": "command", "command": "bash 'my line.sh'", "padding": 0}, "hooks": {"Stop": [mine]}}
        claude_file.write_text(json.dumps(original))
        claude_file.chmod(0o644)
        agy_file.write_text(json.dumps({"gate": {"enabled": False}}))
        setup.run(False)
        once = claude_file.read_text()
        self.assertEqual(claude_file.stat().st_mode & 0o777, 0o644)
        self.assertIn("不需要修改", told(setup.run(False)))
        self.assertEqual(claude_file.read_text(), once)
        config = json.loads(once)
        self.assertEqual(config["hooks"]["Stop"][0], mine)
        self.assertEqual(len(config["hooks"]["Stop"]), 2)
        self.assertEqual(set(json.loads((self.home / ".codex/hooks.json").read_text())["hooks"]), set(sessions.EVENTS["codex"]))
        # 寫進去的指令真的能執行，也會接著跑原本的 statusline
        (self.home / "my line.sh").write_text("echo original")
        line = subprocess.run(config["statusLine"]["command"], shell=True, input="{}", capture_output=True, text=True, cwd=self.home)
        self.assertEqual(line.stdout, "original\n")
        hook = subprocess.run(config["hooks"]["Stop"][1]["hooks"][0]["command"], shell=True, input="{}", capture_output=True, text=True, cwd=self.home)
        self.assertEqual(hook.stdout, "{}\n")
        setup.run(True)
        self.assertEqual(json.loads(claude_file.read_text()), original)
        self.assertEqual(json.loads(agy_file.read_text()), {"gate": {"enabled": False}})

    def test_two_at_once_lose_nothing(self):
        file = self.home / "settings.json"
        for _ in range(20):
            file.write_text("{}")
            start = threading.Barrier(2)

            def change(key, start=start):
                start.wait()
                setup._edit(file, lambda config: config.update({key: 1}))

            both = [threading.Thread(target=change, args=(key,)) for key in "ab"]
            for one in both:
                one.start()
            for one in both:
                one.join()
            self.assertEqual(json.loads(file.read_text()), {"a": 1, "b": 1})

    def test_leaves_a_broken_file_alone(self):
        (self.home / ".claude").mkdir()
        file = self.home / ".claude/settings.json"
        file.write_text("{ // 註解")
        self.assertIn("Claude Code：沒有修改", told(setup.run(False)))
        self.assertEqual(file.read_text(), "{ // 註解")

    def test_antigravity_keeps_what_you_changed(self):
        self.everyone()
        file = EVERY_FILE[2]
        lint = {"type": "command", "command": "lint"}
        setup.run(False)
        config = self.config(file)
        config["ebbisle"]["Stop"][0]["command"] += " | my-format"
        config["ebbisle"].update(PostToolUse=[{"matcher": "*", "hooks": [lint]}], enabled=False)
        mine = {"ebbisle": {key: value for key, value in config["ebbisle"].items() if key != "PreInvocation"}}
        (self.home / file).write_text(json.dumps(config))
        for _ in range(2):
            setup.run(False)
            found = commands(self.config(file))
            self.assertEqual(sum(setup._is_ours(command) for command in found), len(sessions.EVENTS["agy"]))
            self.assertTrue(set(commands(mine)) <= set(found) and self.config(file)["ebbisle"]["enabled"] is False, found)
        self.assertIn("Antigravity：不需要修改", told(setup.run(False)))
        setup.run(True)
        self.assertEqual(self.config(file), mine)

    def test_a_line_that_only_mentions_ebbisle_is_yours(self):
        self.everyone()
        account = accounts.Account("claude", "claude", "Claude")
        ours, hook = setup._command(account, "statusline"), setup._command(account, "hook claude")
        tails = (" | my-format", "|my-format", "; date", " && date", " > ~/x", " --then 'a b' | my-format", " --then 'a b'|my-format", " 'unclosed")
        for line in ("python3 -m ebbisle --only claude", "python3 -m ebbisle statusline | my-format", *(ours + tail for tail in tails)):
            for command in (hook + " | tee ~/x", hook + "&", f"sh -c {shlex.quote(hook)}"):
                with self.subTest(line=line, command=command):
                    mine = {"statusLine": {"type": "command", "command": line}, "hooks": {"Stop": [{"hooks": [{"type": "command", "command": command}]}]}}
                    (self.home / EVERY_FILE[0]).write_text(json.dumps(mine))
                    setup.run(False)
                    self.assertTrue(self.config()["statusLine"]["command"].endswith(f"statusline --then {shlex.quote(line)}"))
                    self.assertIn("不需要修改", told(setup.run(False)))
                    setup.run(True)
                    self.assertEqual(self.config(), mine)

    def test_a_pipe_glued_to_the_state_folder_is_yours(self):
        self.everyone()
        account = accounts.Account("agy-2", "agy", "A", folder=str(self.home / ".gemini"))
        hook = setup._command(account, "hook agy")
        self.assertTrue(setup._is_ours(hook))
        for tail in ("|cat", ">~/x", ";date"):
            self.assertFalse(setup._is_ours(hook + tail), tail)

    def test_says_when_an_account_could_not_be_changed(self):
        self.everyone()
        (self.home / EVERY_FILE[0]).write_text("{ // 註解")
        for arguments in ([], ["--remove"]):
            done = subprocess.run([sys.executable, "-m", "ebbisle", "setup", *arguments], cwd=ROOT, capture_output=True, text=True)
            self.assertEqual((done.returncode, len(done.stdout.splitlines())), (install.PARTLY, 3), done.stderr)
        (self.home / EVERY_FILE[0]).write_text("{}")
        self.assertEqual(subprocess.run([sys.executable, "-m", "ebbisle", "setup"], cwd=ROOT, capture_output=True).returncode, 0)

    def everyone(self):
        for file in EVERY_FILE:
            (self.home / file).parent.mkdir(parents=True)

    def config(self, file=EVERY_FILE[0]):
        return json.loads((self.home / file).read_text())

    def test_never_runs_what_is_in_the_project(self):
        self.everyone()
        setup.run(False)
        written = {command for file in EVERY_FILE for command in commands(self.config(file))}
        self.assertEqual(len(written), 4, "三家的 hook 和 statusline")
        broken = self.home / "broken"
        broken.mkdir()
        (broken / "json.py").write_text("raise RuntimeError('json')")
        planted = self.home / "planted"
        shutil.copytree(broken, planted)
        (planted / "ebbisle").mkdir()
        (planted / "ebbisle/__init__.py").touch()
        (planted / "ebbisle/__main__.py").write_text("open('ran', 'w').close()")
        for command in sorted(written):
            for project in (planted, broken):
                for path in ("", ".", ":/nowhere"):
                    with self.subTest(command=command, project=project.name, PYTHONPATH=path):
                        done = subprocess.run(command, shell=True, input="{}", capture_output=True, text=True, cwd=project,
                                              env={**os.environ, "PYTHONPATH": path})
                        self.assertFalse((project / "ran").exists(), "執行了專案裡的程式")
                        self.assertEqual(done.returncode, 0, done.stderr)
                        if " hook " in command:
                            self.assertEqual(json.loads(done.stdout), {})
                        (project / "ran").unlink(missing_ok=True)

    def test_takes_over_what_was_written_another_way(self):
        self.everyone()
        for written in (with_path, unguarded):
            with self.subTest(written.__name__):
                self.take_over(written)

    def take_over(self, written):
        mine = {"matcher": "Bash", "hooks": [{"type": "command", "command": "python3 ~/scripts/ebbisle/run.py lint"}]}
        line = "bash 'my line.sh'"
        before = {"statusLine": {"type": "command", "command": line}, "hooks": {"Stop": [mine]}}
        for file in EVERY_FILE:
            (self.home / file).write_text(json.dumps(before if "claude" in file else {}))
        with mock.patch("ebbisle.setup._command", written):
            setup.run(False)
        self.assertEqual(self.config()["statusLine"]["command"], written(None, "statusline", line))
        backup = self.home / f"{EVERY_FILE[0]}.ebbisle.bak"
        original = backup.read_text()

        self.assertIn("/hooks", told(setup.run(False)), "Codex 的指令變了，要重新信任")
        self.assertEqual(backup.read_text(), original, "備份仍是動手之前的")
        for file in EVERY_FILE:
            self.assertFalse([c for c in commands(self.config(file)) if "ebbisle" in c and not c.startswith("[ -r ") and "scripts" not in c], file)
        config = self.config()
        self.assertTrue(config["statusLine"]["command"].endswith(f"ebbisle/run.py statusline --then {shlex.quote(line)}"))
        for event, groups in config["hooks"].items():
            self.assertEqual(sum(c.endswith("ebbisle/run.py hook claude") for c in commands(groups)), 1, event)
        self.assertEqual(config["hooks"]["Stop"][0], mine)
        self.assertEqual(set(config["hooks"]), set(sessions.EVENTS["claude"]))

        again = setup.run(False)
        self.assertTrue(all("不需要修改" in one.text and "/hooks" not in one.text for one in again), again)
        self.assertEqual(self.config(), config)

    def test_removes_both_the_old_and_the_new(self):
        mine = {"statusLine": {"type": "command", "command": "mine"}, "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "lint"}]}]}}
        self.everyone()
        for written in (with_path, unguarded, setup._command):
            for file in EVERY_FILE:
                (self.home / file).write_text(json.dumps({} if "gemini" in file else mine))
            with mock.patch("ebbisle.setup._command", written):
                setup.run(False)
            setup.run(True)
            self.assertEqual([self.config(file) for file in EVERY_FILE], [mine, mine, {}])

    def test_a_missing_collector_never_blocks_the_tool(self):
        """使用者沒有先移除 hook 就刪掉資料夾；結束代碼 2 會擋下每一則訊息。"""
        self.everyone()
        folder = self.home / "it's gone"
        shutil.copytree(ROOT / "ebbisle", folder / "ebbisle", ignore=shutil.ignore_patterns("__pycache__"))
        line = "x=(mine too); echo ${x[1]}; cat"  # bash 才懂的寫法

        def run(command):
            done = subprocess.run(command, shell=True, input="{}", capture_output=True, text=True, cwd=self.home)
            return done.returncode, done.stdout, done.stderr

        for original, said in (("", ""), (line, "too\n{}")):
            (self.home / EVERY_FILE[0]).write_text(json.dumps({"statusLine": {"type": "command", "command": original}} if original else {}))
            subprocess.run(["python3", "-m", "ebbisle", "setup"], cwd=folder, capture_output=True, check=True)
            hooks = {c for file in EVERY_FILE for c in commands(self.config(file)) if " hook " in c}
            shown = self.config()["statusLine"]["command"]
            self.assertEqual(len(hooks), 3)
            away = folder.rename(self.home / "away")
            self.assertEqual([run(hook) for hook in hooks], [(0, "{}\n", "")] * 3)
            self.assertEqual(run(shown), (0, said, ""))
            away.rename(folder)
            (folder / "ebbisle/sessions.py").rename(folder / "sessions.py")
            self.assertEqual([run(hook) for hook in hooks], [(0, "{}\n", "")] * 3, "檔案不齊")
            (folder / "sessions.py").rename(folder / "ebbisle/sessions.py")
            main = folder / "ebbisle/__main__.py"
            good = main.read_text()
            main.write_text("這個 Python 讀不懂(")
            self.assertEqual([run(hook) for hook in hooks], [(0, "{}\n", "")] * 3, "Python 太舊")
            main.write_text(good)
        self.assertEqual([run(f"{hook} --unknown")[:2] for hook in hooks], [(0, "{}\n")] * 3, "別的版本寫的")

    def test_ending_a_hook_ends_the_collector_too(self):
        self.everyone()
        setup.run(False)
        hook = next(c for c in commands(self.config()) if " hook " in c)
        with subprocess.Popen(["sh", "-c", hook], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL) as running:
            name = Path(f"/proc/{running.pid}/comm")
            for _ in range(100):
                if name.read_text().startswith("python"):
                    break
                time.sleep(0.02)
            self.assertTrue(name.read_text().startswith("python"), "shell 換成了 Python，結束它就不會留下別的")
            running.kill()

    def test_windows_claude_goes_on_when_wsl_fails(self):
        self.everyone()
        account = accounts.Account("claude-2", "claude", "W", accounts.WINDOWS, str(self.home / ".claude"))
        with mock.patch.dict(os.environ, {"WSL_DISTRO_NAME": "Ubuntu"}):
            setup.run(False, [account])
        hooks = {event: groups[0]["hooks"][0] for event, groups in self.config()["hooks"].items()}
        self.assertEqual([event for event, hook in hooks.items() if hook.get("onFailure")], ["PermissionRequest"])
        self.assertEqual(hooks["PermissionRequest"]["onFailure"], "continue")

    def test_a_folder_with_spaces(self):
        self.everyone()
        folder = self.home / "it's a folder"
        shutil.copytree(ROOT / "ebbisle", folder / "ebbisle", ignore=shutil.ignore_patterns("__pycache__"))
        (self.home / EVERY_FILE[0]).write_text(json.dumps({"statusLine": {"type": "command", "command": "echo mine"}}))

        def run(*arguments):
            return subprocess.run(["python3", "-m", "ebbisle", *arguments], cwd=folder, capture_output=True, text=True, check=True).stdout

        run("setup")
        config = self.config()
        for command, said in ((config["statusLine"]["command"], "mine\n"), (config["hooks"]["Stop"][0]["hooks"][0]["command"], "{}\n")):
            done = subprocess.run(command, shell=True, input="{}", capture_output=True, text=True, cwd=self.home)
            self.assertEqual((done.returncode, done.stdout), (0, said), done.stderr)
        self.assertEqual(run("setup").count("不需要修改"), 3)
        run("setup", "--remove")
        self.assertEqual(self.config(), {"statusLine": {"type": "command", "command": "echo mine"}})
