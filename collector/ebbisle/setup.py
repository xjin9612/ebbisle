"""把 statusline 和 hook 寫進各家的設定檔，或移除。

只動自己加的項目，動手前會備份成 *.ebbisle.bak。
"""

from __future__ import annotations

import json
import os
import re
import shlex
import shutil
from dataclasses import dataclass
from pathlib import Path

from . import accounts, approvals, homes, providers
from .accounts import WINDOWS, Account, BadAccounts
from .sessions import EVENTS
from .store import data_dir, load_json, locked, save_json
from .text import t

OFF = "off"
# Claude 的 Notification 在這裡就先過濾，少啟動幾次 Python
MATCHERS = {"Notification": "permission_prompt|elicitation_dialog|elicitation_url_dialog|agent_needs_input"}

TIMEOUTS = {
    **{(tool, event): 3 for tool in EVENTS for event in ("Interrupt", "SessionEnd")},
    **{(tool, approvals.EVENT): wait + 10 for tool, wait in approvals.WAIT.items()},  # 等小島回答
}


@dataclass
class Result:
    """一個帳號改得怎麼樣；`failed` 是該改卻沒有改成。"""

    text: str
    failed: bool = False
    # 找不到資料夾，不知道裡面的 hook 拿掉了沒
    missing: bool = False


def install() -> list[Result]:
    """安裝和更新時用：使用者換過設定資料夾的，改寫到新的那裡。"""
    homes.follow()
    return run(False)


def run(remove: bool, chosen: list[Account] | None = None) -> list[Result]:
    """`chosen` 省略就是全部的帳號；移除時包含以前用過的資料夾。"""
    jobs = _jobs()
    report: list[Result] = []
    if chosen is None:
        chosen = [*accounts.load(providers.tools()), *(homes.past() if remove else [])]
    for account in chosen:
        if account.tool not in jobs:
            continue
        name = "Claude Code" if account.name == "Claude" else account.name
        try:
            folder = account.home()
        except BadAccounts as error:
            report.append(Result(t("{name}：沒有修改，{error}", name=name, error=error), failed=True))
            continue
        place, change = jobs[account.tool]
        file = folder / place
        if not folder.is_dir() and (account.has_own_folder() or account.where == WINDOWS):
            # 使用者指定或自己加的，可能是磁碟沒有掛載
            if remove:
                report.append(Result(t("{name}：找不到 {folder}，裡面的 hook 沒有拿掉", name=name, folder=folder), missing=True))
            else:
                report.append(Result(t("{name}：找不到 {folder}，沒有設定", name=name, folder=folder), failed=True))
            continue
        if not folder.is_dir():
            report.append(Result(t("{name}：沒有安裝，略過", name=name)))
            continue
        try:
            changed = _edit(file, lambda config, change=change, account=account: change(config, account, remove))
        except (OSError, ValueError, TypeError, AttributeError) as error:
            report.append(Result(t("{name}：沒有修改，{file} 讀寫失敗（{error}）", name=name, file=file, error=error), failed=True))
            continue
        done = t("{name}：已移除", name=name) if remove else t("{name}：已設定", name=name)
        said = [done if changed else t("{name}：不需要修改", name=name)]
        if account.tool == "codex" and changed and not remove:
            said.append(t("請開 Codex 執行一次 /hooks 信任它"))
        if not remove and keeps_own_line(account):
            said.append(t("原本就有 statusline，在 Windows 沒辦法接在它後面，所以沒有改，讀不到這個帳號在終端機的用量"))
        report.append(Result(t("，").join(said)))
    return report


def _jobs() -> dict:
    """每一家的設定檔，和怎麼改。"""
    return {"claude": ("settings.json", _claude), "codex": ("hooks.json", _groups), "agy": ("config/hooks.json", _agy)}


def file_of(account: Account) -> Path:
    return account.home() / _jobs()[account.tool][0]


def keeps_own_line(account: Account) -> bool:
    """Windows 的 Claude 原本就有 statusline，所以沒有換成我們的，終端機的用量讀不到。"""
    if account.tool != "claude" or account.where != WINDOWS:
        return False
    line = _line(load_json(file_of(account)))
    return bool(line) and not _is_ours(line)


