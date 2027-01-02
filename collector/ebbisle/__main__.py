"""指令入口：python3 -m ebbisle"""

from __future__ import annotations

import json
import os
import sys
import time
from pathlib import Path

from .store import is_removed, log_error
from .text import age, follow_windows, span, t


def main() -> int:
    # 這兩個由 AI 工具頻繁呼叫，先分流，不載入用不到的模組
    match sys.argv[1:]:
        case ["hook", tool]:
            return run_hook(tool, None)
        case ["hook", tool, "--account", account]:
            return run_hook(tool, account)
        case ["hook", tool, "--account", account, "--state", folder]:
            os.environ["EBBISLE_HOME"] = folder
            return run_hook(tool, account)
        case ["hook", *_]:  # 別的版本寫的；交給 argparse 會以 2 結束，AI 工具會當成擋下
            print("{}")
            return 0
        case ["statusline", "--account", account, *then]:
            return statusline(account, then)
        case ["statusline", *then]:
            return statusline("claude", then)
    try:
        return command_line()
    except Exception as error:  # 訊息可能夾帶指令的輸出；小島看到 Traceback 就知道是程式出錯，位置在日誌
        log_error("command", error)
        print(f"Traceback: {type(error).__name__}", file=sys.stderr)
        return 1


def command_line() -> int:
    import argparse

    from . import providers, sessions, setup, system
    from .accounts import WINDOWS, WSL, BadAccounts
    from .collect import collect
    from .install import PARTLY

    if folder := os.environ.get("EBBISLE_DIR"):
        sessions.connect_island(folder, os.environ.get("EBBISLE_USER_DIR"))
    if sys.argv[1:2] == ["setup"]:
        follow_windows()
    if sys.argv[1:] == ["ask"]:
        from .ask import answer

        print(json.dumps(answer(json.load(sys.stdin)), ensure_ascii=False))
        return 0
    try:
        sources = providers.load()
    except BadAccounts as error:
        print(error, file=sys.stderr)
        return 1

    parser = argparse.ArgumentParser(prog="ebbisle", description=t("查詢各家 AI 的剩餘用量"))
    parser.add_argument("--json", action="store_true", help=t("輸出 JSON"))
    parser.add_argument("--only", action="append", metavar="ID", choices=[p.id for p in sources], help=t("只查某一家，可重複"))
    commands = parser.add_subparsers(dest="command")
    listing = commands.add_parser("accounts", help=t("列出、新增、移除帳號")).add_subparsers(dest="action")
    new = listing.add_parser("add", help=t("新增帳號"))
    new.add_argument("tool", choices=list(providers.tools()))
    new.add_argument("name", help=t("顯示的名稱"))
    new.add_argument("--where", choices=[WSL, WINDOWS], default=WSL, help=t("工具裝在哪裡"))
    new.add_argument("--folder", default="", help=t("這個帳號的設定資料夾，省略就用預設的"))
    new.add_argument("--desktop", action="store_true", help=t("Claude 桌面版登入的是這個帳號"))
    listing.add_parser("remove", help=t("移除帳號和它的 hook")).add_argument("id")
    commands.add_parser("setup", help=t("設定 statusline 和 hook")).add_argument("--remove", action="store_true", help=t("移除設定"))
    gone = commands.add_parser("uninstall", help=t("移除 hook、statusline 和收集器的程式"))
    gone.add_argument("--purge", action="store_true", help=t("連設定和紀錄一起刪"))
    gone.add_argument("--target", type=Path, default=Path(__file__).resolve().parent.parent, help=t("收集器裝在哪裡"))
    commands.add_parser("system", help=t("輸出 WSL、Docker、port 的 JSON"))
    commands.add_parser("ask", help=t("小島用的：從標準輸入收請求，回 JSON"))
    args = parser.parse_args()
    if args.command == "setup":
        report = setup.run(True) if args.remove else setup.install()
        print("\n".join(one.text for one in report))
        return PARTLY if any(one.failed for one in report) else 0
    if args.command == "uninstall":
        from . import uninstall

        answer = uninstall.run(args.target, args.purge)
        print(json.dumps(answer, ensure_ascii=False) if args.json else "\n".join(told(answer)))
        return 0 if answer["done"] else PARTLY
    if args.command == "system":
        print(json.dumps(system.read(), ensure_ascii=False))
        return 0
    if args.command == "accounts":
        try:
            print("\n".join(manage(args)))
        except BadAccounts as error:
            print(error, file=sys.stderr)
            return 1
        return 0
    result = collect(args.only)
    print(json.dumps(result, ensure_ascii=False, indent=2) if args.json else render(result))
    return 0


