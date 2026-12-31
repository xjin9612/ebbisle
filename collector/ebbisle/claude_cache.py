"""Claude Code 的 statusline 帶來的用量。

每次畫面更新都會執行到這裡，所以只載入必要的模組。
欄位說明：https://code.claude.com/docs/en/statusline
"""

from __future__ import annotations

import json
import time
from pathlib import Path

from .store import data_dir, is_removed, load_json, locked, save_json

KEYS = ("five_hour", "seven_day")
SAME_RESET = 300  # 重置時間差在 5 分鐘內，視為同一個視窗
# 忘掉的對話再重送舊數字時認不出來，所以多留一些
KEEP_SESSIONS = 500
# 官方文件：對話第一次回應之後才會有 rate_limits
NOT_YET = "not yet"


def path(account: str = "claude") -> Path:
    return data_dir() / ("claude-statusline.json" if account == "claude" else f"claude-statusline.{account}.json")


def forget(account: str) -> None:
    with locked("claude"):
        path(account).unlink(missing_ok=True)


def record(payload: dict, now: int | None = None, account: str = "claude") -> None:
    """存下用量。

    同時開好幾個 session 時，閒置的那個會重送舊數字。所以只在該 session
    真的有新回應時才相信它，就算重置時間比較早也一樣：使用者可能換了帳號。
    第一次看到的 session 分不出是不是重送，取較大或重置時間較晚的。
    """
    limits = payload.get("rate_limits")
    limits = limits if isinstance(limits, dict) else None
    now = now or int(time.time())
    with locked("claude"):
        if is_removed(account):
            return
        cache = load_json(path(account))
        sessions = cache.setdefault("sessions", {})
        session = str(payload.get("session_id", ""))
        progress = (payload.get("cost") or {}).get("total_api_duration_ms")
        if limits is None:
            if session and session not in sessions:
                cache["sessions"] = dict([*sessions.items(), (session, NOT_YET)][-KEEP_SESSIONS:])
                save_json(path(account), cache)
            return
        if progress is None:  # 沒有進度就看數字有沒有變
            progress = json.dumps(limits, sort_keys=True)
        known = session in sessions
        answered = known and sessions[session] != progress
        sessions.pop(session, None)
        sessions[session] = progress
        cache["sessions"] = dict(list(sessions.items())[-KEEP_SESSIONS:])
        windows = cache.setdefault("windows", {})
        for key in KEYS:
            new = _window(limits.get(key), now)
            if new:
                windows[key] = _newer(windows.get(key), new, known, answered)
        save_json(path(account), cache)


def _window(raw: object, now: int) -> dict | None:
    if not isinstance(raw, dict) or not isinstance(raw.get("used_percentage"), (int, float)):
        return None
    resets_at = raw.get("resets_at")
    return {"used": raw["used_percentage"], "resets_at": int(resets_at) if resets_at else None, "as_of": now}


def _newer(old: dict | None, new: dict, known: bool, answered: bool) -> dict:
    if not old or answered:
        return new
    if known:
        return old
    gap = (new["resets_at"] or 0) - (old["resets_at"] or 0)
    return new if gap > SAME_RESET or (gap >= -SAME_RESET and new["used"] > old["used"]) else old
