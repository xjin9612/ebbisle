"""AI 工具在哪個終端機分頁，以及怎麼切過去。

每種終端機一個檔案，加一個檔案就多支援一種。切過去分兩段：
這裡先切好 WSL 裡的部分，並把分頁標題改成小島指定的字；小島再到 Windows 找標題符合的視窗或分頁。
"""

from __future__ import annotations

import importlib
import pkgutil
from abc import ABC, abstractmethod

from ..text import t


class Gone(Exception):
    """分頁已經關了，訊息會直接給使用者看。"""

    def __init__(self, message: str | None = None):
        super().__init__(message or t("那個終端機分頁已經關了"))


class Terminal(ABC):
    id: str
    # 小的先問。一般分頁什麼環境都認得，所以排最後
    order: int = 0

    @abstractmethod
    def find(self) -> dict | None:
        """hook 是從這種終端機啟動的，就回傳日後切過去要用的資料；不是就回 None。hook 會頻繁呼叫，要快。"""

    @abstractmethod
    def show(self, place: dict, title: str) -> None:
        """切到 `place`，並把 Windows 那邊看得到的標題改成 `title`；分頁不在了丟 Gone。"""

    def alive(self, place: dict) -> bool:
        """分頁還開著嗎。"""
        return True


def alive(place: dict | None) -> bool:
    return bool(place) and any(kind.id == place.get("kind") and kind.alive(place) for kind in _kinds())


def find() -> dict | None:
    for kind in _kinds():
        if place := kind.find():
            return {"kind": kind.id, **place}
    return None


def show(place: dict | None, title: str) -> None:
    for kind in _kinds():
        if place and kind.id == place.get("kind"):
            return kind.show(place, "".join(c for c in title if c.isprintable()))
    raise Gone(t("不知道這個工作在哪個終端機"))


def _kinds() -> list[Terminal]:
    modules = (importlib.import_module(f"{__name__}.{m.name}") for m in pkgutil.iter_modules(__path__))
    return sorted((m.TERMINAL() for m in modules if hasattr(m, "TERMINAL")), key=lambda kind: kind.order)
