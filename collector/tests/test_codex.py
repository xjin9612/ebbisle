import json

from ebbisle.model import NotInstalled, ReadFailed
from ebbisle.providers import codex
from support import CODEX_SERVER, NOW, Sandbox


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

    def test_crash_and_missing(self):
        with self.assertRaises(NotInstalled):
            codex.PROVIDER().read()
        self.script("codex", "raise SystemExit(1)")
        with self.assertRaises(ReadFailed):
            codex.PROVIDER().read()
