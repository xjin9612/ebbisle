import contextlib
import json
import sqlite3
import subprocess
import sys
from unittest import mock

from ebbisle import sessions, store
from support import ROOT, SessionBox


class SessionTest(SessionBox):
    def test_a_claude_turn(self):
        self.send("claude", "UserPromptSubmit", 100)
        self.send("claude", "PostToolUse", 110)
        self.send("claude", "Notification", 120, notification_type="idle_prompt")
        self.assertEqual(self.state()["claude:s"], {"tool": "claude", "project": "app", "state": "running", "since": 100, "turn_started": 100, "seen": 100})
        self.send("claude", "Notification", 130, notification_type="permission_prompt")
        self.assertEqual((self.state()["claude:s"]["state"], self.state()["claude:s"]["since"]), ("waiting", 130))
        self.send("claude", "PostToolUse", 140)
        self.send("claude", "Stop", 150)
        done = self.state()["claude:s"]
        self.assertEqual((done["state"], done["since"], done["turn_started"]), ("done", 150, 100))
        self.send("claude", "UserPromptSubmit", 200)
        self.assertEqual(self.state()["claude:s"]["turn_started"], 200)
        self.send("claude", "SessionEnd", 210)
        self.assertEqual(self.state(), {})

    def test_escape_ends_waiting(self):
        for tool in ("claude", "codex"):
            self.send(tool, "UserPromptSubmit", 100)
            self.send(tool, "Notification", 110, notification_type="permission_prompt")
            self.send(tool, "Interrupt", 120)
            self.assertEqual(self.state()[f"{tool}:s"]["state"], "idle")

    def test_a_turn_that_failed_is_not_waiting_or_done(self):
        """沒有問題可以回答，也沒有做完。"""
        self.send("claude", "UserPromptSubmit", 100)
        self.send("claude", "StopFailure", 110, error="rate_limit", error_details="429 secret", last_assistant_message="secret")
        self.send("claude", "PostToolUse", 111)
        failed = self.state()["claude:s"]
        self.assertEqual((failed["state"], failed["since"], failed["failure"]), ("failed", 110, "rate_limit"))
        self.assertNotIn("secret", json.dumps(failed))
        self.send("claude", "UserPromptSubmit", 200)
        again = self.state()["claude:s"]
        self.assertEqual((again["state"], again["turn_started"], again.get("failure")), ("running", 200, None))
        self.send("claude", "StopFailure", 210, error="something new")
        self.assertEqual((self.state()["claude:s"]["state"], self.state()["claude:s"].get("failure")), ("failed", None))
        for reason, state in (("ERROR", "failed"), ("NO_TOOL_CALL", "done"), ("USER_CANCELED", "idle")):
            self.send("agy", "PreInvocation", 100)
            self.send("agy", "Stop", 120, fullyIdle=True, terminationReason=reason, error="secret")
            self.assertEqual(self.state()["agy:s"]["state"], state)
            self.assertNotIn("failure", self.state()["agy:s"])

    def test_a_failed_tool_means_it_goes_on(self):
        self.send("claude", "Notification", 100, notification_type="permission_prompt")
        self.send("claude", "PostToolUseFailure", 110)
        self.assertEqual(self.state()["claude:s"]["state"], "running")

    def test_late_tool_news_does_not_revive_a_finished_turn(self):
        for end in ("Stop", "Interrupt"):
            self.send("claude", "UserPromptSubmit", 100)
            self.send("claude", end, 200)
            before = self.state()
            self.send("claude", "PostToolUse", 201)
            self.send("claude", "PostToolUseFailure", 202)
            self.assertEqual(self.state(), before)

    def test_late_tool_news_does_not_bring_back_a_closed_session(self):
        self.send("claude", "UserPromptSubmit", 100)
        self.send("claude", "SessionEnd", 200)
        for name in ("PostToolUse", "PostToolUseFailure"):
            self.send("claude", name, 201)
        self.assertEqual(self.state(), {})
        self.send("claude", "UserPromptSubmit", 300)
        self.assertEqual(self.state()["claude:s"]["state"], "running", "接續同一個對話就重新算")

    def test_heartbeat_is_kept_but_not_every_time(self):
        self.send("claude", "UserPromptSubmit", 100)
        self.send("claude", "PostToolUse", 130)
        self.assertEqual(self.state()["claude:s"]["seen"], 100)
        self.send("claude", "PostToolUse", 500)
        self.assertEqual((self.state()["claude:s"]["seen"], self.state()["claude:s"]["since"]), (500, 100))

    def test_subagents_are_ignored(self):
        self.send("claude", "UserPromptSubmit", 100)
        self.send("claude", "Stop", 110, agent_id="x")
        self.assertEqual(self.state()["claude:s"]["state"], "running")
        self.send("agy", "PreInvocation", 100, rootConversationId="other")
        self.assertNotIn("agy:s", self.state())

    def test_codex_and_agy(self):
        self.send("codex", "UserPromptSubmit", 100)
        self.send("codex", "PermissionRequest", 105)
        self.assertEqual(self.state()["codex:s"]["state"], "waiting")
        self.send("codex", "Interrupt", 110)
        self.assertEqual(self.state()["codex:s"]["state"], "idle")
        self.assertEqual(self.send("agy", "PreInvocation", 100), {})
        self.assertEqual(self.send("agy", "Stop", 120, fullyIdle=False), {"decision": "stop"})
        self.assertEqual(self.state()["agy:s"]["state"], "running")
        self.send("agy", "Stop", 130, fullyIdle=True)
        self.assertEqual(self.state()["agy:s"]["state"], "done")

    def test_each_tool_names_its_sessions(self):
        self.send("claude", "UserPromptSubmit", 100)
        payload = {"session_id": "s", "session_name": "開發\n1號 " + "x" * 200}
        command = [sys.executable, "-m", "ebbisle", "statusline"]
        subprocess.run(command, input=json.dumps(payload), capture_output=True, text=True, cwd=ROOT, check=True)
        self.send("claude", "Stop", 200)
        self.assertEqual((self.state()["claude:s"]["name"][:7], len(self.state()["claude:s"]["name"])), ("開發 1號 x", 80))
        sessions.rename("claude", "s", "改名了")
        sessions.rename("claude", "s", None)
        sessions.rename("claude", "someone else", "x")
        self.assertEqual({key: one["name"] for key, one in self.state().items()}, {"claude:s": "改名了"})

        (self.home / ".codex").mkdir()
        index = [{"id": "s", "thread_name": "舊"}, {"id": "s", "thread_name": "新"}, {"id": "other", "thread_name": "接續 s 的"}]
        half = '\n{"id": "s", "thread_na'  # 正在寫的
        (self.home / ".codex/session_index.jsonl").write_text("\n".join(json.dumps(row) for row in index) + half)
        self.send("codex", "UserPromptSubmit", 100)
        self.assertEqual(self.state()["codex:s"]["name"], "新")

        (self.home / ".gemini/antigravity-cli").mkdir(parents=True)
        with contextlib.closing(sqlite3.connect(self.home / ".gemini/antigravity-cli/conversation_summaries.db")) as database:
            database.execute("CREATE TABLE conversation_summaries (conversation_id text, title text)")
            database.execute("INSERT INTO conversation_summaries VALUES ('s', '檢視原型')")
            database.commit()
        self.send("agy", "PreInvocation", 100)
        self.assertEqual(self.state()["agy:s"]["name"], "檢視原型")

    def test_a_missing_or_strange_index_is_not_an_error(self):
        self.send("codex", "UserPromptSubmit", 100)
        self.send("agy", "PreInvocation", 100)
        (self.home / ".codex").mkdir()
        (self.home / ".codex/session_index.jsonl").write_text("s?")
        self.send("codex", "Stop", 200)
        self.assertEqual([one.get("name") for one in self.state().values()], [None, None])

    def test_mirrors_to_the_island(self):
        folder = self.home / "island"
        folder.mkdir()
        sessions.connect_island(str(folder))
        self.assertEqual(list(folder.iterdir()), [], "還沒有東西可以同步")
        self.send("claude", "UserPromptSubmit", 100)
        self.assertIn("claude:s", store.load_json(folder / "sessions.json")["sessions"])

    def test_a_long_turn_is_not_forgotten(self):
        hour = 3600
        self.send("codex", "UserPromptSubmit", 1)
        for at in range(1800, 13 * hour, 1800):
            self.send("codex", "PostToolUse", at)
        self.send("claude", "UserPromptSubmit", 13 * hour)
        self.send("codex", "Stop", 13 * hour)
        self.assertEqual(self.state()["codex:s"]["turn_started"], 1)
        self.send("claude", "Stop", 26 * hour)
        self.assertEqual(list(self.state()), ["claude:s"], "很久沒動靜的照樣忘記")

    def test_a_busy_subagent_keeps_the_session_alive(self):
        hour = 3600
        self.send("claude", "UserPromptSubmit", 1)
        self.send("agy", "PreInvocation", 1)
        for at in range(1200, 13 * hour, 1200):
            self.send("claude", "PostToolUse", at, agent_id="sub")
            self.send("agy", "PreInvocation", at, conversationId="sub", rootConversationId="s")
        self.assertEqual({key: (one["state"], one["since"]) for key, one in self.state().items()}, {"claude:s": ("running", 1), "agy:s": ("running", 1)})
        self.send("claude", "Stop", 13 * hour)
        [row] = store.read_rows(store.activity_file())
        self.assertEqual((row["t"], row["end"]), (1, 13 * hour))
        self.send("claude", "PostToolUse", 13 * hour + 99, agent_id="sub")
        self.assertEqual(self.state()["claude:s"]["state"], "done", "做完就不再理會")

    def test_what_could_not_be_mirrored_is_sent_later(self):
        island = self.home / "island"
        island.mkdir()
        sessions.connect_island(str(island))
        self.send("claude", "UserPromptSubmit", 100)
        real = store.save_json
        def busy(path, *given):
            if path.parent == island:
                raise PermissionError(13, "busy")
            real(path, *given)
        with mock.patch("ebbisle.store.save_json", busy):
            self.send("claude", "Stop", 200)
        def state():
            return json.loads((island / "sessions.json").read_text())["sessions"]["claude:s"]["state"]
        self.assertEqual(state(), "running")
        self.assertIn("mirror sessions.json: PermissionError 13", store.log_file().read_text())
        sessions.connect_island(str(island))
        self.assertEqual(state(), "done")

    def test_hook_command_never_fails(self):
        for data, tool in (("oops", "claude"), ("[]", "codex"), ("{}", "agy")):
            done = subprocess.run([sys.executable, "-m", "ebbisle", "hook", tool], input=data, capture_output=True, text=True, cwd=ROOT)
            self.assertEqual((done.returncode, json.loads(done.stdout)), (0, {}))
