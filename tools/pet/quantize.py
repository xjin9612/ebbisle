"""把 index.html 輸出的 spritesheet 減成 256 色，檔案約剩四分之一。需要 Pillow。

python3 tools/pet/quantize.py 下載的.png assets/pets/captain/spritesheet.png
"""

import sys

from PIL import Image

source, target = sys.argv[1:]
image = Image.open(source).convert("RGBA")
# 只有 FASTOCTREE 會保留半透明
image.quantize(256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE).save(target, optimize=True)
