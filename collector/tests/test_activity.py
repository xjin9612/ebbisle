import json
from datetime import datetime

from ebbisle import activity, store
from support import NOW, SessionBox


class ActivityTest(SessionBox):
    def test_adds_up_each_hour(self):
        def at(day, hour, minute=0):
            return int(datetime(2026, 12, day, hour, minute).timestamp())
        def event(name, when, session="s", project="app"):
            return self.send("claude", name, when, session_id=session, cwd=f"/w/{project}")
        event("UserPromptSubmit", at(24, 23, 30))
        event("PostToolUse", at(25, 0, 10))
        event("Stop", at(25, 0, 15))
        event("UserPromptSubmit", at(25, 9))
        event("Interrupt", at(25, 9, 1))
        event("UserPromptSubmit", at(25, 9, 30), "lost", "web")  # 終端機被關掉，之後沒有消息
        event("UserPromptSubmit", at(25, 11, 50), "now", "web")
        result = activity.build(at(25, 12, 5))
        self.assertEqual(result["days"], [5, 6, 0, 1, 2, 3, 4])
        self.assertEqual((result["hours"][5][23], result["hours"][6][0], result["hours"][6][9]), (30, 5, 1), "中間 40 分鐘沒動靜，只算 30 分鐘")
        self.assertEqual((result["hours"][6][11], result["hours"][6][12], result["total"]), (10, 5, 51))
        self.assertEqual(result["projects"], [{"name": "app", "minutes": 36}, {"name": "web", "minutes": 15}])
        store.activity_file().write_bytes(b'oops\n{}\n{"t": null, "end": 1, "project": ""}\n[1]\n' + "專".encode()[:2])
        self.assertEqual(activity.build(at(25, 12, 5))["total"], 15)

    def test_sleep_counts_for_at_most_half_an_hour(self):
        hour = 3600
        start = NOW - 20 * hour
        for name, at in (("UserPromptSubmit", 0), ("PostToolUse", 600), ("PostToolUse", 600 + 8 * hour), ("Stop", 900 + 8 * hour)):
            self.send("claude", name, start + at)
        # 只有開始和結束，中間 45 分鐘沒有消息
        self.send("agy", "PreInvocation", start)
        self.send("agy", "Stop", start + 2700)
        minutes = {}
        for row in store.read_rows(store.activity_file()):
            minutes[row["tool"]] = minutes.get(row["tool"], 0) + (row["end"] - row["t"]) / 60
        self.assertEqual(minutes, {"claude": 10 + 30 + 5, "agy": 30})

    def test_a_new_prompt_does_not_lose_the_time_before_it(self):
        self.send("claude", "UserPromptSubmit", NOW - 600)
        self.send("claude", "UserPromptSubmit", NOW - 300)
        self.send("claude", "Notification", NOW - 60, notification_type="permission_prompt")
        rows = [json.loads(line) for line in store.activity_file().read_text().splitlines()]
        self.assertEqual([(r["t"], r["end"]) for r in rows], [(NOW - 600, NOW - 300), (NOW - 300, NOW - 60)])
