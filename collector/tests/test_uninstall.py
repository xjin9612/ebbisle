import io
import json
import os
import shutil
import subprocess
import sys
import zipfile
from unittest import mock

from ebbisle import accounts, install, setup, store
from ebbisle.providers import tools
from support import ROOT, AccountBox

HERE = ROOT / "ebbisle"


def archive():
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as zip:
        for file in HERE.rglob("*"):
            if file.suffix in (".py", ".json"):
                zip.write(file, f"ebbisle/{file.relative_to(HERE)}")
    return out.getvalue()


class UninstallTest(AccountBox):
    def setUp(self):
        super().setUp()
        self.target = self.home / "share/ebbisle"
        self.claude = self.home / ".claude/settings.json"
        self.claude.write_text(json.dumps({"model": "opus", "statusLine": {"type": "command", "command": "mine"}}))
        # 狀態資料夾用預設的位置
        del os.environ["EBBISLE_HOME"]
        self.state = self.home / ".local/state/ebbisle"
        self.assertEqual(self.installer("--build", "abc").returncode, 0)
        self.assertEqual(json.loads((self.target / install.LIST).read_text())["build"], "abc")

    def installer(self, *options):
        code = (HERE / "install.py").read_text()
        return subprocess.run([sys.executable, "-c", code, str(self.target), *options], input=archive(), capture_output=True)

    def remove(self, *options):
        """和小島一樣：用它帶來的程式做。"""
        done = self.installer("--remove", *options)
        return json.loads(done.stdout), done

    def config(self):
        return json.loads(self.claude.read_text())

    def test_leaves_nothing_behind(self):
        caches = {name: value for name, value in os.environ.items() if name != "PYTHONDONTWRITEBYTECODE"}
        subprocess.run([sys.executable, "-m", "ebbisle", "setup"], cwd=self.target, env=caches, capture_output=True, check=True)
        self.assertTrue(list(self.target.rglob("__pycache__")))
        answer, done = self.remove()
        self.assertEqual((answer["done"], answer["left"], done.returncode), (True, [], 0), done.stderr)
        self.assertEqual(self.config(), {"model": "opus", "statusLine": {"type": "command", "command": "mine"}})
        self.assertFalse(self.target.exists())
        self.assertTrue(self.state.exists(), "沒說要刪的留著")
        answer, _ = self.remove("--purge")
        self.assertEqual((answer["done"], answer["left"]), (True, []), "再按一次也可以")
        self.assertFalse(self.state.exists())

    def test_stops_before_deleting_when_a_hook_cannot_go(self):
        good = self.claude.read_text()
        self.claude.write_text("{ // 註解")
        answer, _ = self.remove("--purge")
        self.assertFalse(answer["done"])
        self.assertIn(str(self.claude), "".join(answer["said"]))
        self.assertTrue((self.target / "ebbisle/run.py").exists() and self.state.exists())
        self.claude.write_text(good)
        self.assertTrue(self.remove()[0]["done"])

    def test_keeps_what_is_yours(self):
        (self.target / "ebbisle/mine.py").write_text("mine")
        (self.target / "ebbisle/text.py").write_text("changed")
        answer, _ = self.remove()
        self.assertEqual(answer["left"], [str(self.target)])
        self.assertEqual(sorted(f.name for f in self.target.rglob("*") if f.is_file()), ["mine.py", "text.py"])

    def test_works_when_the_installed_one_is_gone(self):
        shutil.rmtree(self.target)
        answer, _ = self.remove()
        self.assertEqual((answer["done"], answer["left"]), (True, []))
        self.assertNotIn("hooks", self.config())

    def test_never_deletes_a_repo_or_a_folder_you_chose(self):
        (self.target / ".git").mkdir()
        chosen = self.home / "chosen"
        with mock.patch.dict(os.environ, EBBISLE_HOME=str(chosen)):
            answer, _ = self.remove("--purge")
        self.assertEqual(answer["left"], [str(self.target), str(chosen)])
        self.assertTrue((self.target / "ebbisle/run.py").exists() and chosen.exists())

    def test_what_could_not_be_deleted_is_tried_again(self):
        locked = self.target / "ebbisle/providers"
        locked.chmod(0o500)
        self.addCleanup(lambda: locked.exists() and locked.chmod(0o700))
        self.assertEqual(install.delete(self.target), [self.target])
        self.assertTrue((locked / "codex.py").exists() and not (self.target / "ebbisle/run.py").exists())
        locked.chmod(0o700)
        (locked / "codex.py").chmod(0)
        self.assertEqual(install.delete(self.target), [self.target])
        (locked / "codex.py").chmod(0o600)
        self.assertEqual(install.delete(self.target), [])

    def test_says_which_hooks_it_could_not_reach(self):
        accounts.add(tools(), "claude", "工作", folder=str(self.second))
        self.second.rename(self.home / "away")
        answer, _ = self.remove()
        self.assertTrue(answer["done"])
        self.assertEqual([str(self.second) in one for one in answer["missing"]], [True])

    def test_by_hand(self):
        done = subprocess.run([sys.executable, "-m", "ebbisle", "uninstall", "--purge"], cwd=self.target, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("Claude Code：已移除", done.stdout)
        self.assertFalse(self.target.exists() or self.state.exists())

    def test_says_when_a_folder_is_not_there(self):
        """例如在沒有掛載的磁碟上。"""
        new = accounts.add(tools(), "claude", "工作", folder=str(self.second))
        setup.run(False)
        away = self.second.rename(self.home / "away")
        [result] = setup.run(False, [new])
        self.assertTrue(result.failed and str(self.second) in result.text)
        done = self.run_cli("accounts", "remove", new.id)
        self.assertEqual(done.returncode, 0)
        self.assertIn(f"工作：找不到 {self.second}，裡面的 hook 沒有拿掉", done.stdout)
        hook = json.loads((away / "settings.json").read_text())["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"]
        subprocess.run(hook, shell=True, input='{"session_id":"s","hook_event_name":"UserPromptSubmit"}', text=True, capture_output=True, check=True)
        self.assertEqual(store.load_json(store.data_dir() / "sessions.json").get("sessions", {}), {}, "留下的 hook 不再做任何事")
