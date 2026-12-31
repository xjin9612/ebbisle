//! 每一頁共用的零件：卡片、列、開關、分段選擇和按鈕。

use super::*;

/// 卡片的圓角 = 小島的圓角 − 留白，兩條弧才同心。
const CARD_ROUND: f32 = ROUND - PAD;
const SWITCH: (f32, f32) = (42.0, 24.0);
/// 按鈕和分段選擇的高度。
pub(super) const CONTROL: f32 = 32.0;
const BUTTON_PAD: f32 = 12.0;
/// 箭頭和它左邊的留白。
const ARROW: f32 = 16.0;
/// 分段選擇的凹槽比選中的那格多出來的邊。
pub(super) const GROOVE: f32 = 2.0;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Look {
    /// 沒有底色，不搶眼。
    Quiet,
    Chosen,
    Button,
    /// 一組按鈕裡最常按的那個。
    Primary,
}

pub(super) type Button = (String, Look, Action);

/// 一列右邊的東西。
pub(super) enum Control {
    /// 整列都能按。
    Switch(bool, Action),
    /// 多選一：文字、是不是現在選的、選了會怎樣。
    Pick(Vec<(String, bool, Action)>),
    Buttons(Vec<Button>),
    State(String, Ink),
    /// 狀態還沒讀到，先占著位置。
    Pending,
    /// 正在做的事，轉圈。
    Busy,
    /// 加上底色的狀態。
    Badge(String, Ink),
}

/// 一列：左邊名稱和說明，右邊狀態或操作。
pub(super) struct Row {
    pub name: String,
    pub detail: String,
    pub control: Control,
    /// 列出的是內容，不是設定的名稱。
    pub bold: bool,
    /// 整列能按時的動作。
    pub action: Option<Action>,
    /// 右邊的按鈕至少多寬，上下幾列才對得齊。
    pub least: f32,
    /// 排在下面的按鈕。
    pub below: Vec<Button>,
    /// 說明寫的是出了什麼問題。
    pub wrong: bool,
    /// 說明還沒讀到，先占著位置。
    pub loading: bool,
}

impl Row {
    pub fn new(name: impl Into<String>, detail: impl Into<String>, control: Control) -> Self {
        Self { name: name.into(), detail: detail.into(), control, bold: false, action: None, least: 0.0, below: Vec::new(), wrong: false, loading: false }
    }

    pub fn item(name: impl Into<String>, detail: impl Into<String>, control: Control) -> Self {
        Self { bold: true, ..Self::new(name, detail, control) }
    }
}

/// Segoe UI 粗體每個字的寬，單位是字級，分成幾級取最寬的；漢字佔滿一格。
fn advance(c: char) -> f32 {
    match c {
        ' ' | '!' | '\'' | ',' | '.' | ':' | ';' | 'I' | 'i' | 'j' | 'l' | '|' | '·' => 0.3,
        '(' | ')' | '-' | '/' | '[' | '\\' | ']' | '`' | 'f' | 'r' | 't' | '{' | '}' | '›' => 0.41,
        '"' | '*' | '?' | 'E' | 'F' | 'J' | 'L' | '_' | 'a' | 'c' | 'e' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' => 0.53,
        'D' | 'G' | 'H' | 'N' | 'O' | 'Q' | 'w' => 0.77,
        '%' | '…' => 0.84,
        '@' | 'M' | 'W' | 'm' => 0.97,
        c if c.is_ascii_lowercase() || c.is_ascii_digit() => 0.6,
        c if c.is_ascii() => 0.7,
        _ => 1.04,
    }
}

/// 估計文字的寬度，寧可多估。
pub fn text_width(text: &str, size: f32) -> f32 {
    text.chars().map(advance).sum::<f32>() * size
}

