"""整理翻譯檔：補上新的文字，刪掉程式裡已經沒有的。

python3 tools/i18n.py en

小島的在 locales/en.json，收集器的在 collector/ebbisle/locales/en.json。值留空的還沒翻，畫面上會顯示原文。
"""

from __future__ import annotations

import ast
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def island() -> set[str]:
    """`t!("…")` 和 `mark!("…")` 裡的文字。"""
    found: set[str] = set()
    for file in (ROOT / "src").rglob("*.rs"):
        code = file.read_text(encoding="utf-8").split("#[cfg(test)]")[0]
        code = re.sub(r"^\s*//.*$", "", code, flags=re.M)
        found |= {json.loads(text) for text in re.findall(r'(?<!\w)(?:t|mark)!\(\s*("(?:[^"\\]|\\.)*")', code)}
    return found


def collector() -> set[str]:
    """`t("…")` 和 `mark("…")` 裡的文字。"""
    found: set[str] = set()
    for file in (ROOT / "collector/ebbisle").rglob("*.py"):
        for node in ast.walk(ast.parse(file.read_text(encoding="utf-8"))):
            if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id in ("t", "mark"):
                found |= {a.value for a in node.args[:1] if isinstance(a, ast.Constant)}
    return found


def sync(file: Path, keys: set[str]) -> str:
    old = json.loads(file.read_text(encoding="utf-8")) if file.exists() else {}
    new = {key: old.get(key, "") for key in sorted(keys)}
    file.parent.mkdir(exist_ok=True)
    file.write_text(json.dumps(new, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    left = sum(not text for text in new.values())
    return f"{file.relative_to(ROOT)}：{len(new)} 句，{left} 句還沒翻，刪掉 {len(old.keys() - keys)} 句"


if __name__ == "__main__":
    if len(sys.argv) != 2 or not re.fullmatch(r"[A-Za-z]+(-[A-Za-z]+)*", sys.argv[1]):
        sys.exit(__doc__)
    print(sync(ROOT / "locales" / f"{sys.argv[1]}.json", island()))
    print(sync(ROOT / "collector/ebbisle/locales" / f"{sys.argv[1]}.json", collector()))
