"""Codex：向 `codex app-server` 查 account/rateLimits/read，查不到才翻對話紀錄。

協定說明：https://developers.openai.com/codex/app-server
"""

from __future__ import annotations

import contextlib
import json
import os
import queue
import signal
import subprocess
import threading
import time
from datetime import datetime
from pathlib import Path

from .. import __version__, shell
from ..model import NoLimits, NotInstalled, Provider, ReadFailed, Reading, Window, window_label
from ..text import t

TIMEOUT = 25
RECENT_FILES = 6
TAIL_BYTES = 512 * 1024


class Codex(Provider):
    id = "codex"
    name = "Codex"

    def read(self) -> Reading:
        command = shell.command(self.account, "codex")
        if not command:
            raise NotInstalled
        home = self.account.home()
        env = shell.env_for(self.account, command[0], {"CODEX_HOME": home} if self.account.has_own_folder() else {})
        try:
            return Reading(int(time.time()), parse_live(ask(command, env, shell.folder(self.account))))
        except NoLimits:
            raise
        except ReadFailed:
            logged = from_logs(home)
            if logged:
                return logged
            raise


def ask(command: list[str], env: dict, folder: Path | None) -> dict:
    """走一次 JSON-RPC：initialize → initialized → 查額度。"""
    process = subprocess.Popen(
        [*command, "app-server"], cwd=folder, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        text=True, encoding="utf-8", env=env, start_new_session=True,
    )
    lines: queue.Queue = queue.Queue()

    def pump() -> None:
        for line in process.stdout:
            lines.put(line)
        lines.put(None)

    reader = threading.Thread(target=pump, daemon=True)
    reader.start()
    deadline = time.monotonic() + TIMEOUT

    def send(message: dict) -> None:
        process.stdin.write(json.dumps(message) + "\n")
        process.stdin.flush()

    def answer(request_id: int) -> dict:
        while True:
            try:
                line = lines.get(timeout=max(0.0, deadline - time.monotonic()))
            except queue.Empty:
                raise ReadFailed(t("Codex 太久沒有回應")) from None
            if line is None:
                raise ReadFailed(t("Codex 查詢中斷，請確認版本"))
            try:
                message = json.loads(line)
            except ValueError:
                continue
            if message.get("id") != request_id:
                continue
            if "error" in message:
                text = str(message["error"].get("message", ""))
                if "chatgpt authentication" in text:
                    raise NoLimits(t("用 API key 登入，沒有額度可以查"))
                if "authentication" in text:
                    raise ReadFailed(t("尚未登入，請執行 codex login"))
                raise ReadFailed(t("codex：{text}", text=text[:120]), brief=f"codex error {message['error'].get('code')}")
            return message["result"]

    try:
        client = {"name": "ebbisle", "title": None, "version": __version__}
        send({"id": 1, "method": "initialize", "params": {"clientInfo": client, "capabilities": None}})
        answer(1)
        send({"method": "initialized"})
        send({"id": 2, "method": "account/rateLimits/read"})
        return answer(2)
    except OSError as error:
        raise ReadFailed(t("Codex 查詢中斷")) from error
    finally:
        # 先關輸入讓它自己收尾；npm 版外面包了一層 node，沒結束就整組停掉
        try:
            process.stdin.close()
            process.wait(timeout=2)
        except (OSError, subprocess.TimeoutExpired):
            pass
        with contextlib.suppress(ProcessLookupError):
            os.killpg(process.pid, signal.SIGKILL)
        process.wait()
        reader.join(timeout=1)
        process.stdout.close()


def parse_live(result: dict) -> list[Window]:
    limits = result.get("rateLimitsByLimitId") or {"codex": result.get("rateLimits")}
    windows = []
    for limit_id, limit in limits.items():
        prefix = "" if limit_id == "codex" else f"{(limit or {}).get('limitName') or limit_id} · "
        for slot in ("primary", "secondary"):
            raw = (limit or {}).get(slot)
            if raw:
                minutes = raw.get("windowDurationMins")
                windows.append(Window(
                    f"{limit_id}:{minutes or slot}", prefix + window_label(minutes),
                    raw["usedPercent"], raw.get("resetsAt"), minutes,
                ))
    if not windows and any((limit or {}).get("individualLimit") for limit in limits.values()):
        raise NoLimits(t("這個帳號只有消費上限，還不支援顯示"))
    if not windows:
        raise ReadFailed(t("codex 沒有回報額度"))
    return windows


def from_logs(home: Path) -> Reading | None:
    """備援：對話紀錄裡最後一次的額度。只反映上次在這台使用時的狀態。"""
    files = sorted((home / "sessions").glob("*/*/*/*.jsonl"), key=lambda f: f.stat().st_mtime, reverse=True)
    readings = [r for r in map(_last_limits, files[:RECENT_FILES]) if r]
    return max(readings, key=lambda r: r.as_of, default=None)


def _last_limits(file: Path) -> Reading | None:
    with open(file, "rb") as handle:
        handle.seek(max(0, file.stat().st_size - TAIL_BYTES))
        lines = handle.read().decode("utf-8", "replace").splitlines()
    for line in reversed(lines):
        if '"used_percent"' not in line:
            continue
        try:
            event = json.loads(line)
            limits = event["payload"]["rate_limits"]
            limit_id = limits.get("limit_id") or "codex"
            if limit_id != "codex":
                continue
            as_of = int(datetime.fromisoformat(event["timestamp"].replace("Z", "+00:00")).timestamp())
            windows = [
                Window(f"codex:{raw.get('window_minutes') or slot}", window_label(raw.get("window_minutes")),
                       raw["used_percent"], raw.get("resets_at"), raw.get("window_minutes"))
                for slot in ("primary", "secondary") if (raw := limits.get(slot))
            ]
        except (ValueError, KeyError, TypeError, AttributeError):
            continue
        if windows:
            return Reading(as_of, windows)
    return None


PROVIDER = Codex
