"""GNU screen：先切到那個視窗，再改外層分頁的標題。"""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

from ..shell import find
from ..text import t
from . import Gone, Terminal
from .tab import Tab, write_title


class Screen(Terminal):
    id = "screen"
    order = 1  # 在 screen 裡開 tmux 時，兩個的環境變數都在，要先問 tmux

    def find(self) -> dict | None:
        session, window = os.environ.get("STY"), os.environ.get("WINDOW")
        inside = Tab().find() if session and window else None
        return {"session": session, "window": window, **inside} if inside else None

    def alive(self, place: dict) -> bool:
        return Tab().alive(place)

    def show(self, place: dict, title: str) -> None:
        if not self.alive(place):
            raise Gone
        try:
            words = [find("screen") or "screen", "-S", place["session"], "-X", "select", place["window"]]
            done = subprocess.run(words, stdin=subprocess.DEVNULL, capture_output=True, timeout=5)
            if done.returncode:
                raise Gone(t("找不到那個 screen"))
            write_title(_outside(place["session"]), title)
        except (OSError, KeyError, subprocess.TimeoutExpired) as error:
            raise Gone(t("執行 screen 失敗")) from error


def _outside(session: str) -> str:
    """接著這個 screen 的分頁；有好幾個時，取最近打過字的。"""
    # session 的開頭是伺服器的 pid，它開著每個接著的分頁
    opened = {os.readlink(link) for link in Path("/proc", session.partition(".")[0], "fd").iterdir()}
    tabs = [tty for tty in opened if tty.startswith("/dev/pts/") and tty != "/dev/pts/ptmx"]
    if not tabs:
        raise Gone(t("screen 沒有接在任何終端機分頁上"))
    return max(tabs, key=lambda tty: os.stat(tty).st_atime)


TERMINAL = Screen