/// 太長就從後面截短，以…結尾；用在後面還要接數字的名稱。
pub(super) fn shorten(text: &str, size: f32, width: f32) -> String {
    if text_width(text, size) <= width {
        return text.into();
    }
    let mut left = width - text_width("…", size);
    let fits = |c: &char| {
        left -= advance(*c) * size;
        left >= 0.0
    };
    text.chars().take_while(fits).chain(['…']).collect()
}

/// 折成幾行，寬度寧可多估；超過 `most` 行就截短。
pub(super) fn lines(text: &str, size: f32, width: f32, most: usize) -> Vec<String> {
    let (mut done, mut rest) = (Vec::new(), text.trim());
    while text_width(rest, size) > width && done.len() + 1 < most {
        let mut left = width;
        let fits = rest.char_indices().find(|(_, c)| {
            left -= advance(*c) * size;
            left < 0.0
        });
        let end = fits.map_or(rest.len(), |(at, _)| at).max(rest.chars().next().map_or(0, char::len_utf8));
        // 英文在空白換行；漢字哪裡都可以
        let inside_word = |at: usize| rest[..at].ends_with(|c: char| c.is_ascii_graphic()) && rest[at..].starts_with(|c: char| c.is_ascii_graphic());
        let cut = if inside_word(end) { rest[..end].rfind(' ').map_or(end, |at| at + 1) } else { end };
        let (line, more) = rest.split_at(cut);
        done.push(line.trim_end().to_string());
        rest = more.trim_start();
    }
    if !rest.is_empty() {
        done.push(shorten(rest, size, width));
    }
    done
}

pub(super) fn hairline(s: &mut Scene, y: f32) {
    s.items.push(Item::Fill { at: rect(LEFT, y, WIDE, 1.0), radius: 0.0, ink: Ink::Hair });
}

/// 在 `first` 之後畫的東西後面墊一張卡片，回傳下一張的位置。
pub(super) fn backdrop(s: &mut Scene, first: usize, top: f32, bottom: f32) -> f32 {
    s.items.insert(first, Item::Fill { at: rect(PAD, top, INNER, bottom - top), radius: CARD_ROUND, ink: Ink::Card });
    bottom + CARD_GAP
}

/// 相關的幾列放在同一張卡片，中間用細線隔開。
pub(super) fn group(s: &mut Scene, top: f32, rows: Vec<Row>) -> f32 {
    let (first, mut y) = (s.items.len(), top);
    let arrows = rows.iter().any(|row| row.action.is_some());
    for (n, row) in rows.into_iter().enumerate() {
        if n > 0 {
            hairline(s, y);
        }
        y = draw(s, y, row, arrows);
    }
    backdrop(s, first, top, y)
}

