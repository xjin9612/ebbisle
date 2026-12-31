# ebbisle

Windows 螢幕頂端的小島，顯示 AI 的剩餘用量與工作狀態。小島是 Rust 原生程式，資料由 WSL 裡的 Python 收集器提供。

動手前先讀 `docs/DEVELOPMENT.md`，提交前跑完「開發環境」的檢查。

- 收集器不加相依套件：hook 會頻繁執行，載入要快。
- hook 不可以讓 AI 工具失敗：任何例外都要攔下，照常結束。
- 小島只向 GitHub 查新版和下載更新（`src/win/update.rs`），其他都不連網；不讀 token。
- `src/` 裡只有 `src/win/` 可以用 Windows API，其他的要能在 Linux 測試。
- 使用者文件是 `README.md`（英文）與 `README.zh-TW.md`（繁體中文），改一份時同步另一份。`docs/` 與 `collector/README.md` 只寫繁體中文。
