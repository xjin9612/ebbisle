import json
import os
import shutil
from unittest import mock

from ebbisle import accounts, providers, setup, store
from ebbisle.ask import answer
from ebbisle.collect import collect
from ebbisle.model import NotInstalled, ReadFailed, Reading, Window
from support import NOW, AccountBox, Fake, told


class CheckTest(AccountBox):
    def setUp(self):
        super().setUp()
        self.island()
        self.usage(claude=Reading(NOW - 120, [Window("5h", "5 小時", 40)]), codex=ReadFailed("尚未登入"), agy=NotInstalled())
        setup.run(False)

    def usage(self, **answers):
        collect(sources=[Fake(id, answer) for id, answer in answers.items()])

    def rows(self):
        reply = answer({"do": "check"})
        self.assertIsNone(reply["error"])
        return {row["name"]: row for row in reply["checks"]}

    def told(self, tool, at):
        store.append_activity([{"t": at - 60, "end": at, "tool": tool, "project": "app"}])

    def test_says_what_works_and_what_does_not(self):
        self.told("claude", NOW - 300)
        rows = self.rows()
        self.assertEqual({name: row["state"] for name, row in rows.items()}, {
            "把工作狀態傳給小島": "good", "Claude 的用量": "good", "Claude 的提醒": "good",
            "Codex 的用量": "bad", "Codex 的提醒": "unsure", "Antigravity": "absent",
        })
        self.assertIn("2 分鐘前", rows["Claude 的用量"]["detail"])
        self.assertIn("5 分鐘前", rows["Claude 的提醒"]["detail"])
        self.assertEqual(rows["Codex 的用量"]["detail"], "尚未登入")
        self.assertIn("/hooks", rows["Codex 的提醒"]["detail"])
        self.assertFalse(any(row["fix"] for row in rows.values()))

    def test_old_news_does_not_count(self):
        self.told("claude", NOW - 8 * 86400)
        self.assertEqual(self.rows()["Claude 的提醒"]["state"], "unsure")
        # 還在跑的工作也算有消息
        store.save_json(store.data_dir() / "sessions.json", {"sessions": {"claude:s": {"tool": "claude", "seen": NOW}}})
        self.assertEqual(self.rows()["Claude 的提醒"]["state"], "good")

    def test_antigravity_hooks_you_turned_off(self):
        file = self.home / ".gemini/config/hooks.json"
        file.parent.mkdir(parents=True)
        setup.run(False)
        self.told("agy", NOW)
        self.assertEqual(self.rows()["Antigravity 的提醒"]["state"], "good")
        config = json.loads(file.read_text())
        config["ebbisle"]["enabled"] = False
        file.write_text(json.dumps(config))
        row = self.rows()["Antigravity 的提醒"]
        self.assertEqual((row["state"], row["fix"], "enabled" in row["detail"]), ("bad", False, True), "重新安裝也不會打開，所以不給「修好」")

    def test_finds_every_way_the_settings_can_be_broken(self):
        file = self.home / ".claude/settings.json"
        good = json.loads(file.read_text())

        def state(change):
            config = json.loads(json.dumps(good))
            change(config)
            file.write_text(json.dumps(config))
            before = file.read_bytes()
            row = self.rows()["Claude 的提醒"]
            self.assertEqual(file.read_bytes(), before, "檢查不能改設定檔")
            return row["state"], row["fix"]

        self.told("claude", NOW)
        mine = {"hooks": [{"type": "command", "command": "lint"}]}
        self.assertEqual(state(lambda c: None), ("good", False))
        self.assertEqual(state(lambda c: c["hooks"]["Stop"].append(mine)), ("good", False), "使用者自己的加在後面")
        self.assertEqual(state(lambda c: c["hooks"].pop("Stop")), ("bad", True))
        self.assertEqual(state(lambda c: c.pop("hooks")), ("bad", True))
        self.assertEqual(state(lambda c: c.pop("statusLine")), ("bad", True))
        self.assertEqual(state(lambda c: c["hooks"]["Stop"][0]["hooks"][0].update(command="python3 -m ebbisle hook old")), ("bad", True))
        self.assertEqual(state(lambda c: c.update(disableAllHooks=True)), ("bad", False))
        file.write_text("{ // 註解")
        row = self.rows()["Claude 的提醒"]
        self.assertEqual((row["state"], row["fix"]), ("bad", False))
        self.assertIn(str(file), row["detail"])
        file.unlink()
        self.assertTrue(self.rows()["Claude 的提醒"]["fix"])
        setup.run(False)
        self.assertEqual(self.rows()["Claude 的提醒"]["state"], "good", "重新設定就會好")

    def test_a_tool_that_was_never_used_cannot_be_fixed_yet(self):
        shutil.rmtree(self.home / ".codex")
        row = self.rows()["Codex 的提醒"]
        self.assertEqual((row["state"], row["fix"]), ("unsure", False))

    def test_a_tool_that_is_used_but_cannot_be_found(self):
        self.told("agy", NOW)
        rows = self.rows()
        self.assertNotIn("Antigravity", rows)
        self.assertEqual(rows["Antigravity 的用量"]["state"], "unsure")

    def test_claude_on_windows_keeps_its_own_line(self):
        file = self.home / "Users/me/.claude/settings.json"
        file.parent.mkdir()
        file.write_text(json.dumps({"statusLine": {"type": "command", "command": "mine"}}))
        patch = mock.patch.dict(os.environ, {"WSL_DISTRO_NAME": "Ubuntu"})
        patch.start()
        self.addCleanup(patch.stop)
        accounts.add(providers.tools(), "claude", "Claude Windows", accounts.WINDOWS)
        self.assertIn("沒有改", told(setup.run(False)))
        self.usage(**{"claude-2": ReadFailed("對話一次就會出現")})
        row = self.rows()["Claude Windows 的用量"]
        self.assertEqual(row["state"], "bad")
        self.assertIn("statusline", row["detail"])
        self.assertFalse(self.rows()["Claude Windows 的提醒"]["fix"], "修好也不會換掉它")
        # 桌面版讀得到就沒有問題
        self.usage(**{"claude-2": Reading(NOW, [Window("5h", "5 小時", 40)])})
        self.assertEqual(self.rows()["Claude Windows 的用量"]["state"], "good")

    def test_one_account_does_not_speak_for_another(self):
        new = accounts.add(providers.tools(), "codex", "Codex work", folder=str(self.home / "work/.codex"))
        setup.run(False)
        self.usage(**{"claude": NotInstalled(), "codex": ReadFailed("x"), new.id: ReadFailed("x")})
        self.told("codex", NOW - 60)
        self.assertEqual([self.rows()[name]["state"] for name in ("Codex 的提醒", "Codex work 的提醒")], ["unsure"] * 2, "舊的紀錄沒寫是誰")
        store.append_activity([{"t": NOW - 60, "end": NOW, "tool": "codex", "account": new.id, "project": "app"}])
        self.assertEqual([self.rows()[name]["state"] for name in ("Codex 的提醒", "Codex work 的提醒")], ["unsure", "good"])

    def test_a_broken_record_does_not_stop_the_check(self):
        store.save_json(store.data_dir() / "sessions.json", {"sessions": {"claude:s": {"seen": NOW}}})
        self.assertIn("Claude 的提醒", self.rows())

    def test_every_tool_is_checked(self):
        (self.home / ".gemini").mkdir()
        setup.run(False)
        for account in accounts.load(providers.tools()):
            self.assertIsNone(setup.problem(account), account.id)
            setup.file_of(account).unlink()
            self.assertTrue(setup.problem(account), account.id)

    def test_an_island_that_cannot_be_written(self):
        name = "把工作狀態傳給小島"
        folder = store.island_dir()
        left = set(os.listdir(folder))
        self.assertEqual(self.rows()[name]["state"], "good")
        self.assertEqual(set(os.listdir(folder)), left, "試寫的檔案要刪掉")
        folder.rename(folder.with_name("gone"))
        self.assertEqual(self.rows()[name]["state"], "bad")
        (store.data_dir() / "island.json").unlink()
        self.assertEqual(self.rows()[name]["state"], "bad")
