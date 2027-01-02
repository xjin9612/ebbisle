"""尋找並執行外部 CLI。"""

from __future__ import annotations

import contextlib
import os
import pwd
import shutil
import signal
import subprocess
import time
from collections.abc import Iterable
from pathlib import Path

from .accounts import WINDOWS, Account
from .store import data_dir, island_dir, load_json, save_json

# Windows 端用 wsl.exe 呼叫時不會載入 .bashrc，PATH 可能缺這些位置
EXTRA_DIRS = (".local/bin", ".npm-global/bin", ".bun/bin", ".volta/bin", ".local/share/pnpm")

WINDOWS_ROOT = Path("/mnt/c")
# 載入使用者的 shell 可能要一兩秒，結果留一小時
ASK_SHELL_AGAIN = 3600
SHELL_TIMEOUT = 10
MARK = "ebbisle-found"


def command(account: Account, name: str) -> list[str] | None:
    """執行這個帳號的 CLI 要用的指令；沒安裝就是 None。"""
    if account.where != WINDOWS:
        found = find(name)
        return [found] if found else None
    # 交給 cmd 找：npm 裝的是 .cmd，不能直接執行
    cmd = _cmd()
    try:
        known = subprocess.run([cmd, "/d", "/c", "where", name], cwd=folder(account), stdin=subprocess.DEVNULL, capture_output=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return None
    return [cmd, "/d", "/c", name] if known.returncode == 0 else None


def ask_windows(*arguments: str) -> str:
    """在 Windows 執行並回傳輸出；失敗就是空的。"""
    try:
        # cmd 不能在 WSL 的資料夾裡執行
        done = subprocess.run([_cmd(), "/d", "/c", *arguments], cwd=WINDOWS_ROOT, stdin=subprocess.DEVNULL, capture_output=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return ""
    return done.stdout.decode(errors="replace").strip() if done.returncode == 0 else ""


def _cmd() -> str:
    return os.environ.get("EBBISLE_CMD", "/mnt/c/Windows/System32/cmd.exe")


def folder(account: Account) -> Path | None:
    """要在哪個資料夾執行；cmd 不能在 WSL 的資料夾裡執行。None 是沒有限制。"""
    if account.where != WINDOWS:
        return None
    places = [p for p in (island_dir(), WINDOWS_ROOT) if p and p.is_dir()]
    return places[0] if places else None


def find(command: str) -> str | None:
    found = shutil.which(command)
    # 經由 WSL interop 找到的是 Windows 版，登入狀態和這裡不同
    if found and not found.startswith("/mnt/"):
        return found
    return shutil.which(command, path=_more_places())


def startable(names: list[str]) -> set[str]:
    """開新分頁時啟動得了哪些。分頁用的是使用者的 shell，它找得到的和 `find` 不同，所以問它。"""
    here = sorted(name for name in names if find(name))
    file = data_dir() / "startable.json"
    known = load_json(file)
    fresh = isinstance(known.get("at"), int) and 0 <= time.time() - known["at"] < ASK_SHELL_AGAIN
    # 剛裝好或移除時馬上重問
    if not fresh or not set(names) <= set(known.get("asked", [])) or known.get("here") != here:
        found = _ask_shell(names)
        # 問不到也要記，不然每次都要等
        known = {"at": int(time.time()), "asked": names, "here": here, "found": here if found is None else found}
        save_json(file, known)
    return set(names).intersection(known.get("found", []))


def _ask_shell(names: list[str]) -> list[str] | None:
    answers = ask([f'command -v {name} | sed "s/^/{MARK} {name} /"' for name in names])
    if answers is None:
        return None
    found = [answer.split(" ", 1) for answer in answers]
    # /mnt 底下是 Windows 版，和 find 一樣不算
    return [name for name, place in found if name in names and not place.startswith("/mnt/")]


def ask(steps: list[str], without: Iterable[str] = ()) -> list[str] | None:
    """在使用者的 shell 執行，回傳以 `MARK` 開頭的每一行；`None` 是沒有回答。

    `without` 是不能帶進去的變數：呼叫的人可能是在別的帳號裡執行的。
    """
    # 先換行：設定檔可能印出沒有換行的字，例如改游標形狀的
    script = "; ".join(["echo", *steps, f"echo {MARK}"])
    env = {name: value for name, value in os.environ.items() if name not in set(without)}
    try:
        child = subprocess.Popen(
            [login_shell(), "-lic", script], cwd=Path.home(), start_new_session=True, env=env,
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        )
    except OSError:
        return None
    with child:
        try:
            out = child.communicate(timeout=SHELL_TIMEOUT)[0]
        except subprocess.TimeoutExpired as error:
            with contextlib.suppress(ProcessLookupError):
                os.killpg(child.pid, signal.SIGKILL)
            out = error.stdout or b""  # 設定檔開的背景程式會占著輸出，這時已經回答了
    lines = out.decode(errors="replace").splitlines()
    return [line.removeprefix(f"{MARK} ") for line in lines if line.startswith(f"{MARK} ")] if MARK in lines else None


def login_shell() -> str:
    return os.environ.get("SHELL") or pwd.getpwuid(os.getuid()).pw_shell


def search_path() -> str:
    """PATH 加上使用者自己裝的 CLI 常在的位置。"""
    return os.pathsep.join([_more_places(), os.environ.get("PATH", "")])


def _more_places() -> str:
    home = Path.home()
    nvm = sorted((home / ".nvm/versions/node").glob("*/bin"), key=_version, reverse=True)
    return os.pathsep.join(map(str, [home / d for d in EXTRA_DIRS] + nvm + [Path("/usr/local/bin")]))


def env_for(account: Account, executable: str, paths: dict[str, Path], **extra: str) -> dict:
    """`paths` 是要告訴 CLI 的資料夾，會換成它那一端的寫法。"""
    env = {**os.environ, **extra, **{key: str(value) for key, value in paths.items()}}
    if account.where == WINDOWS:
        # WSL 的變數預設不會帶到 Windows；/p 會順便轉換路徑
        env["WSLENV"] = ":".join(filter(None, [os.environ.get("WSLENV"), *(f"{key}/p" for key in paths), *extra]))
    else:
        # npm 裝的 CLI 需要同目錄的 node，所以把它的目錄放進 PATH
        env["PATH"] = os.pathsep.join([str(Path(executable).parent), os.environ.get("PATH", "")])
    return env


def _version(path: Path) -> list[int]:
    return [int(n) for n in path.parent.name.lstrip("v").split(".") if n.isdigit()]
