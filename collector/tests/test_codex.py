import json
import time
from datetime import datetime, timezone
from unittest import mock

from ebbisle import store
from ebbisle.collect import collect
from ebbisle.model import NoLimits, NotInstalled, ReadFailed, Reading, Window
from ebbisle.providers import codex
from support import CODEX_SERVER, NOW, Fake, Sandbox


class CodexTest(Sandbox):
    def test_live(self):
        def window(used, minutes, reset):
            return {"usedPercent": used, "windowDurationMins": minutes, "resetsAt": reset}

        limits = {
            "codex": {"primary": window(28, 300, NOW + 60), "secondary": window(59, 10080, NOW + 999)},
            "x": {"limitName": "Spark", "primary": window(1, 300, None), "secondary": None},
        }
        reply = {"id": 2, "result": {"rateLimits": limits["codex"], "rateLimitsByLimitId": limits}}
        self.script("codex", CODEX_SERVER % repr(reply))
        windows = codex.PROVIDER().read().windows
        self.assertEqual([(w.label, w.used_percent) for w in windows], [("5 小時", 28), ("每週", 59), ("Spark · 5 小時", 1)])

    def test_login_error_then_log_fallback(self):
        self.script("codex", CODEX_SERVER % repr({"id": 2, "error": {"message": "codex account authentication required"}}))
        with self.assertRaisesRegex(ReadFailed, "codex login"):
            codex.PROVIDER().read()
        log = self.home / ".codex/sessions/2026/12/25/a.jsonl"
        log.parent.mkdir(parents=True)
        limits = {"limit_id": "codex", "primary": {"used_percent": 9.0, "window_minutes": 10080, "resets_at": NOW + 9}, "secondary": None}
        log.write_text(json.dumps({"timestamp": "2026-12-25T10:00:00.123Z", "payload": {"rate_limits": limits}}) + "\nbroken\n")
        reading = codex.PROVIDER().read()
        self.assertEqual((reading.as_of, reading.windows[0].id, reading.windows[0].used_percent), (1798192800, "codex:10080", 9.0))

    def test_an_account_without_limits_is_not_logged_out(self):
        log = self.home / ".codex/sessions/2026/12/25/a.jsonl"
        log.parent.mkdir(parents=True)
        limits = {"limit_id": "codex", "primary": {"used_percent": 9.0, "window_minutes": 10080, "resets_at": NOW + 9}}
        at = datetime.fromtimestamp(NOW - 50, timezone.utc).isoformat()  # 比第一次查到的新，比確定沒有額度的舊
        log.write_text(json.dumps({"timestamp": at, "payload": {"rate_limits": limits}}))
        spending = {"limit": "100", "used": "40", "remainingPercent": 60, "resetsAt": NOW + 9, "unit": "usd"}
        for reply, said in (
            ({"error": {"message": "chatgpt authentication required to read rate limits"}}, "API key"),
            ({"result": {"rateLimits": {"primary": None, "secondary": None, "individualLimit": spending}}}, "消費上限"),
        ):
            self.script("codex", CODEX_SERVER % repr({"id": 2, **reply}))
            with self.assertRaisesRegex(ReadFailed, said, msg="不能拿以前的紀錄代替"):
                codex.PROVIDER().read()
            collect(sources=[Fake("codex", Reading(NOW - 100, [Window("codex:10080", "每週", 21, NOW + 9999, 10080)]))])
            [entry] = collect(sources=[codex.PROVIDER()])["providers"]
            self.assertEqual((entry["windows"], "final" in entry), ([], False), "也不能拿上次的數字代替")
            self.assertRegex(entry["error"], said)
        self.script("codex", "raise SystemExit(1)")
        [entry] = collect(sources=[codex.PROVIDER()])["providers"]
        self.assertEqual((entry["windows"], "消費上限" in entry["error"]), ([], True), "之後查不到時，更早的對話紀錄也不算")
        collect(sources=[Fake("codex", Reading(int(time.time()) + 60, [Window("codex:10080", "每週", 5, NOW + 9999, 10080)]))])
        [entry] = collect(sources=[codex.PROVIDER()])["providers"]
        self.assertIsNone(entry["error"], "又有額度之後就照舊")

    def test_limits_from_before_the_first_look_do_not_come_back(self):
        log = self.home / ".codex/sessions/2026/12/25/a.jsonl"
        log.parent.mkdir(parents=True)
        limits = {"limit_id": "codex", "primary": {"used_percent": 9.0, "window_minutes": 10080, "resets_at": NOW + 9999}}
        at = datetime.fromtimestamp(NOW - 50, timezone.utc).isoformat()
        log.write_text(json.dumps({"timestamp": at, "payload": {"rate_limits": limits}}))
        self.script("codex", CODEX_SERVER % repr({"id": 2, "error": {"message": "chatgpt authentication required"}}))
        collect(sources=[codex.PROVIDER()])
        self.script("codex", "raise SystemExit(1)")
        for _ in range(2):
            [entry] = collect(sources=[codex.PROVIDER()])["providers"]
            self.assertEqual((entry["windows"], "API key" in entry["error"]), ([], True))
        self.assertNotIn("ok again", (store.data_dir() / "ebbisle.log").read_text())

    def test_a_limit_that_is_gone_stays_gone_when_another_returns(self):
        def look(at, *windows):
            [entry] = collect(sources=[Fake("codex", Reading(at, [Window(id, id, used, NOW + 99999, 10080) for id, used in windows]))])["providers"]
            return {w["id"]: w["used_percent"] for w in entry["windows"]}

        before = (NOW - 200, ("short", 21), ("weekly", 30))
        look(*before)
        collect(sources=[Fake("codex", NoLimits("沒有額度"))])
        self.assertEqual(look(int(time.time()), ("weekly", 5)), {"weekly": 5})
        self.assertEqual(look(*before), {"weekly": 5}, "改讀以前的紀錄時，只剩恢復的那一項")

    def test_setting_the_clock_back_does_not_hide_limits(self):
        with mock.patch("time.time", return_value=NOW + 3600):
            collect(sources=[Fake("codex", NoLimits("沒有額度"))])
        [entry] = collect(sources=[Fake("codex", Reading(NOW, [Window("weekly", "每週", 5, NOW + 9999, 10080)]))])["providers"]
        self.assertEqual((entry["error"], len(entry["windows"])), (None, 1))

    def test_crash_and_missing(self):
        with self.assertRaises(NotInstalled):
            codex.PROVIDER().read()
        self.script("codex", "raise SystemExit(1)")
        with self.assertRaises(ReadFailed):
            codex.PROVIDER().read()
