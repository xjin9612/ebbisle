import json
import os
import subprocess
import threading
from unittest import mock

from ebbisle import accounts, approvals, ask, claude_cache, sessions, setup, store
from ebbisle.collect import collect
from ebbisle.model import NotInstalled, ReadFailed, Reading, Window
from ebbisle.providers import agy, load, tools
from support import AGY_USAGE, CODEX_SERVER, NOW, ROOT, AccountBox, payload


class AccountTest(AccountBox):
    def test_two_claude_accounts_stay_apart(self):
        accounts.add(tools(), "claude", "Claude 工作", folder=str(self.second))
        self.assertEqual([(p.id, p.name) for p in load()], [("agy", "Antigravity"), ("claude", "Claude"), ("codex", "Codex"), ("claude-2", "Claude 工作")])
        self.run_cli("statusline", input=json.dumps(payload(10, NOW + 3600)))
        line = self.run_cli("statusline", "--account", "claude-2", "--then", "echo mine", input=json.dumps(payload(70, NOW + 3600)))
        self.assertEqual(line.stdout, "mine\n")
        used = {p.id: p.read().windows[0].used_percent for p in load() if p.account.tool == "claude"}
        self.assertEqual(used, {"claude": 10, "claude-2": 70})
        event = {"session_id": "s", "cwd": r"C:\work\app", "hook_event_name": "UserPromptSubmit"}
        self.run_cli("hook", "claude", "--account", "claude-2", input=json.dumps(event))
        session = store.load_json(store.data_dir() / "sessions.json")["sessions"]["claude-2:s"]
        self.assertEqual((session["tool"], session["account"], session["project"]), ("claude", "Claude 工作", "app"))

    def test_the_desktop_app_belongs_to_one_account(self):
        file = self.island() / "AppData/Roaming/Claude/plan-usage-history.json"
        file.parent.mkdir(parents=True)
        file.write_text(json.dumps({"samples": [{"t": NOW * 1000, "u": {"fh": 5, "sd": 8}}]}))
        accounts.add(tools(), "claude", "工作", folder=str(self.second), desktop=True)
        first, second = [p for p in load() if p.account.tool == "claude"]
        self.assertEqual(second.read().windows[0].used_percent, 5)
        with self.assertRaises(ReadFailed):
            first.read()

    def test_the_desktop_app_is_not_handed_to_another_account(self):
        def owner():
            return [a.id for a in accounts.load(tools()) if a.desktop]

        other = accounts.add(tools(), "claude", "工作", folder=str(self.second))
        ask.remove("claude")
        self.assertEqual(owner(), [], "桌面版登入的還是移除的那個")
        accounts.add(tools(), "claude", "Claude")
        self.assertEqual(owner(), [])
        for account in [a.id for a in accounts.load(tools()) if a.tool == "claude"]:
            ask.remove(account)
        only = accounts.add(tools(), "claude", "工作", folder=str(self.second))
        self.assertEqual((owner(), only.id != other.id), ([only.id], True))

    def test_a_new_account_never_takes_over_a_removed_one(self):
        old = accounts.add(tools(), "claude", "A", folder=str(self.second))
        self.run_cli("statusline", "--account", old.id, input=json.dumps(payload(83, NOW + 3600)))
        self.run_cli("hook", "claude", "--account", old.id, input=json.dumps({"session_id": "s", "hook_event_name": "UserPromptSubmit"}))
        ask.remove(old.id)
        self.assertEqual(store.load_json(store.data_dir() / "sessions.json"), {"sessions": {}})
        new = accounts.add(tools(), "claude", "B", folder=str(self.second))
        self.assertNotEqual(new.id, old.id)
        with self.assertRaises(ReadFailed):
            next(p for p in load() if p.id == new.id).read()
        for id in ("claude", new.id):
            ask.remove(id)
        self.assertNotIn(accounts.add(tools(), "claude", "C").id, ("claude", old.id, new.id), "預設的那個也一樣")

    def test_an_account_stays_until_its_hooks_are_gone(self):
        account = accounts.add(tools(), "claude", "A", folder=str(self.second))
        setup.run(False)
        file = self.second / "settings.json"
        good = file.read_text()
        file.write_text("{ // 註解")
        done = self.run_cli("accounts", "remove", account.id)
        self.assertEqual((done.returncode, done.stdout), (1, ""))
        self.assertIn(str(file), done.stderr)
        self.assertIn(account.id, [a.id for a in accounts.load(tools())])
        file.write_text(good)
        self.assertEqual(self.run_cli("accounts", "remove", account.id).returncode, 0)
        self.assertEqual(json.loads(file.read_text()), {})

    def test_a_removed_account_stays_removed(self):
        new = accounts.add(tools(), "claude", "工作", folder=str(self.second))
        accounts.remove(tools(), new.id)
        hook = '{"session_id":"s","cwd":"/w/app","hook_event_name":"UserPromptSubmit"}'
        self.assertEqual(self.run_cli("hook", "claude", "--account", new.id, input=hook).stdout, "{}\n")
        line = self.run_cli("statusline", "--account", new.id, "--then", "echo mine", input=json.dumps(payload(5, NOW + 99)))
        self.assertEqual(line.stdout, "mine\n")
        self.assertEqual(sorted(f.name for f in store.data_dir().glob("[!.]*")), ["accounts.json"])
        accounts.remove(tools(), "agy")
        self.assertEqual(json.loads(self.run_cli("hook", "agy", input='{"hookEventName":"Stop","conversationId":"s"}').stdout), {"decision": "stop"})

    def test_removing_while_a_hook_is_running(self):
        """hook 看過帳號還在之後，帳號才被移除。"""
        self.island()
        new = accounts.add(tools(), "claude", "工作", folder=str(self.second))
        event = {"session_id": "s", "cwd": "/w/app", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": {"command": "x"}}
        ask.remove(new.id)
        sessions.handle("claude", {**event, "hook_event_name": "UserPromptSubmit"}, NOW, new.id)
        claude_cache.record(payload(5, NOW + 99), NOW, new.id)
        with mock.patch("ebbisle.approvals.signal.signal"), mock.patch("ebbisle.approvals._wait", side_effect=AssertionError("不能等")):
            self.assertEqual(approvals.ask("claude", event, new.id, lambda: None), {})
        self.assertEqual(sorted(f.name for f in store.data_dir().glob("[!.]*")), ["accounts.json", "island.json"])

    def test_the_first_antigravity_may_have_its_own_folder_too(self):
        one = accounts.Account("agy", "agy", "Antigravity", folder=str(self.home / "work/.gemini"))
        for _ in range(2):
            setup.run(False, [one])
        [hook] = json.loads((self.home / "work/.gemini/config/hooks.json").read_text())["ebbisle"]["Stop"]
        done = subprocess.run(hook["command"], shell=True, input="{}", text=True, capture_output=True, check=True)
        self.assertEqual(json.loads(done.stdout), {})

    def test_an_account_added_while_looking_up_is_kept(self):
        from ebbisle.providers import codex
        done = []
        def read(self_):
            if not done:
                done.append(accounts.add(tools(), "codex", "工作", folder=str(self.home / "work/.codex")).id)
                accounts.remove(tools(), "codex")
                collect(done)
            return Reading(NOW, [Window("w", "每週", 50, NOW + 9999, 10080)])
        with mock.patch.object(codex.PROVIDER, "read", read):
            result = collect()
        self.assertEqual([p["id"] for p in result["providers"] if p["id"].startswith("codex")], ["codex-2"])
        self.assertEqual(result["seen"]["codex-2"], {"w": NOW})
        self.assertNotIn("codex", result["seen"])

    def test_only_claude_has_a_desktop_app(self):
        for tool in ("codex", "agy"):
            with self.assertRaises(accounts.BadAccounts):
                accounts.add(tools(), tool, "x", folder=str(self.home / "work" / accounts.FOLDERS[tool]), desktop=True)
        self.assertFalse(store.accounts_file().exists())

    def test_two_changes_at_once_both_count(self):
        real, other = accounts._save, threading.Thread(target=accounts.remove, args=(tools(), "codex"))
        def slow(*given):
            if not other.ident:
                other.start()
                other.join(0.3)
            real(*given)
        with mock.patch("ebbisle.accounts._save", slow):
            accounts.add(tools(), "claude", "工作", folder=str(self.second))
            other.join(10)
        self.assertEqual([a.id for a in accounts.load(tools())], ["agy", "claude", "claude-2"])

    def test_a_second_antigravity_reports_to_the_same_place(self):
        new = accounts.add(tools(), "agy", "工作", folder=str(self.home / "work/.gemini"))
        setup.run(False, [new])
        [hook] = json.loads((self.home / "work/.gemini/config/hooks.json").read_text())["ebbisle"]["PreInvocation"]
        env = {key: value for key, value in os.environ.items() if key != "EBBISLE_HOME"}
        event = '{"hookEventName":"PreInvocation","conversationId":"s","workspacePaths":["/w/app"]}'
        subprocess.run(hook["command"], shell=True, input=event, text=True, capture_output=True, env={**env, "HOME": str(self.home / "work")}, check=True)
        self.assertEqual(list(store.load_json(store.data_dir() / "sessions.json")["sessions"]), [f"{new.id}:s"])
        self.assertFalse((self.home / "work/.local").exists())
        self.assertIsNone(setup.problem(new))
        setup.run(True, [new])
        self.assertEqual((self.home / "work/.gemini/config/hooks.json").read_text(), "{}")

    def test_each_account_uses_its_own_folder(self):
        self.script("codex", "import os, sys\nprint(os.environ['CODEX_HOME'], file=open(os.environ['EBBISLE_HOME'] + '/seen', 'w'))\nraise SystemExit(1)")
        self.script("agy", f"import os\nassert os.environ['HOME'].endswith('/work')\nprint({json.dumps(AGY_USAGE)!r})")
        accounts.add(tools(), "codex", "B", folder=str(self.home / "work/.codex"))
        accounts.add(tools(), "agy", "C", folder=str(self.home / "work/.gemini"))
        by_id = {p.id: p for p in load()}
        with self.assertRaises(ReadFailed):
            by_id["codex-2"].read()
        self.assertEqual((store.data_dir() / "seen").read_text().strip(), str(self.home / "work/.codex"))
        self.assertEqual(len(by_id["agy-2"].read().windows), 2)

    def test_a_tool_on_windows(self):
        user = self.island()
        (user / ".codex").mkdir()
        self.script("cmd", f"""import json, os, sys
assert sys.argv[1:3] == ['/d', '/c'] and os.getcwd() == {str(store.island_dir())!r}, sys.argv
if sys.argv[3] == 'where': raise SystemExit(sys.argv[4] == 'agy')
sys.argv = sys.argv[3:]
assert 'CODEX_HOME/p' in os.environ['WSLENV'].split(':')
""" + CODEX_SERVER % repr({"id": 2, "result": {"rateLimits": {"primary": {"usedPercent": 28, "windowDurationMins": 300}}}}))
        with mock.patch.dict(os.environ, {"EBBISLE_CMD": str(self.bin / "cmd")}):
            accounts.add(tools(), "codex", "Win", "windows", str(user / ".codex"))
            self.assertEqual(load()[-1].read().windows[0].used_percent, 28)
            with self.assertRaises(NotInstalled):
                agy.PROVIDER(accounts.Account("agy-2", "agy", "Win", "windows")).read()

    def test_hooks_go_to_every_account(self):
        user = self.island()
        (user / ".claude").mkdir()
        accounts.add(tools(), "claude", "工作", folder=str(self.second))
        accounts.add(tools(), "claude", "Win", "windows")
        with mock.patch.dict(os.environ, {"WSL_DISTRO_NAME": "Ubuntu"}):
            setup.run(False)
        def stop(folder):
            return json.loads((folder / "settings.json").read_text())["hooks"]["Stop"][0]["hooks"][0]["command"]
        self.assertTrue(stop(self.home / ".claude").endswith("hook claude"))
        self.assertTrue(stop(self.second).endswith("hook claude --account claude-2"))
        self.assertEqual(stop(user / ".claude"), f'wsl.exe -d Ubuntu --cd "/{ROOT}" --exec python3 -m ebbisle hook claude --account claude-3')
        self.assertEqual(self.run_cli("accounts", "remove", "claude-2").returncode, 0)
        self.assertEqual(json.loads((self.second / "settings.json").read_text()), {})
        self.assertNotIn("claude-2", [a.id for a in accounts.load(tools())])

    def test_leaves_a_windows_status_line_alone(self):
        folder = self.island() / ".claude"
        folder.mkdir()
        mine = {"type": "command", "command": "mine"}
        (folder / "settings.json").write_text(json.dumps({"statusLine": mine}))
        with mock.patch.dict(os.environ, {"WSL_DISTRO_NAME": "Ubuntu"}):
            accounts.add(tools(), "claude", "Win", "windows")
            for _ in range(2):
                self.assertIn("原本就有 statusline", setup.run(False)[-1].text)
            self.assertEqual(json.loads((folder / "settings.json").read_text())["statusLine"], mine)
            setup.run(True)
        self.assertEqual(json.loads((folder / "settings.json").read_text()), {"statusLine": mine})

    def test_says_what_is_wrong(self):
        for arguments, reason in (
            (("claude", "x"), "已經用了"), (("claude", "x", "wsl", "/nowhere"), "找不到"),
            (("agy", "x", "wsl", str(self.second)), ".gemini"), (("claude", "x", "windows"), "先執行一次小島"),
        ):
            with self.assertRaisesRegex(accounts.BadAccounts, reason):
                accounts.add(tools(), *arguments)
        good = {"id": "a", "tool": "claude", "name": "A"}
        lists = ([good, good], [{**good, "tool": "x"}], [{**good, "where": "mac"}], [{**good, "id": "../a"}])
        for bad in ("oops", "[]", '{"accounts": [{}]}', *(json.dumps({"accounts": a}) for a in lists)):
            accounts.accounts_file().write_text(bad)
            done = self.run_cli("--json")
            self.assertEqual((done.returncode, done.stdout), (1, ""))
            self.assertIn("accounts.json", done.stderr)

    def test_windows_paths(self):
        self.assertEqual(str(accounts.to_linux(r"D:\AI\.claude")), "/mnt/d/AI/.claude")
        self.assertEqual(accounts.to_linux("~/x"), self.home / "x")
