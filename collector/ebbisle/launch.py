"""在剛開的終端機分頁裡，進到專案並啟動 AI。

由小島執行：wsl.exe --exec python3 …/launch.py 專案 帳號 [對話]
參數只有英數字，不必處理終端機和 wsl.exe 的引號規則。
"""

from __future__ import annotations

import contextlib
import json
import os
import shlex
import subprocess
import sys
from pathlib import Path

if not __package__:
    sys.path[0] = str(Path(__file__).resolve().parent.parent)

from ebbisle import accounts, projects, shell
from ebbisle.homes import VARIABLES
from ebbisle.text import t

RESUME = {"claude": ["claude", "--resume"], "codex": ["codex", "resume"], "agy": ["agy", "--conversation"]}
START = {"claude": ["claude"], "codex": ["codex"], "agy": ["agy"]}


def main(arguments: list[str]) -> int:
    if arguments == ["--run"]:
        return run(json.load(sys.stdin))
    project, account, *session = arguments
    own = shell.login_shell()
    folder = projects.folder(project)
    if folder and Path(folder).is_dir():
        os.chdir(folder)
        try:
            if windows := on_windows(account, *session):
                subprocess.run(windows[0], env=windows[1])
            else:
                # 經過使用者的 shell，PATH 和他平常開的一樣
                subprocess.run([own, "-lic", command(account, *session)])
        except accounts.BadAccounts as error:
            print(error, flush=True)
    else:
        print(t("找不到這個專案的資料夾，可能已經搬走了"), flush=True)
    # AI 結束後留在 shell，分頁才不會跟著關掉
    os.execvp(own, [own, "-l"])


def find(id: str) -> accounts.Account:
    for account in accounts.load({tool: tool for tool in accounts.FOLDERS}):
        if account.id == id:
            return account
    raise accounts.BadAccounts(t("沒有 {id} 這個帳號", id=id))


def on_windows(id: str, session: str | None = None) -> tuple[list[str], dict] | None:
    """工具裝在 Windows 時的指令和環境變數；裝在 WSL 就是 None。"""
    account = find(id)
    if account.where != accounts.WINDOWS:
        return None
    first, *rest = [*RESUME[account.tool], session] if session else START[account.tool]
    program = shell.command(account, first) or [first]
    variable = {"claude": "CLAUDE_CONFIG_DIR", "codex": "CODEX_HOME", "agy": "USERPROFILE"}[account.tool]
    home = account.home().parent if account.tool == "agy" else account.home()
    return [*program, *rest], shell.env_for(account, program[0], {variable: home} if account.folder else {})


def command(id: str, session: str | None = None) -> str:
    account = find(id)
    words = shlex.join([*RESUME[account.tool], session] if session else START[account.tool])
    if not account.has_own_folder():
        return _not_another(account, words)
    home = account.home()
    name, value = {"claude": ("CLAUDE_CONFIG_DIR", home), "codex": ("CODEX_HOME", home), "agy": ("HOME", home.parent)}[account.tool]
    # 不經過 env：它看不到使用者在 shell 設定的 alias 和函式
    return f"{name}={shlex.quote(str(value))} {words}"


def _not_another(account: accounts.Account, words: str) -> str:
    """使用者的 shell 把設定資料夾指到另外加的帳號時，預設的那個要先拿掉變數。"""
    variable = VARIABLES.get(account.tool)
    tests = []
    for other in accounts.load(dict.fromkeys(accounts.FOLDERS, "")):
        with contextlib.suppress(accounts.BadAccounts):
            if other.tool == account.tool and other.id != account.id:
                home = str(other.home())
                # -ef 認得符號連結，但兩邊都要存在；資料夾不在時只能比文字
                tests += [f"= {shlex.quote(home)}", f"= {shlex.quote(home + '/')}", f"-ef {shlex.quote(home)}"]
    if not variable or not tests:
        return words
    if Path(shell.login_shell()).name == "fish":
        # fish 沒有 unset；set -e 會刪掉使用者用 set -U 永久存的
        is_another = "; or ".join(f'[ "${variable}" {test} ]' for test in tests)
        return f"if {is_another}; env -u {variable} {words}; else; {words}; end"
    return "".join(f'[ "${variable}" {test} ] && unset {variable}; ' for test in tests) + words


def run(shortcut: dict) -> int:
    """設定檔裡的捷徑，沒有終端機可以看，所以輸出交給小島。"""
    os.chdir(Path(shortcut.get("folder") or "~").expanduser())
    env = {**os.environ, "PATH": shell.search_path()}
    return subprocess.run([shell.login_shell(), "-lc", shortcut["run"]], stdin=subprocess.DEVNULL, env=env).returncode


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
