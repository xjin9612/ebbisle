"""同時詢問每一家，整理成一份結果並存檔。"""

from __future__ import annotations

import time
from concurrent.futures import ThreadPoolExecutor

from . import __version__, activity, extra, install, providers, store, trend
from .accounts import BadAccounts
from .model import NoLimits, NotInstalled, Provider, ReadFailed
from .text import t

SCHEMA = 1


def collect(only: list[str] | None = None, sources: list[Provider] | None = None) -> dict:
    given = sources
    sources = providers.load() if given is None else given
    chosen = [p for p in sources if not only or p.id in only]
    latest = store.data_dir() / "latest.json"
    command = None if only else extra.command()
    with ThreadPoolExecutor(max_workers=len(chosen) + 1) as pool:
        more = pool.submit(_read_extra, command, {p.id for p in sources})
        results = list(pool.map(_read, chosen))
    limits, failed, brief, asked_at = more.result()
    with store.locked("latest"):
        before = _valid(store.load_json(latest))
        old = {p["id"]: p for p in before["providers"]}
        now = int(time.time())
        newest = before.get("extra_at")
        # 另一個查詢先問到、卻比較晚存；額度和失敗的原因是同一批，都不採用
        late = isinstance(newest, (int, float)) and asked_at < newest <= time.time()
        # 查的時候使用者關掉或換了指令
        late = late or bool(command and extra.command() != command)
        if only or late:
            failed, asked_at = before.get("extra_error"), newest
        else:
            _note("extra", failed, before.get("extra_error"), brief)

        def more_of(id: str) -> list[dict]:
            last = [w for w in old.get(id, {}).get("windows", []) if w.get("model")]
            if only or late:
                return last
            if limits is not None:
                return limits.get(id, [])
            return extra.keep(last, failed) if failed else []

        times = before.get("seen") if isinstance(before.get("seen"), dict) else {}
        # 什麼時候確定帳號沒有能顯示的額度；更早的對話紀錄不能再拿來用
        emptied = before.get("emptied") if isinstance(before.get("emptied"), dict) else {}
        fresh = []
        for provider, found in zip(chosen, results, strict=True):
            last, more = old.get(provider.id), more_of(provider.id)
            if found and found[0].get("final"):
                emptied[provider.id] = now
            if found:
                entry, why = found
                entry = _newest(_keep_last(entry, last), last, times.get(provider.id) or {}, emptied.get(provider.id) or 0, now)
                _note(provider.id, entry["error"], (last or {}).get("error"), why)
                fresh.append(_expire(_with_extra(entry, more), now))
            elif more:  # 沒裝工具，但使用者的指令查得到
                fresh.append(_expire(_with_extra(_blank(provider), more), now))
        asked = {p.id for p in chosen}
        # 查的時候可能新增或移除了帳號
        current = [p.id for p in (providers.load() if given is None else given)]
        # 只查其中一家時，保留其他家上次的結果
        others = [_expire(p, now) for i, p in old.items() if i in current and i not in asked]
        merged = sorted((p for p in fresh + others if p["id"] in current), key=lambda p: current.index(p["id"]))
        after = {"schema": SCHEMA, "version": __version__, "build": install.build(), "generated_at": now}
        after |= {"providers": merged, "extra_error": failed, "extra_at": asked_at}
        # 每個額度最後的讀數時間；這次沒有回報，或暫時找不到工具的也留著
        after["seen"] = {id: times.get(id) or {} for id in current}
        after["emptied"] = {id: at for id, at in emptied.items() if id in current}
        for one in merged:
            after["seen"][one["id"]] |= {w["id"]: w.get("as_of") or one["as_of"] for w in one["windows"] if not w.get("model")}
        store.append_history(before, after)
        after["trend"] = trend.build(after)
        after["activity"] = activity.build(now)
        store.save_json(latest, after)
    return after


def _valid(latest: dict) -> dict:
    """上次的結果；少了欄位的那一家不要，才不會擋住其他家。"""
    found = latest.get("providers")

    def whole(one: object, fields: set[str]) -> bool:
        return isinstance(one, dict) and fields <= one.keys()

    def good(provider: object) -> bool:
        if not whole(provider, {"id", "as_of", "windows"}) or not isinstance(provider["windows"], list):
            return False
        return all(whole(window, {"id", "used_percent", "resets_at", "minutes"}) for window in provider["windows"])

    return {**latest, "providers": [p for p in found if good(p)] if isinstance(found, list) else []}


def _blank(provider: Provider) -> dict:
    return {"id": provider.id, "name": provider.name, "as_of": None, "error": None, "windows": []}


