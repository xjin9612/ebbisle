"""把小島帶來的收集器放進 WSL，再執行 setup。

小島把這個檔案的內容直接交給 python3 執行，那時 WSL 裡還沒有其他檔案，所以只能用標準函式庫。
標準輸入是 zip，參數是要放的資料夾；結果以 JSON 印出來，錯誤是代號，由小島翻成文字。
手動安裝時第二個參數是收集器的資料夾，結果印成一行一句。
`--remove` 是移除：用 zip 裡的程式做，裝好的那份不齊或比較舊也能清乾淨。
"""

import argparse
import contextlib
import fcntl
import hashlib
import io
import itertools
import json
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

# 上次裝了哪些檔案；使用者自己加的不在裡面，不會動到
LIST = "installed.json"
OLDEST = (3, 10)
# setup 的結束代碼：做完了，但有帳號沒有設定好
PARTLY = 3
# 用到才載入的，少了也不會馬上出錯
LOADED_LATER = ("ask.py", "check.py", "homes.py", "launch.py", "run.py", "uninstall.py")
# 安裝時用的暫存資料夾
WORK = ".ebbisle-installing-"


class Refused(Exception):
    pass


# 太舊的 Python 也要讀得進來，才能說出它太舊，所以型別寫成字串
def install(archive: bytes, target: Path, build: str = "") -> "Path | None":
    """回傳留著使用者原本檔案的資料夾；沒有要留的就是 None。`build` 是哪一次建置的小島帶來的。"""
    # 開發用的工作目錄不能蓋掉
    if any((folder / ".git").exists() for folder in (target, target.parent)):
        raise Refused("repo")
    target.mkdir(parents=True, exist_ok=True)
    # 同時只裝一個，另一個等它裝完；程式結束時系統會放開
    lock = os.open(target, os.O_RDONLY)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX)
        return _install(archive, target, build)
    finally:
        os.close(lock)


def _install(archive: bytes, target: Path, build: str) -> "Path | None":
    with zipfile.ZipFile(io.BytesIO(archive)) as source:
        files = {name: source.read(name) for name in source.namelist()}
    # 裡面的資料夾可能連到使用者開發用的 repo
    if any(not _is_inside(target / name, target) for name in files):
        raise Refused("repo")
    listed = _installed(target)
    strange = listed is None  # 不是安裝器寫的
    listed = listed or {}

    def is_ours(name: str) -> bool:
        """是上次裝的，而且使用者沒有改過。"""
        return listed.get(name) == _digest((target / name).read_bytes())

    yours = [name for name, data in files.items() if (target / name).is_file() and (target / name).read_bytes() != data and not is_ours(name)]
    yours += [LIST] * strange
    gone = [name for name in sorted(listed.keys() - files.keys()) if _is_inside(target / name, target) and (target / name).is_file()]
    outdated = {name: listed[name] for name in gone if is_ours(name)}
    ours = {name: _digest(data) for name, data in files.items()}
    # 過期的刪掉之後才從清單拿掉，中途停下來時下次才會再刪
    files[LIST] = _list(ours | outdated, build)
    # 上次裝到一半被關掉時留下的
    for left in target.glob(f"{WORK}*"):
        shutil.rmtree(left, ignore_errors=True)
    kept = _keep(yours, target) if yours else None
    try:
        _replace(files, target)
        _remove(outdated, ours, target, build)
    except BaseException as error:
        # 都換回去了才能刪；有一個沒換回去，這裡就是唯一的一份
        if kept and all(_same(kept / name, target / name) for name in yours):
            shutil.rmtree(kept, ignore_errors=True)
            kept = None
        error.kept = kept
        raise
    return kept


def _same(one: Path, other: Path) -> bool:
    try:
        return one.read_bytes() == other.read_bytes()
    except OSError:
        return False


def _digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _list(files: dict, build: str) -> bytes:
    """裝了哪些檔案和內容的指紋；指紋不同就是使用者改過或換掉了。"""
    return json.dumps({"installed_by": "ebbisle", "build": build, "files": files}, indent=1).encode()


def build() -> str:
    """裝著的是哪一次建置的小島帶來的；手動安裝和開發用的都是空的。"""
    try:
        return str(json.loads((Path(__file__).resolve().parent.parent / LIST).read_text(encoding="utf-8"))["build"])
    except (OSError, ValueError, KeyError, TypeError):
        return ""


def delete(target: Path) -> "list[Path]":
    """刪掉安裝時放的檔案。使用者加的或改過的留著，這時回傳 `target`。"""
    if not target.exists():
        return []
    # 等正在安裝的裝完
    lock = os.open(target, os.O_RDONLY)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX)
        return _delete(target)
    finally:
        os.close(lock)


def _delete(target: Path) -> "list[Path]":
    listed = None if any((folder / ".git").exists() for folder in (target, target.parent)) else _installed(target)
    if not listed:
        return [target]  # 開發用的，或不是安裝器放的
    stuck = {}
    for name, digest in listed.items():
        file = target / name
        try:
            if _is_inside(file, target) and _digest(file.read_bytes()) == digest:
                file.unlink()
        except FileNotFoundError:
            pass
        except OSError:  # 還在清單裡，下次才知道是安裝時放的
            stuck[name] = digest
    with contextlib.suppress(OSError):
        if not stuck:
            (target / LIST).unlink()
    for left in target.glob(f"{WORK}*"):
        shutil.rmtree(left, ignore_errors=True)
    folders = {parent for name in listed for parent in (target / name).parents if parent == target or target in parent.parents}
    for folder in sorted(folders, reverse=True):  # 由深到淺
        if _is_inside(folder / LIST, target):
            shutil.rmtree(folder / "__pycache__", ignore_errors=True)
            with contextlib.suppress(OSError):
                folder.rmdir()  # 還有東西就刪不掉
    return [target] if target.exists() else []


