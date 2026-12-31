import json

from ebbisle.model import ReadFailed
from ebbisle.providers import agy
from support import AGY_USAGE, Sandbox


class AgyTest(Sandbox):
    def test_read(self):
        self.script("agy", f"import sys\nassert sys.argv[1:] == ['usage', '--json']\nprint({json.dumps(AGY_USAGE)!r})")
        first, second = agy.PROVIDER().read().windows
        self.assertEqual((first.label, first.used_percent, first.resets_at), ("Gemini · 每週", 75.0, 1798761600))
        self.assertEqual((second.label, second.used_percent, second.resets_at), ("Claude／GPT · 5 小時", 0, None))

    def test_failures(self):
        self.script("agy", "raise SystemExit(3)")
        with self.assertRaisesRegex(ReadFailed, "1.5.22"):
            agy.PROVIDER().read()
        for bad in ("oops", "{}", '{"command":{"data":{"groups":[]}}}'):
            with self.assertRaises(ReadFailed):
                agy.parse(bad)
