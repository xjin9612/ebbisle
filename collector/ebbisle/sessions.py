"""AI 的工作狀態：各家的 hook 在開始、等待、做完時呼叫這裡。

事件說明：
  Claude Code  https://code.claude.com/docs/en/hooks
  Codex        https://learn.chatgpt.com/docs/hooks
  Antigravity  https://antigravity.google/docs/hooks
"""

from __future__ import annotations

import time
from pathlib import PureWindowsPath

from . import approvals, names, projects, terminals
from .store import account_name, append_activity, data_dir, is_removed, load_json, locked, mirror, resend, save_json

RUNNING, WAITING, FAILED, DONE, IDLE, GONE = "running", "waiting", "failed", "done", "idle", None
ENDED = (FAILED, DONE, IDLE)
FORGET_AFTER = 12 * 3600
HEARTBEAT = 60  # 同一狀態下，最多多久記一次「還活著」
QUIET = 30 * 60  # 這麼久沒動靜就當作停在那時，例如終端機被關掉、電腦睡眠
WAITING_KINDS = {"permission_prompt", "elicitation_dialog", "elicitation_url_dialog", "agent_needs_input"}

# 使用者按 Esc 時不會有 Stop，只有 Interrupt
COMMON = {"UserPromptSubmit": RUNNING, "PostToolUse": RUNNING, "Stop": DONE, "Interrupt": IDLE, "SessionEnd": GONE}
EVENTS = {
    "claude": {**COMMON, "PostToolUseFailure": RUNNING, "Notification": WAITING, "PermissionRequest": WAITING, "StopFailure": FAILED, "SubagentStop": RUNNING},
    "codex": {**COMMON, "PermissionRequest": WAITING},
    # Antigravity 沒有「等待核准」的事件，只看得出開始和結束
    "agy": {"PreInvocation": RUNNING, "Stop": DONE},
}
# Claude 說的原因，小島看得懂的；說明文字可能夾帶對話內容，所以只記這個代號
FAILURES = {
    "rate_limit", "authentication_failed", "oauth_org_not_allowed", "account_on_hold", "billing_error", "invalid_request",
    "model_not_found", "server_error", "max_output_tokens", "cloud_credential_error",
}
# 每一輪開始和結束時才查名稱，用工具時不查
NAMED_AT = {"UserPromptSubmit", "PreInvocation", "Stop"}
# 只有 Stop 的回傳值會影響 agy；"stop" 表示照常結束
REPLIES = {("agy", "Stop"): {"decision": "stop"}}


def reply(tool: str, event: dict) -> dict:
    return REPLIES.get((tool, _event_name(event)), {})


def handle(tool: str, event: dict, now: int | None = None, account: str | None = None) -> dict:
    """更新工作狀態，回傳要印給該工具的 JSON。"""
    name, id = _event_name(event), account or tool
    if tool in approvals.WAIT and name:
        approvals.settle(event, id)
    change = _change(tool, name, event)
    if change:
        session, state = f"{id}:{change[0]}", change[1]
        if tool in approvals.WAIT and state == RUNNING and approvals.pending(session):
            state = WAITING  # 同時用好幾個工具，其他的還在等
        _update(session, tool, state, event, now or int(time.time()), account_name(id))
    elif parent := (event.get("agent_id") and event.get("session_id")) or event.get("rootConversationId"):
        _touch(f"{id}:{parent}", now or int(time.time()))
    return reply(tool, event)


def rename(account: str, session: str, name: str | None) -> None:
    """Claude Code 的 statusline 說這個對話現在叫什麼。"""
    path, key, name = data_dir() / "sessions.json", f"{account}:{session}", names.clean(name)
    if not name:
        return
    with locked("sessions"):
        sessions = load_json(path).get("sessions", {})
        if key in sessions and sessions[key].get("name") != name:
            sessions[key]["name"] = name
            save_json(path, {"sessions": sessions})
            mirror("sessions.json", {"sessions": sessions})


def answered(tool: str, event: dict, account: str | None = None) -> None:
    """在小島上回答了，工作繼續。"""
    key = f"{account or tool}:{event['session_id']}"
    if load_json(data_dir() / "sessions.json").get("sessions", {}).get(key, {}).get("state") == WAITING and not approvals.pending(key):
        _update(key, tool, RUNNING, event, int(time.time()), account_name(account or tool))


def _event_name(event: dict) -> str:
    return event.get("hook_event_name") or event.get("hookEventName") or ""


def _change(tool: str, name: str, event: dict) -> tuple[str, str | None] | None:
    if name not in EVENTS[tool]:
        return None
    state = EVENTS[tool][name]
    if tool == "agy":
        session = event.get("conversationId")
        if event.get("rootConversationId") not in (None, "", session):
            return None  # 子代理，主對話會自己回報
        if name == "Stop" and not event.get("fullyIdle", True):
            return None  # 還有背景工作
        if event.get("terminationReason") == "USER_CANCELED":
            state = IDLE
        elif name == "Stop" and event.get("terminationReason") == "ERROR":
            state = FAILED
    else:
        session = event.get("session_id")
        if event.get("agent_id"):
            return None
        if name == approvals.EVENT and tool == "claude" and approvals.unattended():
            return None
        if name == "Notification" and event.get("notification_type") not in WAITING_KINDS:
            return None
    return (session, state) if session else None


