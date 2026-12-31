import json

from ebbisle import store
from support import AccountBox


class LogTest(AccountBox):
    def lines(self):
        return store.log_file().read_text().splitlines()

    def test_hook_errors_are_logged_without_what_was_said(self):
        for arguments in (["hook", "claude"], ["statusline"]):
            done = self.run_cli(*arguments, input='{"prompt": "秘密", oops')
            self.assertEqual((done.returncode, done.stderr), (0, ""))
        first, second = self.lines()
        self.assertRegex(first, r"^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d hook claude: JSONDecodeError, __main__\.py:\d+ → ")
        self.assertIn("statusline: JSONDecodeError", second)
        self.assertNotIn("秘密", first + second)

    def test_a_crash_is_logged_without_what_was_said(self):
        done = self.run_cli("ask", input='{"do": "秘密"}')
        self.assertEqual((done.returncode, done.stderr), (1, "Traceback: KeyError\n"))
        [line] = self.lines()
        self.assertIn("command: KeyError, __main__.py:", line)
        self.assertNotIn("秘密", line)

    def test_a_full_log_moves_aside(self):
        store.log("舊的")
        with open(store.log_file(), "a") as file:
            file.write("x" * store.LOG_LIMIT + "\n")
        store.log("新的")
        self.assertEqual(len(self.lines()), 1)
        self.assertIn("舊的", store.old_log().read_text())

    def test_the_island_gets_the_latest_part(self):
        with open(store.old_log(), "w") as file:
            file.write("早" * store.LOG_TAIL)
        store.log("最後")
        reply = json.loads(self.run_cli("ask", input='{"do": "log"}').stdout)
        self.assertTrue(reply["log"].endswith("最後\n"))
        self.assertLessEqual(len(reply["log"].encode()), store.LOG_TAIL + 6)

    def test_logging_never_fails(self):
        store.log_file().mkdir()
        store.log("寫不進去")
