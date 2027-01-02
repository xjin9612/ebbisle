# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow==13.1.0", "resvg-py==0.6.0"]
# ///
"""畫 README 的示範動畫，中文和英文各一支：uv run tools/demo.py

版面來自 `cargo run --example preview -- <語言> demo`，和小島用同一份程式；游標、寵物和轉場在這裡合成。
需要 ffmpeg，以及 Segoe UI、微軟正黑體和 Consolas：預設讀 WSL 看得到的 Windows 字型，其他位置用第一個參數指定。
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from io import BytesIO
from pathlib import Path

import resvg_py
from PIL import Image, ImageChops, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
FONTS = Path(sys.argv[1] if len(sys.argv) > 1 else "/mnt/c/Windows/Fonts")
FONT_FILES = ["segoeui.ttf", "segoeuib.ttf", "seguisb.ttf", "seguisym.ttf", "msjh.ttc", "msjhbd.ttc", "consola.ttf"]
SIZE = (620, 736)
SCALE = 1.5  # 高解析度螢幕上看才清楚
FPS = 20
DESKTOP = (62, 112, 118)
PET, TUCK = (120, 130), 4
MORPH = 6  # 換場景用幾格
TRAVEL = 12  # 游標移動用幾格

# 場景、寵物的動作、停幾格、之後游標去哪裡；有目的地的到了就按下去
STORY = [
    ("line", "running", 14, None),
    ("ask", "waiting", 34, "allow"),
    ("allowed", "done", 16, None),
    ("line", "running", 12, "open"),
    ("usage", "running", 46, "work"),
    ("work", "running", 36, "launch"),
    ("launch", "running", 36, "trend"),
    ("trend", "running", 36, "away"),
]


def scenes(language: str) -> dict[str, dict]:
    command = ["cargo", "run", "--quiet", "--locked", "--example", "preview", "--", language, "demo"]
    printed = subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout
    found = {}
    for part in printed.split("</svg>\n")[:-1]:
        about, svg = part.split("\n", 1)
        one = json.loads(about)
        png = resvg_py.svg_to_bytes(
            svg_string=f"{svg}</svg>", zoom=SCALE * 2, skip_system_fonts=True,
            font_files=[str(FONTS / name) for name in FONT_FILES if (FONTS / name).exists()],
        )
        image = Image.open(BytesIO(bytes(png))).convert("RGBA")
        one["image"] = image.resize((px(one["w"]), px(one["h"])), Image.LANCZOS)
        found[one["name"]] = one
    return found


def px(value: float) -> int:
    return round(value * SCALE)


def pet_frames() -> dict[str, tuple[list[Image.Image], int]]:
    folder = ROOT / "assets/pets/captain"
    sheet = Image.open(folder / "spritesheet.png").convert("RGBA")
    states = json.loads((folder / "pet.json").read_text(encoding="utf-8"))["ebbisle"]["states"]
    w, h = sheet.width // 8, 208
    size = (px(PET[0]), px(PET[1]))

    def cell(n: int) -> Image.Image:
        x, y = n % 8 * w, n // 8 * h
        return sheet.crop((x, y, x + w, y + h)).resize(size, Image.LANCZOS)

    return {name: ([cell(one["row"] * 8 + n) for n in range(one["frames"])], one["ms"]) for name, one in states.items()}


def island(canvas: Image.Image, old: dict, new: dict, part: float) -> float:
    """畫出從 `old` 變到 `new` 走了 `part` 的小島，回傳它的高度。"""
    w, h, radius = (old[key] + (new[key] - old[key]) * part for key in ("w", "h", "radius"))
    box = (px((SIZE[0] - w) / 2), px(-radius), px((SIZE[0] + w) / 2), px(h))
    big = Image.new("L", (canvas.width * 2, canvas.height * 2))
    ImageDraw.Draw(big).rounded_rectangle((box[0] * 2, box[1] * 2, box[2] * 2 - 1, box[3] * 2 - 1), px(radius) * 2, fill=255)
    shape = big.resize(canvas.size, Image.LANCZOS)
    rgb, alpha = new["glass"]
    glass = Image.new("RGB", canvas.size, (rgb >> 16, rgb >> 8 & 255, rgb & 255))
    canvas.paste(glass, mask=shape.point(lambda value: round(value * alpha)))
    for scene, seen in ((old, max(0.0, 1 - part * 2.5)), (new, min(1.0, max(0.0, part * 1.6 - 0.6)))):
        if seen > 0:
            layer = Image.new("RGBA", canvas.size)
            layer.paste(scene["image"], (px((SIZE[0] - scene["w"]) / 2), 0))
            mask = ImageChops.multiply(layer.getchannel("A"), shape).point(lambda value, seen=seen: round(value * seen))
            canvas.paste(layer.convert("RGB"), mask=mask)
    return h


def pointer(canvas: Image.Image, at: tuple[float, float], pressed: bool) -> None:
    size = 2 * (0.88 if pressed else 1.0)
    shape = [(0, 0), (0, 17), (4, 13.4), (6.6, 19.4), (9.2, 18.3), (6.7, 12.5), (12, 12.2)]
    big = Image.new("RGBA", (px(18) * 2, px(26) * 2))
    points = [((x + 1.5) * SCALE * size, (y + 1.5) * SCALE * size) for x, y in shape]
    draw = ImageDraw.Draw(big)
    draw.polygon(points, fill="white")
    draw.line([*points, points[0], points[1]], fill="black", width=px(2.2), joint="curve")
    small = big.resize((big.width // 2, big.height // 2), Image.LANCZOS)
    canvas.paste(small, (px(at[0]), px(at[1])), small)


def ease(t: float) -> float:
    return 1 - (1 - t) ** 3


def film(language: str):
    """一格一格產生畫面。"""
    found, pets = scenes(language), pet_frames()
    resting = (SIZE[0] - 70, SIZE[1] - 150)
    mouse, tick, last = resting, 0, found[STORY[-1][0]]
    for name, mood, stay, to in STORY:
        scene = found[name]
        goal = {None: mouse, "away": resting, "open": (SIZE[0] / 2 + 30, 4)}.get(to)
        if goal is None:
            x, y = scene["to"][to]
            goal = ((SIZE[0] - scene["w"]) / 2 + x, y)
        begin = mouse
        for n in range(stay):
            canvas = Image.new("RGB", (px(SIZE[0]), px(SIZE[1])), DESKTOP)
            height = island(canvas, last, scene, ease(min(1.0, (n + 1) / MORPH)))
            frames, ms = pets.get(f"{mood}:{language}") or pets[mood]
            pet = frames[tick * 1000 // FPS // ms % len(frames)]
            canvas.paste(pet, (px((SIZE[0] - PET[0]) / 2), px(height - TUCK)), pet)
            way = min(1.0, max(0.0, (n - (stay - TRAVEL - 4)) / TRAVEL))
            way = way * way * (3 - 2 * way)
            mouse = (begin[0] + (goal[0] - begin[0]) * way, begin[1] + (goal[1] - begin[1]) * way)
            pointer(canvas, mouse, pressed=to not in (None, "away", "open") and n >= stay - 2)
            tick += 1
            yield canvas
        last = scene


def record(language: str, file: Path) -> None:
    file.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        for n, frame in enumerate(film(language)):
            frame.save(f"{folder}/{n:04}.png", compress_level=1)
        palette = "split[a][b];[a]palettegen=max_colors=128:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle"
        command = ["ffmpeg", "-y", "-loglevel", "error", "-framerate", str(FPS), "-i", f"{folder}/%04d.png", "-vf", palette, str(file)]
        subprocess.run(command, check=True)
    print(f"{file.relative_to(ROOT)}：{file.stat().st_size / 1024:.0f} KB")


if __name__ == "__main__":
    with ProcessPoolExecutor() as both:
        files = {language: ROOT / f"docs/screenshots/{language}/demo.gif" for language in ("zh-TW", "en")}
        list(both.map(record, files.keys(), files.values()))