def told(answer: dict) -> list[str]:
    """移除的結果，一行一句。"""
    if not answer["done"]:
        return [*answer["said"], t("程式和紀錄都還沒刪，修好上面的設定檔再試一次")]
    return [*answer["said"], *(t("{path} 還在，裡面有你自己的檔案，或是沒有權限刪除", path=path) for path in answer["left"])]


def manage(args) -> list[str]:
    from . import accounts, providers
    from .ask import remove

    known = accounts.load(providers.tools())
    if args.action == "add":
        new = accounts.add(providers.tools(), args.tool, args.name, args.where, args.folder, args.desktop)
        return [t("已新增 {name}（{id}），接著執行 python3 -m ebbisle setup 設定它的 hook", name=new.name, id=new.id)]
    if args.action == "remove":
        return remove(args.id)
    return [f"{a.id}  {a.name}  {a.where}  {a.home()}" for a in known]


def statusline(account: str, options: list[str]) -> int:
    """`options` 可以是 `--then 指令`：存完用量後，接著執行原本的 statusline 指令。"""
    from .claude_cache import record
    from .sessions import rename

    then = " ".join(options).removeprefix("--then").removeprefix("=").strip()

    raw = sys.stdin.buffer.read()
    payload: dict = {}
    try:
        payload = json.loads(raw)
        if not is_removed(account):
            record(payload, account=account)
            rename(account, payload.get("session_id", ""), payload.get("session_name"))
    except Exception as error:  # 記錄失敗也不能弄壞 Claude Code 的狀態列
        log_error("statusline", error)
    if then:
        import subprocess

        # 原本的指令可能用了 bash 的語法
        bash = "/bin/bash" if os.path.exists("/bin/bash") else None
        return subprocess.run(then, shell=True, executable=bash, input=raw).returncode
    try:
        print(_status(payload))
    except Exception as error:
        log_error("statusline", error)
    return 0


def _status(payload: dict) -> str:
    limits = payload.get("rate_limits") or {} if isinstance(payload, dict) else {}
    parts = [
        t("{label} 剩 {left}%", label=label, left=format(100 - limits[key]["used_percentage"], ".0f"))
        for key, label in (("five_hour", t("5 小時")), ("seven_day", t("每週")))
        if (limits.get(key) or {}).get("used_percentage") is not None
    ]
    return " · ".join(parts)


def run_hook(tool: str, account: str | None) -> int:
    reply: dict = {}
    try:
        from . import approvals, sessions

        event = json.load(sys.stdin)
        def record():
            return sessions.handle(tool, event, account=account)
        if is_removed(account or tool):
            reply = sessions.reply(tool, event)
        elif tool in approvals.WAIT and approvals.wanted(tool, event):
            reply = approvals.ask(tool, event, account or tool, record)
            if reply:
                sessions.answered(tool, event, account)
        else:
            reply = record()
    except Exception as error:  # 記錄失敗不能影響 AI 工具
        log_error(f"hook {tool}", error)
    print(json.dumps(reply))
    return 0


def render(result: dict) -> str:
    now = result["generated_at"]
    if not result["providers"]:
        return t("找不到支援的 AI 工具")
    blocks = []
    for provider in result["providers"]:
        lines = [t("{name}（{age}）", name=provider["name"], age=age(provider["as_of"], now)) if provider["as_of"] else provider["name"]]
        if provider["error"]:
            lines.append(f"  ! {provider['error']}")
        width = max((_width(w["label"]) for w in provider["windows"]), default=0)
        for window in provider["windows"]:
            label = window["label"] + " " * (width - _width(window["label"]))
            lines.append(f"  {label}  {_left(window)}{_reset(window, now)}")
        blocks.append("\n".join(lines))
    return "\n\n".join(blocks)


def _left(window: dict) -> str:
    if window["remaining_percent"] is not None:
        return t("剩 {left}%", left=format(window["remaining_percent"], ">5.1f"))
    if window["remaining_amount"] is not None:
        return t("剩 {left}", left=format(window["remaining_amount"], "g"))
    return t("已過重置時間，等下次更新")


def _reset(window: dict, now: int) -> str:
    if not window["resets_at"]:
        return ""
    clock = time.strftime("%m/%d %H:%M", time.localtime(window["resets_at"]))
    return "  " + t("{span}後重置（{clock}）", span=span(window["resets_at"] - now), clock=clock)


def _width(text: str) -> int:
    import unicodedata

    return sum(2 if unicodedata.east_asian_width(c) in "WF" else 1 for c in text)


if __name__ == "__main__":
    sys.exit(main())
