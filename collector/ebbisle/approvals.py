"""在小島上回答 Claude Code 和 Codex 的權限詢問。

Claude 問的時候，hook 和終端機同時等答案，先回的算數。Codex 要等 hook 結束，終端機才會問，
所以只在小島能馬上回答時等，而且只等一下。hook 開一個 FIFO 等小島的答案；
FIFO 另一頭沒有人，就表示已經不等了。

格式說明：https://code.claude.com/docs/en/hooks#permissionrequest 、https://learn.chatgpt.com/docs/hooks
"""

from __future__ import annotations

import json
import os
import select
import signal
import sys
import time
import zlib
from collections.abc import Callable
from pathlib import Path, PureWindowsPath

from .store import account_name, data_dir, is_removed, island_dir, island_settings, load_json, locked, mirror, save_json
from .text import mark, t

EVENT = "PermissionRequest"
FILE = "requests.json"
WAIT = {"claude": 3600, "codex": 20}  # setup 給 hook 的時限要比這個長
READY = "ready.lock"
GONE = "gone"
# 要在終端機看計畫，按允許沒有意義
IN_TERMINAL = {"ExitPlanMode"}
QUESTION = "AskUserQuestion"
VERBS = {
    "Bash": mark("執行指令"),
    "Write": mark("寫入檔案"),
    "Edit": mark("修改檔案"),
    "Read": mark("讀取檔案"),
    "WebFetch": mark("讀取網頁"),
    "WebSearch": mark("搜尋網路"),
    "apply_patch": mark("修改檔案"),
    QUESTION: mark("你選擇"),
}
MAIN = {"Bash": "command", "apply_patch": "command", "Read": "file_path", "WebFetch": "url", "WebSearch": "query"}
# 已經顯示的，或不影響會做什麼的參數
SHOWN = {
    "Bash": {"command", "description", "timeout"},
    "apply_patch": {"command", "description"},
    "Read": {"file_path"},
    "WebFetch": {"url", "prompt"},
    "WebSearch": {"query"},
    "Write": {"file_path", "content"},
    "Edit": {"file_path", "old_string", "new_string"},
}
NOTES = {
    "dangerouslyDisableSandbox": mark("不在隔離環境（sandbox）裡執行"),
    "replace_all": mark("檔案裡相同的地方全部都改"),
    "run_in_background": mark("在背景執行"),
}
PLACES = {
    "localSettings": mark("存到這個專案，只給你用"),
    "projectSettings": mark("存到這個專案"),
    "userSettings": mark("所有專案都算"),
    "session": mark("到這次對話結束"),
}
TEXT_LIMIT = 20_000
# isprintable() 算看得見，畫面上卻是空白或會讓前一個字變樣的；src/backup.rs 有同樣的一份
BLANKS = ((0x34F, 0x34F), (0x115F, 0x1160), (0x17B4, 0x17B5), (0x180B, 0x180F), (0x2800, 0x2800), (0x3164, 0x3164),
          (0xFE00, 0xFE0F), (0xFFA0, 0xFFA0), (0xE0100, 0xE01EF))


class Removed(Exception):
    """帳號剛被移除，到終端機問。"""


def unattended() -> bool:
    """`claude -p` 和 SDK：沒有人在終端機回答，等下去只會卡住。"""
    return os.environ.get("CLAUDE_CODE_ENTRYPOINT", "").startswith("sdk")


def ready() -> bool:
    """小島開著，而且能馬上回答。那時它占著這個檔案，誰都打不開；當掉的話 Windows 會放開。"""
    island = island_dir()
    if not island:
        return False
    try:
        with open(island / READY, "rb"):
            return False
    except PermissionError:
        return True
    except OSError:
        return False


def wanted(tool: str, event: dict) -> bool:
    if event.get("hook_event_name") != EVENT or event["tool_name"] in IN_TERMINAL:
        return False
    if tool == "codex":
        return ready()
    if event["tool_name"] == QUESTION and not _questions(event):
        return False
    # 裝在 Windows 的 Claude 不會有這個變數，分不出是不是 -p，所以不等
    if not os.environ.get("CLAUDE_CODE_ENTRYPOINT") or unattended():
        return False
    island = island_dir()
    settings = island_settings()
    # 不知道使用者關掉了沒，就到終端機問
    return bool(island and island.is_dir() and settings is not None and settings.get("approve", True) is True)