def problem(account: Account) -> str | None:
    """這個帳號的設定缺了什麼，沒問題就是 None。`OFF` 是使用者自己關掉的，重新設定也沒有用。"""
    file = file_of(account)
    text = file.read_text(encoding="utf-8") if file.exists() else "{}"
    config = json.loads(text or "{}")
    if account.tool == "claude" and config.get("disableAllHooks"):
        return OFF
    if account.tool == "agy" and (config.get("ebbisle") or {}).get("enabled") is False:
        return OFF
    before = _ours(config)
    _jobs()[account.tool][1](config, account, False)
    return None if before == _ours(config) else "changed"


def _is_ours(command: str) -> bool:
    """整句都是我們寫的才算；使用者接了管線或別的指令，就是他自己的。"""
    try:
        words = shlex.split(command)
    except ValueError:
        return False
    match _unguarded(words):
        case ["python3", "-E", file, *rest] if file.endswith("/ebbisle/run.py"):
            pass
        case ["wsl.exe", "-d", _, "--cd", _, "--exec", "python3", "-m", "ebbisle", *rest]:
            pass
        case [path, "python3", "-m", "ebbisle", *rest] if path.startswith("PYTHONPATH="):  # 1.0.0 之前的寫法
            pass
        case _:
            return False
    match rest:
        case ["statusline", *_, "--then", original]:
            if not command.endswith(f" --then {shlex.quote(original)}"):
                return False
            rest = rest[:-2]
    match rest:
        case ["hook", _, "--account", _, "--state", folder] if folder.startswith("/"):
            if not command.endswith(f" --state {shlex.quote(folder)}"):  # 後面直接接了管線
                return False
            rest = rest[:-2]
    match rest:
        case [*_, "--account", id] if re.fullmatch(r"[A-Za-z0-9_-]+", id):
            rest = rest[:-2]
    return rest == ["statusline"] or (len(rest) == 2 and rest[0] == "hook" and rest[1] in EVENTS)


def _unguarded(words: list[str]) -> list[str]:
    """去掉「檔案不在時」那一段，留下平常執行的；不是 `_command` 寫的就原樣回傳。"""
    for spare in (["echo", "{};"], ["true;"], ["bash", "-c", f"{words[-1]};"] if words else []):
        file, end = words[2:3], 7 + len(spare)
        if words[:end] == ["[", "-r", *file, "]", "||", "exec", *spare, "exec"] and words[end : end + 3] == ["python3", "-E", *file]:
            return words[end:]
    return words


def _ours(config: dict) -> list[str]:
    """設定檔裡我們加的項目。只看內容，使用者換過順序不算。"""
    found = [_line(config)] if _is_ours(_line(config)) else []
    for event, groups in {**config.get("hooks", {}), **config.get("ebbisle", {})}.items():
        for group in groups if isinstance(groups, list) else []:
            for hook in group.get("hooks", [group]):
                if _is_ours(hook.get("command", "")):
                    found.append(json.dumps([event, group.get("matcher"), hook], sort_keys=True))
    return sorted(found)


def _edit(file: Path, change) -> bool:
    with locked("setup"):
        return _replace(file, change)


def _replace(file: Path, change) -> bool:
    file = file.resolve()  # 設定檔可能是 dotfiles 的連結，改本體才不會把連結換掉
    text = file.read_text(encoding="utf-8") if file.exists() else "{}"
    config = json.loads(text or "{}")
    before, had_ours = json.dumps(config), bool(_ours(config))
    change(config)
    if json.dumps(config) == before:
        return False
    backup = file.with_name(file.name + ".ebbisle.bak")
    mode = 0o600
    if file.exists():
        mode = file.stat().st_mode & 0o777
        # 已經有自己的設定時，備份的仍要是動手之前的版本
        if not had_ours or not backup.exists():
            shutil.copy2(file, backup)
    file.parent.mkdir(parents=True, exist_ok=True)
    save_json(file, config, mode)
    return True


