"""所有來源共用的資料格式與介面。"""

from __future__ import annotations

from abc import ABC, abstractmethod
from dataclasses import dataclass, field

from .accounts import Account
from .text import t

FIVE_HOURS = 5 * 60
ONE_WEEK = 7 * 24 * 60


class NotInstalled(Exception):
    """這台機器沒有這個工具，畫面上不必顯示。"""


class ReadFailed(Exception):
    """工具在，但這次讀不到用量。訊息會直接給使用者看。

    訊息裡有別的程式說的話時要給 `brief`，日誌只記它：那些話可能夾帶 token。
    """

    def __init__(self, text: str, brief: str | None = None):
        super().__init__(text)
        self.brief = brief or text


class NoLimits(ReadFailed):
    """問到了，但這個帳號沒有能顯示的額度；不能拿以前的數字代替。"""


def _number(value: object) -> int | float | None:
    if value is None:
        return None
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise TypeError(type(value).__name__)
    if not abs(value) < 2**53:  # NaN 和無限大也在這裡擋下
        raise ValueError("number out of range")
    return value


def _whole(value: object) -> int | None:
    number = _number(value)
    return None if number is None else int(number)


@dataclass
class Window:
    """一個額度視窗，例如「5 小時」或「每週」。"""

    id: str
    label: str
    used_percent: float | None
    resets_at: int | None = None  # Unix 秒
    minutes: int | None = None
    remaining_amount: float | None = None  # 只給次數、不給百分比的額度
    as_of: int | None = None  # 和其他額度的讀數時間不同時才要給

    def to_dict(self) -> dict:
        """欄位不是小島讀得懂的數字就丟 TypeError 或 ValueError：它一個欄位讀不懂，全部都讀不出來。"""
        used, amount = _number(self.used_percent), _number(self.remaining_amount)
        resets_at, minutes = _whole(self.resets_at), _whole(self.minutes)
        remaining = None if used is None else round(max(0.0, 100 - used), 1)
        return {
            "id": self.id,
            "label": self.label,
            "used_percent": used,
            "remaining_percent": remaining,
            "remaining_amount": amount,
            "resets_at": resets_at,
            "minutes": minutes,
            "reset": False,  # 已過重置時間、數字被清掉時是 True
            "as_of": _whole(self.as_of),
        }


@dataclass
class Reading:
    """某一家在 as_of 這個時間點的用量。"""

    as_of: int
    windows: list[Window] = field(default_factory=list)

    def to_dict(self) -> dict:
        return {"as_of": _whole(self.as_of), "windows": [window.to_dict() for window in self.windows]}


class Provider(ABC):
    """新增一家 AI：在 providers/ 放一個檔案，實作這個類別，並設定 PROVIDER。

    每個帳號各有一個物件；物件的 id 和 name 是帳號的，不是工具的。
    """

    id: str
    name: str

    def __init__(self, account: Account | None = None):
        self.account = account or Account(self.id, self.id, self.name, desktop=True)
        self.id, self.name = self.account.id, self.account.name

    @abstractmethod
    def read(self) -> Reading:
        """讀取目前用量；沒安裝丟 NotInstalled，讀不到丟 ReadFailed。"""


def window_label(minutes: int | None) -> str:
    if not minutes:
        return t("額度")
    if abs(minutes - FIVE_HOURS) < 30:
        return t("5 小時")
    if abs(minutes - ONE_WEEK) < 60:
        return t("每週")
    if minutes >= 1440:
        return t("{n} 天", n=round(minutes / 1440))
    if minutes >= 60:
        return t("{n} 小時", n=round(minutes / 60))
    return t("{n} 分鐘", n=minutes)