def ask(tool: str, event: dict, account: str, asked: Callable[[], object]) -> dict:
    """等小島回答，回傳要印給 `tool` 的 JSON；沒等到就回 {}，由終端機決定。

    `asked` 在小島看得到詢問之後呼叫。先記錄「在等你」的話，小島會多提醒一次。
    """
    id = os.urandom(6).hex()
    pipe = _pipe(id)
    for number in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
        signal.signal(number, lambda *_: sys.exit(0))  # 走到下面的 finally
    os.mkfifo(pipe, 0o600)
    # 讀寫都開，才不會在別人寫完關掉後一直讀到結尾
    reader = os.open(pipe, os.O_RDWR | os.O_NONBLOCK)
    def publish(requests: dict) -> None:
        if is_removed(account):
            raise Removed
        requests[id] = _describe(tool, event, account)

    try:
        _change(publish)
        asked()
        choice = _wait(tool, reader)
    except Removed:
        return {}
    finally:
        _change(lambda requests: requests.pop(id, None))
        os.close(reader)
        pipe.unlink(missing_ok=True)
    return _decision(tool, event, choice)


def _wait(tool: str, reader: int) -> str:
    until = time.monotonic() + WAIT[tool]
    while (left := until - time.monotonic()) > 0:
        # 小島關掉或開始勿擾時，Codex 不必等到時間到
        found, _, _ = select.select([reader], [], [], min(left, 1) if tool == "codex" else left)
        if found:
            return os.read(reader, select.PIPE_BUF).decode()
        if tool == "codex" and not ready():
            break
    return GONE


def answer(id: str, choice: str, picks: list[list[int]] | None = None) -> bool:
    """把小島的答案交給等著的 hook；沒有人在等就回 False。`picks`：每一題選了第幾個。"""
    return id in _load() and _send(id, json.dumps(picks) if choice == "picked" else choice)


def settle(event: dict, account: str) -> None:
    """在終端機回答時 Claude 不會通知 hook，要從後來的事件看出哪些詢問已經有結果。"""
    done = [id for id, one in _load().items() if one["session"] == _session(event, account) and _settles(event, one["about"])]
    for id in done:
        _send(id, GONE)
    if done:
        _change(lambda requests: [requests.pop(id, None) for id in done])


def release(session: str) -> None:
    """使用者要去終端機回答：Codex 的 hook 不等了，終端機才會問。"""
    for id, one in _load().items():
        if one["session"] == session and one.get("until"):
            _send(id, GONE)


def dismiss(account: str) -> None:
    """帳號移除了，它的詢問都到終端機回答。"""
    def drop(requests: dict) -> None:
        for id in [id for id, one in requests.items() if one["session"].split(":", 1)[0] == account]:
            del requests[id]
            _send(id, GONE)

    _change(drop)  # 拿到鎖才看有哪些，正在登記的才不會漏掉


def pending(session: str) -> bool:
    """主對話有沒有在等；子代理在等不影響主對話的狀態。"""
    return any(one["session"] == session and not one["about"]["agent"] and _waiting(id) for id, one in _load().items())


def tidy() -> None:
    """收掉 hook 已經不在的詢問，例如 WSL 被關掉時留下的。"""
    if _load():
        _change(lambda requests: None)


def _settles(event: dict, about: dict) -> bool:
    name, now = event["hook_event_name"], _about(event)
    if name.startswith("PostToolUse"):
        return about == now
    if name == "SessionEnd":
        return True
    return name in ("UserPromptSubmit", "Stop", "StopFailure", "Interrupt", "SubagentStop") and about["agent"] == now["agent"]


def _about(event: dict) -> dict:
    """認得出是同一次工具呼叫的內容；詢問時還沒有 tool_use_id。"""
    given = event.get("tool_input")
    if event.get("tool_name") == QUESTION and isinstance(given, dict):
        given = given.get("questions")  # 答完之後，工具的輸入會多出答案
    call = json.dumps([event.get("tool_name"), given], sort_keys=True)
    return {"agent": event.get("agent_id"), "call": f"{zlib.crc32(call.encode())}-{len(call)}"}


