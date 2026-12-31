import json
import time
from unittest import mock

from ebbisle import check, extra, store
from ebbisle.collect import collect
from ebbisle.model import NotInstalled, ReadFailed, Reading, Window
from support import NOW, AccountBox, Fake

FABLE = {"account": "claude", "model": "Fable", "used_percent": 4, "resets_at": NOW + 86400}


class ExtraTest(AccountBox):
    def setUp(self):
        super().setUp()
        self.island()

    def use(self, command):
        store.save_json(store.island_dir() / "settings.used.json", {"limits_command": command})

    def answer(self, *rows):
        self.use(f"echo '{json.dumps(rows)}'")

    def claude(self, used=40, only=None):
        reading = used if isinstance(used, Exception) else Reading(NOW - 900, [Window("seven_day", "每週", used, NOW + 9999, 10080)])
        self.result = collect(only, [Fake("claude", reading), Fake("codex", Reading(NOW, []))])
        return self.result["providers"][0]

    def test_is_listed_with_its_account(self):
        self.answer(FABLE)
        main, fable = self.claude()["windows"]
        self.assertNotIn("model", main)
        self.assertEqual((fable["model"], fable["label"], fable["remaining_percent"], fable["error"]), ("Fable", "Fable 每週", 96, None))
        self.assertGreaterEqual(fable["as_of"], NOW, "和其他額度的時間分開算")
        self.assertEqual([row["name"] for row in self.result["trend"]["rows"]], ["claude", "claude · Fable"])
        self.assertEqual(self.result["providers"][1]["windows"], [])

    def test_a_failure_keeps_the_last_numbers_and_says_why(self):
        self.answer(FABLE, {**FABLE, "model": "Opus", "resets_at": None})
        self.claude()
        self.use("echo no; echo 登入過期 >&2; exit 3")
        for _ in range(2):
            entry = self.claude(50)
            self.assertEqual((entry["error"], entry["windows"][0]["used_percent"]), (None, 50), "不影響原本的額度")
            [fable] = [w for w in entry["windows"] if w.get("model")]
            self.assertEqual((fable["used_percent"], fable["error"]), (4, "查額外額度的指令失敗：登入過期"))
        [line] = store.log_file().read_text().splitlines()
        self.assertTrue(line.endswith("extra: exit 3"), line)
        self.use(None)
        self.assertEqual(len(self.claude()["windows"]), 1, "不用了就不再顯示")

    def test_nothing_it_says_is_logged(self):
        rows = [json.dumps([{**FABLE, "account": "秘密"}]), json.dumps([{**FABLE, "model": 7, "x": "秘密"}]), "秘密"]
        for command in (*(f"echo '{row}'" for row in rows), "echo 秘密 >&2; exit 1"):
            self.use(command)
            self.claude()
            self.assertTrue(self.result["extra_error"], command)
        self.assertNotIn("秘密", store.log_tail())

    def test_a_command_the_island_has_not_accepted_does_not_run(self):
        store.save_json(store.island_dir() / "settings.json", {"theme": "pink", "limits_command": "echo '[]'"})
        self.assertIsNone(extra.command())

    def test_does_not_mix_with_the_numbers_that_are_kept(self):
        self.answer(FABLE)
        self.claude()
        entry = self.claude(ReadFailed("斷線"))
        self.assertEqual([w["id"] for w in entry["windows"]], ["seven_day", "model:Fable:10080"])
        with mock.patch("ebbisle.extra.run") as read:
            entry = self.claude(only=["claude"])
        self.assertFalse(read.called, "只查一家時不執行")
        self.assertEqual([w["id"] for w in entry["windows"]], ["seven_day", "model:Fable:10080"])

    def test_is_listed_even_when_the_tool_is_not_installed(self):
        self.answer(FABLE)
        entry = self.claude(NotInstalled())
        self.assertEqual((entry["id"], [w["model"] for w in entry["windows"]]), ("claude", ["Fable"]))
        self.use("exit 1")
        self.assertEqual(self.claude(NotInstalled())["windows"][0]["remaining_percent"], 96, "沿用上次的")
        self.use(None)
        self.assertEqual([p["id"] for p in (self.claude(NotInstalled()), self.result)[1]["providers"]], ["codex"])

    def test_a_slower_lookup_does_not_bring_back_the_old_number(self):
        def found(at, **used):
            rows = [{**FABLE, "model": model, "used_percent": n} for model, n in used.items()]
            answer = (None, "x", "x", at) if not used else (extra.parse(json.dumps(rows), {"claude"}, int(at)), None, None, at)
            with mock.patch("ebbisle.collect._read_extra", return_value=answer):
                windows = self.claude()["windows"][1:]
            return {w["model"]: w["used_percent"] for w in windows}
        found(NOW - 30, X=10, Y=10)
        new = {"X": 50, "Y": 50}
        self.assertEqual([found(NOW - 10, **new), found(NOW - 10.5, X=30), found(NOW - 20), found(NOW - 15, X=50, Y=30), found(NOW, **new)], [new] * 5)
        self.assertEqual([sum(row["values"]) for row in self.result["trend"]["rows"][1:]], [40, 40])
        self.assertEqual(found(NOW, X=50), {"X": 50}, "新的查詢沒有，就是不見了")
        found(NOW)
        found(NOW - 1, X=9)
        self.assertEqual((self.result["extra_error"], self.result["providers"][0]["windows"][1]["used_percent"]), ("x", 50), "失敗的原因也是比較新的那次")

    def test_one_model_may_have_two_limits(self):
        short = {**FABLE, "used_percent": 10, "minutes": 300, "resets_at": NOW + 3600}
        self.answer(short, {**FABLE, "used_percent": 50})
        for _ in range(3):
            self.assertEqual([w["used_percent"] for w in self.claude()["windows"]], [40, 10, 50])
        self.assertEqual(len(store.read_rows(store.history_file())), 3, "數字沒有變")
        self.answer(FABLE, FABLE)
        self.claude()
        self.assertIn("Fable", self.result["extra_error"])

    def test_turning_it_off_while_it_is_running(self):
        def slow(_):
            self.use(None)
            self.claude()
            return json.dumps([FABLE])
        self.answer(FABLE)
        with mock.patch("ebbisle.extra.run", slow):
            self.assertEqual(len(self.claude()["windows"]), 1)

    def test_turning_it_off_wins_over_a_slow_lookup(self):
        fable = ({"claude": extra.parse(json.dumps([FABLE]), {"claude"}, NOW)["claude"]}, None, None, NOW - 1)
        with mock.patch("ebbisle.collect._read_extra", return_value=fable):
            self.claude()
        self.use(None)
        self.assertEqual(len(self.claude()["windows"]), 1)
        with mock.patch("ebbisle.collect._read_extra", return_value=fable):
            self.assertEqual(len(self.claude()["windows"]), 1)

    def test_the_time_is_when_the_command_answered(self):
        real, nested = extra.parse, []
        def slow(*given):
            if not nested:
                nested.append(True)
                self.answer({**FABLE, "used_percent": 50})
                self.claude()
            return real(*given)
        self.answer({**FABLE, "used_percent": 30})
        with mock.patch("ebbisle.extra.parse", slow):
            self.assertEqual(self.claude()["windows"][1]["used_percent"], 50)

    def test_is_blanked_after_the_reset(self):
        self.answer({**FABLE, "resets_at": NOW - 5})
        self.assertEqual((self.claude()["windows"][1]["used_percent"], self.result["extra_error"]), (None, None))

    def test_a_stuck_command_is_ended(self):
        with mock.patch("ebbisle.extra.TIMEOUT", 0.3):
            started = time.time()
            with self.assertRaisesRegex(ReadFailed, "沒有結束"):
                extra.run("sleep 20 | cat")
            self.assertLess(time.time() - started, 5)

    def test_refuses_what_it_does_not_understand(self):
        wrong = ({"used_percent": 101}, {"used_percent": "4"}, {"used_percent": True}, {"model": ""}, {"model": "a\nb"}, {"model": 1},
                 {"resets_at": "soon"}, {"minutes": 0}, {"used_percent": float("nan")}, {"resets_at": float("inf")})
        for text in ("", "oops", "{}x", '{"a": 1}', "[1]", "[{}]", *(json.dumps([{**FABLE, **bad}]) for bad in wrong)):
            with self.subTest(text), self.assertRaisesRegex(ReadFailed, "看不懂"):
                extra.parse(text, {"claude"}, NOW)
        with self.assertRaisesRegex(ReadFailed, "claude-9"):
            extra.parse(json.dumps([{**FABLE, "account": "claude-9"}]), {"claude"}, NOW)
        self.assertEqual(extra.parse("[]", set(), NOW), {})

    def test_the_check_page_says_whether_it_works(self):
        def row():
            return {one["name"]: one for one in check.run()}.get("額外的額度")

        self.assertIsNone(row())
        self.answer(FABLE)
        self.claude()
        self.assertEqual(row()["state"], "good")
        self.use("nothing-like-this")
        self.claude()
        self.assertEqual(row()["state"], "bad")
        self.assertIn("not found", row()["detail"])