/// `arrows`：右邊留位置給箭頭，同一張卡片的標籤才對得齊。
pub(super) fn draw(s: &mut Scene, y: f32, row: Row, arrows: bool) -> f32 {
    let single = row.detail.is_empty() && !row.loading;
    let h = if single { 44.0 } else { 58.0 };
    let (middle, right) = (y + h / 2.0, LEFT + WIDE);
    let mut action = row.action;
    let mut x = right;
    match row.control {
        Control::Switch(on, set) => {
            let (w, h) = SWITCH;
            x -= w;
            s.items.push(Item::Switch { at: rect(x, middle - h / 2.0, w, h), on: if on { 1.0 } else { 0.0 } });
            action = Some(set);
        }
        Control::Pick(choices) => {
            x -= choices.iter().map(|(text, ..)| choice_width(text)).sum::<f32>() + 2.0 * GROOVE;
            segment(s, rect(x, middle - CONTROL / 2.0, right - x, CONTROL), &choices);
        }
        Control::Buttons(buttons) => {
            for one in buttons.iter().rev() {
                let w = button_width(&one.0).max(row.least);
                x -= w;
                button(s, rect(x, middle - CONTROL / 2.0, w, CONTROL), one);
                x -= 8.0;
            }
        }
        Control::State(text, ink) => {
            let w = text_width(&text, 13.0);
            x -= w;
            s.text(rect(x, y + if single { 0.0 } else { 8.0 }, w, if single { h } else { 22.0 }), text, 13.0, false, ink, Align::Right);
        }
        Control::Pending => {
            const WIDTH: f32 = 40.0;
            x -= WIDTH;
            s.skeleton(rect(x, y + if single { h / 2.0 - 6.0 } else { 13.0 }, WIDTH, 12.0));
        }
        Control::Busy => {
            const SPINNER: f32 = 20.0;
            x -= SPINNER;
            s.mark.get_or_insert((rect(x, middle - SPINNER / 2.0, SPINNER, SPINNER), Mark::Busy));
        }
        Control::Badge(text, ink) => {
            if arrows {
                x -= ARROW;
            }
            if action.is_some() {
                s.text(rect(x, y, ARROW, h), "›", 15.0, false, Ink::Dim, Align::Right);
            }
            let w = text_width(&text, 13.0) + 20.0;
            x -= w;
            let at = rect(x, middle - 12.0, w, 24.0);
            s.items.push(Item::Fill { at, radius: 12.0, ink: if ink == Ink::Hot { Ink::HotSoft } else { Ink::Badge } });
            s.text(at, text, 13.0, false, ink, Align::Center);
        }
    }
    if let Some(action) = action {
        s.buttons.push((rect(PAD + 4.0, y + 4.0, INNER - 8.0, h - 8.0), action));
    }
    let (w, size) = (x - LEFT - if x < right { 12.0 } else { 0.0 }, if row.bold { 15.0 } else { 14.0 });
    if single {
        s.text(rect(LEFT, y, w, h), row.name, size, row.bold, Ink::Text, Align::Left);
    } else {
        s.text(rect(LEFT, y + 8.0, w, 22.0), row.name, size, row.bold, Ink::Text, Align::Left);
        if row.loading {
            s.skeleton(rect(LEFT, y + 35.0, 120.0, 10.0));
        }
        s.text(rect(LEFT, y + 30.0, w, 20.0), row.detail, 13.0, false, if row.wrong { Ink::Hot } else { Ink::Dim }, Align::Left);
    }
    if row.below.is_empty() { y + h } else { flow(s, y + h, &row.below) + 12.0 }
}

/// 搜尋框；按了才開始收鍵盤的字。
pub(super) fn search(s: &mut Scene, at: Rect, view: &PortView, hint: String) {
    const CLEAR: f32 = 28.0;
    let (back, ink) = if view.typing { (Ink::Thumb, Ink::OnThumb) } else { (Ink::Groove, Ink::Text) };
    s.items.push(Item::Fill { at, radius: INNER_ROUND, ink: Ink::Groove });
    if view.typing {
        s.items.push(Item::Fill { at: rect(at.x + GROOVE, at.y + GROOVE, at.w - 2.0 * GROOVE, at.h - 2.0 * GROOVE), radius: INNER_ROUND - GROOVE, ink: back });
    }
    let inside = rect(at.x + BUTTON_PAD, at.y, at.w - 2.0 * BUTTON_PAD - if view.query.is_empty() { 0.0 } else { CLEAR - BUTTON_PAD }, at.h);
    let shown = match (view.query.is_empty(), view.typing) {
        (true, false) => hint,
        (_, true) => format!("{}|", tail(&view.query, 13.0, inside.w - 6.0)),
        (false, false) => view.query.clone(),
    };
    s.text(inside, shown, 13.0, false, if view.query.is_empty() && !view.typing { Ink::Dim } else { ink }, Align::Left);
    if !view.query.is_empty() {
        let clear = rect(at.x + at.w - CLEAR, at.y, CLEAR, at.h);
        s.text(clear, "✕", 12.0, false, ink, Align::Center);
        s.buttons.push((clear, Action::ClearSearch));
    }
    s.buttons.push((Rect { w: at.w - if view.query.is_empty() { 0.0 } else { CLEAR }, ..at }, Action::Search));
}

