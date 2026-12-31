"""最近 7 天和 30 天，每天用掉多少每週額度、和前 7 天比多用多少，以及上一期剩多少沒用。"""

from __future__ import annotations

from collections import defaultdict
from datetime import date, datetime, timedelta

from .store import history_file, read_rows

DAYS = 7
MONTH = 30
WEEK = 7 * 86400
SAME_RESET = 300
ROUNDING = 2  # 各來源的小數位數不同，差這麼少不算變小


def build(result: dict, today: date | None = None) -> dict:
    today = today or date.today()
    days = [today - timedelta(days=n) for n in range(MONTH - 1, -1, -1)]
    grown, unused, first = _history()
    now = datetime.now().timestamp()
    rows = []
    for provider in result["providers"]:
        for window in provider["windows"]:
            if (window["minutes"] or 0) < 2 * 24 * 60:
                continue
            group = window.get("model") or window["label"].rpartition(" · ")[0]
            key = provider["id"], window["id"]
            used = grown.get(key, [])
            per_day = _daily(used)
            month = [round(per_day.get(day, 0), 1) for day in days]
            rows.append({
                "name": f"{provider['name']} · {group}" if group else provider["name"],
                "values": month[-DAYS:],
                "month": month,
                "change": _change(used, now) if first.get(key, now) <= now - 2 * WEEK else None,
                "unused": unused.get(key),
            })
    return {"days": [day.weekday() for day in days[-DAYS:]], "dates": [f"{day.month}/{day.day}" for day in days], "rows": rows}


def _daily(used: list[tuple[int, float]]) -> dict[date, float]:
    per_day: dict = defaultdict(float)
    for at, amount in used:
        per_day[datetime.fromtimestamp(at).date()] += amount
    return per_day


def _change(used: list[tuple[int, float]], now: float) -> float:
    """最近 7 天比再前面 7 天多用多少；算到同一個時刻，今天還沒過完也能比。"""
    this = sum(amount for at, amount in used if at > now - WEEK)
    before = sum(amount for at, amount in used if now - 2 * WEEK < at <= now - WEEK)
    return round(this - before, 1)


def _history() -> tuple[dict, dict, dict]:
    """歷史紀錄裡每次增加的量，重置後從 0 重新算起；重置前剩多少；第一筆的時間。"""
    grown: dict = defaultdict(list)
    unused: dict = {}
    first: dict = {}
    last: dict = {}
    oldest = datetime.now().timestamp() - (MONTH + 8) * 86400
    for row in read_rows(history_file()):
        try:
            key, at, value, reset = (str(row["provider"]), str(row["window"])), int(row["t"]), float(row["used_percent"]), int(row["resets_at"] or 0)
        except (ValueError, KeyError, TypeError, OverflowError):
            continue
        if at < oldest:
            continue
        first.setdefault(key, at)
        # 第一筆不知道是哪天用掉的，只當起點
        before, before_reset = last.get(key, (value, reset))
        # 有的來源不知道重置時間，只能看數字有沒有變小
        renewed = abs(reset - before_reset) > SAME_RESET if reset and before_reset else before - value > ROUNDING
        amount = value if renewed else max(0, value - before)
        if renewed:
            unused[key] = round(100 - before, 1)
        if amount:
            grown[key].append((at, amount))
        last[key] = (value, reset or (0 if renewed else before_reset))
    return grown, unused, first
