"""Claude：Claude Code 的 statusline，加上 Claude 桌面版留在 Windows 的用量紀錄。

statusline 的 rate_limits 有官方文件：https://code.claude.com/docs/en/statusline
桌面版的 plan-usage-history.json 沒有文件，格式可能改變，讀不懂就略過。
"""

from __future__ import annotations

import json
from pathlib import Path

from .. import claude_cache, shell
from ..model import FIVE_HOURS, ONE_WEEK, NotInstalled, Provider, ReadFailed, Reading, Window
from ..store import load_json, windows_home
from ..text import mark, t

WINDOWS = {"five_hour": (mark("5 小時"), FIVE_HOURS, "fh"), "seven_day": (mark("每週"), ONE_WEEK, "sd")}


class Claude(Provider):
    id = "claude"
    name = "Claude"

    def read(self) -> Reading:
        terminal = load_json(claude_cache.path(self.id)).get("windows", {})
        desktop = _desktop_windows() if self.account.desktop else {}
        if not terminal and not desktop:
            if not self.account.home().is_dir() and not shell.command(self.account, "claude"):
                raise NotInstalled
            raise ReadFailed(t("還沒有資料，用 Claude Code 對話一次就會出現"))
        picked = {key: _merge(terminal.get(key), desktop.get(key)) for key in WINDOWS}
        found = {key: value for key, value in picked.items() if value}
        windows = [
            Window(key, t(WINDOWS[key][0]), value["used"], value["resets_at"], WINDOWS[key][1], as_of=value["as_of"])
            for key, value in found.items()
        ]
        return Reading(max(v["as_of"] for v in found.values()), windows)


def _merge(terminal: dict | None, desktop: dict | None) -> dict | None:
    """取較新的一筆；桌面版沒有重置時間，仍在同一視窗時向 statusline 借。"""
    if not terminal or not desktop:
        return terminal or desktop
    reset = terminal["resets_at"]
    if desktop["as_of"] <= terminal["as_of"]:
        return terminal
    if reset and desktop["as_of"] < reset:
        return {**desktop, "used": max(desktop["used"], terminal["used"]), "resets_at": reset}
    return desktop


def _desktop_files() -> list[Path]:
    # 不知道是哪個 Windows 使用者就不找，才不會讀到別人的
    home = windows_home()
    if not home:
        return []
    patterns = (
        "AppData/Roaming/Claude",
        "AppData/Local/Claude-Data/*",
        "AppData/Local/Packages/*[Cc]laude*/LocalCache/Roaming/Claude",
    )
    files = []
    for pattern in patterns:
        try:
            files += [p for p in home.glob(f"{pattern}/plan-usage-history.json") if p.is_file()]
        except OSError:
            continue
    return files


def _desktop_windows() -> dict:
    best: dict = {}
    for file in _desktop_files():
        try:
            sample = json.loads(file.read_text(encoding="utf-8"))["samples"][-1]
            as_of = int(sample["t"] / 1000)
            usage = sample["u"]
            for key, (_, _, short) in WINDOWS.items():
                if isinstance(usage.get(short), (int, float)) and as_of > best.get(key, {}).get("as_of", 0):
                    best[key] = {"used": usage[short], "resets_at": None, "as_of": as_of}
        except (OSError, ValueError, KeyError, IndexError, TypeError, AttributeError):
            continue
    return best


PROVIDER = Claude
