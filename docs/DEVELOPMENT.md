# 開發說明

使用方式見 [README](../README.zh-TW.md)，收集器見 [collector/README.md](../collector/README.md)。

## 開發環境

- Rust 的版本寫在 `rust-toolchain.toml`，rustup 會自動安裝。
- 收集器需要 Linux 或 WSL 的 Python 3.10 以上，沒有相依套件。
- [ruff](https://docs.astral.sh/ruff/) 檢查 Python，規則在 `ruff.toml`。

提交前這些都要通過，與 CI 相同：

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
ruff check
(cd collector && python3 -W error::ResourceWarning -m unittest discover -s tests)
python3 -m unittest discover -s tools
```

CI 會用 Python 3.10 再跑一次收集器的測試。

改了 `src/win/` 時，這幾項要在 Windows 上執行。`cargo test` 在 Windows 上會用 Direct2D 畫出每一頁；設定環境變數 `EBBISLE_PICTURES` 為一個資料夾，就把它們存成圖。`tools/smoke.ps1` 執行小島一段時間，檢查它沒有當掉，記憶體與 CPU 沒有超過上限。它用另外的資料夾，不動你的設定與紀錄，也不呼叫 WSL；小島已經在執行時會停下來。

`cargo run --example preview > preview.svg` 把各種樣子畫成一張圖，不需要 Windows；`cargo run --example preview -- en` 畫英文版。

README 的動畫用 `uv run tools/demo.py` 重拍，中文和英文一起。它用 `examples/` 的示範資料和同一份版面，改了畫面後執行一次就好；需要 [uv](https://docs.astral.sh/uv/)、ffmpeg 和 Windows 的字型。

## 架構

小島是 Rust 寫的原生程式，不用 WebView。

| 位置 | 內容 |
|---|---|
| `src/usage.rs` | 資料格式、用完預測、建議用哪一家 |
| `src/alerts.rs` | 額度提醒 |
| `src/quiet.rs` | 勿擾的時段，和這段時間錯過的提醒 |
| `src/place.rs` | 在哪個螢幕、靠哪一邊 |
| `src/sessions.rs` | AI 工作狀態與提醒 |
| `src/approvals.rs`、`collector/ebbisle/approvals.py` | 等著核准的權限詢問，和要使用者選的題目 |
| `src/launch.rs` | 「開工」頁的專案、帳號選擇與捷徑 |
| `src/i18n.rs` | 介面文字的翻譯 |
| `src/system.rs` | 系統頁的資料 |
| `src/accounts.rs` | 帳號，以及向收集器提出的請求 |
| `src/pet.rs` | 寵物的狀態、格式與匯入檢查 |
| `src/setup.rs` | WSL 裡的收集器裝好了沒，以及安裝的進度 |
| `src/checkup.rs`、`collector/ebbisle/check.py` | 「檢查」頁：每一項設定好了沒 |
| `src/update.rs`、`src/win/update.rs` | 查新版、下載、核對並換掉自己；只有這裡連網 |
| `src/settings.rs` | 設定檔的每一項和預設值 |
| `src/backup.rs`、`src/zip.rs` | 設定的匯出與匯入 |
| `src/scene/` | 版面和顏色，只算出要畫什麼 |
| `src/motion.rs` | 互動的動態：參數、曲線、動到一半的樣子，見[互動動態](motion.md) |
| `src/win/` | 視窗、繪圖、系統匣、系統讀數、呼叫 WSL |
| `collector/ebbisle/extra.py` | 執行使用者的指令，查官方工具沒有提供的額度 |
| `tools/` | 發版、翻譯檔、Windows 實機檢查、畫內建寵物、拍 README 的動畫 |
| `collector/` | 在 WSL 執行的用量收集器；新增一家只改這裡 |

小島和收集器分在 Windows 與 WSL 兩端：

```mermaid
flowchart LR
    AI[Claude Code、Codex、Antigravity] -- hook --> C[收集器]
    C -- "sessions.json、requests.json" --> I[小島]
    I -- "wsl.exe：用量、系統、ask" --> C
    C -- FIFO --> H[等待核准的 hook]
```

- hook 直接把狀態寫到小島的資料夾，小島不必呼叫 WSL 就能知道。
- WSL 的 AI 工具執行的是 `collector/ebbisle/run.py`。目前資料夾是使用者的專案，不能用 `python3 -m`，它會載入專案裡同名的檔案。
- Codex 等 hook 結束，才會在終端機問。小島能馬上回答時占著 `ready.lock`，hook 打不開它才等；小島當掉時 Windows 會放開。
- 小島每次呼叫收集器，都用 `EBBISLE_DIR` 和 `EBBISLE_USER_DIR` 告訴它小島的資料夾和 Windows 使用者的資料夾。兩者沒有固定的相對位置，不能從一個推算另一個。
- 收集器不讀 `settings.json`，只讀 `settings.used.json`：小島檢查過、正在用的那一份。使用者改到一半或寫錯時，兩邊才會用同樣的設定。這一份寫好了，小島才套用；寫不進去就都沿用原本的，再重試。
- 收集器寫不進小島的資料夾時，下次被呼叫再比對補送。
- 小島要收集器做事時，把 JSON 從標準輸入交給 `ebbisle ask`，內容不經過引號規則。

建置時 `build.rs` 把 `collector/ebbisle` 放進執行檔。按「安裝」或「更新」時，小島把這些檔案包成 zip，連同 `collector/ebbisle/install.py` 從標準輸入交給 WSL 的 `python3`。收集器回報的版本比小島舊，或版本相同但不是同一次建置（`build.rs` 算的 `EBBISLE_BUILD`）時，才會出現「更新」；手動安裝的不比對建置。兩邊的版本寫在 `Cargo.toml` 和 `collector/ebbisle/__init__.py`，測試會檢查一致。

按「移除」時也是同一個安裝程式，加上 `--remove`：在暫存資料夾執行小島帶的那一份，裝好的不齊或比較舊也能清乾淨。先拿掉每個帳號的 hook，都成功才刪檔案。

從「開工」頁啟動時，小島開新分頁執行 `collector/ebbisle/launch.py`，參數只有專案的代號、帳號和對話的 id，由它切到資料夾並啟動 AI。

## 介面文字與新增語言

程式裡直接寫繁體中文，並放進 `t!`（Rust）或 `t()`（Python）。原文同時是翻譯檔的 key；還沒翻的句子顯示原文。

- 一句話整句放進去，數值用 `{名稱}`，不要拼接：其他語言的語序不同。
- 常數裡的文字用 `mark!` 或 `mark()` 標記，使用時再翻。
- 紀錄檔的內容不翻。
- 測試會擋下沒有經過 `t!` 的中文，檢查翻譯檔的 key 與 `{名稱}`，並確認每種語言的文字放得進版面。Windows 上的測試再用實際的字型量一次。

翻成英文時：頁名、設定名稱和 README 一致；`{when}`、`{span}`、`{ago}` 會出現在句子中間，用小寫。

新增語言，以日文為例：

1. 執行 `python3 tools/i18n.py ja`，產生 `locales/ja.json` 和 `collector/ebbisle/locales/ja.json`。
2. 填好兩個檔案的值。
3. 在 `src/i18n.rs` 的 `LOCALES` 加一行。設定頁會多一個語言選項。

之後改了文字，再執行一次第 1 步，會補上新的句子並刪掉不用的。

第一次開啟時依 Windows 的語言選，寫進 `settings.json` 的 `language`，收集器跟著用；沒有對應的就用英文。小島還沒開過時，`setup` 自己問 Windows，記在 `~/.local/state/ebbisle/language.json`。

## 新增一項設定

1. 在 `src/settings.rs` 的 `Settings` 加欄位和預設值。
2. 在 `src/scene/help.rs` 加說明，在 [settings.md](settings.md) 加一列。漏掉或預設值不一致時，測試不會過。
3. 會執行指令的設定，加進 `src/backup.rs` 的 `commands`，匯入時才會先問使用者。只適用這台電腦的，加進 `settle`。

## 新增一家 AI

在 `collector/ebbisle/providers/` 加一個檔案，小島就會顯示它的用量；已經有 `accounts.json` 的使用者要自己加入帳號。要能在「設定」頁加入帳號，在 `src/accounts.rs` 的 `TOOLS` 和 `accounts.py` 的 `FOLDERS` 加上它。要顯示它的工作狀態，再到 `sessions.py` 和 `setup.py` 加上它的 hook。要能從「開工」頁啟動，在 `launch.py` 加上啟動和接續對話的指令。

## 新增一種終端機

分成兩段，通常只需要其中一段。

```mermaid
flowchart LR
    A[按「切過去」] --> B["terminals/*.py<br>切好 WSL 裡的 pane，改分頁標題"]
    B --> C["src/win/terminal.rs<br>找到標題符合的視窗或分頁"]
    C --> D[切過去，還原標題]
```

- 多工器這類在 WSL 裡的：在 `collector/ebbisle/terminals/` 加一個檔案，參考 `tmux.py`。
- 分頁各有標題的 Windows 終端機：在 `src/win/terminal.rs` 實作 `Host`，參考 `WindowsTerminal`。

## 圖示

- `assets/icon.svg`：退潮後露出的小島，上面立著燈塔；岩石上的水痕是降下的水位，亮著的燈是有 AI 在等你。
- `assets/icon-small.svg`：16 到 24px 用的簡化版。
- `assets/icon.ico`：16、20、24px 取自簡化版，32、48、64、256px 取自 `icon.svg`。
- `assets/social-preview.svg`：1280×640 的社群分享圖，文字已轉成外框。
- 改了 SVG 時重新輸出同名的 PNG 與 `icon.ico`。社群分享圖要在 repo 的 Settings → General → Social preview 手動上傳。
