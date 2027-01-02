"""本機檔案：最新結果、用量和工作時段的紀錄。"""

from __future__ import annotations

import fcntl
import json
import os
import time
from contextlib import contextmanager
from pathlib import Path


def data_dir() -> Path:
    custom = os.environ.get("EBBISLE_HOME")
    base = os.environ.get("XDG_STATE_HOME") or Path.home() / ".local" / "state"
    path = Path(custom) if custom else Path(base) / "ebbisle"
    path.mkdir(parents=True, exist_ok=True, mode=0o700)
    return path


@contextmanager
def locked(name: str):
    """避免兩個程序同時改同一份檔案。"""
    with open(data_dir() / f".{name}.lock", "w") as handle:
        fcntl.flock(handle, fcntl.LOCK_EX)
        yield


def load_json(path: Path) -> dict:
    return _parse(path) or {}


def _parse(path: Path) -> dict | None:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return value if isinstance(value, dict) else None


def save_json(path: Path, value: dict, mode: int = 0o600) -> None:
    """先寫暫存檔再換名，讀的人不會看到寫一半的內容。"""
    # 不用 tempfile：它載入很慢，而 hook 每次執行都會用到這裡
    temp = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    try:
        with open(os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, mode), "w", encoding="utf-8") as handle:
            json.dump(value, handle, ensure_ascii=False, indent=2)
        os.replace(temp, path)
    except BaseException:
        temp.unlink(missing_ok=True)
        raise


def island_dir() -> Path | None:
    """小島在 Windows 端的資料夾；小島第一次呼叫收集器時會帶進來。"""
    folder = load_json(data_dir() / "island.json").get("folder")
    return Path(folder) if folder else None


def windows_home() -> Path | None:
    """使用者在 Windows 的資料夾；和小島的資料夾一樣，由小島帶進來。"""
    home = load_json(data_dir() / "island.json").get("home")
    return Path(home) if home else None


def island_settings() -> dict | None:
    """小島正在用的設定，它檢查過才寫。None 是還不知道，不能當成預設值。

    不讀 settings.json：使用者可能正在改，而哪裡寫錯只有小島看得出來。
    """
    folder = island_dir()
    return _parse(folder / "settings.used.json") if folder else None


def mirror(name: str, value: dict) -> None:
    """同步一份到 Windows，小島不必呼叫 WSL 就能立刻知道。寫不進去時由 `resend` 補送。"""
    folder = island_dir()
    if not folder or not folder.is_dir():
        return
    for _ in range(3):
        try:
            save_json(folder / name, value)
            return
        except OSError as error:
            failed = error
            time.sleep(0.05)  # 小島正好在讀
    log(f"mirror {name}: {type(failed).__name__} {failed.errno}")


def resend(name: str, lock: str) -> None:
    """Windows 那一份和這裡不同就補送；上次沒寫進去，或小島換了資料夾。"""
    folder = island_dir()
    if not folder:
        return
    with locked(lock):
        saved = load_json(data_dir() / name)
        if saved and load_json(folder / name) != saved:
            mirror(name, saved)


def accounts_file() -> Path:
    return data_dir() / "accounts.json"


def homes_file() -> Path:
    """使用者在 shell 裡換過的設定資料夾，見 `homes`。"""
    return data_dir() / "homes.json"


def is_removed(account: str) -> bool:
    """帳號移除了，但已經開著的工具還留著它的 hook。"""
    retired = load_json(accounts_file()).get("retired")
    return isinstance(retired, list) and account in retired


def account_name(id: str) -> str | None:
    """帳號顯示的名稱。hook 會頻繁呼叫，所以不載入 accounts 模組。"""
    accounts = load_json(accounts_file()).get("accounts")
    found = [a for a in accounts if isinstance(a, dict) and a.get("id") == id] if isinstance(accounts, list) else []
    return found[0].get("name") if found else None


LOG_LIMIT = 256 * 1024
LOG_TAIL = 32 * 1024


def log_file() -> Path:
    return data_dir() / "ebbisle.log"