def _session(event: dict, account: str) -> str:
    return f"{account}:{event['session_id']}"


def _describe(agent: str, event: dict, account: str) -> dict:
    tool, given = event["tool_name"], event.get("tool_input") or {}
    text = _text(tool, given, event.get("cwd") or "")
    if agent == "codex" and given.get("description"):
        # Codex 把為什麼要問寫在這裡，例如要在隔離環境外面重跑
        text = t("（{note}）", note=_visible(str(given["description"]))) + "\n" + text
    now = int(time.time())
    return {
        "session": _session(event, account),
        "account": account_name(account) or {"codex": "Codex"}.get(agent),
        "project": PureWindowsPath(event.get("cwd") or "").name,  # 兩種斜線都認得
        "what": t(VERBS[tool]) if tool in VERBS else t("使用 {tool}", tool=_visible(tool)),
        "text": _cut(text),
        "cut": len(text) > TEXT_LIMIT,  # 看不到全部，小島就不給允許的按鈕
        "diff": tool == "Edit",  # 每行開頭是 +、- 或空白
        "always": _always(event),
        "questions": _questions(event) if tool == QUESTION else [],
        "at": now,
        "until": now + WAIT[agent] if agent == "codex" else None,  # 過了就改在終端機問
        "about": _about(event),
    }


def _text(tool: str, given: dict, cwd: str) -> str:
    if tool == QUESTION:
        return ""
    if tool not in SHOWN:
        return _visible(json.dumps(given, ensure_ascii=False, indent=1))
    path = str(given.get("file_path", ""))
    if cwd:
        path = path.removeprefix(f"{cwd}/")
    head = [_visible(path)] if tool in ("Write", "Edit") else []
    # 其他參數也可能改變效果，例如關掉 sandbox
    head += [t("（{note}）", note=_visible(note)) for key in given if key not in SHOWN[tool] and (note := _note(key, given[key]))]
    if tool == "Write":
        body = [_visible(str(given.get("content", "")))]
    elif tool == "Edit":
        body = _diff(str(given.get("old_string", "")), str(given.get("new_string", "")))
    else:
        body = [_visible(str(given.get(MAIN[tool], "")))]
    return "\n".join([*head, *body])


def _questions(event: dict) -> list[dict]:
    """要使用者選的題目；看不懂就回空的，到終端機回答。"""
    try:
        found = [
            {
                "question": _visible(one["question"]),
                "options": [{"label": _visible(o["label"]), "about": _visible(o.get("description") or "")} for o in one["options"]],
                "several": bool(one.get("multiSelect")),
            }
            for one in event["tool_input"]["questions"]
        ]
    except (KeyError, TypeError, AttributeError):
        return []
    # Claude 用題目對應答案，兩題一樣就分不出來
    same = len({one["question"] for one in event["tool_input"]["questions"]}) < len(found)
    return found if all(one["options"] for one in found) and not same else []


def _picked(event: dict, choice: str) -> dict:
    """選項的編號換成 Claude 要的答案。選不對就回空的，由終端機決定。"""
    questions, answers = event["tool_input"]["questions"], {}
    try:
        for one, picks in zip(questions, json.loads(choice), strict=True):
            labels = [one["options"][n]["label"] for n in sorted(set(picks)) if n >= 0]
            if not labels or len(labels) != len(picks) or (len(labels) > 1 and not one.get("multiSelect")):
                return {}
            answers[one["question"]] = ", ".join(labels)
    except (ValueError, IndexError, TypeError):
        return {}
    return {"behavior": "allow", "updatedInput": {**event["tool_input"], "answers": answers}}


def _note(key: str, value: object) -> str:
    if value in (None, False, ""):
        return ""
    return t(NOTES[key]) if value is True and key in NOTES else t("{key}：{value}", key=key, value=json.dumps(value, ensure_ascii=False))


def _diff(before: str, after: str) -> list[str]:
    import difflib

    # 先換成編號再切行，看不見的字元才不會被當成換行
    old, new = _visible(before).split("\n"), _visible(after).split("\n")
    if old == new:
        return [t("（只有換行字元不同）")]
    rows = []
    for kind, a, b, c, d in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes():
        if kind == "equal":
            rows += [f"  {line}" for line in old[a:b]]
        else:
            rows += [f"- {line}" for line in old[a:b]] + [f"+ {line}" for line in new[c:d]]
    return rows


