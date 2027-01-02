"""對話的名稱：使用者取的，或工具自動產生的標題。

Claude Code 在 statusline 的 session_name 提供，見 https://code.claude.com/docs/en/statusline
Codex 和 Antigravity 沒有文件，讀它們自己的索引；格式變了就當作沒有名稱。
"""

from __future__ import annotations

import contextlib
import json
from pathlib import Path

LIMIT = 80


def find(tool: str, account: str, id: str) -> str | None:
    """Codex 和 Antigravity 這個對話的名稱。hook 會呼叫，不可以失敗。"""
    readers = {"codex": _codex, "agy": _agy}
    if tool not in readers:
        return None
    try:
        return clean(readers[tool](_home(tool, account), id))
    except Exception:
        return None


def clean(name: object) -> str | None:
    text = " ".join("".join(c if c.isprintable() else " " for c in str(name or "")).split())
    return text[:LIMIT] or None


def _home(tool: str, account: str) -> Path:
    from . import accounts

    known = {a.id: a for a in accounts.load({id: id for id in accounts.FOLDERS})}
    return (known.get(account) or accounts.Account(tool, tool, tool)).home()


def _codex(home: Path, id: str) -> str | None:
    # 每次改名都加一行，最後一行才是現在的
    for line in reversed((home / "session_index.jsonl").read_text(encoding="utf-8").splitlines()):
        if id not in line:  # 別的對話的名稱也可能有這個 id，所以下面再比對一次
            continue
        with contextlib.suppress(ValueError, AttributeError):  # 正在寫的那一行
            if (row := json.loads(line)).get("id") == id:
                return row.get("thread_name")
    return None


def _agy(home: Path, id: str) -> str | None:
    import sqlite3
    from contextlib import closing

    file = home / "antigravity-cli" / "conversation_summaries.db"
    with closing(sqlite3.connect(f"{file.as_uri()}?mode=ro", uri=True, timeout=0.2)) as database:
        row = database.execute("SELECT title FROM conversation_summaries WHERE conversation_id = ?", (id,)).fetchone()
    return row[0] if row else None