def _touch(key: str, now: int) -> None:
    """子代理有消息：主對話在等它，也還活著。狀態不變。"""
    path = data_dir() / "sessions.json"
    with locked("sessions"):
        sessions = load_json(path).get("sessions", {})
        old = sessions.get(key)
        if not old or old["state"] != RUNNING or now - old.get("seen", 0) < HEARTBEAT:
            return
        before = dict(sessions)
        sessions[key] = {**old, "seen": now, **_counted(old, now)}
        append_activity(_finished(before, sessions, now, key))
        save_json(path, {"sessions": sessions})
        mirror("sessions.json", {"sessions": sessions})


def _counted(old: dict, now: int) -> dict:
    """同一段工作又有消息時，工作時段從什麼時候算起；沒有斷過就不必寫。"""
    if now - old.get("seen", old["since"]) > QUIET:
        return {"counted_from": now}
    return {"counted_from": old["counted_from"]} if "counted_from" in old else {}


def _update(key: str, tool: str, state: str | None, event: dict, now: int, account: str | None) -> None:
    path = data_dir() / "sessions.json"
    with locked("sessions"):
        if is_removed(key.split(":", 1)[0]):
            return
        sessions = load_json(path).get("sessions", {})
        before = dict(sessions)
        old = sessions.pop(key, None)
        if (not old or old["state"] in ENDED) and _event_name(event).startswith("PostToolUse"):
            return  # 工具的消息晚到，那一輪或整個對話已經結束了
        if state is not GONE:
            restarted = state == RUNNING and (not old or old["state"] in ENDED)
            new_turn = restarted or not old or _event_name(event) == "UserPromptSubmit"
            sessions[key] = {
                "tool": tool,
                "project": _project(event) or (old or {}).get("project", ""),
                "state": state,
                "since": old["since"] if old and old["state"] == state and not new_turn else now,
                "turn_started": now if new_turn else old["turn_started"],
                "seen": now,
            }
            if state == FAILED and event.get("error") in FAILURES:
                sessions[key]["failure"] = event["error"]
            if account:
                sessions[key]["account"] = account
            if state == RUNNING and old and sessions[key]["since"] == old["since"]:
                sessions[key] |= _counted(old, now)
            found = names.find(tool, *key.split(":", 1)) if _event_name(event) in NAMED_AT else None
            if name := found or (old or {}).get("name"):
                sessions[key]["name"] = name
            if _event_name(event) in NAMED_AT:
                projects.remember(_folder(event), tool, *key.split(":", 1), name, now)
            if place := terminals.find():
                sessions[key]["terminal"] = place
            if old and now - old.get("seen", 0) < HEARTBEAT and {**sessions[key], "seen": 0} == {**old, "seen": 0}:
                sessions[key] = old  # 沒有新消息，不必重寫檔案
        sessions = {k: s for k, s in sessions.items() if now - s.get("seen", s["since"]) < FORGET_AFTER}
        append_activity(_finished(before, sessions, now, key))
        if sessions != before:
            save_json(path, {"sessions": sessions})
            mirror("sessions.json", {"sessions": sessions})


def last_sign(session: dict, now: int) -> int:
    """執行中的工作算到什麼時候。"""
    seen = session.get("seen", session["since"])
    return now if now - seen <= QUIET else seen


def counted_from(session: dict) -> int:
    """工作時段從什麼時候算起；中間太久沒動靜時，從再有動靜那時重新算。"""
    return session.get("counted_from", session["since"])


def _finished(before: dict, after: dict, now: int, heard: str) -> list[dict]:
    """剛結束的執行時段。`heard` 是剛傳來消息的工作。"""
    rows = []
    for key, old in before.items():
        new = after.get(key, {})
        if old["state"] != RUNNING or (new.get("state") == RUNNING and counted_from(new) == counted_from(old)):
            continue
        # 有後續消息就知道它當時還在，但分不出是跑得久還是電腦睡著，所以有上限
        end = min(now, old.get("seen", old["since"]) + QUIET) if key == heard else last_sign(old, now)
        rows.append({"t": counted_from(old), "end": end, "tool": old["tool"], "account": key.split(":", 1)[0], "project": old["project"]})
    return rows


def _folder(event: dict) -> str:
    return event.get("cwd") or next(iter(event.get("workspacePaths") or []), "")


def _project(event: dict) -> str:
    # 工具可能在 Windows；PureWindowsPath 兩種斜線都認得
    return PureWindowsPath(_folder(event)).name


def forget(account: str) -> None:
    """帳號移除了，它的工作不再列出。"""
    path = data_dir() / "sessions.json"
    with locked("sessions"):
        sessions = load_json(path).get("sessions", {})
        left = {key: one for key, one in sessions.items() if key.split(":", 1)[0] != account}
        if left != sessions:
            save_json(path, {"sessions": left})
            mirror("sessions.json", {"sessions": left})


def connect_island(folder: str, home: str | None = None) -> None:
    """記住小島的資料夾和使用者的資料夾；小島呼叫收集器時會帶進來。"""
    path = data_dir() / "island.json"
    before = load_json(path)
    if before != {"folder": folder, "home": home}:
        save_json(path, {"folder": folder, "home": home})
    approvals.tidy()
    resend("sessions.json", "sessions")
    resend(approvals.FILE, "requests")
