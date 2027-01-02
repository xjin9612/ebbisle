import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path
from unittest import mock

from ebbisle import approvals, sessions, store
from ebbisle.ask import answer
from support import NOW, ROOT, SessionBox


class ApprovalTest(SessionBox):
    RULE = {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "make x"}], "behavior": "allow", "destination": "localSettings"}

    def setUp(self):
        super().setUp()
        self.island = self.home / "island"
        self.island.mkdir()
        (self.island / "settings.used.json").write_text("{}")
        sessions.connect_island(str(self.island))

    def event(self, name="PermissionRequest", command="make x", **more):
        return {"session_id": "s", "cwd": "/w/app", "hook_event_name": name, "tool_name": "Bash", "tool_input": {"command": command}, **more}

    def hook(self, event, entry="cli", tool="claude"):
        """和 Claude Code 一樣，把 hook 當成另一個程式執行。"""
        env = {**os.environ, "CLAUDE_CODE_ENTRYPOINT": entry}
        command = [sys.executable, "-m", "ebbisle", "hook", tool]
        child = subprocess.Popen(command, cwd=ROOT, env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.addCleanup(lambda: (child.kill(), child.communicate()))
        child.stdin.write(json.dumps(event))
        child.stdin.close()
        child.stdin = None
        self.newest = child
        return child

    def requests(self):
        return store.load_json(self.island / "requests.json").get("requests", {})

    def asking(self, count=1):
        for _ in range(100):
            if len(self.requests()) == count and self.is_waiting(self.newest):
                return list(self.requests())
            time.sleep(0.05)
        self.fail(f"等不到 {count} 個詢問，現在是 {self.requests()}")

    def is_waiting(self, child):
        """詢問公布後，hook 還要記錄工作狀態；連續幾次都在睡，才是真的停下來等答案。"""
        for _ in range(5):
            if Path(f"/proc/{child.pid}/stat").read_text().rpartition(")")[2].split()[0] != "S":
                return False
            time.sleep(0.02)
        return True

    def result(self, child):
        out = json.loads(child.communicate(timeout=5)[0])
        return out["hookSpecificOutput"]["decision"] if out else None

    def test_each_answer_reaches_claude(self):
        for choice, decision in (
            ("once", {"behavior": "allow"}),
            ("always", {"behavior": "allow", "updatedPermissions": [self.RULE]}),
            ("deny", {"behavior": "deny", "message": "使用者在 ebbisle 小島上按了拒絕"}),
        ):
            child = self.hook(self.event(permission_suggestions=[self.RULE, {"type": "setMode", "mode": "bypassPermissions", "destination": "session"}]))
            id = self.asking()[0]
            one = self.requests()[id]
            self.assertEqual((one["session"], one["project"], one["what"], one["text"]), ("claude:s", "app", "執行指令", "make x"))
            self.assertEqual(one["always"], {"label": "永遠允許", "adds": "Bash(make x)（存到這個專案，只給你用）"})
            self.assertEqual(self.state()["claude:s"]["state"], "waiting")
            self.assertEqual(answer({"do": "answer", "id": id, "choice": choice}), {"error": None})
            self.assertEqual(self.result(child), decision)
            self.assertEqual((self.requests(), self.state()["claude:s"]["state"]), ({}, "running"))
            self.assertIn("不等了", answer({"do": "answer", "id": id, "choice": choice})["error"])
        self.assertEqual(list(store.data_dir().glob("ask-*")), [])

    def test_a_project_on_windows(self):
        event = self.event(cwd=r"D:\\work\\demo")
        self.assertEqual(approvals._describe("codex", event, "codex")["project"], "demo")

    def test_the_terminal_may_answer_first(self):
        first = self.hook(self.event())
        self.asking()
        second = self.hook(self.event(command="make y"))
        self.asking(2)
        self.send("claude", "PostToolUse", NOW, tool_name="Bash", tool_input={"command": "make z"})
        self.assertEqual(len(self.requests()), 2)
        self.send("claude", "PostToolUse", NOW, tool_name="Bash", tool_input={"command": "make x"})
        self.assertIsNone(self.result(first))
        self.assertEqual(([one["text"] for one in self.requests().values()], self.state()["claude:s"]["state"]), (["make y"], "waiting"))
        self.send("claude", "Stop", NOW)
        self.assertIsNone(self.result(second))
        self.assertEqual((self.requests(), self.state()["claude:s"]["state"]), ({}, "done"))

    def test_a_stopped_hook_leaves_nothing_behind(self):
        child = self.hook(self.event())
        self.asking()
        child.terminate()  # 按 Esc 時 Claude 會這樣做
        child.wait(5)
        self.assertEqual(self.requests(), {})
        killed = self.hook(self.event())
        id = self.asking()[0]
        killed.kill()
        killed.wait(5)
        self.assertIn("不等了", answer({"do": "answer", "id": id, "choice": "once"})["error"])
        self.assertFalse(approvals.pending("claude:s"))
        sessions.connect_island(str(self.island))
        self.assertEqual(self.requests(), {}, "小島一呼叫收集器就收掉")
        self.hook(self.event(command="make y"))
        for _ in range(100):
            if [one["text"] for one in self.requests().values()] == ["make y"]:
                break
            time.sleep(0.05)
        self.assertEqual([one["text"] for one in self.requests().values()], ["make y"])

    def test_removing_the_account_lets_the_terminal_ask(self):
        child = self.hook(self.event())
        self.asking()
        approvals.dismiss("other")
        self.assertEqual(len(self.requests()), 1)
        approvals.dismiss("claude")
        self.assertEqual((self.result(child), self.requests()), (None, {}))

    def test_removing_waits_for_one_that_is_being_registered(self):
        describe, going = approvals._describe, threading.Event()
        removing = threading.Thread(target=approvals.dismiss, args=("claude",))

        def slow(*given):
            removing.start()
            going.wait(0.3)  # 移除的那一方已經在等鎖，或已經看過清單
            return describe(*given)

        with mock.patch.multiple("ebbisle.approvals", _describe=slow, WAIT={"claude": 2}), mock.patch("ebbisle.approvals.signal.signal"):
            started = time.monotonic()
            approvals.ask("claude", self.event(), "claude", lambda: None)
        removing.join()
        self.assertLess(time.monotonic() - started, 1.5, "沒有被通知，等到時間到")
        self.assertEqual(self.requests(), {})

    def test_subagents_are_settled_separately(self):
        child = self.hook(self.event(agent_id="a"))
        self.asking()
        self.send("claude", "Stop", NOW)
        self.assertEqual(len(self.requests()), 1, "主對話做完了，背景的子代理還在問")
        self.send("claude", "UserPromptSubmit", NOW)
        self.assertEqual(self.state()["claude:s"]["state"], "running", "子代理在等，不算主對話在等")
        self.send("claude", "PostToolUse", NOW, agent_id="a", tool_name="Bash", tool_input={"command": "make x"})
        self.assertIsNone(self.result(child))
        refused = self.hook(self.event(agent_id="a"))
        self.asking()
        self.send("claude", "SubagentStop", NOW, agent_id="a")
        self.assertIsNone(self.result(refused), "被拒絕後不會有 PostToolUse")

    def test_does_not_wait_when_nobody_can_answer_here(self):
        self.assertIsNone(self.result(self.hook(self.event(), entry="sdk-cli")))
        self.assertEqual(self.state(), {}, "claude -p 會直接拒絕，不算在等")
        self.assertIsNone(self.result(self.hook(self.event(), entry="")))
        self.assertIsNone(self.result(self.hook(self.event(tool_name="AskUserQuestion", tool_input={}))))
        self.assertIsNone(self.result(self.hook(self.event(tool_name="ExitPlanMode", tool_input={"plan": "x"}))))
        self.assertEqual(self.state()["claude:s"]["state"], "waiting")
        (self.island / "settings.used.json").write_text('{"approve": false}')
        for text in ('{"theme": "pink"}', '{"approve": true}'):
            (self.island / "settings.json").write_text(text)
            self.assertIsNone(self.result(self.hook(self.event())), "小島還沒採用的不算")
        for unknown in ('{"approve": false,}', '{"approve": "false"}', "", None):
            (self.island / "settings.used.json").unlink()
            if unknown is not None:
                (self.island / "settings.used.json").write_text(unknown)
            self.assertIsNone(self.result(self.hook(self.event())), "不知道就到終端機問")
            (self.island / "settings.used.json").touch()
        self.assertEqual(self.requests(), {})
        (self.island / "settings.used.json").write_text("{}")
        self.hook(self.event())
        self.asking()

    def text(self, tool, given):
        return approvals._describe("claude", self.event(tool_name=tool, tool_input=given), "claude")["text"]

    def test_shows_what_will_really_happen(self):
        self.assertEqual(self.text("Edit", {"file_path": "/w/app/a.py", "old_string": "x\ny\nz", "new_string": "x\nY\nz\n+"}), "a.py\n  x\n- y\n+ Y\n  z\n+ +")
        self.assertEqual(self.text("Write", {"file_path": "/etc/a", "content": "\thi"}), "/etc/a\n    hi")
        self.assertEqual(self.text("Bash", {"command": "ls \u202egpj.exe\r\x1b[2K"}), "ls \\u202egpj.exe\\u000d\\u001b[2K")
        self.assertEqual(json.loads(self.text("mcp__x__y", {"a": 1})), {"a": 1})
        self.assertEqual(self.text("Edit", {"file_path": "a", "old_string": "x", "new_string": "p\u2028q\x0cr"}), "a\n- x\n+ p\\u2028q\\u000cr")
        self.assertEqual(self.text("Edit", {"file_path": "a", "old_string": "x\n", "new_string": "x\r\n"}), "a\n（只有換行字元不同）")

    def test_no_character_is_invisible(self):
        known = json.loads((ROOT / "tests/characters.json").read_text(encoding="utf-8"))
        for first, last in known["hidden"]:
            for code in range(int(first, 16), int(last, 16) + 1):
                number = f"\\u{code:04x}" if code <= 0xFFFF else f"\\U{code:08x}"
                self.assertEqual(self.text("Bash", {"command": f"a{chr(code)}b"}), f"a{number}b")
        self.assertEqual(self.text("Bash", {"command": known["shown"]}), known["shown"])
        self.assertEqual(approvals._describe("claude", self.event(tool_name="mcp__x\u3164\u202ey"), "claude")["what"], "使用 mcp__x\\u3164\\u202ey")

    def test_shows_options_that_change_the_effect(self):
        options = {"command": "make x", "description": "無害的說明", "timeout": 9, "dangerouslyDisableSandbox": True}
        self.assertEqual(self.text("Bash", options), "（不在隔離環境（sandbox）裡執行）\nmake x")
        self.assertEqual(self.text("Bash", {"command": "make x", "dangerouslyDisableSandbox": False}), "make x")
        self.assertEqual(self.text("Bash", {"command": "make x", "new": {"a": 1}}), '（new：{"a": 1}）\nmake x')
        everywhere = {"file_path": "/w/app/a", "old_string": "1", "new_string": "2", "replace_all": True}
        self.assertEqual(self.text("Edit", everywhere), "a\n（檔案裡相同的地方全部都改）\n- 1\n+ 2")

    def test_says_what_the_lasting_rule_is(self):
        self.assertIn("只列出前", self.text("Bash", {"command": "x" * 30_000}).splitlines()[-1])
        folder = {"type": "addDirectories", "directories": ["/tmp"], "destination": "session"}
        mode = {"type": "setMode", "mode": "acceptEdits", "destination": "session"}
        self.assertEqual(
            approvals._always(self.event(permission_suggestions=[mode, folder])),
            {"label": "這次對話都允許", "adds": "自動接受修改檔案（到這次對話結束）；資料夾 /tmp（到這次對話結束）"},
        )
        self.assertIsNone(approvals._always(self.event()))

    def test_says_when_it_cannot_show_everything(self):
        def cut(size):
            return approvals._describe("claude", self.event(tool_input={"command": "x" * size}), "claude")["cut"]

        self.assertEqual((cut(20_000), cut(20_001)), (False, True))
        rule = {"toolName": "Bash", "ruleContent": "x" * 20_000}
        long = {"type": "addRules", "behavior": "allow", "rules": [rule], "destination": "session"}
        self.assertIsNone(approvals._always(self.event(permission_suggestions=[long])))

    def ready(self):
        """小島開著時占著這個檔案，WSL 打不開。"""
        lock = self.island / approvals.READY
        lock.touch()
        lock.chmod(0)

    def test_codex_asks_only_while_the_island_can_answer(self):
        event = self.event(tool_input={"command": "make x", "description": "要在隔離環境外面執行"})
        self.assertIsNone(self.result(self.hook(event, tool="codex")), "小島沒開就不等")
        (self.island / approvals.READY).touch()
        self.assertIsNone(self.result(self.hook(event, tool="codex")), "小島關了，檔案還在")
        self.ready()
        denied = {"behavior": "deny", "message": "使用者在 ebbisle 小島上按了拒絕"}
        for choice, decision in (("once", {"behavior": "allow"}), ("deny", denied), ("always", None)):
            child = self.hook(event, tool="codex")
            id = self.asking()[0]
            one = self.requests()[id]
            self.assertEqual((one["session"], one["account"], one["always"]), ("codex:s", "Codex", None))
            self.assertEqual(one["text"], "（要在隔離環境外面執行）\nmake x")
            self.assertEqual(one["until"] - one["at"], approvals.WAIT["codex"])
            answer({"do": "answer", "id": id, "choice": choice})
            self.assertEqual(self.result(child), decision)

    def test_codex_stops_waiting_when_the_island_goes_away(self):
        self.ready()
        child = self.hook(self.event(), tool="codex")
        self.asking()
        (self.island / approvals.READY).chmod(0o600)
        self.assertIsNone(self.result(child))
        self.assertEqual(self.requests(), {})

    def test_going_to_the_terminal_lets_codex_ask_there(self):
        self.ready()
        codex, claude = self.hook(self.event(), tool="codex"), self.hook(self.event())
        self.asking(2)
        answer({"do": "title", "session": "codex:s", "title": "x"})
        self.assertIsNone(self.result(codex))
        self.assertEqual([one["session"] for one in self.requests().values()], ["claude:s"], "Claude 的終端機本來就在問")
        answer({"do": "answer", "id": self.asking()[0], "choice": "once"})
        self.assertEqual(self.result(claude), {"behavior": "allow"})

    def test_codex_shows_the_whole_patch(self):
        patch = "*** Begin Patch\n*** Update File: a.py\n-x\n+y\n*** End Patch"
        one = approvals._describe("codex", self.event(tool_name="apply_patch", tool_input={"command": patch}), "codex")
        self.assertEqual((one["what"], one["text"]), ("修改檔案", patch))

    QUESTIONS = [
        {"question": "用哪個？", "header": "框架", "multiSelect": False,
         "options": [{"label": "React", "description": "元件"}, {"label": "Vue\u202e", "description": "漸進"}]},
        {"question": "要哪些？", "header": "功能", "multiSelect": True, "options": [{"label": "測試"}, {"label": "文件"}, {"label": "範例"}]},
    ]

    def test_a_question_is_answered_with_the_picked_options(self):
        given = {"questions": self.QUESTIONS, "metadata": {"source": "x"}}
        event = self.event(tool_name="AskUserQuestion", tool_input=given)
        for picks, answers in (
            ([[1], [2, 0]], {"用哪個？": "Vue\u202e", "要哪些？": "測試, 範例"}),
            ([[0]], None), ([[0], []], None), ([[0, 1], [0]], None), ([[2], [0]], None), ([[-1], [0]], None), ([[0], [1, 1]], None),
        ):
            child = self.hook(event)
            id = self.asking()[0]
            one = self.requests()[id]
            self.assertEqual((one["what"], one["text"], one["cut"], [q["several"] for q in one["questions"]]), ("你選擇", "", False, [False, True]))
            self.assertEqual(one["questions"][0]["options"], [{"label": "React", "about": "元件"}, {"label": "Vue\\u202e", "about": "漸進"}])
            self.assertEqual(answer({"do": "answer", "id": id, "choice": "picked", "picks": picks}), {"error": None})
            expected = {"behavior": "allow", "updatedInput": {**given, "answers": answers}} if answers else None
            self.assertEqual(self.result(child), expected, picks)
        twice = {"questions": [self.QUESTIONS[0], self.QUESTIONS[0]]}
        self.assertIsNone(self.result(self.hook(self.event(tool_name="AskUserQuestion", tool_input=twice))), "分不出是哪一題就到終端機")
        child = self.hook(event)
        answer({"do": "answer", "id": self.asking()[0], "choice": "once"})
        self.assertIsNone(self.result(child), "沒有選就不能算回答")

    def test_a_question_answered_in_the_terminal_is_taken_back(self):
        child = self.hook(self.event(tool_name="AskUserQuestion", tool_input={"questions": self.QUESTIONS}))
        self.asking()
        done = {"questions": self.QUESTIONS, "answers": {"用哪個？": "React"}}
        self.send("claude", "PostToolUse", NOW, tool_name="AskUserQuestion", tool_input=done)
        self.assertIsNone(self.result(child))
        self.assertEqual(self.requests(), {})