def _read(provider: Provider) -> tuple[dict, str | None] | None:
    """一家的結果，和查不到時要記進日誌的話。沒安裝就是 None。"""
    entry = _blank(provider)
    try:
        return {**entry, **provider.read().to_dict()}, None
    except NotInstalled:
        return None
    except NoLimits as error:
        return {**entry, "error": str(error), "final": True}, error.brief
    except ReadFailed as error:
        return {**entry, "error": str(error)}, error.brief
    except BadAccounts as error:
        return {**entry, "error": str(error)}, str(error)
    except Exception as error:  # 一家壞掉不能拖垮其他家
        store.log_error(provider.id, error)
        return {**entry, "error": t("未預期的錯誤：{name}: {error}", name=type(error).__name__, error=error)}, None


def _read_extra(command: str | None, known: set[str]) -> tuple[dict | None, str | None, str | None, float]:
    """使用者的指令查到的額度、查不到的原因、要記進日誌的話，和問到的時間。沒有設定指令也有時間，之前問的才不會又出現。"""
    if not command:
        return None, None, None, time.time()
    at = None
    try:
        text = extra.run(command)
        at = time.time()
        return extra.parse(text, known, int(at)), None, None, at
    except ReadFailed as error:
        return None, str(error), error.brief, at or time.time()
    except Exception as error:  # 不能拖垮其他的
        store.log_error("extra", error)
        return None, t("未預期的錯誤：{name}: {error}", name=type(error).__name__, error=error), None, at or time.time()


def _note(name: str, error: str | None, last: str | None, brief: str | None) -> None:
    """用量查不到時記原因；同樣的原因只記一次。`brief` 是 None 表示 log_error 記過了。"""
    if error != last and (brief or not error):
        store.log(f"{name}: {brief or 'ok again'}")


def _keep_last(new: dict, old: dict | None) -> dict:
    """這次讀不到就沿用上次的數字；as_of 不變，畫面看得出是舊資料。"""
    if not new.pop("final", False) and new["error"] and old:
        return {**new, "as_of": old["as_of"], "windows": [w for w in old["windows"] if not w.get("model")]}
    return new


def _newest(new: dict, old: dict | None, seen: dict, emptied: int, now: int) -> dict:
    """同時查兩次，或改讀對話紀錄時，這次的可能比上次舊；每個額度都留讀數時間較新的。`emptied` 之前的額度都已經確定沒有了。"""
    if new["error"]:
        return new
    old = old or {"as_of": None, "windows": []}

    def dated(entry: dict) -> list[dict]:
        # 合併後帳號的時間會變，沒有自己時間的要先寫上
        return [{**w, "as_of": w.get("as_of") or entry["as_of"]} for w in entry["windows"] if not w.get("model")]

    last = {w["id"]: w for w in dated(old)}

    def pick(window: dict) -> dict:
        before = last.get(window["id"])
        # 上次的時間在未來，是時鐘調過，不能一直等到那時
        return before if before and before["as_of"] and window["as_of"] < before["as_of"] <= now else window

    def is_late(window: dict) -> bool:
        # 中間有一次沒有回報這一項，所以只剩時間可以比
        return window["id"] not in last and any(window["as_of"] < at <= now for at in (seen.get(window["id"]) or 0, emptied))

    windows = [pick(w) for w in dated(new) if not is_late(w)]
    if old["as_of"] and new["as_of"] < old["as_of"] <= now:
        mine = {w["id"] for w in windows}
        windows += [w for id, w in last.items() if id not in mine]
    if new["windows"] and not windows:  # 全部都太舊，等於這次沒有查到
        return {**new, "as_of": old["as_of"], "error": old.get("error"), "windows": []}
    return {**new, "as_of": max([new["as_of"], *(w["as_of"] for w in windows)]), "windows": windows}


def _with_extra(entry: dict, more: list[dict]) -> dict:
    return {**entry, "windows": [*entry["windows"], *more]}


def _expire(entry: dict, now: int) -> dict:
    """數字屬於已經重置的視窗時清掉，不拿舊值充數。"""
    windows = []
    for window in entry["windows"]:
        reset, minutes = window["resets_at"], window["minutes"]
        as_of = window.get("as_of") or entry["as_of"]
        no_reset_and_old = not reset and minutes and as_of and now - as_of > minutes * 60
        if (reset and reset <= now) or no_reset_and_old:
            blank = {"used_percent": None, "remaining_percent": None, "remaining_amount": None, "resets_at": None, "reset": True}
            window = {**window, **blank}
        windows.append(window)
    return {**entry, "windows": windows}
