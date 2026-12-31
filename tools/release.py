"""發版用：檢查版本、取出更新說明、打包 zip。

python tools/release.py check v1.0.0
python tools/release.py notes v1.0.0 notes.md
python tools/release.py pack v1.0.0 path/to/ebbisle.exe
"""

import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = "https://github.com/xjin9612/ebbisle"
FILES = ("README.md", "README.zh-TW.md", "LICENSE", "THIRD_PARTY.md")


def notes(version: str) -> str:
    text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    found = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    if not found or not found[1].strip():
        sys.exit(f"CHANGELOG.md 沒有 {version} 的內容")
    return found[1].strip() + "\n"


def check(version: str) -> None:
    cargo = re.search(r'^version = "(.+?)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
    if cargo != version:
        sys.exit(f"標籤是 {version}，Cargo.toml 是 {cargo}")
    notes(version)


def packed_links(text: str, file: Path, version: str, inside: set[Path]) -> str:
    """指向 zip 外面的相對連結，改成這個版本在 GitHub 的網址。`inside` 是 zip 裡的檔案。"""

    def link(found: re.Match, kind: str) -> str:
        before, target, after = found.groups()
        path, mark, section = target.partition("#")
        if not path or re.match(r"[a-z][a-z0-9+.-]*:|//", path, re.I):
            return found[0]
        real = (file.parent / path).resolve()
        if real in inside:
            return found[0]
        if not real.is_file() or not real.is_relative_to(ROOT):
            sys.exit(f"{file.relative_to(ROOT)} 的連結 {target} 找不到檔案")
        return f"{before}{REPO}/{kind}/v{version}/{real.relative_to(ROOT).as_posix()}{mark}{section}{after}"

    # 圖片要用 raw 才拿得到檔案本身，所以要先換
    kinds = (
        (r"(!\[[^\]]*\]\()([^)\s]+)(\))", "raw"),
        (r'(\bsrc=")([^"]+)(")', "raw"),
        (r"(\]\()([^)\s]+)(\))", "blob"),
        (r'(\bhref=")([^"]+)(")', "blob"),
    )
    for pattern, kind in kinds:
        text = re.sub(pattern, lambda found, kind=kind: link(found, kind), text)
    return text


def pack(version: str, exe: str) -> None:
    sources = [p for p in (ROOT / "collector").rglob("*") if p.is_file() and "__pycache__" not in p.parts and "tests" not in p.parts]
    with zipfile.ZipFile(f"ebbisle-v{version}.zip", "w", zipfile.ZIP_DEFLATED) as archive:
        archive.write(exe, "ebbisle/ebbisle.exe")
        files = [*(ROOT / name for name in FILES), *sorted(sources)]
        for file in files:
            name = Path("ebbisle") / file.relative_to(ROOT)
            if file.suffix == ".md":
                text = packed_links(file.read_text(encoding="utf-8"), file, version, set(files))
                archive.writestr(zipfile.ZipInfo.from_file(file, name), text, zipfile.ZIP_DEFLATED)
            else:
                archive.write(file, name)


def main() -> None:
    command, tag, *rest = sys.argv[1:]
    version = tag.removeprefix("v")
    if command == "check":
        check(version)
    elif command == "notes":
        Path(rest[0]).write_text(notes(version), encoding="utf-8")
    elif command == "pack":
        pack(version, rest[0])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
