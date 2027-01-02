import json
import os
import shlex
import shutil
import subprocess
import unittest
from unittest import mock

from ebbisle import accounts, homes, launch, setup, store
from ebbisle.ask import answer
from ebbisle.collect import collect
from ebbisle.model import ReadFailed
from ebbisle.providers import codex, tools
from support import NOW, AccountBox, Fake, told

FISH = shutil.which("fish")


class HomesTest(AccountBox):
    """`work/.claude` 和 `work/.codex` 是使用者在 shell 裡換的資料夾。"""

    def setUp(self):
        super().setUp()
        self.shell = self.home / "sh"
        self.exports(CLAUDE_CONFIG_DIR=self.second)
        patch = mock.patch.dict(os.environ, SHELL=str(self.shell))
        patch.start()
        self.addCleanup(patch.stop)

    def exports(self, **variables):
        """登入 shell 的設定檔寫了這些，還會印一些字。"""
        lines = "".join(f"export {name}='{value}'\n" for name, value in variables.items())
        self.shell.write_text(f"#!/bin/sh\n{lines}printf '\\033[5 q歡迎'\nexec /bin/sh -c \"$2\"\n")
        self.shell.chmod(0o755)

    def hooked(self, folder):
        file = folder / "settings.json"
        return file.exists() and "hook claude" in file.read_text()

    def test_follows_the_folder_your_shell_points_to(self):
        self.assertEqual(self.run_cli("setup").returncode, 0)
        self.assertEqual((self.hooked(self.second), self.hooked(self.home / ".claude")), (True, False))
        [account] = [a for a in accounts.load(tools()) if a.tool == "claude"]
        self.assertEqual(account.home(), self.second)
        self.run_cli("setup", "--remove")
        self.assertFalse(self.hooked(self.second))

    def test_moves_when_it_changes(self):
        default = self.home / ".claude"
        self.exports()
        setup.install()
        self.exports(CLAUDE_CONFIG_DIR=self.second)
        setup.install()
        [account] = [a for a in accounts.load(tools()) if a.tool == "claude"]
        self.assertEqual((account.home(), self.hooked(self.second)), (self.second, True))
        self.exports()
        setup.install()
        setup.install()
        self.assertTrue(self.hooked(default))
        setup.run(True)
        self.assertEqual((self.hooked(default), self.hooked(self.second)), (False, False), "移除時連以前用過的一起")

    def test_a_folder_that_is_not_there_is_said(self):
        setup.install()
        away = self.second.rename(self.home / "away")
        self.assertIn(str(self.second), told([one for one in setup.install() if one.failed]))
        self.exports()
        setup.install()
        self.assertEqual([str(self.second) in one.text for one in setup.run(True) if one.missing], [True])
        away.rename(self.second)
        setup.run(True)
        self.assertFalse(self.hooked(self.second), "掛載回來再試一次就清得掉")

    def test_the_same_folder_written_another_way_is_not_a_move(self):
        setup.install()
        link = self.home / "link"
        link.symlink_to(self.second)
        for same in (f"{self.second}/", link):
            self.exports(CLAUDE_CONFIG_DIR=same)
            self.assertNotIn("已移除", told(setup.install()))
            self.assertTrue(self.hooked(self.second))

    def test_going_back_to_a_folder_another_account_took(self):
        setup.install()
        accounts.add(tools(), "claude", "另一個", folder=str(self.home / ".claude"))
        self.exports()
        setup.install()
        one, other = [a.home() for a in accounts.load(tools()) if a.tool == "claude"]
        self.assertNotEqual(one, other)
        self.assertNotIn("--account", (self.second / "settings.json").read_text())
        self.assertEqual(launch.command("claude"), f"CLAUDE_CONFIG_DIR={self.second} claude")

    def test_a_windows_account_keeps_its_folder(self):
        folder = self.island() / ".claude"
        folder.mkdir()
        accounts.add(tools(), "claude", "W", where=accounts.WINDOWS)
        self.exports(CLAUDE_CONFIG_DIR=folder)
        self.assertEqual(homes.moved(), {})
        self.assertIn(shlex.quote(str(folder)), launch.command("claude"))
        folder.rename(self.home / "away")
        self.assertEqual([str(folder) in one.text for one in setup.run(True) if one.missing], [True])

    def test_a_folder_another_tool_uses_now_is_still_cleaned(self):
        shared = self.home / "shared"
        shared.mkdir()
        self.exports(CLAUDE_CONFIG_DIR=shared)
        setup.install()
        self.exports(CODEX_HOME=shared)
        setup.install()
        self.assertTrue(self.hooked(shared) and (shared / "hooks.json").exists())
        setup.run(True)
        self.assertFalse(self.hooked(shared) or json.loads((shared / "hooks.json").read_text()))

    def test_running_inside_another_account_changes_nothing(self):
        self.exports()
        with mock.patch.dict(os.environ, CLAUDE_CONFIG_DIR=str(self.second)):
            self.run_cli("setup")
        self.assertEqual((self.hooked(self.second), self.hooked(self.home / ".claude")), (False, True))

    def test_keeps_the_last_answer_when_the_shell_says_nothing(self):
        setup.install()
        self.shell.write_text("#!/bin/sh\nexit 1\n")
        setup.install()
        self.assertTrue(self.hooked(self.second))

    def test_an_account_you_added_keeps_its_folder(self):
        accounts.add(tools(), "claude", "工作", folder=str(self.second))
        for _ in range(2):
            self.assertNotIn("沒有修改", told(setup.install()))
        self.assertIn("--account claude-2", (self.second / "settings.json").read_text())
        self.assertTrue(self.hooked(self.home / ".claude"))
        link = self.home / "link"
        link.symlink_to(self.second)
        self.script("claude", "import os\nprint(os.environ.get('CLAUDE_CONFIG_DIR'))")
        for id, used in (("claude", "None"), ("claude-2", str(self.second))):
            for before in (str(self.second), f"{self.second}/", str(link), "/elsewhere"):
                env = {**os.environ, "CLAUDE_CONFIG_DIR": before}
                done = subprocess.run(["bash", "-c", launch.command(id)], env=env, capture_output=True, text=True, check=True)
                expected = before if id == "claude" and before == "/elsewhere" else used
                self.assertEqual(done.stdout.strip(), expected, "開工頁啟動的要是選的那個帳號")
        self.second.rename(self.home / "away")
        for before in (str(self.second), f"{self.second}/"):
            env = {**os.environ, "CLAUDE_CONFIG_DIR": before}
            done = subprocess.run(["bash", "-c", launch.command("claude")], env=env, capture_output=True, text=True, check=True)
            self.assertEqual(done.stdout.strip(), "None", "資料夾暫時不在也一樣")
        with mock.patch.dict(os.environ, {"SHELL": "/usr/bin/fish"}):
            self.assertNotIn("unset", launch.command("claude"), "fish 沒有 unset")

    @unittest.skipUnless(FISH, "沒有 fish")
    def test_an_account_you_added_is_not_used_from_fish(self):
        accounts.add(tools(), "claude", "工作", folder=str(self.second))
        self.script("claude", "import os\nprint(os.environ.get('CLAUDE_CONFIG_DIR'))")
        config = self.home / ".config/fish/config.fish"
        config.parent.mkdir(parents=True)
        with mock.patch.dict(os.environ, {"SHELL": FISH}):
            line = launch.command("claude")
        env = {k: v for k, v in os.environ.items() if k != "CLAUDE_CONFIG_DIR" and not k.startswith("XDG_")}

        def fish(run):
            return subprocess.run([FISH, "-lc", run], env=env, capture_output=True, text=True).stdout.strip()

        for before, used in ((self.second, "None"), ("/elsewhere", "/elsewhere")):
            for written, once in ((f"set -gx CLAUDE_CONFIG_DIR {before}", "true"), ("", f"set -Ux CLAUDE_CONFIG_DIR {before}")):
                config.write_text(written)
                fish(once)
                self.assertEqual([fish(line), fish("echo $CLAUDE_CONFIG_DIR")], [used, str(before)], "只影響這一次，使用者的設定要留著")

    def test_codex_is_asked_about_the_same_folder(self):
        place = self.home / "work/.codex"
        self.script("codex", "import os\nprint(os.environ.get('CODEX_HOME'), file=open(os.environ['EBBISLE_HOME'] + '/seen', 'w'))\nraise SystemExit(1)")
        for exported, seen in (({"CODEX_HOME": place}, str(place)), ({}, "None")):
            self.exports(**exported)
            homes.follow()
            with self.assertRaises(ReadFailed):
                codex.Codex(accounts.Account("codex", "codex", "Codex")).read()
            self.assertEqual((store.data_dir() / "seen").read_text().strip(), seen)

    def test_the_checkup_notices(self):
        self.exports()
        self.island()
        setup.install()
        collect(sources=[Fake("claude", Exception("x"))])
        store.append_activity([{"t": NOW - 60, "end": NOW, "tool": "claude", "project": "app"}])

        def alerts():
            return next(row for row in answer({"do": "check"})["checks"] if row["name"] == "Claude 的提醒")

        self.assertEqual(alerts()["state"], "good")
        before = json.dumps(sorted(str(p) for p in self.home.rglob("*")))
        self.exports(CLAUDE_CONFIG_DIR=self.second)
        row = alerts()
        self.assertEqual((row["state"], row["fix"], str(self.second) in row["detail"]), ("bad", True, True))
        self.assertEqual(json.dumps(sorted(str(p) for p in self.home.rglob("*"))), before, "檢查不改設定")
        setup.install()
        self.assertEqual(alerts()["state"], "good")
