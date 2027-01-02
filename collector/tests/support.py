"""測試共用的環境。"""

import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

from ebbisle import homes, sessions, store
from ebbisle.model import Provider

ROOT = Path(__file__).parent.parent
NOW = int(time.time())
# `agy usage --json` 的輸出
AGY_USAGE = {"command": {"data": {"groups": [
    {"name": "Gemini Models", "buckets": [
        {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.25, "reset_time": "2027-01-01T00:00:00Z"},
        {"id": "off", "disabled": True},
    ]},
    {"name": "Claude and GPT models", "buckets": [
        {"id": "3p-5h", "window": "5h", "remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z"},
    ]},
]}}}
# 假的 codex app-server，% 後面填它的回答
CODEX_SERVER = """
import json, sys, time
for line in sys.stdin:
    m = json.loads(line)
    if m.get("id") == 1: print(json.dumps({"method": "noise"})); print(json.dumps({"id": 1, "result": {}}), flush=True)
    if m.get("id") == 2: print(json.dumps(%s), flush=True); time.sleep(60)
"""


class Sandbox(unittest.TestCase):
    """每個測試用自己的家目錄，不碰真實資料。"""

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.home = Path(temp.name)
        self.bin = self.home / ".local/bin"
        self.bin.mkdir(parents=True)
        (self.bin / "python3").symlink_to(sys.executable)  # 設定檔裡的指令也用跑測試的這個版本
        env = {"HOME": temp.name, "EBBISLE_HOME": f"{temp.name}/state", "PATH": f"{self.bin}:/usr/bin:/bin"}
        patch = mock.patch.dict(os.environ, env)
        patch.start()
        for name in homes.VARIABLES.values():  # 測試可能是在某個帳號裡執行的
            os.environ.pop(name, None)
        self.addCleanup(patch.stop)

    def script(self, name, body):
        file = self.bin / name
        file.write_text(f"#!{sys.executable}\n{body}")
        file.chmod(0o755)


class Fake(Provider):
    def __init__(self, id, answer):
        self.id, self.name, self.answer = id, id, answer

    def read(self):
        if isinstance(self.answer, Exception):
            raise self.answer
        return self.answer


def payload(five, reset, session="a", api=1):
    return {"session_id": session, "cost": {"total_api_duration_ms": api},
            "rate_limits": {"five_hour": {"used_percentage": five, "resets_at": reset}}}


def told(report):
    """setup 說的話，一個帳號一行。"""
    return "\n".join(one.text for one in report)


class SessionBox(Sandbox):
    def setUp(self):
        super().setUp()
        # 測試本身可能是從終端機分頁執行的
        patch = mock.patch("ebbisle.terminals.find", return_value=None)
        patch.start()
        self.addCleanup(patch.stop)

    def send(self, tool, name, at, **more):
        key = "hookEventName" if tool == "agy" else "hook_event_name"
        base = {"conversationId": "s", "workspacePaths": ["/w/app"]} if tool == "agy" else {"session_id": "s", "cwd": "/w/app"}
        return sessions.handle(tool, {**base, key: name, **more}, at)

    def state(self):
        return store.load_json(store.data_dir() / "sessions.json").get("sessions", {})


class AccountBox(Sandbox):
    def setUp(self):
        super().setUp()
        self.second = self.home / "work/.claude"
        for folder in (self.home / ".claude", self.second, self.home / ".codex", self.home / "work/.codex", self.home / "work/.gemini"):
            folder.mkdir(parents=True)

    def island(self):
        """假的 Windows 使用者資料夾。小島的資料夾不一定在它底下。"""
        user, folder = self.home / "Users/me", self.home / "Local/ebbisle"
        user.mkdir(parents=True)
        folder.mkdir(parents=True)
        sessions.connect_island(str(folder), str(user))
        return user

    def run_cli(self, *arguments, input="{}"):
        return subprocess.run([sys.executable, "-m", "ebbisle", *arguments], input=input, capture_output=True, text=True, cwd=ROOT)