def _remove(outdated: dict, ours: dict, target: Path, build: str) -> None:
    """刪掉過期的；刪不掉的留在清單裡，下次再刪。"""
    left, failed = {}, None
    for name, digest in outdated.items():
        try:
            (target / name).unlink()
        except OSError as error:
            left[name] = digest
            failed = error
    if outdated:
        with tempfile.TemporaryDirectory(dir=target, prefix=WORK) as work:
            Path(work, LIST).write_bytes(_list(ours | left, build))
            os.replace(Path(work, LIST), target / LIST)
    if failed:
        raise failed


def _is_inside(path: Path, target: Path) -> bool:
    return path.parent.resolve().is_relative_to(target.resolve())


def _keep(names: list, target: Path) -> Path:
    """要換掉的檔案裡，不是上次裝的那些先留一份。"""
    folder = next(path for path in (target / f"replaced-{n}" for n in itertools.count(1)) if not path.exists())
    try:
        for name in names:
            shutil.copy2(target / name, _with_folder(folder / name))
    except BaseException:
        shutil.rmtree(folder, ignore_errors=True)
        raise
    return folder


def _replace(files: dict, target: Path) -> None:
    fresh = {name for name in files if not (target / name).exists()}
    # 新的寫好、舊的也留了一份才換上，中途失敗就全部換回去
    with tempfile.TemporaryDirectory(dir=target, prefix=WORK) as work:
        new, old = Path(work, "new"), Path(work, "old")
        for name, data in files.items():
            _with_folder(new / name).write_bytes(data)
            if (target / name).is_file():
                shutil.copy2(target / name, _with_folder(old / name))
        changed = []
        try:
            for name in files:
                _with_folder(target / name)
                changed.append(name)
                os.replace(new / name, target / name)
        except BaseException:
            for name in changed:
                # 一個還原不了，其他的還是要還原
                with contextlib.suppress(OSError):
                    if name in fresh:
                        (target / name).unlink(missing_ok=True)
                    else:
                        os.replace(old / name, target / name)
            raise


def _with_folder(path: Path) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    return path


def _installed(target: Path) -> "dict | None":
    """上次裝的檔案和指紋；`None` 是有這個檔名，但不是安裝器寫的。"""
    if not (target / LIST).exists():
        return {}
    try:
        found = json.loads((target / LIST).read_text(encoding="utf-8"))
    except ValueError:
        return None
    if not isinstance(found, dict) or found.get("installed_by") != "ebbisle" or not isinstance(found.get("files"), dict):
        return None
    return found["files"]


def pack(folder: Path) -> bytes:
    """手動安裝：把 `folder` 裡的收集器包成小島帶的樣子。"""
    # 缺檔案的會把已經裝好的當成過期刪掉，所以先確認載入得了
    with tempfile.TemporaryDirectory() as home:
        env = {**os.environ, "EBBISLE_HOME": home, "PYTHONPATH": ""}
        command = [sys.executable, "-B", "-m", "ebbisle", "--help"]
        whole = all((folder / "ebbisle" / name).is_file() for name in LOADED_LATER)
        works = whole and subprocess.run(command, cwd=folder, env=env, capture_output=True).returncode == 0
    if not works:
        raise Refused("source")
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as archive:
        for file in sorted((folder / "ebbisle").rglob("*")):
            if file.suffix in (".py", ".json"):
                archive.write(file, file.relative_to(folder).as_posix())
    return out.getvalue()


def setup(target: Path) -> dict:
    done = subprocess.run([sys.executable, "-m", "ebbisle", "setup"], cwd=target, capture_output=True, encoding="utf-8")
    if done.returncode not in (0, PARTLY):
        print(done.stderr, file=sys.stderr)
        raise Refused("setup")
    return {"said": done.stdout.splitlines(), "partly": done.returncode == PARTLY}


def take_out(target: Path, purge: bool) -> int:
    with tempfile.TemporaryDirectory() as folder:
        with zipfile.ZipFile(io.BytesIO(sys.stdin.buffer.read())) as source:
            source.extractall(folder)
        command = [sys.executable, "-B", "-m", "ebbisle", "--json", "uninstall", "--target", str(target), *["--purge"] * purge]
        return subprocess.run(command, cwd=folder).returncode


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("target", type=Path)
    parser.add_argument("source", type=Path, nargs="*")
    parser.add_argument("--build", default="")
    parser.add_argument("--remove", action="store_true")
    parser.add_argument("--purge", action="store_true")
    given = parser.parse_args()
    target, source = given.target, given.source
    if given.remove:
        return take_out(target.resolve(), given.purge)
    answer, kept = {}, None
    try:
        if sys.version_info < OLDEST:
            raise Refused("python")
        if source and (source[0] / "ebbisle").resolve() == (target / "ebbisle").resolve():
            raise Refused("source")  # 會把使用者自己加的檔案當成安裝器的
        kept = install(pack(source[0]) if source else sys.stdin.buffer.read(), target, given.build)
        answer = setup(target)
    except Refused as why:
        answer = {"error": str(why)}
    except (OSError, ValueError, zipfile.BadZipFile) as error:
        answer = {"error": "files", "why": str(error)}
        kept = getattr(error, "kept", kept)
    answer["kept"] = str(kept) if kept else None
    if not source:
        print(json.dumps(answer))
        return 0
    lines = answer.get("said") or ["Not installed: " + " ".join(filter(None, [answer.get("error"), answer.get("why")]))]
    print("\n".join(lines + ([f"Your own files: {kept}"] if kept else [])))
    return 1 if "error" in answer else PARTLY if answer["partly"] else 0


if __name__ == "__main__":
    sys.exit(main())