/// 放不下就從前面截掉，正在打的字才看得到。
fn tail(text: &str, size: f32, width: f32) -> &str {
    let cut = text.char_indices().map(|(at, _)| at).find(|at| text_width(&text[*at..], size) <= width);
    cut.map_or("", |at| &text[at..])
}

/// 還沒讀到的幾列。
pub(super) fn placeholder(s: &mut Scene, top: f32, rows: usize) -> f32 {
    const ROW: f32 = 58.0;
    const BUTTON: f32 = 64.0;
    let first = s.items.len();
    for n in 0..rows {
        let y = top + n as f32 * ROW;
        if n > 0 {
            hairline(s, y);
        }
        // 長短不一，才不像畫壞的格線
        s.skeleton(rect(LEFT, y + 13.0, [130.0, 96.0, 150.0][n % 3], 12.0));
        s.skeleton(rect(LEFT, y + 34.0, [220.0, 180.0, 200.0][n % 3], 10.0));
        s.skeleton(rect(LEFT + WIDE - BUTTON, y + 17.0, BUTTON, 24.0));
    }
    backdrop(s, first, top, top + rows as f32 * ROW)
}

fn choice_width(text: &str) -> f32 {
    text_width(text, 13.0) + 20.0
}

/// 選項排成一條需要多寬。
pub(super) fn segment_width(choices: &[(String, bool, Action)]) -> f32 {
    choices.iter().map(|(text, ..)| choice_width(text)).sum::<f32>() + 2.0 * GROOVE
}

/// 凹槽裡的選項，選中的那格浮起來。`at` 比需要的寬時平均分配。
pub(super) fn segment(s: &mut Scene, at: Rect, choices: &[(String, bool, Action)]) {
    s.items.push(Item::Fill { at, radius: INNER_ROUND, ink: Ink::Groove });
    let spare = (at.w - segment_width(choices)) / choices.len().max(1) as f32;
    let mut x = at.x + GROOVE;
    for (text, chosen, action) in choices {
        let cell = rect(x, at.y + GROOVE, choice_width(text) + spare, at.h - 2.0 * GROOVE);
        if *chosen {
            s.items.push(Item::Fill { at: cell, radius: INNER_ROUND - GROOVE, ink: Ink::Thumb });
        }
        s.text(cell, text, 13.0, *chosen, if *chosen { Ink::OnThumb } else { Ink::Dim }, Align::Center);
        s.buttons.push((cell, action.clone()));
        x += cell.w;
    }
}

pub(super) fn button_width(text: &str) -> f32 {
    text_width(text, 13.0) + 2.0 * BUTTON_PAD
}

pub(super) fn button(s: &mut Scene, at: Rect, (text, look, action): &Button) {
    let (back, ink) = match look {
        Look::Quiet => (None, Ink::Text),
        Look::Chosen => (Some(Ink::Primary), Ink::OnPrimary),
        Look::Button => (Some(Ink::Button), Ink::Text),
        Look::Primary => (Some(Ink::Primary), Ink::OnPrimary),
    };
    if let Some(ink) = back {
        s.items.push(Item::Fill { at, radius: INNER_ROUND, ink });
    }
    let size = if at.h > CONTROL { 14.0 } else { 13.0 };
    s.text(at, text, size, back == Some(Ink::Primary), ink, Align::Center);
    s.buttons.push((at, action.clone()));
}

/// 由左往右排按鈕，放不下就換行。
pub(super) fn flow(s: &mut Scene, mut y: f32, buttons: &[Button]) -> f32 {
    let mut x = LEFT;
    for one in buttons {
        let w = button_width(&one.0).min(WIDE);
        if x + w > LEFT + WIDE {
            (x, y) = (LEFT, y + CONTROL + 8.0);
        }
        button(s, rect(x, y, w, CONTROL), one);
        x += w + 8.0;
    }
    y + CONTROL
}
