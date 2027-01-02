<p align="center">
  <img src="assets/icon.svg" width="128" height="128" alt="ebbisle">
</p>

<h1 align="center">ebbisle</h1>

<p align="center"><strong>AI 剩餘用量與工作狀態，就在 Windows 螢幕頂端。</strong></p>

<p align="center"><a href="README.md">English</a> | 繁體中文</p>

<p align="center">
  <a href="https://github.com/xjin9612/ebbisle/releases/latest"><img src="https://img.shields.io/github/v/release/xjin9612/ebbisle" alt="最新版本"></a>
  <a href="https://github.com/xjin9612/ebbisle/actions/workflows/ci.yml"><img src="https://github.com/xjin9612/ebbisle/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT"></a>
</p>

貼在螢幕頂端的小島，平時是一條細線，滑鼠移上去就展開。

- **用量**：Claude、Codex、Antigravity 還剩多少、何時重置、幾點用完，現在該用哪一家
- **工作**：哪個 AI 在等你、執行中、出錯或剛做完。按一下切到那個終端機分頁，或[直接回答](#在小島上核准) Claude Code 的權限詢問和選擇題
- **開工**：接續最近專案的對話、開新對話、執行自訂捷徑
- **趨勢、時段、系統**：每天用掉多少額度、AI 在哪些時段工作，以及 CPU、記憶體、GPU、WSL、Docker 和連接埠

小島下面的寵物會依 AI 的狀態換動作。可以關掉，也可以匯入自己的或 Codex 的[寵物](docs/pets.md)。

<p align="center"><img src="docs/screenshots/zh-TW/demo.gif" width="620" alt="小島跳出 Claude Code 的權限詢問，按「允許一次」之後展開，依序看用量、工作、開工和趨勢"></p>

## 安裝

需要 Windows 11、WSL，以及 WSL 裡的 Python 3.10 以上。Windows 10 也能執行，但背景沒有模糊效果。

1. 從[最新版本](https://github.com/xjin9612/ebbisle/releases/latest)下載 zip 並解壓縮，執行 `ebbisle.exe`。檔案沒有簽章，SmartScreen 會警告。
2. 滑鼠移到螢幕頂端的小島上，按「安裝」。它會先列出要改什麼，你同意後才把收集器放進 WSL，並設定你有裝的工具的 hook，和 Claude Code 的 statusline。
3. 有用 Codex 的話，開 Codex 執行一次 `/hooks`，信任新加的 hook。

之後才裝的工具，用過一次後，在「設定」頁按「檢查」再按「修好」。開機啟動和介面語言也在「設定」頁。想用指令安裝，見[收集器說明](collector/README.md#手動安裝)。

### 更新

有新版時小島會通知，你在「用量」頁按「更新」才會下載並核對檔案。新版開不起來就換回原本的版本。設定、帳號和寵物都會留著。

更新改到 hook 時，要在 Codex 再執行一次 `/hooks`，「用量」頁會提醒你。信任之前，Codex 不會執行它們。

### 移除

在「設定」頁的「一般」最下面按「移除」，選擇要不要連設定、帳號、紀錄，和匯入的寵物與食物圖一起刪。它會拿掉加在各家工具設定檔裡的內容、WSL 裡的程式和開機啟動。完成後刪掉 `ebbisle.exe`。

小島打不開時，在 WSL 執行下面的指令，成功後再刪掉 `%LOCALAPPDATA%\ebbisle` 和 `ebbisle.exe`。想留著設定和紀錄，就省略 `--purge`，也留著那個資料夾。

```bash
cd ~/.local/share/ebbisle && python3 -m ebbisle uninstall --purge
```

有設定檔改不了時，程式和紀錄都不刪，修好再試一次。有打開過開機啟動的話，在 PowerShell 執行 `reg delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v ebbisle /f`。各家設定檔在第一次修改前的備份 `*.ebbisle.bak` 會留下。

## 多個帳號、裝在 Windows 的工具

預設讀 WSL 裡的三家，各一個帳號。要加第二組帳號，或工具裝在 Windows，在「設定」頁的「帳號」加，或見[收集器說明](collector/README.md#帳號與工具位置)。每個帳號要有自己的設定資料夾，並先登入一次。收集器一定要在 WSL 執行，所以 Windows 工具的 hook 會啟動 WSL。

## 使用

- **細線**：長度是最吃緊那項額度的剩餘量，快用完時變成橘色。
- **切到終端機**：按「工作」頁右邊有「›」的，或提醒上的「切過去」。
- **提醒**：AI 等你回覆或出錯時、跑滿 1 分鐘的工作做完時、額度剩 20% 和 5% 時，以及快用完的額度重置時。還剩很多的每週額度快重置時也會說。
- **隱藏**：按系統匣圖示，選「隱藏小島」；再按圖示或再開一次程式就回來。隱藏時不跳提醒。你正在用的視窗在同一個螢幕全螢幕時會自動隱藏，切到別的螢幕又會出現。
- **勿擾**：從系統匣圖示打開，或在「設定」頁設定每天的時段。權限詢問也不跳，結束後一次列出錯過的。
- **用量的更新**：每 5 分鐘查一次，沒有 AI 在工作時約 30 分鐘。定時的查詢不會啟動 WSL；它沒開時顯示上次的數字和時間，按「重查」會啟動它。

更多操作和計算方式見[使用說明](docs/usage.md)。

## 在小島上核准

WSL 裡的 Claude Code 要權限時，小島會顯示指令或修改的內容，長到顯示不完時不能按允許。終端機照樣會問，先回答的算數。不想用就在「設定」頁關掉。

- **允許一次**、**拒絕**：只管這一次。
- **永遠允許**：加上 Claude Code 自己建議的規則，小島會寫出是哪些、存在哪裡，從那裡刪掉就收回了；多半是該專案的 `.claude/settings.local.json`。規則只到這次對話結束時，按鈕是**這次對話都允許**。兩種都有 3 秒可以取消。
- **選擇題**：每一題都選好再按「送出」。要自己打字，到終端機選「其他」。

WSL 裡的 Codex 也支援，但沒有「永遠允許」，而且預設關閉：它等小島結束才會在終端機問，沒有回答時最多晚 20 秒。

哪些時候不等小島等細節，見[使用說明](docs/usage.md#在小島上核准)。

## 設定

常用的在「設定」頁改，其他改 `%LOCALAPPDATA%\ebbisle\settings.json`，每一項見[設定檔](docs/settings.md)，或按「設定」頁的「說明」複製範例。檔案寫錯時，小島會說在第幾行，並沿用上一次正確的設定；修好之前，在「設定」頁改的不會寫進檔案。

這幾項要在檔案裡填，會執行你的指令：

- `away`：離開電腦時，把提醒交給你在 WSL 的指令，例如[傳到 Telegram](docs/settings.md#離開時的通知)。
- `limits_command`：查官方工具沒有提供的[額度](docs/settings.md#額外的額度)，例如 Claude 某個模型的每週額度。
- `shortcuts`、`launch.terminal`：[自訂捷徑](docs/settings.md#開工)，和用別的終端機開分頁。

「設定」頁也能[匯出、匯入和恢復預設](docs/settings.md#匯出匯入恢復預設)。匯出的檔案有你的指令，公開前先看過。

## 出問題時

在「設定」頁的「一般」按「檢查」。它會看 WSL、收集器和每個帳號，有問題的寫出怎麼處理，能修的按「修好」。

回報問題時按「開啟日誌」，附上那份紀錄。它不會主動記對話內容和 token，但有路徑、名稱和其他程式的錯誤訊息，貼上前先看過。小島打不開時，看 `%LOCALAPPDATA%\ebbisle\ebbisle.log`。

## 隱私與安全

不收集使用資料，也不讀你的登入 token。

- 小島只連 GitHub：每天查一次新版，按「更新」時下載。不會送出你的資料，不過 GitHub 看得到你的 IP。在「設定」頁可以關掉。
- 用量來自官方工具和你電腦上的檔案。收集器會讀這些工具的對話紀錄，但只留下額度、專案資料夾、對話的 id 和名稱。
- hook 只記工具、帳號、專案資料夾的完整路徑、對話的 id 和名稱、狀態、出錯的種類、時間和終端機分頁。對話名稱看得出大概在做什麼。
- 等你回答的指令、修改或題目會暫存在你的電腦，hook 結束就刪掉。
- 資料都只留在你的電腦，除非你設定了 `away.command`：它收到的提醒裡可能有帳號、專案和對話的名稱。`limits_command` 連到哪裡也由你的指令決定。

## 已知限制

- Claude 的數字只有在這台電腦用 Claude Code 或 Claude 桌面版後才會更新。在另一台電腦用掉的額度，要等這台再用一次才看得到。
- Antigravity 沒有「等待核准」的事件，小島看得到它在執行和做完，但不能在小島上核准。查它的用量要 Antigravity CLI 1.5.22 以上。
- Claude Code 的計畫和 sandbox 的網路詢問，要到終端機回答。`claude -p` 和 SDK 不會等小島。
- Claude Code 建議用 2.1.335 以上，舊版按 Esc 中斷時不會通知，工作會多顯示一陣子。
- Windows Terminal 和 WezTerm 以外的終端機，只切得到目前顯示的分頁。

## 開發

建置、測試與程式架構見[開發說明](docs/DEVELOPMENT.md)。新增一家 AI 或一種終端機，多半只要加一個檔案。

## 授權

[MIT](LICENSE)。參考了哪些專案見 [THIRD_PARTY.md](THIRD_PARTY.md)。
