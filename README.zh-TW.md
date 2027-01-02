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

貼在螢幕頂端的小島，平時縮成一條細線，滑鼠移上去就展開。七頁內容：

- **用量**：Claude、Codex、Antigravity 的剩餘量、重置時間、幾點用完、現在該用哪一家
- **工作**：哪個 AI 在等你、還在跑、剛做完，按一下就切到那個終端機分頁，或直接在這裡回答 Claude Code 的權限詢問和選擇題
- **開工**：接續最近專案的對話、開新對話、自訂捷徑
- **趨勢**：每天用掉多少每週額度，比上週多用或少用多少，剩多少沒用
- **時段**：AI 在哪些時段工作、花在哪些專案
- **系統**：CPU、記憶體、GPU、WSL、Docker、使用中的連接埠
- **設定**：一般、外觀、提醒、帳號

小島下面掛著一隻寵物，依 AI 的狀態換動作。可以關掉，也可以匯入自己的或 Codex 的寵物，見[寵物](docs/pets.md)。

![展開後的樣子](docs/screenshots/pages.png)

## 安裝

需要 Windows 11、WSL，以及 WSL 裡的 Python 3.10 以上。Windows 10 也能執行，但背景沒有模糊效果。

1. 從[最新版本](https://github.com/xjin9612/ebbisle/releases/latest)下載 zip 並解壓縮，執行 `ebbisle.exe`。檔案沒有簽章，SmartScreen 會警告。
2. 滑鼠移到螢幕頂端的小島上，按「安裝」。它會列出要改什麼，你同意後才把收集器放到 WSL 的 `~/.local/share/ebbisle`，並設定你有裝的工具的 hook，和 Claude Code 的 statusline。之後才裝的工具，用過一次後，在「設定」頁按「檢查」再按「修好」。
3. 有用 Codex 的話，開 Codex 執行一次 `/hooks`，信任新加的 hook。
4. 要開機啟動，在「設定」頁打開「開機啟動」。之後搬動資料夾，開啟一次小島就會跟著改。

介面依 Windows 的語言顯示繁體中文或英文，在「設定」頁可以改。

不用按鈕的話，也可以在解壓縮的資料夾開 PowerShell，執行：

```powershell
wsl sh -c "python3 collector/ebbisle/install.py ~/.local/share/ebbisle collector && cd ~/.local/share/ebbisle && python3 -m ebbisle"
```

### 更新

小島每天向 GitHub 查一次，有新版就通知。你在「用量」頁按了「更新」才會動手：下載新版，和 GitHub 公布的檔案指紋核對，再開啟新版。新版開得起來，才會取代你的 `ebbisle.exe`，並更新 WSL 裡的部分；開不起來就換回原本的版本。

- 想自己來：結束小島，解壓縮新版的 zip，執行新的 `ebbisle.exe`；「用量」頁說 WSL 裡的比較舊時，按「更新」。
- 更新改到 hook 時，要開 Codex 執行一次 `/hooks` 重新信任，「用量」頁會提醒你。信任之前，Codex 不會執行它們。
- 設定、帳號和匯入的寵物都會留著。更新要蓋掉你在收集器資料夾裡加的或改過的檔案時，你的那份移到同一個資料夾的 `replaced-1`（已經有就用下一個號碼），更新完會告訴你。

### 移除

在「設定」頁最下面按「移除」。它會拿掉加在各家工具設定檔裡的內容、WSL 裡的程式和開機啟動，再問你要不要連設定、帳號和紀錄一起刪。完成後刪掉 `ebbisle.exe`。

小島打不開時，在 WSL 執行，再刪掉 `%LOCALAPPDATA%\ebbisle` 和 `ebbisle.exe`：

```bash
cd ~/.local/share/ebbisle && python3 -m ebbisle uninstall --purge
```

- 省略 `--purge` 就留著設定、帳號和紀錄，它們在 `~/.local/state/ebbisle`。
- 有設定檔改不了時什麼都不刪，修好再試一次。
- 各家工具的設定檔，第一次修改前備份成 `*.ebbisle.bak`，移除後還在。

## 多個帳號、裝在 Windows 的工具

預設讀 WSL 裡的三家，各一個帳號。要加第二組 Claude，或工具裝在 Windows，在「設定」頁的「帳號」加，或見[收集器說明](collector/README.md#帳號與工具位置)。收集器本身一定要在 WSL 執行。

- 每個帳號要有自己的設定資料夾，並先在那裡登入一次。
- 裝在 Windows 的工具，它的 hook 會啟動 WSL。

## 操作

- **展開**：滑鼠移到細線。有 AI 剛開始等你時直接開「工作」頁。
- **切到終端機**：按「工作」頁右邊有「›」的，或提醒上的「切過去」。
- **回答詢問**：見[在小島上核准](#在小島上核准)。
- **隱藏或結束**：按系統匣圖示。再開一次程式會叫回隱藏的小島。隱藏期間不跳提醒，叫回來時一次列出還沒處理的工作；離開時的通知照常寄。
- **勿擾**：從系統匣圖示打開，或在「設定」頁的「提醒」設定每天的時段。這段時間不跳提醒，要你核准的也不跳，離開時的通知也不寄。結束後一次列出錯過的。
- **換位置或樣子**：在「設定」頁的「外觀」。

你正在用的視窗在小島所在的螢幕全螢幕時，小島自動隱藏，期間的提醒之後才顯示。其他操作見[使用說明](docs/usage.md)。

## 行為

- 細線的長度是最吃緊那項額度的剩餘量，變成橘色表示剩 20% 以下，或剩一半以下而且照目前速度撐不到重置。
- 用量每 5 分鐘查一次，沒有 AI 在工作時改成約 30 分鐘。定時的查詢不會啟動 WSL；它沒開時只顯示上次的數字和時間，按「重查」會啟動它。
- 額度剩 20%（可以改）和 5% 時各提醒一次。原本剩 20% 以下的額度重置後，和每週額度 24 小時內重置、還剩 30% 以上時，也會提醒。
- AI 等你回覆，或出錯停下來時馬上提醒；做完只在這次跑滿 1 分鐘時提醒。

怎麼推算用完時間、建議先用哪一家，見[使用說明](docs/usage.md#用量)。

## 在小島上核准

WSL 裡的 Claude Code 要權限時，小島會顯示完整的指令或修改內容。終端機照樣會問，先回答的算數。

- **允許一次**、**拒絕**：只管這一次。
- **永遠允許**：加上 Claude Code 自己建議的規則。小島會寫出是哪些、用在哪裡；多半存到該專案的 `.claude/settings.local.json`，從那裡刪掉就收回了。規則只到這次對話結束時，按鈕是**這次對話都允許**。兩種都有 3 秒可以取消。
- 內容超過 20,000 字時，小島顯示不了全部，只能拒絕，或到終端機允許。
- **選擇題**：每一題都選好再按「送出」。要自己打字回答，到終端機選「其他」。

不想用就在「設定」頁關掉。

也支援 WSL 裡的 Codex，但沒有「永遠允許」。它等小島結束，才會在終端機問，所以預設關閉，要在「設定」頁打開。沒有在小島上回答的話，終端機最多晚 20 秒才問；按「切過去」就馬上問。小島沒開、隱藏、勿擾、全螢幕，或電腦鎖定時，它不會等。

細節見[使用說明](docs/usage.md#在小島上核准)。

## 設定

常用的在「設定」頁改，其他改 `%LOCALAPPDATA%\ebbisle\settings.json`。「設定」頁的「說明」列出每一項，範例可以直接複製；完整的清單見[設定檔](docs/settings.md)。檔案寫錯時，小島會說在第幾行，並沿用上一次正確的設定。修好之前，在「設定」頁改的不會寫進檔案。

這幾項要在檔案裡填，會執行你的指令：

- `away`：離開電腦時，把提醒從標準輸入交給你在 WSL 的指令，例如傳到 Telegram。要填 `"on": true` 和 `command`；WSL 沒開時不會寄。見[離開時的通知](docs/settings.md#離開時的通知)。
- `limits_command`：查官方工具沒有提供的額度，例如 Claude 只算 Fable 的每週額度。見[額外的額度](docs/settings.md#額外的額度)。
- `shortcuts`、`launch.terminal`：自訂捷徑，和用別的終端機開分頁。見[開工](docs/settings.md#開工)。

「設定」頁也能匯出、匯入和恢復預設。匯出的檔案不含帳號，但有你的指令，公開前先看過。匯入時，裡面有指令會先列出來，讓你決定。匯入和恢復預設前，原本的設定會留成 `settings.before.json`，匯入它就能還原；原本就寫錯的，要先修好那一份。圖片沒有備份：匯入的寵物會換掉 id 相同的，匯入的食物圖會換掉你原本的。

動態的速度和彈性也能調，見[互動動態](docs/motion.md)。

## 出問題時

數字沒出來、提醒沒跳時，在「設定」頁的「一般」按「檢查」。它會看 WSL（沒開時會啟動它）、收集器和每個帳號，有問題的寫出怎麼處理。檢查也會重查用量，但不會改設定。按「修好」並同意後，才重新安裝收集器，並補回不見的設定。

回報問題時，在同一個地方按「開啟日誌」並附上那份紀錄。裡面沒有對話內容和 token，貼上前先看有沒有不想公開的路徑或名稱。紀錄多半是繁體中文。小島打不開時，直接看 `%LOCALAPPDATA%\ebbisle\ebbisle.log`。

## 隱私與安全

不收集使用資料，也不讀你的登入 token。

- 小島只連 GitHub：每天問一次最新的版本號（沒問到就 6 小時後再問），按「更新」時下載新版。不會送出你的資料，不過 GitHub 看得到你的 IP。在「設定」頁關掉「有新版時通知」就不會自動查。
- 用量來自官方工具（`codex app-server`、`agy usage`）和你電腦上的檔案。收集器也會讀這些工具的對話紀錄，但只留下額度、專案資料夾、對話的 id 和名稱，不留對話內容。
- hook 只記工具、帳號、專案資料夾的完整路徑、對話的 id 和名稱、狀態、出錯的種類、時間和終端機分頁，不記你寫的內容。對話名稱是你取的，或工具自動取的，看得出大概在做什麼。
- Claude Code 或 Codex 等你回答時，那個指令、修改或題目會暫存在你的電腦，hook 結束就刪掉；在終端機回答的，可能要等那個指令跑完。WSL 中途被關掉而留下的，下次小島讀取 WSL 時刪掉。
- `limits_command` 要讀什麼、連到哪裡，由你的指令決定。
- ebbisle 存的資料都只留在你的電腦，除非你設定了 `away.command`：它會收到提醒的文字，裡面可能有帳號、專案和對話的名稱。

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
