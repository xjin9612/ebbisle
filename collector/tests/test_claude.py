import json
import subprocess
import sys

from ebbisle import claude_cache, sessions, store
from ebbisle.collect import collect
from ebbisle.model import NotInstalled, ReadFailed
from ebbisle.providers import claude
from support import NOW, ROOT, Sandbox, payload


class ClaudeTest(Sandbox):
    def window(self):
        return store.load_json(claude_cache.path())["windows"]["five_hour"]

    def test_idle_session_cannot_overwrite_or_refresh(self):
        reset = NOW + 3600
        claude_cache.record(payload(10, reset, "a", 1), NOW - 900)
        claude_cache.record(payload(30, reset, "b", 5), NOW - 600)
        claude_cache.record(payload(10, reset, "a", 1), NOW - 10)
        claude_cache.record(payload(30, reset, "b", 5), NOW)
        self.assertEqual((self.window()["used"], self.window()["as_of"]), (30, NOW - 600))
        claude_cache.record(payload(30, reset, "b", 6), NOW)
        self.assertEqual(self.window()["as_of"], NOW)

    def test_new_window_replaces_and_old_window_is_ignored(self):
        claude_cache.record(payload(90, NOW + 60), NOW)
        claude_cache.record(payload(2, NOW + 18000, api=2), NOW)
        claude_cache.record(payload(95, NOW + 60, "b"), NOW)
        self.assertEqual(self.window()["used"], 2)

    def test_a_fresh_answer_may_lower_the_number(self):
        claude_cache.record(payload(80, NOW + 3600, api=1), NOW - 60)
        claude_cache.record(payload(5, NOW + 3600, api=2), NOW)
        self.assertEqual(self.window()["used"], 5)

    def test_another_account_in_the_same_folder(self):
        def week(used, reset, session, api, at):
            limits = {"seven_day": {"used_percentage": used, "resets_at": NOW + reset * 86400}}
            claude_cache.record({"session_id": session, "cost": {"total_api_duration_ms": api}, "rate_limits": limits}, at)
            return store.load_json(claude_cache.path())["windows"]["seven_day"]["used"]
        week(90, 6, "a", 1, NOW - 3600)
        self.assertEqual(week(5, 2, "b", 1, NOW - 60), 90, "第一次看到，可能是重送舊的")
        self.assertEqual(week(7, 2, "b", 2, NOW - 30), 7, "真的有新回應")
        self.assertEqual(week(90, 6, "a", 1, NOW), 7, "前一個帳號的對話只是重送")
        week(8, 6, "b", 3, NOW)
        self.assertEqual(week(90, 6, "a", 1, NOW), 8, "重置時間剛好一樣")
        self.assertEqual(week(90, 9, "a", 1, NOW + 7 * 86400), 8, "已經過了重置時間也一樣")
        self.assertEqual([week(*one, None, NOW) for one in ((9, 9, "c"), (3, 2, "b"), (9, 9, "c"))], [9, 3, 3], "沒有進度時，只是重送的也不算")

    def test_the_first_answer_of_a_new_session_counts(self):
        claude_cache.record(payload(90, NOW + 9999, "a"), NOW - 60)
        claude_cache.record({"session_id": "b"}, NOW - 30)  # 還沒有回應
        self.assertEqual(self.window()["used"], 90)
        claude_cache.record(payload(5, NOW + 3600, "b"), NOW)
        self.assertEqual(self.window()["used"], 5)
        for n in range(200):
            claude_cache.record({"session_id": f"other-{n}"}, NOW)
        claude_cache.record(payload(90, NOW + 9999, "a"), NOW)
        self.assertEqual(self.window()["used"], 5, "很久沒用的對話重送的也認得出來")

    def test_each_limit_keeps_its_own_time(self):
        store.save_json(claude_cache.path(), {"windows": {
            "five_hour": {"used": 90, "resets_at": None, "as_of": NOW - 86400}, "seven_day": {"used": 5, "resets_at": NOW + 86400, "as_of": NOW},
        }})
        [entry] = collect(sources=[claude.PROVIDER()])["providers"]
        self.assertEqual([(w["used_percent"], w["as_of"]) for w in entry["windows"]], [(None, NOW - 86400), (5, NOW)])

    def test_reads_only_the_island_owner(self):
        self.desktop(NOW - 60, 36)
        self.assertEqual(len(claude._desktop_files()), 1)
        sessions.connect_island(str(self.home), str(self.home / "Users/other"))
        self.assertEqual(claude._desktop_files(), [])
        sessions.connect_island(str(self.home))
        self.assertEqual(claude._desktop_files(), [], "不知道是誰就不找")

    def desktop(self, at, five):
        sessions.connect_island(str(self.home), str(self.home / "Users/me"))
        file = self.home / "Users/me/AppData/Roaming/Claude/plan-usage-history.json"
        file.parent.mkdir(parents=True)
        file.write_text(json.dumps({"samples": [{"t": at * 1000, "u": {"fh": five, "sd": 8}}]}))

    def test_newer_desktop_sample_wins_and_borrows_reset(self):
        claude_cache.record(payload(10, NOW + 3600), NOW - 600)
        self.desktop(NOW - 60, 36)
        reading = claude.PROVIDER().read()
        self.assertEqual((reading.windows[0].used_percent, reading.windows[0].resets_at), (36, NOW + 3600))
        self.assertEqual((reading.windows[1].id, reading.windows[1].used_percent), ("seven_day", 8))

    def test_missing_and_waiting(self):
        with self.assertRaises(NotInstalled):
            claude.PROVIDER().read()
        (self.home / ".claude").mkdir()
        with self.assertRaises(ReadFailed):
            claude.PROVIDER().read()

    def test_statusline_command_chains_and_survives_garbage(self):
        def run(data, *a):
            return subprocess.run([sys.executable, "-m", "ebbisle", "statusline", *a], input=data, capture_output=True, text=True, cwd=ROOT)
        self.assertEqual(run(json.dumps(payload(25, NOW + 99))).stdout, "5 小時 剩 75%\n")
        self.assertIn('"session_id"', run(json.dumps(payload(25, NOW + 99)), "--then", "cat").stdout)
        self.assertEqual(run("not json", "--then", "echo hi").stdout, "hi\n")
        self.assertEqual(run("{}", "--then=echo hi").stdout, "hi\n")
        for strange in ("[]", '{"rate_limits": [1]}', '{"rate_limits": {"five_hour": {"used_percentage": "4"}}}'):
            self.assertEqual((run(strange).returncode, run(strange).stderr), (0, ""), strange)
