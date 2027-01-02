"""小島的「檢查」：每個帳號的用量和提醒設定好了沒。只看，不改設定。

用量看 latest.json，小島會先查一次再來問。
"""

from __future__ import annotations

import os
import time

from . import accounts, extra, homes, providers, setup
from .activity import DAYS
from .store import activity_file, data_dir, island_dir, load_json, read_rows
from .text import age, span, t

GOOD, BAD, UNSURE, ABSENT = "good", "bad", "unsure", "absent"
WEEK = DAYS * 86400


def run() -> list[dict]:
    now = int(time.time())
    result = load_json(data_dir() / "latest.json")
    latest = {p["id"]: p for p in result.get("providers", [])}
    known = accounts.load(providers.tools())
    heard, moved = _heard(known), homes.moved()
    rows = [_island()]
    for account in known:
        usage = latest.get(account.id)
        last = heard.get(account.id, 0)
        if not usage and now - last > WEEK:
            rows.append(_row(account.name, ABSENT, ""))
            continue
        rows += [_usage(account, usage, now), _alerts(account, last, now, moved.get(account.tool) if homes.is_usual(account) else None)]
    if extra.command():
        error = result.get("extra_error")
        rows.append(_row(t("額外的額度"), BAD if error else GOOD, error or ""))
    return rows


def _usage(account: accounts.Account, usage: dict | None, now: int) -> dict:
    name = t("{name} 的用量", name=account.name)
    if not usage:
        return _row(name, UNSURE, t("最近用過，但找不到它的程式，查不到用量"))
    if not usage["error"]:
        return _row(name, GOOD, age(usage["as_of"], now) if usage["as_of"] else "")
    try:
        if not usage["as_of"] and setup.keeps_own_line(account):
            return _row(name, BAD, t("Windows 的 Claude Code 已經有自己的 statusline，小島不會改它，所以讀不到這個帳號在終端機的用量"))
    except accounts.BadAccounts:
        pass  # 下面的原因就是它
    return _row(name, BAD, usage["error"])


def _row(name: str, state: str, detail: str, fix: bool = False) -> dict:
    """`fix`：重新安裝就會好。"""
    return {"name": name, "state": state, "detail": detail, "fix": fix}


def _island() -> dict:
    """工作狀態是直接寫進小島的資料夾，寫不進去就不會提醒。"""
    name, folder = t("把工作狀態傳給小島"), island_dir()
    if not folder:
        return _row(name, BAD, t("還不知道小島在哪裡，請重新開啟小島"))
    probe = folder / f".check.{os.getpid()}.tmp"
    try:
        probe.write_text("", encoding="utf-8")
        probe.unlink()
    except OSError as error:
        return _row(name, BAD, t("寫不進 {folder}：{error}", folder=folder, error=error.strerror))
    return _row(name, GOOD, "")


def _alerts(account: accounts.Account, heard: int, now: int, moved: str | None) -> dict:
    """`moved` 是使用者的 shell 現在指定的設定資料夾，和裝的地方不同才有。"""
    name = t("{name} 的提醒", name=account.name)
    if moved is not None:
        return _row(name, BAD, t("設定資料夾換成 {folder} 了，那裡還沒有設定", folder=moved or f"~/{accounts.FOLDERS[account.tool]}"), fix=True)
    try:
        if not account.home().is_dir():
            return _row(name, UNSURE, t("還沒有用過。用一次再檢查，才能設定"))
        problem = setup.problem(account)
    except accounts.BadAccounts as error:
        return _row(name, BAD, str(error))
    except (OSError, ValueError, TypeError, AttributeError) as error:
        return _row(name, BAD, t("看不懂 {file}：{error}", file=setup.file_of(account), error=error))
    if problem == setup.OFF and account.tool == "agy":
        return _row(name, BAD, t("設定檔裡的 ebbisle 是 enabled: false，所以沒有提醒。要用就改成 true"))
    if problem == setup.OFF:
        return _row(name, BAD, t("設定檔裡的 disableAllHooks 把提醒關掉了，請改成 false 或刪掉那一行"))
    if problem:
        return _row(name, BAD, t("設定不見了，或和現在的版本不同"), fix=True)
    if now - heard <= WEEK:
        return _row(name, GOOD, t("{span}前收到消息", span=span(max(0, now - heard))))
    if account.tool == "codex":
        return _row(name, UNSURE, t("最近 7 天沒有消息。有在用的話，請開 Codex 執行 /hooks 信任它"))
    return _row(name, UNSURE, t("最近 7 天沒有消息。用一次再檢查，就知道有沒有設定好"))


def _heard(known: list[accounts.Account]) -> dict[str, int]:
    """每個帳號最後一次傳來消息的時間。"""
    last: dict[str, int] = {}
    tools = [account.tool for account in known]
    # 紀錄沒有寫帳號時，那一家只有一個帳號才知道是誰
    only = {account.tool: account.id for account in known if tools.count(account.tool) == 1}
    for row in read_rows(activity_file()):
        try:
            id, end = row.get("account") or only.get(row["tool"]), int(row["end"])
        except (ValueError, KeyError, TypeError, OverflowError):
            continue
        if id:
            last[id] = max(last.get(id, 0), end)
    for key, session in load_json(data_dir() / "sessions.json").get("sessions", {}).items():
        id = key.split(":", 1)[0]
        last[id] = max(last.get(id, 0), session.get("seen", 0))
    return last
