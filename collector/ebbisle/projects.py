"""最近用 AI 工作過的專案，和每個專案最近的對話。小島的「開工」頁用。"""

from __future__ import annotations

import contextlib
import json
import time
import zlib
from pathlib import Path

from . import terminals
from .store import data_dir, load_json, locked, save_json
from .text import t

KEEP = 30
SHOWN = 8
SEED_FILES = 60
TAIL = 64 * 1024
TEMPORARY = "/tmp/"


def _file() -> Path:
    return data_dir() / "projects.json"


def remember(folder: str, tool: str, account: str, session: str, name: str | None, now: int) -> None:
    """hook 在每一輪開始和結束時呼叫。資料夾一律記成 WSL 的寫法。"""
    folder = _linux(folder)
    if not folder.startswith("/") or folder.startswith(TEMPORARY):
        return
    with locked("projects"):
        projects = load_json(_file()).get("projects", {})
        # AI 會切到子資料夾；同一個對話一律算在開始的那個專案
        folder = next((known for known, one in projects.items() if one["last"]["session"] == session), folder)
        old = projects.get(folder, {}).get("last", {})
        name = name or (old.get("name") if old.get("session") == session else None)
        projects[folder] = {"at": now, "last": {"tool": tool, "account": account, "session": session, "name": name}}
        _save(projects, searched=load_json(_file()).get("searched", False))


def _linux(folder: str) -> str:
    """裝在 Windows 的工具給的是 D:\\… 這種。"""
    if folder[1:3] not in (":\\", ":/"):
        return folder
    from .accounts import to_linux

    return str(to_linux(folder))


def _save(projects: dict, searched: bool) -> None:
    """`searched`：找過以前的對話紀錄了。"""
    newest = sorted(projects.items(), key=lambda item: -item[1]["at"])[:KEEP]
    save_json(_file(), {"searched": searched, "projects": dict(newest)})


def recent() -> list[dict]:
    if not load_json(_file()).get("searched"):
        # 磁碟可能回應很慢，要在鎖外面看；hook 會等這個鎖
        found = {folder: one for folder, one in _from_claude().items() if _is_there(folder)}
        with locked("projects"):
            # 找的時候 hook 可能已經記了新的
            _save({**found, **load_json(_file()).get("projects", {})}, searched=True)
    projects = load_json(_file()).get("projects", {})
    sessions = load_json(data_dir() / "sessions.json").get("sessions", {})
    found = [(folder, one) for folder, one in projects.items() if _is_there(folder)][:SHOWN]
    names = _names([Path(folder) for folder, _ in found])
    rows = []
    for folder, one in found:
        last = one["last"]
        key = f"{last['account']}:{last['session']}"
        now = sessions.get(key, {})
        rows.append({
            "id": _id(folder),
            "name": names[Path(folder)],
            "at": one["at"],
            "account": last["account"],
            "session": last["session"],
            "said": now.get("name") or last.get("name"),
            "open": key if terminals.alive(now.get("terminal")) else None,
        })
    return rows


def _is_there(folder: str) -> bool:
    try:
        return Path(folder).is_dir()
    except OSError:  # 沒有權限進去
        return False


def _names(paths: list[Path]) -> dict[Path, str]:
    """同名的加上磁碟或上一層資料夾，還是一樣就寫完整路徑。"""
    def longer(path: Path) -> str:
        drive = path.parts[2].upper() if path.parts[1:2] == ("mnt",) and len(path.parts) > 3 else ""
        return t("{name}（{drive}:）", name=path.name, drive=drive) if len(drive) == 1 else f"{path.parent.name}/{path.name}"

    names = {path: path.name for path in paths}
    for better in (longer, str):
        taken = list(names.values())
        names = {path: name if taken.count(name) == 1 else better(path) for path, name in names.items()}
    return names


def folder(id: str) -> str | None:
    return next((folder for folder in load_json(_file()).get("projects", {}) if _id(folder) == id), None)


def _id(folder: str) -> str:
    return f"{zlib.crc32(folder.encode()):08x}"


def _from_claude() -> dict:
    """第一次用時還沒有紀錄，先從 Claude Code 的對話紀錄找。格式沒有文件，讀不懂的略過。"""
    from .accounts import FOLDERS, BadAccounts, load

    projects: dict = {}
    files = []
    for account in load(dict.fromkeys(FOLDERS, "")):
        if account.tool == "claude":
            with contextlib.suppress(BadAccounts):
                files += [(file, account.id) for file in account.home().glob("projects/*/*.jsonl")]
    for file, account in sorted(files, key=lambda one: -one[0].stat().st_mtime)[:SEED_FILES]:
        try:
            found = _transcript(file)
        except (OSError, ValueError, KeyError):
            continue
        folder = _linux(found[0]) if found else TEMPORARY
        if folder not in projects and not folder.startswith(TEMPORARY):
            last = {"tool": "claude", "account": account, "session": file.stem, "name": found[1]}
            projects[folder] = {"at": int(min(file.stat().st_mtime, time.time())), "last": last}
    return projects


def _transcript(file: Path) -> tuple[str, str | None] | None:
    """對話所在的資料夾和名稱；`claude -p` 的不算。"""
    folder = given = made = None
    with open(file, "rb") as lines:
        for _, line in zip(range(40), lines, strict=False):
            if b'"entrypoint":"sdk' in line:
                return None
            if b'"cwd":' in line:
                folder = json.loads(line).get("cwd")
                break
        lines.seek(max(0, file.stat().st_size - TAIL))
        for line in lines.read().splitlines():
            if line.startswith((b'{"type":"custom-title"', b'{"type":"ai-title"')):
                row = json.loads(line)
                given, made = row.get("customTitle") or given, row.get("aiTitle") or made
    return (folder, given or made) if folder else None
