import json
from datetime import date, datetime
from unittest import mock

from ebbisle import store, trend
from support import Sandbox


class TrendTest(Sandbox):
    def test_a_source_without_reset_times_is_not_another_reset(self):
        day = int(datetime(2026, 12, 25, 9).timestamp())
        with open(store.data_dir() / "history.jsonl", "w") as file:
            for n, (used, reset) in enumerate([(60, 1000), (5, None), (6, 900_000), (5.5, None), (7, 900_000)]):
                file.write(json.dumps({"t": day + n, "provider": "a", "window": "w", "used_percent": used, "resets_at": reset}) + "\n")
        with mock.patch("ebbisle.trend.datetime", wraps=datetime) as clock:
            clock.now.return_value = datetime(2026, 12, 25, 12)
            grown, unused, _ = trend._history()
        self.assertEqual((dict(trend._daily(grown["a", "w"])), unused["a", "w"]), ({date(2026, 12, 25): 7.5}, 40))

    def test_adds_up_each_day(self):
        def at(day, hour):
            return int(datetime(2026, 12, day, hour).timestamp())
        rows = [(23, 9, 40, 1), (23, 20, 50, 1), (24, 9, 58, 1), (24, 12, 6, 90000), (25, 9, 9, 90000)]
        with open(store.data_dir() / "history.jsonl", "w") as file:
            for day, hour, used, reset in rows:
                file.write(json.dumps({"t": at(day, hour), "provider": "a", "window": "w", "used_percent": used, "resets_at": reset}) + "\n")
        window = {"id": "w", "label": "Gemini · 每週", "minutes": 10080}
        with mock.patch("ebbisle.trend.datetime", wraps=datetime) as clock:
            clock.now.return_value = datetime(2026, 12, 25, 12)
            result = trend.build({"providers": [{"id": "a", "name": "A", "windows": [window]}]}, date(2026, 12, 25))
        [row] = result["rows"]
        self.assertEqual((result["days"], result["dates"][0], result["dates"][-1]), ([5, 6, 0, 1, 2, 3, 4], "11/26", "12/25"))
        self.assertEqual((row["name"], row["values"], row["unused"], row["change"]), ("A · Gemini", [0, 0, 0, 0, 10, 14, 3], 42, None))
        self.assertEqual(row["month"], [0] * 23 + row["values"])

    def test_compares_with_the_week_before(self):
        now = datetime(2026, 12, 25, 12)
        hour = 3600
        # 一開始只是起點；15 天前、10 天前、剛過 7 天、不到 7 天、剛才
        rows = [(20 * 24, 0), (15 * 24, 5), (10 * 24, 15), (7 * 24 + 1, 20), (7 * 24 - 1, 28), (1, 48)]
        with open(store.data_dir() / "history.jsonl", "w") as file:
            for ago, used in rows:
                file.write(json.dumps({"t": int(now.timestamp()) - ago * hour, "provider": "a", "window": "w", "used_percent": used, "resets_at": 1}) + "\n")
        window = {"id": "w", "label": "每週", "minutes": 10080}
        with mock.patch("ebbisle.trend.datetime", wraps=datetime) as clock:
            clock.now.return_value = now
            [row] = trend.build({"providers": [{"id": "a", "name": "A", "windows": [window]}]}, now.date())["rows"]
        self.assertEqual(row["change"], 28 - 15)
        self.assertEqual(sum(row["month"]), 48)
