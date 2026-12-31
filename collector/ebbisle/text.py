"""給使用者看的文字。程式裡直接寫繁體中文，它同時是 locales/<語言>.json 的 key。

一句話要整句放進 t()，不要用好幾段拼：其他語言的語序不同。
"""

from __future__ import annotations

from functools import lru_cache
from pathlib import Path

from .store import data_dir, island_settings, load_json, save_json

FILE = "language.json"
STALE_AFTER = 10 * 60


def t(text: str, /, **values: object) -> str:
    """翻成小島設定的語言，再填入數值；還沒翻的用原文。"""
    found = _catalog().get(text) or text
    return found.format(**values) if values else found


def mark(text: str) -> str:
    """常數裡的文字：先標記，用的時候再交給 t()。"""
    return text


def age(as_of: int, now: int) -> str:
    seconds = max(0, now - as_of)
    if seconds < 60:
        return t("剛剛更新")
    return t("{span}前更新，可能過時", span=span(seconds)) if seconds > STALE_AFTER else t("{span}前更新", span=span(seconds))


def span(seconds: int) -> str:
    minutes = max(1, seconds // 60)
    if minutes < 60:
        return t("{minutes} 分鐘", minutes=minutes)
    hours, minutes = divmod(minutes, 60)
    if hours < 48:
        return t("{hours} 小時 {minutes} 分", hours=hours, minutes=minutes)
    return t("{days} 天 {hours} 小時", days=hours // 24, hours=hours % 24)


def follow_windows() -> None:
    """小島還沒選過語言時，依 Windows 的語言選；小島第一次開啟後以它的設定為準。"""
    if _language():
        return
    from .shell import ask_windows

    code = ask_windows("powershell", "-NoProfile", "-Command", "(Get-UICulture).Name").split("-")[0].lower()
    if code:
        known = code == "zh" or Path(__file__).with_name("locales").joinpath(f"{code}.json").exists()
        save_json(data_dir() / FILE, {"language": code if known else "en"})
        _catalog.cache_clear()


def _language() -> str | None:
    return (island_settings() or {}).get("language") or load_json(data_dir() / FILE).get("language")


@lru_cache(maxsize=1)
def _catalog() -> dict:
    language = _language()
    # 語言會組成檔名
    return load_json(Path(__file__).with_name("locales") / f"{Path(str(language)).name}.json") if language else {}
