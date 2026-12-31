"""小島的請求：從標準輸入收一份 JSON，回一份 JSON。

用標準輸入而不是參數，內容就不必經過 Windows 和 shell 的引號規則。
"""

from __future__ import annotations

import os
import re
import subprocess
from dataclasses import asdict
from pathlib import Path

from . import accounts, approvals, check, claude_cache, projects, providers, sessions, setup, terminals
from .accounts import FOLDERS, WINDOWS, WSL, BadAccounts
from .shell import search_path, startable
from .store import data_dir, load_json, log, log_tail
from .text import t

NOTIFY_TIMEOUT = 30


def answer(request: dict) -> dict:
    """失敗時回 {"error": 原因}，原因會直接給使用者看。"""
    try:
        return {"error": None, **ACTIONS[request["do"]](request)}
    except (BadAccounts, terminals.Gone) as error:
        return {"error": str(error)}


def _title(request: dict) -> dict:
    approvals.release(request["session"])
    session = load_json(data_dir() / "sessions.json").get("sessions", {}).get(request["session"], {})
    terminals.show(session.get("terminal"), request["title"])
    return {}


def _notify(request: dict) -> dict:
    """執行使用者指定的指令，通知內容從標準輸入給它。"""
    env = {**os.environ, "PATH": search_path()}
    try:
        done = subprocess.run(
            request["command"], shell=True, input=request["text"], env=env, timeout=NOTIFY_TIMEOUT,
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
    except subprocess.TimeoutExpired:
        log("notify: timeout")
        return {"error": t("通知指令超過 {n} 秒沒有結束", n=NOTIFY_TIMEOUT)}
    if done.returncode:
        log(f"notify: exit {done.returncode}")
        reason = (done.stderr.strip() or done.stdout.strip() or t("沒有成功（代碼 {code}）", code=done.returncode)).splitlines()[-1]
        return {"error": t("通知指令失敗：{reason}", reason=reason)}
    return {}


def _answer(request: dict) -> dict:
    if approvals.answer(request["id"], request["choice"], request.get("picks")):
        return {}
    return {"error": t("這個詢問已經不等了，可能在終端機回答過")}


def _accounts(_: dict) -> dict:
    """`ready` 是啟動得了，小島自動選帳號時用；裝在 Windows 的不會自動選，不必查。"""
    known = accounts.load(providers.tools())
    ready = startable(sorted({a.tool for a in known if a.where != WINDOWS}))
    return {"accounts": [{**asdict(a), "ready": a.where == WINDOWS or a.tool in ready} for a in known]}


def _projects(_: dict) -> dict:
    """`launcher` 是小島在新分頁裡要執行的程式。"""
    launcher = str(Path(__file__).with_name("launch.py").resolve())
    return {**_accounts(_), "launcher": launcher, "projects": projects.recent()}


def _log(_: dict) -> dict:
    return {"log": log_tail()}


def _check(_: dict) -> dict:
    return {"checks": check.run()}


def _add(request: dict) -> dict:
    tools = providers.tools()
    folder, where = from_windows(request["folder"])
    new = accounts.add(tools, request["tool"], _name(tools, request["tool"], folder), where, folder)
    [done] = setup.run(False, [new])
    return {**_accounts(request), "said": done.text, "partly": done.failed}


def _remove(request: dict) -> dict:
    return {"said": t("，").join(remove(request["id"])), **_accounts(request)}


def remove(id: str) -> list[str]:
    """hook 拿不掉時不移除帳號，修好設定檔後才能再試一次。"""
    known = accounts.load(providers.tools())
    gone = [a for a in known if a.id == id]
    if not gone:
        raise BadAccounts(t("沒有 {id} 這個帳號", id=id))
    report = setup.run(True, gone)
    if any(one.failed for one in report):
        raise BadAccounts(t("，").join(one.text for one in report))
    accounts.remove(providers.tools(), id)
    # 正在執行的 hook 拿到鎖之後會再看一次帳號還在不在，所以要先移除帳號，再拿同樣的鎖清掉
    approvals.dismiss(id)
    sessions.forget(id)
    claude_cache.forget(id)
    return [*(one.text for one in report), t("已移除帳號 {name}", name=gone[0].name)]


def from_windows(folder: str) -> tuple[str, str]:
    r"""檔案總管選的資料夾換成設定的寫法：\\wsl.localhost\Ubuntu\home\me 是 WSL 的，C:\ 開頭是 Windows 的。"""
    share = re.fullmatch(r"\\\\wsl(?:\.localhost|\$)\\([^\\]+)(.*)", folder, re.IGNORECASE)
    if not share:
        return folder, WINDOWS
    distro = os.environ.get("WSL_DISTRO_NAME")
    if distro and share[1].lower() != distro.lower():
        raise BadAccounts(t("收集器在 {distro}，讀不到 {other} 裡的資料夾", distro=distro, other=share[1]))
    return share[2].replace("\\", "/") or "/", WSL


def _name(tools: dict[str, str], tool: str, folder: str) -> str:
    """.claude-work 是「Claude work」；看不出來就用編號。"""
    path = Path(folder.replace("\\", "/"))
    # Antigravity 的資料夾一定叫 .gemini，看上一層才分得出來
    last = path.parent.name if tool == "agy" and path.name == FOLDERS["agy"] else path.name
    extra = last.lstrip(".").removeprefix(tool).strip("-_ .")
    taken = [a.name for a in accounts.load(tools)]
    wanted = [f"{tools[tool]} {extra}"] if extra else []
    return next(name for name in (*wanted, *(f"{tools[tool]} {n}" for n in range(2, len(taken) + 3))) if name not in taken)


ACTIONS = {
    "title": _title, "answer": _answer, "notify": _notify, "accounts": _accounts, "projects": _projects,
    "log": _log, "check": _check, "add": _add, "remove": _remove,
}
