"""最近 7 天，AI 在哪些時段工作、花在哪些專案。"""

from __future__ import annotations

from collections import Counter
from datetime import date, datetime, timedelta

from .sessions import RUNNING, counted_from, last_sign
from .store import activity_file, data_dir, load_json, read_rows
from .text import t
from .trend import DAYS

PROJECTS = 5


def build(now: int) -> dict:
    today = date.fromtimestamp(now)
    days = [today - timedelta(days=n) for n in range(DAYS - 1, -1, -1)]
    first = int(datetime.combine(days[0], datetime.min.time()).timestamp())
    hours: Counter = Counter()
    projects: Counter = Counter()
    for start, end, project in _spans(now):
        start, end = max(start, first), min(end, now)
        while start < end:
            at = datetime.fromtimestamp(start)
            seconds = min(end - start, 3600 - at.minute * 60 - at.second)
            hours[at.date(), at.hour] += seconds
            projects[project or t("（不明）")] += seconds
            start += seconds
    return {
        "days": [day.weekday() for day in days],
        "hours": [[round(hours[day, hour] / 60, 1) for hour in range(24)] for day in days],
        "projects": [{"name": name, "minutes": round(seconds / 60, 1)} for name, seconds in projects.most_common(PROJECTS)],
        "total": round(sum(hours.values()) / 60, 1),
    }


def _spans(now: int):
    """每一段工作的開始、結束和專案，包含還在跑的。"""
    for row in read_rows(activity_file()):
        try:
            span = int(row["t"]), int(row["end"]), str(row["project"])
        except (ValueError, KeyError, TypeError, OverflowError):
            continue
        yield span
    for session in load_json(data_dir() / "sessions.json").get("sessions", {}).values():
        if session["state"] == RUNNING:
            yield counted_from(session), last_sign(session, now), session["project"]
