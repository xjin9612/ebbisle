"""Antigravity CLI：執行 `agy usage --json`，需要 1.5.22 以上。

指令說明：https://antigravity.google/docs/cli/commands/usage/
官方沒有列出 JSON 欄位，欄位名稱參考 agy-hud（MIT）的實測結果。
"""

from __future__ import annotations

import json
import subprocess
import tempfile
import time
from datetime import datetime

from .. import shell
from ..accounts import WINDOWS
from ..model import FIVE_HOURS, ONE_WEEK, NotInstalled, Provider, ReadFailed, Reading, Window, window_label
from ..text import t

TIMEOUT = 45
MINUTES = {"5h": FIVE_HOURS, "weekly": ONE_WEEK}


class Agy(Provider):
    id = "agy"
    name = "Antigravity"

    def read(self) -> Reading:
        command = shell.command(self.account, "agy")
        if not command:
            raise NotInstalled
        # agy 不能指定設定資料夾，只會用家目錄底下的 .gemini，所以換掉家目錄
        variable = "USERPROFILE" if self.account.where == WINDOWS else "HOME"
        paths = {variable: self.account.home().parent} if self.account.folder else {}
        env = shell.env_for(self.account, command[0], paths, AGY_CLI_DISABLE_AUTO_UPDATE="true")
        try:
            with tempfile.TemporaryDirectory(prefix="ebbisle-") as scratch:
                done = subprocess.run(
                    [*command, "usage", "--json"], cwd=shell.folder(self.account) or scratch, env=env, timeout=TIMEOUT,
                    stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", errors="replace",
                )
        except subprocess.TimeoutExpired:
            raise ReadFailed(t("agy 太久沒有回應")) from None
        if done.returncode != 0:
            raise ReadFailed(t("查不到 agy 的用量（代碼 {code}），請確認已登入且版本為 1.5.22 以上", code=done.returncode))
        return Reading(int(time.time()), parse(done.stdout))


def parse(text: str) -> list[Window]:
    try:
        groups = json.loads(text)["command"]["data"]["groups"]
        windows = [w for g in groups for b in g.get("buckets") or [] if (w := _window(g, b))]
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        raise ReadFailed(t("看不懂 agy 回報的用量，版本可能不同")) from error
    if not windows:
        raise ReadFailed(t("agy 沒有回報任何額度"))
    return windows


def _window(group: dict, bucket: dict) -> Window | None:
    fraction, amount = bucket.get("remaining_fraction"), bucket.get("remaining_amount")
    if bucket.get("disabled") or (fraction is None and amount is None):
        return None
    minutes = MINUTES.get(bucket.get("window"))
    used = None if fraction is None else round((1 - fraction) * 100, 1)
    label = window_label(minutes) if minutes else str(bucket.get("window") or t("額度"))
    return Window(bucket["id"], f"{_short(group.get('name', ''))} · {label}", used, _epoch(bucket.get("reset_time")), minutes, amount)


def _short(name: str) -> str:
    return name.removesuffix(" models").removesuffix(" Models").replace(" and ", t("／"))


def _epoch(text: str | None) -> int | None:
    if not text:
        return None
    # 還沒用過的額度，重置時間會是 1970 年
    return int(datetime.fromisoformat(text.replace("Z", "+00:00")).timestamp()) or None


PROVIDER = Agy