def _command(account: Account, arguments: str, original: str = "") -> str:
    """`original` 是使用者原本的 statusline，接在後面執行。"""
    folder = Path(__file__).resolve().parent.parent
    # 第二個 Antigravity 帳號要換掉 HOME 才能用，hook 不能跟著把狀態存到那裡
    moved = account.tool == "agy" and account.folder and account.where != WINDOWS
    if account.id != account.tool or moved:
        arguments += f" --account {account.id}"
    if account.where == WINDOWS:
        # 開頭用兩條斜線：Git Bash 會把 /home 換成 C:/Program Files/Git/home，// 則不會
        return f'wsl.exe -d {os.environ["WSL_DISTRO_NAME"]} --cd "/{folder}" --exec python3 -m ebbisle {arguments}'
    if moved:
        arguments += f" --state {shlex.quote(str(data_dir()))}"
    spare = "true" if arguments.startswith("statusline") else "echo '{}'"
    if original:
        arguments += f" --then {shlex.quote(original)}"
        spare = f"bash -c {shlex.quote(original)}"
    file = shlex.quote(str(folder / "ebbisle/run.py"))
    # 檔案不在時 python3 以 2 結束，Claude Code 和 Codex 會當成擋下。
    # 一定要 exec：不然工具結束 hook 時只結束 shell，留下等著核准的 python3。
    # -E：使用者的 PYTHONPATH 可能有「.」，也會先從專案找模組。
    return f"[ -r {file} ] || exec {spare}; exec python3 -E {file} {arguments}"


def _line(config: dict) -> str:
    return (config.get("statusLine") or {}).get("command", "")


def _claude(config: dict, account: Account, remove: bool) -> None:
    _groups(config, account, remove)
    line = config.get("statusLine") or {}
    current = _line(config)
    original = _original(current) if _is_ours(current) else current
    if not remove and original and account.where == WINDOWS:
        return
    if not remove:
        config["statusLine"] = {**line, "type": "command", "command": _command(account, "statusline", original)}
    elif _is_ours(current):
        if original:
            config["statusLine"] = {**line, "command": original}
        else:
            del config["statusLine"]


def _original(command: str) -> str:
    """取回 --then 後面原本的指令。"""
    parts = shlex.split(command)
    return parts[parts.index("--then") + 1] if "--then" in parts else ""


def _others(groups: list) -> list:
    """留下不是我們加的；一組裡全是我們的，整組就不留。"""
    kept = []
    for group in groups:
        hooks = group.get("hooks") or []
        others = [hook for hook in hooks if not _is_ours(hook.get("command", ""))]
        if len(others) < len(hooks):
            group = {**group, "hooks": others}
        if (others or not hooks) and not _is_ours(group.get("command", "")):
            kept.append(group)
    return kept


def _groups(config: dict, account: Account, remove: bool) -> None:
    tool = account.tool
    hooks = config.setdefault("hooks", {})
    for event in list(hooks):
        hooks[event] = _others(hooks[event])
        if not hooks[event]:
            del hooks[event]
    if not remove:
        for event in EVENTS[tool]:
            handler = {"type": "command", "command": _command(account, f"hook {tool}"), "timeout": TIMEOUTS.get((tool, event), 10)}
            if event.startswith("PostToolUse"):
                handler["async"] = True  # 每次用工具都會觸發，不要拖慢它
            if event == approvals.EVENT and tool == "claude" and account.where == WINDOWS:
                # 沒裝 Git Bash 時，這個 hook 失敗或逾時會擋下工具，例如 WSL 打不開
                handler["onFailure"] = "continue"
            group = {"hooks": [handler]}
            if event in MATCHERS:
                group["matcher"] = MATCHERS[event]
            hooks.setdefault(event, []).append(group)
    if not hooks:
        del config["hooks"]


def _agy(config: dict, account: Account, remove: bool) -> None:
    ours = config.setdefault("ebbisle", {})
    for event in [event for event, hooks in ours.items() if isinstance(hooks, list)]:
        ours[event] = _others(ours[event])
        if not ours[event]:
            del ours[event]
    if not remove:
        for event in EVENTS["agy"]:
            ours.setdefault(event, []).append({"type": "command", "command": _command(account, "hook agy"), "timeout": 10})
    if not ours:
        del config["ebbisle"]
