"""使用者在 shell 的設定檔裡換過的設定資料夾，例如 CLAUDE_CONFIG_DIR。

小島呼叫收集器時不經過使用者的 shell，看不到這些變數。所以安裝時問一次並記下來，之後都用記下的。
"""

from __future__ import annotations

import contextlib
import os.path
from pathlib import Path

from . import providers, shell
from .accounts import FOLDERS, WSL, Account, BadAccounts, load
from .store import homes_file, load_json, save_json

VARIABLES = {"claude": "CLAUDE_CONFIG_DIR", "codex": "CODEX_HOME"}


def moved() -> dict[str, str]:
    """和記下的不同的工具，以及現在的資料夾；空白是改回預設的。"""
    saved, now = load_json(homes_file()), _ask()
    if now is None:
        return {}
    taken = {(tool, home.resolve()) for tool, home in _others()}

    def place(tool: str, folder: str | None) -> Path:
        return Path(folder or Path.home() / FOLDERS[tool]).resolve()

    changed = {tool: now.get(tool, "") for tool in VARIABLES if place(tool, now.get(tool)) != place(tool, saved.get(tool))}
    # 另外加成帳號的，不能再當成預設的那個
    return {tool: folder for tool, folder in changed.items() if (tool, place(tool, folder)) not in taken}


def follow() -> None:
    """記下現在的，和換掉的那些。換掉的先不清：裡面的 hook 還是記在同一個帳號，移除 ebbisle 時才一起拿掉。"""
    changes = moved()
    if not changes:
        return
    saved, used = load_json(homes_file()), _used()
    used += [one for a in load(providers.tools()) if is_usual(a) and a.tool in changes and (one := [a.tool, str(a.home())]) not in used]
    now = {tool: folder for tool in VARIABLES if (folder := changes.get(tool, saved.get(tool)))}
    save_json(homes_file(), {**now, "used": used})


def past() -> list[Account]:
    """以前用過、現在那個工具沒有在用的資料夾。"""
    tools = providers.tools()
    now = {(a.tool, a.home().resolve()) for a in load(tools) if is_usual(a)} | {(tool, home.resolve()) for tool, home in _others()}
    return [Account(tool, tool, tools[tool], folder=folder) for tool, folder in _used() if tool in tools and (tool, Path(folder).resolve()) not in now]


def _used() -> list[list[str]]:
    found = load_json(homes_file()).get("used")
    return [one for one in found if isinstance(one, list) and len(one) == 2] if isinstance(found, list) else []


def _others() -> list[tuple[str, Path]]:
    """指定了資料夾，或裝在 Windows 的帳號：哪個工具，資料夾在哪裡。"""
    found = []
    for account in load(providers.tools()):
        with contextlib.suppress(BadAccounts):
            if not is_usual(account):
                found.append((account.tool, account.home()))
    return found


def is_usual(account: Account) -> bool:
    """沒有另外指定資料夾的。"""
    return account.where == WSL and not account.folder


def _ask() -> dict[str, str] | None:
    """`None` 是 shell 沒有回答。"""
    answers = shell.ask([f'printf "%s\\n" "{shell.MARK} {tool} ${name}"' for tool, name in VARIABLES.items()], without=VARIABLES.values())
    if answers is None:
        return None
    found = (answer.split(" ", 1) for answer in answers if " " in answer)
    return {tool: os.path.normpath(folder) for tool, folder in found if folder.startswith("/") and Path(folder) != Path.home() / FOLDERS[tool]}
