"""AI 工具執行 hook 和 statusline 的入口：python3 -E …/ebbisle/run.py hook claude

執行時的目前資料夾是 AI 正在處理的專案。不能用 -m，它會先從那裡找模組。
"""

import os
import sys

if __name__ == "__main__":
    sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    from ebbisle.__main__ import main

    sys.exit(main())
