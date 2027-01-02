"""要查哪些帳號，以及每個帳號的工具裝在哪裡。

沒有 accounts.json 時，每家工具各一個帳號，都在 WSL、都用預設的設定資料夾。
"""

from __future__ import annotations

import json
import re
from dataclasses import asdict, dataclass, replace
from pathlib import Path

from .store import accounts_file, homes_file, load_json, locked, save_json, windows_home
from .text import t

WSL, WINDOWS = "wsl", "windows"
# 各家預設的設定資料夾
FOLDERS = {"claude": ".claude", "codex": ".codex", "agy": ".gemini"}


class BadAccounts(Exception):
    """帳號設定有問題，訊息會直接給使用者看。"""


@dataclass(frozen=True)
class Account:
    id: str
    tool: str
    name: str
    where: str = WSL
    # 這個帳號的設定資料夾；空白就用預設的
    folder: str = ""
    # Claude 桌面版登入的是這個帳號，它留下的用量紀錄算在這裡
    desktop: bool = False

    def home(self) -> Path:
        """設定資料夾，一律是 WSL 看得到的路徑。"""
        if self.folder:
            return to_linux(self.folder)
        name = FOLDERS.get(self.tool, f".{self.tool}")
        if self.where == WINDOWS:
            home = windows_home()
            if not home:
                raise BadAccounts(t("還不知道 Windows 使用者是誰，請先執行一次小島，或用 --folder 指定設定資料夾"))
            return home / name
        return Path(self._moved() or Path.home() / name)

    def has_own_folder(self) -> bool:
        """設定資料夾不是預設的，執行它的時候要說是哪一個。"""
        return bool(self.folder or (self.where == WSL and self._moved()))

    def _moved(self) -> str | None:
        return load_json(homes_file()).get(self.tool)


def load(tools: dict[str, str]) -> list[Account]:
    """`tools` 是支援的工具：id 和名稱。"""
    file = accounts_file()
    if not file.exists():
        return [Account(id, id, name, desktop=id == "claude") for id, name in tools.items()]
    try:
        accounts = [Account(**entry) for entry in json.loads(file.read_text(encoding="utf-8"))["accounts"]]
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise BadAccounts(t("看不懂 {file}：{error}", file=file, error=error)) from error
    ids = [a.id for a in accounts]
    for account in accounts:
        if account.tool not in tools:
            raise BadAccounts(t("{file}：不支援 {tool}，可以用 {list}", file=file, tool=account.tool, list=t("、").join(tools)))
        if account.where not in (WSL, WINDOWS):
            raise BadAccounts(t("{file}：where 要是 {wsl} 或 {windows}，不是 {where}", file=file, wsl=WSL, windows=WINDOWS, where=account.where))
        # id 會寫進檔名和 hook 的指令
        if not re.fullmatch(r"[A-Za-z0-9_-]+", str(account.id)) or ids.count(account.id) > 1:
            raise BadAccounts(t("{file}：id「{id}」重複，或有英文、數字、-、_ 以外的字", file=file, id=account.id))
    return accounts


def _save(accounts: list[Account], retired: set[str]) -> None:
    save_json(accounts_file(), {"accounts": [asdict(a) for a in accounts], "retired": sorted(retired)})


def _retired() -> set[str]:
    """移除過的 id。用量、對話和 hook 都認 id，所以不再給別的帳號用。"""
    found = load_json(accounts_file()).get("retired")
    return {id for id in found if isinstance(id, str)} if isinstance(found, list) else set()


def remove(tools: dict[str, str], id: str) -> None:
    with locked("accounts"):
        _save([a for a in load(tools) if a.id != id], _retired() | {id})


def add(tools: dict[str, str], tool: str, name: str, where: str = WSL, folder: str = "", desktop: bool = False) -> Account:
    if desktop and tool != "claude":
        raise BadAccounts(t("--desktop 只能用在 Claude，它是指 Claude 桌面版登入的帳號"))
    with locked("accounts"):
        return _add(tools, tool, name, where, folder, desktop)


def _add(tools: dict[str, str], tool: str, name: str, where: str, folder: str, desktop: bool) -> Account:
    accounts = load(tools)
    taken = {a.id for a in accounts} | _retired()
    id = next(i for i in (tool, *(f"{tool}-{n}" for n in range(2, len(taken) + 3))) if i not in taken)
    new = Account(id, tool, name, where, folder, desktop)
    home = new.home()
    if not home.is_dir():
        raise BadAccounts(t("找不到設定資料夾 {home}，請先用這個帳號登入一次", home=home))
    if tool == "agy" and home.name != FOLDERS["agy"]:
        raise BadAccounts(t("Antigravity 的設定資料夾名稱一定要是 .gemini"))
    for other in accounts:
        if other.tool == tool and other.home().resolve() == home.resolve():
            raise BadAccounts(t("{name} 已經用了 {home}，每個帳號要有自己的設定資料夾", name=other.name, home=home))
    # 移除了桌面版的帳號時不轉給其他的，那是別人的用量；只有唯一的 Claude 帳號才當作是它
    new = replace(new, desktop=desktop or (tool == "claude" and not any(a.tool == tool for a in accounts)))
    if desktop:
        accounts = [replace(a, desktop=False) for a in accounts]
    _save([*accounts, new], _retired())
    return new


def to_linux(folder: str) -> Path:
    r"""C:\Users\me 換成 /mnt/c/Users/me；其他照舊。"""
    drive = re.fullmatch(r"([A-Za-z]):[\\/]+(.*)", folder)
    if drive:
        return Path("/mnt", drive[1].lower(), drive[2].replace("\\", "/"))
    return Path(folder).expanduser()
