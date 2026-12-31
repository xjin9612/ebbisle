"""tmux：先切到那個 pane，再改外層分頁的標題。"""

from __future__ import annotations

import os
import subprocess

from ..shell import find
from ..text import t
from . import Gone, Terminal
from .tab import write_title


class Tmux(Terminal):
    id = "tmux"

    def find(self) -> dict | None:
        # TMUX 的格式是「socket,伺服器 pid,session」
        socket, pane = os.environ.get("TMUX", "").split(",")[0], os.environ.get("TMUX_PANE")
        return {"socket": socket, "pane": pane} if socket and pane else None

    def alive(self, place: dict) -> bool:
        try:
            return bool(_tmux(place, "display-message", "-p", "-t", place["pane"], "#{pane_id}"))
        except Gone:
            return False

    def show(self, place: dict, title: str) -> None:
        pane = place["pane"]
        # 有好幾個分頁開著 tmux 時，切最近用過的那個
        clients = _tmux(place, "list-clients", "-F", "#{client_activity} #{client_tty}").split("\n")
        client = max(filter(None, clients), default="").rpartition(" ")[2]
        if not client:
            raise Gone(t("tmux 沒有接在任何終端機分頁上"))
        _tmux(place, "switch-client", "-c", client, "-t", pane)
        _tmux(place, "select-window", "-t", pane)
        _tmux(place, "select-pane", "-t", pane)
        try:
            write_title(client, title)
        except OSError as error:
            raise Gone from error


def _tmux(place: dict, *arguments: str) -> str:
    try:
        done = subprocess.run([find("tmux") or "tmux", "-S", place["socket"], *arguments], capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise Gone(t("執行 tmux 失敗")) from error
    if done.returncode:
        raise Gone(t("那個 tmux 的窗格已經關了"))
    return done.stdout.strip()


TERMINAL = Tmux
