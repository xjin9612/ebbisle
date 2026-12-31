import json
from pathlib import Path
from unittest import mock

from ebbisle import store
from ebbisle.collect import collect
from ebbisle.model import NotInstalled, ReadFailed, Reading, Window
from ebbisle.providers import load
from support import NOW, Fake, Sandbox


class CollectTest(Sandbox):
    def reading(self, used, reset=NOW + 3600, as_of=NOW):
        return Reading(as_of, [Window("w", "5 小時", used, reset, 300)])

    def history(self):
        return (store.data_dir() / "history.jsonl").read_text().splitlines()

    def test_new_provider_only_needs_the_interface(self):
        result = collect(sources=[Fake("new", self.reading(40)), Fake("gone", NotInstalled()), Fake("bug", KeyError("x"))])
        self.assertEqual([p["id"] for p in result["providers"]], ["new", "bug"])
        self.assertEqual(result["providers"][0]["windows"][0]["remaining_percent"], 60)
        self.assertIn("KeyError", result["providers"][1]["error"])

    def test_failure_keeps_last_numbers_and_their_time(self):
        collect(sources=[Fake("a", self.reading(40, as_of=NOW - 500))])
        entry = collect(sources=[Fake("a", ReadFailed("斷線"))])["providers"][0]
        self.assertEqual((entry["error"], entry["as_of"], entry["windows"][0]["used_percent"]), ("斷線", NOW - 500, 40))

    def test_failures_are_logged_once(self):
        for answer in (ReadFailed("斷線"), ReadFailed("斷線"), self.reading(40), self.reading(41), ReadFailed("斷線")):
            collect(sources=[Fake("a", answer)])
        lines = store.log_file().read_text().splitlines()
        self.assertEqual([line.split(" ", 2)[2] for line in lines], ["a: 斷線", "a: ok again", "a: 斷線"])

    def test_the_log_never_repeats_what_another_program_said(self):
        for answer in (KeyError("秘密"), ReadFailed("codex：秘密", brief="codex error 7")):
            entry = collect(sources=[Fake("a", answer)])["providers"][0]
            self.assertIn("秘密", entry["error"], "畫面上照樣看得到")
        text = store.log_file().read_text()
        self.assertNotIn("秘密", text)
        self.assertTrue("a: KeyError, collect.py:" in text and "a: codex error 7" in text, text)

    def test_one_with_a_new_format_does_not_stop_the_others(self):
        for strange in ({"used_percent": "40"}, {"used_percent": True}, {"used_percent": 4, "resets_at": "soon"}, {"used_percent": 4, "minutes": [5]},
                        {"used_percent": float("nan")}, {"used_percent": 4, "resets_at": float("inf")}, {"used_percent": 4, "resets_at": 1e30}):
            result = collect(sources=[Fake("a", Reading(NOW, [Window("w", "x", **strange)])), Fake("b", self.reading(40))])
            self.assertEqual([p["id"] for p in result["providers"] if p["error"]], ["a"], strange)

    def test_times_are_whole_numbers(self):
        entry = collect(sources=[Fake("a", Reading(NOW + 0.5, [Window("w", "x", 40.5, NOW + 3600.5, 300.0)]))])["providers"][0]
        window = entry["windows"][0]
        self.assertEqual(json.dumps([entry["as_of"], window["used_percent"], window["resets_at"], window["minutes"]]), f"[{NOW}, 40.5, {NOW + 3600}, 300]")

    def test_reset_windows_are_blanked(self):
        for reading in (self.reading(90, NOW - 5), self.reading(90, None, NOW - 6 * 3600)):
            window = collect(sources=[Fake("a", reading)])["providers"][0]["windows"][0]
            self.assertEqual((window["used_percent"], window["reset"]), (None, True))

    def test_an_older_reading_never_replaces_a_newer_one(self):
        week = NOW + 86400
        def read(used, at, *more):
            return collect(sources=[Fake("a", Reading(at, [Window("w", "每週", used, week, 10080), *more]))])
        read(50, NOW - 10, Window("x", "x", 7, week))
        old = read(10, NOW - 3600)["providers"][0]  # 改讀對話紀錄，或另一個查詢比較慢
        self.assertEqual([(w["id"], w["used_percent"]) for w in old["windows"]], [("w", 50), ("x", 7)])
        self.assertEqual(old["as_of"], NOW - 10)
        self.assertEqual(sum(read(50, NOW)["trend"]["rows"][0]["values"]), 0, "沒有多用")
        self.assertEqual(read(40, NOW)["providers"][0]["windows"][0]["used_percent"], 40, "新的變少是真的")
        # 沒有寫時間的，不能因為合併就變新
        collect(sources=[Fake("a", Reading(NOW, [])), Fake("b", Reading(NOW - 10, [Window("s", "s", 8, week)]))])
        def b(at, *windows):
            reading = Reading(at, [Window(id, id, used, week) for id, used in windows])
            [_, entry] = collect(sources=[Fake("a", Reading(NOW, [])), Fake("b", reading)])["providers"]
            return {w["id"]: w["used_percent"] for w in entry["windows"]}
        self.assertEqual(b(NOW - 20, ("s", 7), ("w", 20)), {"s": 8, "w": 20})
        self.assertEqual(b(NOW - 15, ("s", 7), ("w", 30)), {"s": 8, "w": 30})
        self.assertEqual(b(NOW - 5, ("s", 8)), {"s": 8})
        self.assertEqual(b(NOW - 60, ("s", 8), ("w", 10)), {"s": 8}, "中間少了一次，還是比之前舊")
        self.assertEqual(b(NOW - 2, ("s", 8), ("w", 31)), {"s": 8, "w": 31})
        collect(sources=[Fake("a", Reading(NOW, [])), Fake("b", NotInstalled())])
        self.assertEqual(b(NOW - 60, ("s", 1), ("w", 1)), {}, "暫時找不到工具，之後改讀舊的紀錄")
        self.assertEqual(b(NOW - 1, ("s", 9), ("w", 32)), {"s": 9, "w": 32})
        read(60, NOW + 9999)
        self.assertEqual(read(41, NOW)["providers"][0]["windows"][0]["used_percent"], 41, "時鐘調過，不能卡在未來的讀數")

    def test_a_record_cut_short_does_not_stop_anything(self):
        for name in ("history.jsonl", "activity.jsonl"):
            (store.data_dir() / name).write_bytes(b'{"t": null, "provider": "a", "window": "w", "used_percent": 1, "resets_at": 1}\n' + "專案".encode()[:4])
        store.save_json(store.data_dir() / "latest.json", {"providers": [{"id": "a"}, {"id": "b", "as_of": 1, "windows": [{}]}, 7]})
        store.save_json(store.data_dir() / "sessions.json", {"sessions": {"claude:s": {"tool": "claude", "state": "running", "since": NOW, "project": "app"}}})
        for used in (10, 12):
            result = collect(sources=[Fake("a", Reading(NOW, [Window("w", "每週", used, NOW + 86400, 10080)]))])
        self.assertEqual(result["trend"]["rows"][0]["values"][-1], 2)
        self.assertEqual(len(store.read_rows(store.history_file())), 3, "不能接在寫到一半的後面")

    def test_history_only_records_changes(self):
        for used in (10, 10, 12):
            collect(sources=[Fake("a", self.reading(used))])
        self.assertEqual([json.loads(r)["used_percent"] for r in self.history()], [10, 12])

    def test_history_that_cannot_be_read_right_now_is_kept(self):
        line = json.dumps({"t": NOW, "provider": "a", "window": "w", "used_percent": 1, "resets_at": 1}) + "\n"
        store.history_file().write_text(line * (store.HISTORY_LIMIT // len(line) + 1))
        before = len(self.history())
        with mock.patch.object(Path, "read_bytes", side_effect=PermissionError("busy")):
            store.append_activity([])
            store._append(store.history_file(), [{"t": NOW}])
        self.assertEqual(len(self.history()), before + 1)

    def test_old_history_is_dropped(self):
        line = json.dumps({"t": NOW - 90 * 86400, "provider": "a", "window": "w", "used_percent": 1, "resets_at": 1}) + "\n"
        store.history_file().write_text(line * (store.HISTORY_LIMIT // len(line) + 1))
        collect(sources=[Fake("a", self.reading(10))])
        self.assertEqual(len(self.history()), 1)

    def test_only_keeps_the_others(self):
        both = [Fake("a", self.reading(1)), Fake("b", self.reading(2))]
        collect(sources=both)
        self.assertEqual(len(collect(["b"], both)["providers"]), 2)

    def test_three_builtin(self):
        self.assertEqual([p.id for p in load()], ["agy", "claude", "codex"])