def old_log() -> Path:
    """換檔前的那一份。"""
    return data_dir() / "ebbisle.old.log"


def log(message: str) -> None:
    """寫不進去就算了：記錄錯誤不能再弄出錯誤。"""
    try:
        file = log_file()
        if file.exists() and file.stat().st_size > LOG_LIMIT:
            os.replace(file, old_log())
        with open(os.open(file, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600), "a", encoding="utf-8", errors="replace") as handle:
            handle.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} {message}\n")
    except OSError:
        pass


def log_error(where: str, error: BaseException) -> None:
    """只記錯誤的種類和程式位置；訊息可能夾帶對話內容，檔案錯誤的不會。"""
    steps, trace = [], error.__traceback__
    while trace:
        steps.append(f"{Path(trace.tb_frame.f_code.co_filename).name}:{trace.tb_lineno}")
        trace = trace.tb_next
    detail = f" ({error})" if isinstance(error, OSError) else ""
    log(f"{where}: {type(error).__name__}{detail}, {' → '.join(steps)}")


def log_tail() -> str:
    """最近的紀錄，包含換檔前的那一份。"""
    text = b""
    for file in (old_log(), log_file()):
        if file.exists():
            text += file.read_bytes()
    return text[-LOG_TAIL:].decode("utf-8", errors="replace")


HISTORY_LIMIT = 512 * 1024
HISTORY_DAYS = 45  # 趨勢看 30 天，還要知道更早一筆才算得出第一天


def history_file() -> Path:
    return data_dir() / "history.jsonl"


def activity_file() -> Path:
    return data_dir() / "activity.jsonl"


def append_activity(rows: list[dict]) -> None:
    _append(activity_file(), rows)


def read_rows(file: Path) -> list[dict]:
    """紀錄檔的每一列；讀不到就是空的。"""
    try:
        return _rows(file.read_bytes())
    except OSError:
        return []


def _rows(data: bytes) -> list[dict]:
    """WSL 突然關掉時會留下寫到一半的列，略過。"""
    rows = []
    for line in data.split(b"\n"):
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if isinstance(row, dict):
            rows.append(row)
    return rows


def _append(file: Path, rows: list[dict]) -> None:
    if rows:
        _trim(file)
        text = "".join(json.dumps(row, ensure_ascii=False) + "\n" for row in rows)
        with open(file, "ab+") as handle:
            if handle.tell():
                handle.seek(-1, os.SEEK_END)
                if handle.read(1) != b"\n":
                    text = "\n" + text  # 上次寫到一半，不能接在它後面
            handle.write(text.encode())


def _trim(file: Path) -> None:
    """檔案大了就丟掉畫面用不到的舊紀錄。"""
    if not file.exists() or file.stat().st_size < HISTORY_LIMIT:
        return
    try:
        rows = _rows(file.read_bytes())
    except OSError:
        return  # 這次讀不到，不能當成沒有紀錄
    oldest = time.time() - HISTORY_DAYS * 86400
    kept = [row for row in rows if isinstance(row.get("t"), (int, float)) and row["t"] >= oldest]
    temp = file.with_suffix(".tmp")
    temp.write_text("".join(json.dumps(row, ensure_ascii=False) + "\n" for row in kept), encoding="utf-8")
    os.replace(temp, file)


def append_history(before: dict, after: dict) -> int:
    """只記錄有變動的額度，回傳寫入筆數。"""
    old = {(p["id"], w["id"]): w for p in before.get("providers", []) for w in p["windows"]}
    rows = []
    for provider in after["providers"]:
        for window in provider["windows"]:
            if window["used_percent"] is None:
                continue
            last = old.get((provider["id"], window["id"]))
            moved = abs((window["resets_at"] or 0) - ((last or {}).get("resets_at") or 0)) > 300
            if last and last["used_percent"] == window["used_percent"] and not moved:
                continue
            rows.append({
                "t": window.get("as_of") or provider["as_of"],
                "provider": provider["id"],
                "window": window["id"],
                "used_percent": window["used_percent"],
                "resets_at": window["resets_at"],
            })
    _append(history_file(), rows)
    return len(rows)
