"""移除：先拿掉各家設定檔裡加的內容，再刪程式；要的話連設定和紀錄一起刪。"""

from __future__ import annotations

import os
import shutil
from pathlib import Path

from . import accounts, approvals, install, providers, setup
from .store import data_dir


def run(target: Path, purge: bool) -> dict:
    """`target` 是收集器裝在哪裡。

    有帳號的設定改不了就停下來，什麼都不刪：帳號清單不見了，就找不到還有哪裡要清。
    """
    report = setup.run(True)
    said = [one.text for one in report]
    if any(one.failed for one in report):
        return {"done": False, "said": said, "left": [], "missing": []}
    for account in accounts.load(providers.tools()):
        approvals.dismiss(account.id)
    left = install.delete(target)
    if purge:
        left += _forget()
    return {"done": True, "said": said, "left": [str(path) for path in left], "missing": [one.text for one in report if one.missing]}


def _forget() -> list[Path]:
    folder = data_dir()
    # 使用者自己指定的資料夾可能還放了別的
    if not os.environ.get("EBBISLE_HOME"):
        shutil.rmtree(folder, ignore_errors=True)
    return [folder] if folder.exists() else []
