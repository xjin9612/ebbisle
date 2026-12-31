# 寵物

小島下緣掛著一隻寵物，依 AI 的狀態換動作。內建的是船長阿浮，也可以匯入自己的。

## 匯入

「設定」頁 →「外觀」→「匯入…」，選 `pet.json` 或 zip。Codex 的寵物不用改就能用。

匯入的寵物放在 `%LOCALAPPDATA%\ebbisle\pets\<id>`。同一個 `id` 再匯入一次就是更新；要移除就刪掉那個資料夾。

## 檔案

| 檔案 | 內容 |
|---|---|
| `pet.json` | 名稱和動畫設定，64 KB 以內 |
| `spritesheet.png` 或 `.webp` | 透明背景的影格，16 MB 以內 |
| 食物的圖 | 可省略，見[食物](#食物) |

檔案都放在同一個資料夾。只讀圖片和設定，不執行任何程式。

圖檔每格 192×208，每列 8 格，所以寬 1536；高是 208 的倍數，9 到 48 列。

## 前 9 列

和 [Codex 寵物的格式](https://codexpets.org/guides/codex-pet-spritesheet-format)相同。沒有另外指定的狀態，用最接近的動作代替。

| 列 | 動作 | 影格 | 用在哪些狀態 |
|---|---|---|---|
| 0 | idle | 6 | `idle`、`sleep` |
| 1 | running-right | 8 | `busy` |
| 2 | running-left | 8 | 不使用 |
| 3 | waving | 4 | `swamped`、`hurry`、`poke` |
| 4 | jumping | 5 | `done`、`reset` |
| 5 | failed | 8 | `low`、`empty`、`offline` |
| 6 | waiting | 6 | `waiting` |
| 7 | running | 6 | `running` |
| 8 | review | 6 | `stuck` |

## 自訂狀態

往下加列，再用 `ebbisle` 欄位說明哪一列是哪個狀態。每一項都可省略。

```json
{
  "id": "my-pet",
  "displayName": "我的寵物",
  "description": "一句話介紹",
  "spritesheetPath": "spritesheet.png",
  "ebbisle": {
    "hanging": false,
    "states": {
      "reset": { "row": 9, "frames": 16, "ms": 110 },
      "idle@30": { "row": 11, "ms": [280, 110, 110, 140, 140, 320] }
    }
  }
}
```

- `row`：從 0 開始。超過 8 格就接到下一列，最多 32 格。
- `ms`：每格的毫秒數，20 到 10000。寫一個數字時每格相同，`frames` 省略就是 8 格。
- `狀態@百分比`：最吃緊的額度剩這麼多以下才用。
- `狀態:語言`：介面是這種語言時才用，例如 `waiting:en`。圖裡有字時用得到；可以和百分比一起寫成 `idle@30:en`。
- `hanging`：圖裡已經畫了繩子就設 `true`。否則小島會加一個鞦韆，座板顯示剩餘額度。

左右擺盪由小島負責，圖裡不用畫。

## 食物

滑鼠移到寵物上時會變成食物，點一下就餵牠。沒有另外指定時是魚乾。寵物可以自己帶，寫在 `ebbisle` 裡：

```json
"treat": { "image": "food.png", "eaten": "bone.png", "at": [0.18, 0.21] }
```

- `image`：正方形、透明背景的 PNG 或 WebP，邊長 32 到 1024，4 MB 以內。和 `pet.json` 放在同一個資料夾。顯示的大小是 44×44。
- `eaten`：吃完剩下的樣子，可省略。省略時，餵完那一下變回一般的游標。
- `at`：點擊的位置在圖上的哪裡，左上角是 `[0, 0]`，右下角是 `[1, 1]`。省略就是正中間。

不做寵物也能換：「設定」頁 →「外觀」→「餵食」→「自己的圖」。圖的規格相同；旁邊有 `<檔名>-eaten.png` 或 `.webp` 就一起帶進來。圖會複製到 `%LOCALAPPDATA%\ebbisle\treat`。

## 狀態

同時符合好幾項時，取表格裡較前面的。

| 狀態 | 什麼時候 |
|---|---|
| `poke` | 滑鼠點了牠，或餵了牠 |
| `done` | 工作做完的提醒 |
| `reset` | 剩 20% 以下的額度重新補滿的提醒 |
| `hurry` | 每週額度快重置、還剩很多的提醒 |
| `swamped` | 2 個以上的工作在等你；等超過 1 小時的不算 |
| `waiting` | 1 個工作在等你，或有要核准的事；等超過 1 小時的不算 |
| `busy` | 3 個以上的工作執行中 |
| `running` | 1 或 2 個工作執行中 |
| `stuck` | 執行中，但 30 分鐘沒動靜 |
| `offline` | 讀不到用量，例如 WSL 沒開 |
| `empty` | 額度用完，也沒有其他額度可用 |
| `low` | 最吃緊的額度剩 20% 以下，或剩不到一半又撐不到重置 |
| `sleep` | 1 小時內沒有工作 |
| `idle` | 其他時候 |

額度剩 20%、5% 和用完的提醒出現時，也會演 `low` 或 `empty`。

## 內建的船長

用 `tools/pet/draw.js` 畫的。改完後用瀏覽器開 `tools/pet/index.html` 預覽並下載，再執行 `tools/pet/quantize.py` 縮小圖檔。
