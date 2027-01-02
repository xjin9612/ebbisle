"""AI 工具執行 hook 和 statusline 的入口：python3 -E …/ebbisle/run.py hook claude

執行時的目前資料夾是 AI 正在處理的專案。不能用 -m，它會先從那裡找模組。
"""

import os
import sys

if __name__ == "__main__":
    sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    try:
        from ebbisle.__main__ import main
    except Exception:  # 檔案不齊，或 Python 太舊讀不懂；這個檔案本身不能用新語法
        if sys.argv[1:2] == ["hook"]:
            print("{}")
        sys.exit(0)
    sys.exit(main())
