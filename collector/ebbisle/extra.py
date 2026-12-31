"""使用者自己的指令查到的額度，用在官方工具沒有提供的，例如只算某個模型的每週額度。

指令寫在小島的設定檔，印出來的格式見 docs/settings.md。
"""

from __future__ import annotations

import json
import os
import signal
import subprocess
from collections.abc import Collection
from pathlib import Path

from .model import ONE_WEEK, ReadFailed, Window, window_label
from .shell import search_path
from .store import island_settings
from .text import t

TIMEOUT = 30
LONGEST = 200


def command() -> str | None:
    found = (island_settings() or {}).get("limits_command")
    return found if isinstance(found, str) and found.strip() else None


def run(line: str) -> str:
    """指令印出的內容，交給 `parse`。"""
    env = {**os.environ, "PATH": search_path()}
    child = subprocess.Popen(
        line, shell=True, cwd=Path.home(), env=env, start_new_session=True,
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    with child:
        try:
            out, error = child.communicate(timeout=TIMEOUT)
        except subprocess.TimeoutExpired:
            # 連它開的程式一起結束，否則管線不會關
            os.killpg(child.pid, signal.SIGKILL)
            raise ReadFailed(t("查額外額度的指令超過 {n} 秒沒有結束", n=TIMEOUT)) from None
    if child.returncode:
        lines = error.decode(errors="replace").strip().splitlines()
        reason = lines[-1][:LONGEST] if lines else t("沒有成功（代碼 {code}）", code=child.returncode)
        raise ReadFailed(t("查額外額度的指令失敗：{reason}", reason=reason), brief=f"exit {child.returncode}")
    return out.decode(errors="replace")


def parse(text: str, accounts: Collection[str], now: int) -> dict[str, list[dict]]:
    found: dict[str, list[dict]] = {}
    try:
        for row in json.loads(text):
            account, model, used, resets_at = row["account"], row["model"], row["used_percent"], row.get("resets_at")
            minutes = row.get("minutes", ONE_WEEK)
            # True 也是 int，要另外擋
            numbers = [used, minutes, *([] if resets_at is None else [resets_at])]
            if any(isinstance(n, bool) or not isinstance(n, (int, float)) for n in numbers) or not 0 <= used <= 100 or minutes <= 0:
                raise ValueError(row)
            if not isinstance(model, str) or not model.strip() or not model.isprintable():
                raise ValueError(row)
            if account not in accounts:
                raise ReadFailed(t("查額外額度的指令寫了 {id}，沒有這個帳號", id=account), brief="unknown account")
            id = f"model:{model}:{int(minutes)}"  # 同一個模型可以有不同週期的額度
            if any(one["id"] == id for one in found.get(account, [])):
                raise ReadFailed(t("查額外額度的指令重複列出 {model}", model=model), brief="listed twice")
            window = Window(id, f"{model} {window_label(int(minutes))}", used, int(resets_at) if resets_at else None, int(minutes))
            found.setdefault(account, []).append({**window.to_dict(), "model": model, "as_of": now, "error": None})
    except (ValueError, KeyError, TypeError, AttributeError, OverflowError) as error:
        raise ReadFailed(t("看不懂查額外額度的指令印出的內容，格式見設定檔的說明")) from error
    return found


def keep(windows: list[dict], error: str | None) -> list[dict]:
    """上次查到的，附上這次查不到的原因。不知道何時重置的不留，因為不知道何時該清掉。"""
    return [{**w, "error": error} for w in windows if w["resets_at"]]
