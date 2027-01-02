# ebbisle 收集器

查詢 Claude、Codex、Antigravity 的剩餘用量，給桌面小島當資料來源。在 WSL 執行，需要 Python 3.10 以上，沒有其他相依套件。

## 使用

用小島的「安裝」，或照下面[手動安裝](#手動安裝)，然後：

```bash
cd ~/.local/share/ebbisle
python3 -m ebbisle
```

- `--json`：輸出小島要讀的格式
- `--only codex`：只查一家，可重複

結果和歷史紀錄放在 `~/.local/state/ebbisle/`。

### 手動安裝

在解壓縮的資料夾開 PowerShell，執行：

```powershell
wsl sh -c "python3 collector/ebbisle/install.py ~/.local/share/ebbisle collector && cd ~/.local/share/ebbisle && python3 -m ebbisle"
```

## 設定

```bash
python3 -m ebbisle setup
```

會寫入這些檔案，原本的內容都保留，修改前備份成 `*.ebbisle.bak`：

| 工具 | 檔案 | 內容 |
|---|---|---|
| Claude Code | `~/.claude/settings.json` | statusline（取得用量）、hook（工作狀態） |
| Codex | `~/.codex/hooks.json` | hook；要開 Codex 執行 `/hooks` 信任一次 |
| Antigravity | `~/.gemini/config/hooks.json` | hook |

原本就有 statusline 的話會接在後面執行，畫面不變。Claude 設定後對話一次才會有數字；Windows 有裝 Claude 桌面版時，小島開過一次之後，也會讀它留下的用量紀錄。

有帳號該設定卻沒有設定好時，結束代碼是 3，其他帳號照常設定。

資料夾搬家後要重新執行一次 setup，再到 Codex 執行 `/hooks` 重新信任。收集器不在時，hook 什麼都不做就結束，不會擋住 AI 工具；原本的 statusline 照常顯示。

在 shell 的設定檔裡用 `CLAUDE_CONFIG_DIR` 或 `CODEX_HOME` 換過資料夾時，setup 會問登入 shell，改寫到那裡，並記在 `~/.local/state/ebbisle/homes.json`。之後又換的話，再執行一次 setup；小島的「檢查」頁也會提醒。舊資料夾裡的 hook 留著，移除 ebbisle 時一起拿掉。

## 移除

```bash
python3 -m ebbisle uninstall           # 拿掉 hook 和 statusline，再刪收集器
python3 -m ebbisle uninstall --purge   # 連設定、帳號和紀錄一起刪
python3 -m ebbisle setup --remove      # 只拿掉 hook 和 statusline
```

- 有設定檔改不了時，收集器和紀錄都不刪，結束代碼是 3；其他帳號的 hook 已經拿掉了，修好再試一次就好。找不到帳號的資料夾時（例如磁碟沒有掛載）照樣移除，並說明那裡的 hook 還留著；掛載後自己刪掉設定檔裡有 `ebbisle` 的項目。
- 不包含 Windows 那邊的 `%LOCALAPPDATA%\ebbisle` 和開機啟動，小島的「移除」才會一起處理。
- 你加在收集器資料夾裡的檔案，和你改過的檔案會留著。用 `EBBISLE_HOME` 指定的狀態資料夾也不刪。

## 帳號與工具位置

不設定時，三家各一個帳號，都在 WSL。工具裝在 Windows，或同一家有好幾個帳號時，用 `accounts` 設定：

```bash
python3 -m ebbisle accounts                # 列出
python3 -m ebbisle accounts add claude "Claude 工作" --folder ~/.claude-work
python3 -m ebbisle accounts add codex "Codex Windows" --where windows
python3 -m ebbisle setup                   # 新增後執行一次，設定 hook
```

要移除時，用列出的 id 執行 `python3 -m ebbisle accounts remove <id>`。

每個帳號要有自己的設定資料夾，並先登入一次：

| 工具 | 在 WSL 建立第二個帳號 |
|---|---|
| Claude Code | `CLAUDE_CONFIG_DIR=~/.claude-work claude` |
| Codex | `CODEX_HOME=~/.codex-work codex`，資料夾要先建好 |
| Antigravity | `HOME=~/agy-work agy`，`--folder` 填 `~/agy-work/.gemini` |

- 平常也要用同樣的寫法開啟，用量才會算在那個帳號。
- `--folder` 省略就用預設的資料夾；也可以填 `C:\Users\...`，要加引號。工具裝在 Windows 時一定要加 `--where windows`，只填 Windows 的路徑仍會用 WSL 裡的工具。
- `--desktop`：Claude 桌面版登入的是這個帳號，只有 Claude 能用。沒有指定時，唯一的 Claude 帳號就是它。移除它之後，桌面版的用量不會算到其他現有的帳號；要改成別的帳號，移除那個帳號，再加上 `--desktop` 重新加入。
- 工具在 Windows 時，hook 會呼叫 `wsl.exe`，WSL 沒開就會被叫醒。
- Windows 的 Claude Code 原本就有 statusline 時不會改它，那個帳號只有工作狀態，沒有終端機的用量。

- 移除帳號時會先拿掉它的 hook。設定檔讀寫失敗就不移除，修好再試一次。找不到它的資料夾時（例如磁碟沒有掛載）仍會移除，並說明那裡的 hook 還留著。
- 移除過的 id 不會再給別的帳號用，新帳號才不會接到舊的用量和對話。已經開著的工具還留著它的 hook，收集器會略過；正在等的詢問改到終端機回答。
- 第二個 Antigravity 帳號要換掉 `HOME` 才能用，所以它的 hook 用 `--state` 寫明狀態存在哪裡。

設定存在 `~/.local/state/ebbisle/accounts.json`。

小島的「設定」頁也能新增和移除。在那裡選資料夾，名稱會依資料夾取，例如 `.claude-work` 是「Claude work」。

## 新增一種終端機

小島的「切過去」要知道 AI 在哪個分頁。hook 會依序問 `ebbisle/terminals/` 裡的每一種，第一個認得的負責。加一個檔案，實作兩個方法：

- `find()`：從環境變數等判斷 hook 是不是從這種終端機啟動，回傳日後要用的資料。
- `show(place, title)`：切到那裡，並把 Windows 那邊看得到的標題改成 `title`。

參考 `tmux.py`。都不認得時由 `tab.py` 處理一般的分頁。

## 專案

hook 在每一輪開始和結束時，把專案資料夾的完整路徑和對話的 id、名稱記到 `projects.json`，最多 30 個。資料夾一律記成 WSL 的寫法，`D:\work` 是 `/mnt/d/work`；`/tmp` 底下的不記。還沒有紀錄時，從每個 Claude 帳號的 `projects/` 找最近的對話。

## 權限詢問

Claude Code 或 Codex 要權限時，hook 把內容寫到 `requests.json`，並開一個 FIFO `ask-<id>` 等答案。Claude Code 最多等 1 小時，Codex 最多 20 秒。小島的答案由 `ask` 寫進 FIFO，hook 再轉成它們要的 JSON。

- FIFO 沒有人在讀，表示那個 hook 已經結束，下次寫檔或小島呼叫收集器時會清掉。
- 不知道小島正在用什麼設定時不等，因為使用者可以關掉這個功能。
- 在終端機先回答時，從後來的 `PostToolUse`、`Stop` 等事件判斷，並叫醒 hook。
- Codex 只在小島占著 `ready.lock` 時才等。
- Claude Code 的選擇題（`AskUserQuestion`）：小島只回傳選了第幾個，hook 對照原本的題目換成答案，放進 `updatedInput`。
- 「永遠允許」只用在 Claude Code，只轉交 Claude Code 建議的 `addRules`、`addDirectories` 和 `acceptEdits`，其他一律不轉。
- `CLAUDE_CODE_ENTRYPOINT` 是 `sdk` 開頭（`claude -p`、SDK）或沒有這個變數時不等。

## 新增一家

在 `ebbisle/providers/` 加一個檔案，就查得到用量：

```python
import time

from ..model import FIVE_HOURS, Provider, Reading, Window


class Example(Provider):
    id = "example"
    name = "Example"

    def read(self) -> Reading:
        return Reading(int(time.time()), [Window("5h", "5 小時", used_percent=40, minutes=FIVE_HOURS)])


PROVIDER = Example
```

要支援多個帳號或 Windows 時，用 `self.account` 和 `shell.command`，參考 `codex.py`。沒安裝就丟 `NotInstalled`，讀不到就丟 `ReadFailed("原因")`。原因裡有別的程式說的話時，另外給 `brief`，日誌只記它。

`accounts.json` 還沒建立時，新的一家會自動出現；已經有的話，要用 `accounts add` 加一次。工作狀態和「開工」頁要另外支援，見[開發說明](../docs/DEVELOPMENT.md#新增一家-ai)。

## 判斷規則

- 讀取失敗時沿用上次的數字，`as_of` 保留原本的時間，並附上 `error`。
- 讀到的比上次的舊時，留上次的。每個額度分開比；時間不同的額度有自己的 `as_of`。
- 視窗已過重置時間就清空數字，不拿舊值充數。
- 歷史紀錄只在數字變動時寫入。紀錄檔裡讀不懂的列會略過。
- 工作時段裡，一段沒有消息的時間最多算 30 分鐘：分不出是跑得久，還是電腦睡著了。之後一直沒有消息的，只算到最後一次消息。

## 紀錄

`~/.local/state/ebbisle/ebbisle.log` 記錄 hook、statusline 和查詢用量的錯誤，超過 256 KB 就換檔，留一份舊的 `ebbisle.old.log`。

- 程式錯誤只記種類和位置，不記訊息，因為訊息可能夾帶對話內容。
- 使用者的指令和官方工具失敗時，只記代碼，不記它們說的話，因為不能保證裡面沒有 token。
- 查不到用量時，同樣的原因只記一次，恢復時再記一次。

## 測試

```bash
python3 -m unittest discover -s tests                        # 全部
python3 -m unittest discover -s tests -p test_sessions.py    # 只跑一個檔
```
