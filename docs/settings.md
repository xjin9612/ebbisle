# 設定檔

`%LOCALAPPDATA%\ebbisle\settings.json`。常用的在「設定」頁就能改；按「說明」會看到同一份內容和能複製的範例。

- 每一項都可省略，省略就用下面的預設值。預設值寫在 [`src/settings.rs`](../src/settings.rs)。
- 存檔就生效，只有 `distro` 和 `collector` 要重開程式；重開前全部照舊。
- 檔案是標準 JSON，不能有註解，最後一項後面不能有逗號。`\` 要寫成 `\\`。
- 寫錯時小島會說在第幾行，而且修好之前不會寫入這個檔案。這段期間沿用上一次正確的設定，在小島上改的也不會寫進檔案。匯入和恢復預設會換掉整個檔案，寫錯的那份留成 `settings.before.json`。
- 完整的樣子見[範例](settings.example.json)。

表格裡的 `away.command` 是 `away` 裡的 `command`：

```json
{ "away": { "on": true, "command": "~/bin/my-notify", "minutes": 5 } }
```

## 一般

| 項目 | 填什麼 | 不填時 |
|---|---|---|
| `language` | `zh-TW` 或 `en`。第一次開啟時選好，寫進檔案 | 依 Windows |
| `topmost` | `true` 是保持在最上層；`false` 時展開或提醒才浮上來 | `true`（開） |
| `updates` | `notify` 是每天向 GitHub 查一次新版，有就通知；`off` 是不查 | `notify` |
| `approve` | 在小島上核准 Claude Code | `true`（開） |
| `approve_codex` | 在小島上核准 Codex。沒有回答的話，終端機晚 20 秒才問 | `false`（關） |
| `refresh_minutes` | 幾分鐘查一次用量 | `5` |
| `slow_when_idle` | 沒有工作在跑時，改成 30 分鐘查一次 | `true`（開） |
| `limits_command` | 查額外額度的指令，在 WSL 執行，見[額外的額度](#額外的額度) | 不查 |
| `distro` | WSL 發行版的名稱 | WSL 預設的 |
| `collector` | 收集器在 WSL 的位置 | `~/.local/share/ebbisle` |

## 外觀

| 項目 | 填什麼 | 不填時 |
|---|---|---|
| `theme` | `dark`（深色玻璃）、`light`（淺色玻璃）、`liquid`（液態玻璃）、`black`（純黑） | `dark` |
| `rest` | 閒置時的樣子：`line`（細線）、`pill`（維持原樣） | `line` |
| `pill` | 小島上顯示：`tightest`（最快用完）、`all`（全部）、`clock`（時間） | `tightest` |
| `place.screen` | 在哪個螢幕：`main`（主螢幕）、`mouse`（跟著滑鼠），或在「設定」頁選好後寫進來的代號。那個螢幕拔掉時用主螢幕 | `main` |
| `place.side` | `left`（靠左）、`center`（置中）、`right`（靠右） | `center` |
| `pet` | 寵物的代號（`pet.json` 的 `id`），填 `null` 就不顯示 | `captain` |
| `feed` | 滑鼠移到寵物上時變成食物；`false` 是讓點擊穿過去 | `true`（開） |
| `treat` | 用哪種食物：`pet`（跟著寵物，沒帶就是魚乾）、`own`（自己的圖） | `pet` |

## 動態

每一項的範圍和手感見[互動動態](motion.md)。

| 項目 | 填什麼 | 不填時 |
|---|---|---|
| `motion.speed` | 全部動作的速度，`0` 是不動 | `1` |
| `motion.bounce` | 展開時超過多少再彈回 | `3` |
| `motion.press` | 按下按鈕時縮多少 | `4` |
| `motion.stretch` | 分頁滑動時拉多長 | `0.6` |
| `motion.slide` | 換頁時從多遠滑進來 | `16` |
| `motion.stagger` | 每張卡片比上一張晚幾毫秒 | `25` |
| `motion.grow` | 進度條走多久，單位是毫秒 | `400` |
| `motion.glide` | 底色移到隔壁多久，單位是毫秒 | `120` |
| `motion.shake` | 查詢失敗時晃多大 | `4` |

## 提醒

| 項目 | 填什麼 | 不填時 |
|---|---|---|
| `alerts.low` | 額度剩百分之幾時提醒，`0` 是不提醒 | `20` |
| `alerts.waiting` | AI 等你回覆，或出錯停下來時提醒 | `true`（開） |
| `alerts.done` | AI 做完時提醒 | `true`（開） |
| `quiet.now` | 勿擾，直到關掉 | `false`（關） |
| `quiet.daily` | 每天固定勿擾 | `false`（關） |
| `quiet.from` | 每天幾點開始，寫成 `22:00` | `22:00` |
| `quiet.to` | 每天幾點結束；比 `from` 早就是到隔天 | `08:00` |
| `away.on` | 離開電腦時，把提醒傳到別處 | `false`（關） |
| `away.command` | 負責傳送的指令，在 WSL 執行。提醒的文字從標準輸入給它 | 不傳送 |
| `away.minutes` | 幾分鐘沒動作算離開 | `5` |

### 離開時的通知

提醒的文字從標準輸入給 `away.command`，要傳到 Telegram 或寄信都由它決定。小島不會替你傳送，也不碰 token。

- 沒碰鍵盤滑鼠超過 `away.minutes` 分鐘，或螢幕鎖定半分鐘，就算離開。
- 離開前就在等你、還沒回覆的也會寄。同一件事只寄一次，失敗也不重寄。
- 離開期間小島不跳提醒，等你回來才顯示。
- 勿擾時不寄；結束時你還沒回來，才一次寄出。WSL 沒開時不會寄。

## 額外的額度

有些額度官方工具不提供，例如只算某個模型的每週額度。能自己查到時，把查的指令填在 `limits_command`，小島會列在那個帳號下面。

指令在 WSL 執行，每次查用量時跑一次，印出 JSON：

```json
[{ "account": "claude", "model": "Fable", "used_percent": 4, "resets_at": 1798887600 }]
```

| 欄位 | 填什麼 | 不填時 |
|---|---|---|
| `account` | 帳號的 id，用 `python3 -m ebbisle accounts` 看 | 一定要填 |
| `model` | 顯示的名稱 | 一定要填 |
| `used_percent` | 用掉百分之幾，0 到 100 | 一定要填 |
| `resets_at` | 重置時間，Unix 秒 | 不顯示重置時間 |
| `minutes` | 額度多久重置一次，單位是分鐘 | `10080`（一週） |

- 沒有額度可以列時印 `[]`。
- 查不到時，以不是 0 的代碼結束，並把原因寫到標準錯誤。小島會沿用上次的數字，並顯示原因；沒有 `resets_at` 的不沿用，只顯示原因。最後一行會和用量一起存在這台電腦，不要印出 token。
- 最多等 30 秒。
- 快用完時一樣會提醒。不影響「建議先用」和小島平時顯示的數字，因為那個模型用完了，還能用別的模型。
- 登入資料由你的指令處理，小島和收集器不讀。

## 開工

| 項目 | 填什麼 | 不填時 |
|---|---|---|
| `launch.account` | 新對話用的帳號的 id，在「開工」頁選就好 | 自動選 |
| `launch.terminal` | 開新分頁的指令，後面會接上要執行的程式 | Windows Terminal |

`shortcuts` 是清單，預設是空的。每個捷徑有這幾項：

| 項目 | 填什麼 | 不填時 |
|---|---|---|
| `shortcuts.name` | 按鈕上的名稱 | 一定要填 |
| `shortcuts.open` | 在 Windows 開啟的程式、檔案、資料夾或網址 | 和 run 二選一 |
| `shortcuts.args` | 打開程式時附加的選項 | 不附加 |
| `shortcuts.run` | 在 WSL 執行的指令，跑完會提醒 | 和 open 二選一 |
| `shortcuts.folder` | 在哪個資料夾執行 `run` | WSL 個人資料夾 |

```json
{
  "launch": { "terminal": "wezterm-gui.exe start --" },
  "shortcuts": [
    { "name": "測試站", "open": "https://example.com" },
    { "name": "工作資料夾", "open": "D:\\work" },
    { "name": "跑測試", "run": "npm test", "folder": "~/work/app" }
  ]
}
```

`run` 沒有畫面，跑完的提醒附上最後一行輸出；失敗時先用標準錯誤的。

## 不在這個檔案裡的

| 項目 | 預設 | 在哪裡改 |
|---|---|---|
| 開機啟動 | 關 | 「設定」頁的「一般」 |
| 帳號 | Claude、Codex、Antigravity 各一個，都在 WSL | 「設定」頁的「帳號」 |

## 匯出、匯入、恢復預設

都在「設定」頁的「一般」。

- **匯出**：存成一個 zip，裝著設定、正在用的匯入寵物和自己的食物圖。不含帳號、登入狀態、用量、對話紀錄和開機啟動。裡面有你的捷徑和指令，公開前先看過。
- **匯入**：讀匯出的 zip，或單獨一份 `settings.json`。整份檢查過才套用。`distro`、`collector`、`launch.account`、`place.screen` 和 `quiet.now` 保留這台電腦的。檔案裡有指令時（包含 `limits_command`）會先列出來，你同意才套用。
- **恢復預設**：捷徑和離開通知也會清掉。語言、`distro`、`collector`、`launch.account`、`place.screen`、`quiet.now`、帳號、開機啟動和匯入的寵物不動。

匯入和恢復預設之前，原本的設定會留成 `settings.before.json`，要還原就匯入它；原本就寫錯的，要先修好那一份。圖片不會留下舊的：`id` 相同的寵物直接換掉，自己的食物只有一組（食物和吃完的圖），不管檔名都會整組換掉。