def _cut(text: str) -> str:
    return text if len(text) <= TEXT_LIMIT else f"{text[:TEXT_LIMIT]}\n" + t("（太長，只列出前 {n} 字）", n=TEXT_LIMIT)


def _visible(text: str) -> str:
    """看不見或會改變排列方向的字元一律寫成編號，畫面上看到的才等於真的要執行的。"""
    plain = text.replace("\r\n", "\n").replace("\t", "    ")
    blank = {chr(code) for first, last in BLANKS for code in range(first, last + 1)}
    return "".join(c if c == "\n" or (c.isprintable() and c not in blank) else _number(c) for c in plain)


def _number(c: str) -> str:
    return f"\\u{ord(c):04x}" if ord(c) <= 0xFFFF else f"\\U{ord(c):08x}"


def _suggested(event: dict) -> list[dict]:
    """Claude 建議的永久規則，只留下會放寬到看得懂的程度的。"""
    known = {
        "addRules": lambda one: one.get("behavior") == "allow",
        "addDirectories": lambda one: True,
        "setMode": lambda one: one.get("mode") == "acceptEdits",
    }
    return [one for one in event.get("permission_suggestions") or [] if known.get(one.get("type"), lambda _: False)(one)]


def _always(event: dict) -> dict | None:
    """「永遠允許」的按鈕文字，和按下去會加上什麼。"""
    updates = _suggested(event)
    if not updates:
        return None
    parts = []
    for one in updates:
        if one["type"] == "addRules":
            what = t("、").join(rule["toolName"] + (f"({rule['ruleContent']})" if rule.get("ruleContent") else "") for rule in one["rules"])
        elif one["type"] == "addDirectories":
            what = t("資料夾 {list}", list=t("、").join(one["directories"]))
        else:
            what = t("自動接受修改檔案")
        place = one.get("destination")
        parts.append(t("{what}（{place}）", what=what, place=t(PLACES[place]) if place in PLACES else place))
    adds = _visible(t("；").join(parts))
    if len(adds) > TEXT_LIMIT:
        return None
    lasting = any(one.get("destination") != "session" for one in updates)
    return {"label": t("永遠允許") if lasting else t("這次對話都允許"), "adds": adds}


def _decision(tool: str, event: dict, choice: str) -> dict:
    if event["tool_name"] == QUESTION and choice.startswith("["):
        decision = _picked(event, choice)
        if not decision:
            return {}
    elif event["tool_name"] == QUESTION:
        return {}  # 只按允許沒有答案
    elif choice == "deny":
        decision = {"behavior": "deny", "message": t("使用者在 ebbisle 小島上按了拒絕")}
    elif choice == "once":
        decision = {"behavior": "allow"}
    elif choice == "always" and tool == "claude":  # Codex 不支援，給了會被當成拒絕
        decision = {"behavior": "allow", "updatedPermissions": _suggested(event)}
    else:
        return {}
    return {"hookSpecificOutput": {"hookEventName": EVENT, "decision": decision}}


def _pipe(id: str) -> Path:
    return data_dir() / f"ask-{id}"


def _send(id: str, choice: str) -> bool:
    try:
        writer = os.open(_pipe(id), os.O_WRONLY | os.O_NONBLOCK)
    except OSError:
        return False
    with open(writer, "w") as pipe:
        pipe.write(choice)
    return True


def _load() -> dict:
    return load_json(data_dir() / FILE).get("requests", {})


def _change(change) -> None:
    with locked("requests"):
        # 順便丟掉 hook 已經被強制結束的
        before = _load()
        requests = {id: one for id, one in before.items() if _waiting(id)}
        change(requests)
        if requests != before:
            save_json(data_dir() / FILE, {"requests": requests})
            mirror(FILE, {"requests": requests})


def _waiting(id: str) -> bool:
    try:
        os.close(os.open(_pipe(id), os.O_WRONLY | os.O_NONBLOCK))
    except OSError:
        _pipe(id).unlink(missing_ok=True)
        return False
    return True
