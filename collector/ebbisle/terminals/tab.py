"""一般的終端機分頁，用標準的跳脫字元改標題。Windows Terminal 和多數終端機都適用。"""

from __future__ import annotations

import os
from pathlib import Path

from . import Gone, Terminal

# /dev/pts 的主裝置編號範圍，每個可放 256 個分頁
PTS_MAJOR = range(136, 144)


class Tab(Terminal):
    id = "tab"
    order = 100

    def find(self) -> dict | None:
        """hook 本身多半沒有終端機，所以往上找。`pid` 取同一個分頁裡最上層的程序，也就是 shell。"""
        pid, found = os.getppid(), None
        while pid > 1:
            try:
                parent, tty = _stat(pid)
            except (OSError, ValueError, IndexError):
                break
            if tty and (not found or found["tty"] == tty):
                found = {"tty": tty, "pid": pid}
            elif found:
                break
            pid = parent
        return found

    def alive(self, place: dict) -> bool:
        try:
            return _stat(place["pid"])[1] == place["tty"]
        except (OSError, ValueError, KeyError, IndexError):
            return False

    def show(self, place: dict, title: str) -> None:
        try:
            # 編號會重複使用，要確認還是原本那個分頁
            if _stat(place["pid"])[1] != place["tty"]:
                raise Gone
            write_title(place["tty"], title)
        except (OSError, ValueError, KeyError, IndexError) as error:
            raise Gone from error


def write_title(tty: str, title: str) -> None:
    with open(tty, "w", encoding="utf-8") as terminal:
        terminal.write(f"\033]0;{title}\007")


def _stat(pid: int) -> tuple[int, str | None]:
    """父程序的編號，和控制它的分頁。"""
    # 程序名稱在括號裡，可能有空白，所以從最後一個括號後面開始算
    fields = Path(f"/proc/{pid}/stat").read_text().rpartition(")")[2].split()
    device = int(fields[4])
    major, minor = device >> 8 & 0xFFF, device & 0xFF | device >> 12 & 0xFFF00
    tty = f"/dev/pts/{(major - PTS_MAJOR[0]) * 256 + minor}" if major in PTS_MAJOR else None
    return int(fields[1]), tty


TERMINAL = Tab
