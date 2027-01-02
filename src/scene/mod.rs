//! 小島的版面。只算出要畫什麼，不管用什麼畫；單位是 96 DPI 的像素。

use crate::accounts::{Account, TOOLS};
use crate::alerts::{About, Alert};
use crate::approvals::{Choice, Picks, Stage};
use crate::checkup::Checkup;
use crate::clock::{Clock, long_weekday, short_weekday, span};
use crate::i18n;
use crate::launch::{Launchpad, Start};
use crate::motion::{Lift, PRESETS};
use crate::place::{MAIN, MOUSE, Screen, Side};
use crate::quiet::Time;
use crate::sessions::{Sessions, State};
use crate::settings::Updates;
use crate::settings::{Pill, Rest, Settings, Theme, Treat};
use crate::setup::Setup;
use crate::setup::VERSION;
use crate::system::{Port, System, Wsl, gigabytes};
use crate::update::Update;
use crate::usage::{Activity, Outlook, Pool, Snapshot, Trend, TrendRow, Window};
use std::collections::BTreeMap;

mod approval;
mod checkup;
mod help;
mod parts;

pub use help::{TOPICS, Topic};
pub use parts::text_width;
use parts::{CONTROL, Control, GROOVE, Look, Row, backdrop, button, button_width, flow, group, hairline, segment, segment_width, shorten};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Text,
    Dim,
    Hot,
    Track,
    /// 趨勢圖裡今天以外的日子。
    Soft,
    /// 熱力圖的深淺，0 是沒有、4 最深。
    Heat(u8),
    /// 選了一塊時，熱力圖其他的格子。
    Faint(u8),
    /// 修改內容裡新增和刪除的行。
    Added,
    Removed,
    /// 選中的分頁的底色，和上面的字。
    Chosen,
    OnChosen,
    /// 每一塊內容的底色，和裡面的分隔線。
    Card,
    Hair,
    /// 分段選擇的凹槽、選中的那格，和上面的字。
    Groove,
    Thumb,
    OnThumb,
    /// 主要按鈕和打開的開關，和上面的字。
    Primary,
    OnPrimary,
    /// 關著的開關，和上面的圓鈕。
    Off,
    Knob,
    /// 狀態標籤的底色：一般的，和要注意的。
    Badge,
    HotSoft,
    /// 按鈕的底色。
    Button,
    /// 按鈕和分段選擇的框線。
    Edge,
    /// 指令和檔案內容的底色。
    Well,
    /// 還沒讀到的內容先占的位置；畫的人會讓光從上面掃過去。
    Skeleton,
    /// 小島的底色。
    Glass,
}

impl Ink {
    /// 要描框線的底色：和卡片太接近，不描就看不出能按。
    pub fn has_edge(self) -> bool {
        matches!(self, Self::Button | Self::Groove)
    }
}

impl Theme {
    /// 顏色（0xRRGGBB）和不透明度。
    pub fn ink(self, ink: Ink) -> (u32, f32) {
        let light = matches!(self, Theme::Light | Theme::Liquid);
        if self == Theme::Liquid {
            // 墨晶色的字和膠囊，配明亮的玻璃
            match ink {
                Ink::Text => return (0x111827, 1.0),
                Ink::Dim => return (0x36445C, 1.0),
                Ink::Hot => return (0x7C2D12, 1.0),
                Ink::Track => return (0x161B33, 0.13),
                Ink::Chosen | Ink::Primary => return (0x1C2542, 1.0),
                Ink::OnChosen | Ink::OnPrimary => return (0xF5F9FF, 1.0),
                Ink::Button => return (0xFFFFFF, 0.72),
                Ink::Card => return (0xFFFFFF, 0.36),
                Ink::Glass => return (0xEDF4FE, 0.74),
                _ => {}
            }
        }
        let text = self.ink_of_text();
        match ink {
            // 主分頁要比下面的次分頁明顯
            Ink::Chosen if light => self.ink(Ink::Primary),
            Ink::OnChosen if light => self.ink(Ink::OnPrimary),
            Ink::Text | Ink::OnChosen | Ink::OnThumb | Ink::Primary => (text, 1.0),
            Ink::Dim => (if light { 0x47595D } else { 0xC2D1D2 }, 1.0),
            Ink::Hot => (if light { 0x8C3509 } else { 0xFFBF90 }, 1.0),
            Ink::HotSoft => (self.ink(Ink::Hot).0, if light { 0.12 } else { 0.14 }),
            Ink::Badge => (text, 0.08),
            Ink::Track => (if light { text } else { 0xFFFFFF }, 0.17),
            Ink::Soft => (text, 0.55),
            Ink::Heat(level) => (text, [0.07, 0.25, 0.45, 0.7, 1.0][usize::from(level.min(4))]),
            Ink::Faint(level) => (text, self.ink(Ink::Heat(level)).1 * 0.3),
            Ink::Added => (if light { 0x0A5228 } else { 0x9BE5B1 }, 1.0),
            Ink::Removed => (if light { 0x86170E } else { 0xFFABA0 }, 1.0),
            Ink::Chosen | Ink::Skeleton => self.ink(Ink::Track),
            Ink::Button => (text, if light { 0.1 } else { 0.14 }),
            // 純黑沒有透出來的背景，卡片要再亮一點才分得出邊界
            Ink::Card if self == Theme::Black => (0xFFFFFF, 0.1),
            Ink::Card => (0xFFFFFF, if light { 0.55 } else { 0.06 }),
            Ink::Hair => (text, 0.1),
            Ink::Edge => (text, if light { 0.38 } else { 0.32 }),
            Ink::Thumb => (0xFFFFFF, if light { 1.0 } else { 0.22 }),
            // 純黑不能再壓暗，改成亮一點
            Ink::Groove if self == Theme::Black => (text, 0.09),
            // 凹下去的地方：淺色加深一點，深色壓暗
            Ink::Groove | Ink::Well => (if light { text } else { 0x000000 }, if light { 0.07 } else { 0.28 }),
            Ink::OnPrimary => (self.ink(Ink::Glass).0, 1.0),
            Ink::Off => (text, 0.25),
            Ink::Knob => (if light { 0xFFFFFF } else { text }, 1.0),
            Ink::Glass => match self {
                Theme::Dark => (0x0D1B1F, 0.92),
                Theme::Light | Theme::Liquid => (0xF4F8F7, 0.88),
                Theme::Black => (0x000000, 1.0),
            },
        }
    }

    fn ink_of_text(self) -> u32 {
        match self {
            Theme::Dark | Theme::Black => 0xF3F8F7,
            Theme::Light => 0x122A30,
            Theme::Liquid => 0x111827,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Text {
        at: Rect,
        text: String,
        size: f32,
        bold: bool,
        ink: Ink,
        align: Align,
    },
    /// 一行等寬字，用來顯示指令；字寬固定，才算得出要在哪裡換行。
    Code {
        at: Rect,
        text: String,
        size: f32,
        ink: Ink,
    },
    Fill {
        at: Rect,
        radius: f32,
        ink: Ink,
    },
    /// 開關；`on` 從 0（關）到 1（開），中間是正在動。
    Switch {
        at: Rect,
        on: f32,
    },
    /// 進度條，從左邊填到 `part`（0 到 1）。
    Bar {
        at: Rect,
        part: f32,
        ink: Ink,
    },
    /// 圓環，從頂端順時針填到 `part`（0 到 1）。
    Ring {
        at: Rect,
        width: f32,
        part: f32,
        ink: Ink,
    },
}

impl Item {
    pub fn at(&self) -> Rect {
        let (Item::Text { at, .. } | Item::Code { at, .. } | Item::Fill { at, .. } | Item::Switch { at, .. } | Item::Bar { at, .. } | Item::Ring { at, .. }) =
            self;
        *at
    }

    pub(crate) fn at_mut(&mut self) -> &mut Rect {
        let (Item::Text { at, .. } | Item::Code { at, .. } | Item::Fill { at, .. } | Item::Switch { at, .. } | Item::Bar { at, .. } | Item::Ring { at, .. }) =
            self;
        at
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub items: Vec<Item>,
    /// 能點的地方，和點了會怎樣。
    pub buttons: Vec<(Rect, Action)>,
    /// 倒數線；長短由畫的人用動畫處理。
    pub timer: Option<(Rect, Countdown)>,
    /// 能捲動的文字：哪一塊、最多捲到第幾行。
    pub scrolls: Vec<(Rect, String, usize)>,
    /// 熱力圖的範圍和天數。
    pub grid: Option<(Rect, usize)>,
    /// 捲動時看得到的範圍；從第幾個 `items` 開始要裁掉範圍外的部分。
    pub clip: Option<(Rect, usize)>,
    /// 螢幕放不下、要捲動才看得到的高度。
    pub overflow: f32,
    /// 選中的分頁。換頁時會滑過去，所以不畫在 `items` 裡。
    pub tab: Option<Rect>,
    /// 載入圈或勾，由畫的人用動畫處理。
    pub mark: Option<(Rect, Mark)>,
    /// 後面還疊著幾則提醒。
    pub behind: usize,
    /// 上面這麼高的地方換頁時不動。
    pub fixed: f32,
    /// 出了什麼問題的那一行，剛發生時會晃一下。
    pub complaint: Option<Rect>,
    /// 正在縮放或晃動的地方，由 `motion` 算出來。
    pub lifts: Vec<Lift>,
    /// 每個 `items` 的不透明度；空的就是全部不透明。
    pub alphas: Vec<f32>,
    /// 下面多留多少地方給正在消失的內容。
    pub room: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Busy,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Countdown {
    /// 提醒還會顯示多久。
    Toast,
    /// 還有多久送出答案。
    Hold,
}

/// 熱力圖的一格：第幾天、幾點。
pub type Cell = (usize, usize);

/// 滑鼠操作留下的暫時狀態，不存檔。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touch {
    /// 每一塊文字捲到第幾行。
    pub scrolled: BTreeMap<String, usize>,
    /// 按過答案的詢問。
    pub answers: BTreeMap<String, Stage>,
    /// 再幾秒送出正在倒數的那個。
    pub hold: u32,
    /// 選到一半的答案。
    pub picks: BTreeMap<String, Picks>,
    /// 滑鼠所在的那一格。
    pub cell: Option<Cell>,
    /// 拖出來的範圍：起點和終點。
    pub block: Option<(Cell, Cell)>,
    /// 趨勢頁看 30 天，不是 7 天。
    pub month: bool,
    /// 整頁往下捲了多少。
    pub page: f32,
    pub section: Section,
    /// 正在看設定檔的哪一頁說明。
    pub help: Option<Topic>,
    /// 正在看檢查結果。
    pub check: bool,
    /// 剛按了複製，有沒有成功。
    pub copied: Option<bool>,
    pub ports: PortView,
}

impl Touch {
    /// 面板上蓋著說明或檢查結果。
    pub fn covered(&self) -> bool {
        self.help.is_some() || self.check
    }
}

/// 連接埠的清單怎麼看。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortView {
    /// 全部列出來。
    pub all: bool,
    pub query: String,
    /// 搜尋框正在收鍵盤的字。
    pub typing: bool,
}

impl PortView {
    /// 打進或貼上的字。
    pub fn add(&mut self, text: &str) {
        const LONGEST: usize = 40;
        let room = LONGEST.saturating_sub(self.query.chars().count());
        self.query.extend(text.chars().filter(|key| !key.is_control()).take(room));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Dismiss,
    Open(Page),
    /// 換到設定頁的這一組。
    Section(Section),
    /// 趨勢頁看 30 天，或 7 天。
    Month(bool),
    /// 切到這個工作的終端機分頁。
    Jump(String),
    /// 回答一個權限詢問。
    Answer(String, Choice),
    /// 選或取消這個詢問的第幾題的第幾個。
    Pick(String, usize, usize),
    /// 取消還沒送出的答案。
    Undo(String),
    /// 換成這份設定。
    Set(Box<Settings>),
    /// 開機啟動不在設定檔裡，要改 Windows 的登錄。
    Autostart(bool),
    ImportPet,
    OpenPets,
    AddAccount(&'static str),
    RemoveAccount(Account),
    TestNotify,
    OpenLog,
    /// 打開或關掉勿擾。
    Quiet(bool),
    EditSettings,
    /// 打開設定檔的說明，或關掉。
    Help(Option<Topic>),
    /// 檢查哪裡沒設定好，或關掉結果。
    Check(bool),
    Copy(String),
    /// 選一張圖當食物。
    PickTreat,
    Export,
    Import,
    Reset,
    /// 開始在搜尋框打字。
    Search,
    ClearSearch,
    /// 全部的連接埠，或只列前幾行。
    AllPorts(bool),
    /// 立刻重查用量。
    Refresh,
    /// 把收集器裝進 WSL，或更新它。
    Install,
    /// 安裝的結果看過了。
    Installed,
    CheckUpdate,
    /// 換成新版。
    Update,
    /// 打開新版的說明。
    OpenRelease,
    /// 開新的終端機分頁啟動 AI。
    Start(Start),
    /// 執行第幾個自訂捷徑。
    Shortcut(usize),
    /// 收起來，要從系統匣或再執行一次程式才會回來。
    Hide,
    Quit,
    /// 移除 ebbisle。
    Uninstall,
}

impl Action {
    /// 按錯了再按一次就好。其他的要真的點在按鈕上才算。
    fn is_harmless(&self) -> bool {
        matches!(
            self,
            Self::Open(_) | Self::Section(_) | Self::Set(_) | Self::Refresh | Self::Help(Some(_)) | Self::Check(true) | Self::Search | Self::AllPorts(_)
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Page {
    #[default]
    Usage,
    Work,
    Launch,
    Trend,
    Activity,
    System,
    Settings,
}

/// 設定頁的分組。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Section {
    #[default]
    General,
    Look,
    Alerts,
    Accounts,
}

/// 哪些東西正在讀。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub usage: bool,
    pub accounts: bool,
    pub projects: bool,
}

impl Data {
    /// 正在安裝收集器或更新小島，這時不能移除。
    pub fn is_changing(&self) -> bool {
        self.setup == Setup::Working || matches!(self.update, Update::Working(_))
    }
}

/// 小島要顯示的全部資料。
#[derive(Clone, Debug, Default)]
pub struct Data {
    pub usage: Snapshot,
    /// 用量來源的狀況，例如 WSL 沒開。
    pub notice: Option<String>,
    pub setup: Setup,
    pub checkup: Checkup,
    pub update: Update,
    /// 使用者按了「檢查新版」：查詢中，或查到什麼。
    pub looked: Option<String>,
    /// 按了「開啟日誌」，還在等 WSL 的紀錄。
    pub opening_log: bool,
    /// 正在移除。
    pub removing: bool,
    pub sessions: Sessions,
    pub system: System,
    pub settings: Settings,
    /// 現在勿擾：手動打開的，或到了每天的時段。
    pub quiet: bool,
    /// 設定檔哪裡寫錯了；修好之前不寫進去。
    pub broken: Option<String>,
    pub accounts: Vec<Account>,
    /// 能選的寵物：id 和名稱。
    pub pets: Vec<(String, String)>,
    /// 接著的螢幕，從左到右。
    pub screens: Vec<Screen>,
    /// 有沒有自己選的食物圖。
    pub own_treat: bool,
    pub autostart: bool,
    /// 帳號讀不到的原因。
    pub accounts_notice: Option<String>,
    /// 帳號、專案、第一次的用量正在讀，還沒有東西可以顯示。
    pub reading: Reading,
    /// 使用者按了重查，還沒有結果。
    pub refreshing: bool,
    /// 重查到現在幾秒了。
    pub waited: u64,
    /// 重查剛有結果，查到了。
    pub refreshed: bool,
    pub launchpad: Launchpad,
    /// 專案讀不到的原因。
    pub launch_notice: Option<String>,
    /// 正在執行的捷徑的名稱。
    pub running: Vec<String>,
    pub touch: Touch,
    /// 排在目前這則後面的提醒有幾則。
    pub waiting_toasts: usize,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

pub const PANEL_W: f32 = 540.0;
/// 小島的邊到卡片，和卡片的邊到內容。
const PAD: f32 = 16.0;
const CARD_PAD: f32 = 16.0;
/// 卡片之間。
const CARD_GAP: f32 = 8.0;
/// 卡片裡的兩欄之間。
const GAP: f32 = 24.0;
/// 小島的圓角。
const ROUND: f32 = 28.0;
/// 按鈕和內嵌底色的圓角。
const INNER_ROUND: f32 = 8.0;
/// 提醒的邊到內容；裡面的圓角 = 外圓角 − 留白。
const TOAST_PAD: f32 = ROUND - INNER_ROUND;
/// 收合時的樣子用的留白。
const PILL_PAD: f32 = 16.0;
const PILL_GAP: f32 = 16.0;
/// 卡片的寬。
const INNER: f32 = PANEL_W - 2.0 * PAD;
/// 文字的左緣和寬；標題和卡片裡的文字對齊同一條線。
const LEFT: f32 = PAD + CARD_PAD;
const WIDE: f32 = PANEL_W - 2.0 * LEFT;
/// 選單和設定頁共用的選項。
pub const THEMES: [(Theme, &str); 4] =
    [(Theme::Dark, mark!("深色玻璃")), (Theme::Light, mark!("淺色玻璃")), (Theme::Liquid, mark!("液態玻璃")), (Theme::Black, mark!("純黑"))];
pub const PILLS: [(Pill, &str); 3] = [(Pill::Tightest, mark!("最快用完")), (Pill::All, mark!("全部顯示")), (Pill::Clock, mark!("只有時間"))];
pub const RESTS: [(Rest, &str); 2] = [(Rest::Line, mark!("縮成細線")), (Rest::Pill, mark!("維持原樣"))];

const PAGES: [(Page, &str); 7] = [
    (Page::Usage, mark!("用量")),
    (Page::Work, mark!("工作")),
    (Page::Launch, mark!("開工")),
    (Page::Trend, mark!("趨勢")),
    (Page::Activity, mark!("時段")),
    (Page::System, mark!("系統")),
    (Page::Settings, mark!("設定")),
];
/// 分頁列，和下方標題、沒有標題時第一張卡片的位置。
const TABS: Rect = rect(PAD, 12.0, INNER, 36.0);
const TOP: f32 = 64.0;
const FIRST: f32 = 60.0;
/// 設定頁分組的高度。
const SECTIONS: f32 = 36.0;
/// 熱力圖格子的間隔。
const CELL_GAP: f32 = 2.0;
const PORTS_PER_LINE: usize = 3;
const PORT_LINES: usize = 5;
const PORT_LINE: f32 = 24.0;

const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Scene {
    fn new(w: f32, h: f32, radius: f32) -> Self {
        Self { w, h, radius, ..Default::default() }
    }

    fn text(&mut self, at: Rect, text: impl Into<String>, size: f32, bold: bool, ink: Ink, align: Align) {
        self.items.push(Item::Text { at, text: text.into(), size, bold, ink, align });
    }

    /// 還沒讀到的內容。
    fn skeleton(&mut self, at: Rect) {
        self.items.push(Item::Fill { at, radius: (at.h / 2.0).min(4.0), ink: Ink::Skeleton });
    }

    fn bar(&mut self, at: Rect, percent: f64, ink: Ink) {
        self.items.push(Item::Bar { at, part: percent as f32 / 100.0, ink });
    }
}

/// 按鈕接得住滑鼠的範圍，比看到的大一點。分頁一直到螢幕最上緣：滑鼠往上甩會停在那裡。
fn reach(at: Rect) -> Rect {
    const AROUND: f32 = 8.0;
    let top = if at.y == TABS.y { 0.0 } else { at.y - AROUND };
    rect(at.x - GROOVE, top, at.w + 2.0 * GROOVE, at.y + at.h + AROUND - top)
}

/// 進度條填滿的部分；空的就沒有。
pub fn filled(at: Rect, part: f32) -> Option<Rect> {
    (part > 0.0).then(|| Rect { w: (at.w * part).clamp(at.h, at.w), ..at })
}

/// 開關的圓鈕。
pub fn knob(at: Rect, on: f32) -> Rect {
    const EDGE: f32 = 3.0;
    let size = at.h - 2.0 * EDGE;
    rect(at.x + EDGE + (at.w - 2.0 * EDGE - size) * on, at.y + EDGE, size, size)
}

impl Scene {
    /// 由上往下切成幾條，各自進場：不動的部分、標題、每張卡片。
    pub fn bands(&self) -> Vec<(f32, f32)> {
        let mut cuts = vec![0.0, self.fixed];
        cuts.extend(self.items.iter().filter_map(|item| if let Item::Fill { at, ink: Ink::Card, .. } = item { Some(at.y) } else { None }));
        cuts.retain(|y| *y == 0.0 || (*y >= self.fixed && *y < self.h));
        cuts.sort_by(f32::total_cmp);
        cuts.dedup();
        let ends = cuts.iter().skip(1).copied().chain([self.h]).collect::<Vec<_>>();
        cuts.into_iter().zip(ends).collect()
    }

    /// 滑鼠在哪個按鈕上。整片都能按的不算，那只是「按別處就關掉」。
    pub fn button(&self, x: f32, y: f32) -> Option<&(Rect, Action)> {
        let exact = self.buttons.iter().find(|(at, action)| at.contains(x, y) && *action != Action::Dismiss);
        exact.or_else(|| self.buttons.iter().find(|(at, action)| action.is_harmless() && reach(*at).contains(x, y)))
    }

    /// 這個按鈕是不是實色的；疊上去的顏色要反過來才看得出來。
    pub fn is_solid(&self, button: Rect) -> bool {
        self.items.iter().any(|item| matches!(item, Item::Fill { at, ink: Ink::Primary, .. } if *at == button))
    }

    /// 離這個位置最近的熱力圖格子，和它的範圍。
    /// 從 `before` 變過來時，答案的按鈕有沒有換位置，或換成別的答案；正要按的人會按錯。
    /// 在空的地方多出來的不算，例如選好之後的「送出」。
    pub fn moves_answers(&self, before: &Scene) -> bool {
        let answers = |s: &Scene| s.buttons.iter().filter(|(_, a)| matches!(a, Action::Answer(..) | Action::Pick(..))).cloned().collect::<Vec<_>>();
        let apart = |a: &Rect, b: &Rect| a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
        let old = answers(before);
        answers(self).iter().any(|(at, action)| old.iter().any(|(was, other)| if action == other { at != was } else { !apart(at, was) }))
    }

    pub fn cell(&self, x: f32, y: f32) -> Option<(Cell, Rect)> {
        let (at, days) = self.grid?;
        let (w, h) = (at.w / 24.0, at.h / days as f32);
        let (hour, day) = ((((x - at.x) / w).max(0.0) as usize).min(23), (((y - at.y) / h).max(0.0) as usize).min(days - 1));
        Some(((day, hour), rect(at.x + hour as f32 * w, at.y + day as f32 * h, w - CELL_GAP, h - CELL_GAP)))
    }
}

/// 沒動作時的細線，長度是最吃緊那項的剩餘量。
pub fn line(data: &Data, now: i64) -> Scene {
    let mut s = Scene::new(150.0, 9.0, 6.0);
    let at = rect(12.0, 3.0, 126.0, 3.0);
    match data.usage.tightest(now) {
        // 快用完時至少留一小段，才看得到是橘色
        Some((p, w)) if w.is_tight(w.read_at(p).unwrap_or(now), now) => s.bar(at, w.remaining().unwrap_or(0.0).max(5.0), Ink::Hot),
        Some((_, w)) => s.bar(at, w.remaining().unwrap_or(0.0), Ink::Text),
        None => s.bar(at, 0.0, Ink::Text),
    }
    s
}

/// 收合著、但有人在等時的樣子。
pub fn waiting(sessions: &Sessions, now: i64) -> Scene {
    let asked = sessions.approvals.listed(now);
    let urgent: Vec<_> = sessions.listed(now).into_iter().filter(|(key, s)| s.is_urgent(now) && !sessions.asks(key, now)).map(|(_, s)| s).collect();
    let name = asked.first().map(|(_, one)| sessions.name_of(one)).or(urgent.first().map(|s| s.label())).filter(|name| !name.is_empty());
    let n = asked.len() + urgent.len();
    let approve = urgent.is_empty() && asked.iter().all(|(_, one)| one.questions.is_empty());
    const WIDEST: f32 = 300.0;
    // 太長時截短名稱，後面的「在等你…」要看得到
    let tail = if approve { t!("{name} 在等你核准", name = "") } else { t!("{name} 在等你回覆", name = "") };
    let name = name.map(|name| shorten(name, 14.0, WIDEST - text_width(&tail, 14.0)));
    let text = match (name.filter(|_| n == 1), approve) {
        (Some(name), true) => t!("{name} 在等你核准", name = name),
        (Some(name), false) => t!("{name} 在等你回覆", name = name),
        (None, true) => t!("{n} 個在等你核准", n = n),
        (None, false) => t!("{n} 個在等你回覆", n = n),
    };
    let w = text_width(&text, 14.0).min(WIDEST);
    let mut s = Scene::new(PILL_PAD + 16.0 + w + PILL_PAD, 34.0, 16.0);
    s.items.push(Item::Fill { at: rect(PILL_PAD, 13.0, 8.0, 8.0), radius: 4.0, ink: Ink::Hot });
    s.text(rect(PILL_PAD + 16.0, 0.0, w, 34.0), text, 14.0, true, Ink::Text, Align::Left);
    s
}

/// 平時的小島。
pub fn pill(data: &Data, kind: Pill, clock: &Clock) -> Scene {
    match kind {
        Pill::Tightest => tightest(&data.usage, clock),
        Pill::All => all(&data.usage, clock.now),
        Pill::Clock => {
            let (time, day) = (clock.when(clock.now), clock.today());
            let (time_w, day_w) = (text_width(&time, 14.0) + PILL_GAP, text_width(&day, 14.0));
            let mut s = Scene::new(2.0 * PILL_PAD + time_w + day_w, 40.0, 18.0);
            s.text(rect(PILL_PAD, 0.0, time_w, 40.0), time, 14.0, true, Ink::Text, Align::Left);
            s.text(rect(PILL_PAD + time_w, 0.0, day_w, 40.0), day, 14.0, false, Ink::Dim, Align::Right);
            s
        }
    }
}

/// 每一家剩最少的那項。
fn all(usage: &Snapshot, now: i64) -> Scene {
    const RING: f32 = 22.0;
    const SHOWN: usize = 5;
    const WIDEST: f32 = 540.0 - 2.0 * PILL_PAD;
    let mut lowest: Vec<_> = usage
        .providers
        .iter()
        .filter_map(|p| {
            let w = p
                .windows
                .iter()
                .filter(|w| w.used_percent.is_some() && w.model.is_none())
                .max_by(|a, b| a.used_percent.partial_cmp(&b.used_percent).unwrap())?;
            // 預設的帳號名稱太長就用代號，例如 Antigravity 顯示成 agy；其他帳號的代號看不出是誰，照樣用名稱
            let short = TOOLS.iter().any(|(id, name)| (*id, *name) == (p.id.as_str(), p.name.as_str()) && name.len() > 8);
            Some((if short { &p.id } else { &p.name }, w.remaining()?, w.is_tight(w.read_at(p).unwrap_or(now), now)))
        })
        .collect();
    if lowest.is_empty() {
        return empty_pill();
    }
    let more = if lowest.len() > SHOWN { format!("+{}", lowest.len() - SHOWN) } else { String::new() };
    lowest.truncate(SHOWN);
    let last = if more.is_empty() { 0.0 } else { PILL_GAP + text_width(&more, 14.0) };
    // 放不下就截短名稱，百分比一定看得到
    let each = (WIDEST - last - PILL_GAP * (lowest.len() - 1) as f32) / lowest.len() as f32 - RING - text_width(" 100%", 14.0);
    let whole: f32 = lowest.iter().map(|(name, ..)| text_width(name, 14.0)).sum();
    let limit = if whole <= each * lowest.len() as f32 { f32::MAX } else { each };
    let mut s = Scene::new(0.0, 40.0, 18.0);
    let mut x = PILL_PAD;
    for (name, left, tight) in lowest {
        let text = format!("{} {left:.0}%", shorten(name, 14.0, limit));
        let (w, ink) = (text_width(&text, 14.0), if tight { Ink::Hot } else { Ink::Text });
        s.items.push(Item::Ring { at: rect(x, 12.0, 16.0, 16.0), width: 3.0, part: left as f32 / 100.0, ink });
        s.text(rect(x + RING, 0.0, w, 40.0), text, 14.0, false, ink, Align::Left);
        x += RING + w + PILL_GAP;
    }
    if !more.is_empty() {
        let w = text_width(&more, 14.0);
        s.text(rect(x, 0.0, w, 40.0), more, 14.0, false, Ink::Dim, Align::Left);
        x += w + PILL_GAP;
    }
    s.w = x - PILL_GAP + PILL_PAD;
    s
}

fn empty_pill() -> Scene {
    let mut s = Scene::new(260.0, 40.0, 18.0);
    s.text(rect(PILL_PAD, 0.0, 228.0, 40.0), t!("還沒有用量資料"), 14.0, false, Ink::Dim, Align::Center);
    s
}

/// 最吃緊的一家。
fn tightest(usage: &Snapshot, clock: &Clock) -> Scene {
    let Some((p, w)) = usage.tightest(clock.now) else { return empty_pill() };
    let as_of = w.read_at(p).unwrap_or(clock.now);
    let left = w.remaining().unwrap_or(0.0);
    let ink = if w.is_tight(as_of, clock.now) { Ink::Hot } else { Ink::Text };
    let name = t!("{name} 剩 {left}%", name = shorten(&p.name, 14.0, 180.0), left = format!("{left:.0}"));
    let right = match (w.outlook(as_of, clock.now), w.resets_at) {
        (Outlook::RunsOut(t), _) => t!("約 {when} 用完", when = clock.when(t)),
        (_, Some(t)) => t!("{when} 重置", when = clock.when(t)),
        _ => String::new(),
    };
    let gap = if right.is_empty() { 0.0 } else { PILL_GAP };
    let (name_w, right_w) = (text_width(&name, 14.0) + gap, text_width(&right, 13.0));
    let mut s = Scene::new(40.0 + name_w + right_w + PILL_PAD, 40.0, 18.0);
    s.items.push(Item::Ring { at: rect(PILL_PAD, 12.0, 16.0, 16.0), width: 3.0, part: left as f32 / 100.0, ink });
    s.text(rect(40.0, 0.0, name_w, 40.0), name, 14.0, true, ink, Align::Left);
    s.text(rect(40.0 + name_w, 0.0, right_w, 40.0), right, 13.0, false, Ink::Dim, Align::Right);
    s
}

/// 選項比這個多，提醒裡就不列，到工作頁選。
const MOST_OPTIONS: usize = 8;

/// `max_height`：螢幕放得下多高。提醒不能捲，按鈕會超出去的就改到工作頁回答。
pub fn toast(alert: &Alert, data: &Data, now: i64, max_height: f32) -> Scene {
    let sessions = &data.sessions;
    if let Some(About::Approval(id)) = &alert.about
        && let Some(one) = sessions.approvals.requests.get(id)
        && one.questions.iter().map(|asked| asked.options.len()).sum::<usize>() <= MOST_OPTIONS
    {
        let mut s = Scene::new(PANEL_W, 0.0, ROUND);
        s.h = approval::card(&mut s, (TOAST_PAD, 0.0), (id, one), data, now, 10) + TOAST_PAD - PAD;
        if s.h <= max_height {
            s.timer.get_or_insert((rect(ROUND, s.h - 7.0, s.w - 2.0 * ROUND, 2.0), Countdown::Toast));
            s.buttons.push((rect(0.0, 0.0, s.w, s.h), Action::Dismiss));
            s.behind = data.waiting_toasts;
            return s;
        }
    }
    if let Some(About::Missed(list)) = &alert.about {
        return missed(&alert.title, list, data.waiting_toasts);
    }
    const ANSWER: (f32, f32) = (84.0, 36.0);
    let mut s = Scene::new(440.0, 76.0, ROUND);
    let w = s.w - 2.0 * TOAST_PAD - ANSWER.0 - 12.0;
    // 只有一行時和按鈕對齊
    let top = if alert.body.is_empty() { 26.0 } else { 14.0 };
    s.text(rect(TOAST_PAD, top, w, 24.0), &alert.title, 15.0, true, Ink::Text, Align::Left);
    s.text(rect(TOAST_PAD, 40.0, w, 20.0), &alert.body, 13.0, false, Ink::Dim, Align::Left);
    let at = rect(s.w - TOAST_PAD - ANSWER.0, TOAST_PAD, ANSWER.0, ANSWER.1);
    let answer = match &alert.about {
        Some(About::Session(key, _)) if sessions.can_jump(key) => (t!("切過去"), Look::Primary, Action::Jump(key.clone())),
        Some(About::Usage) => (t!("去看看"), Look::Primary, Action::Open(Page::Usage)),
        Some(About::Approval(_)) => (t!("去回答"), Look::Primary, Action::Open(Page::Work)),
        _ => (t!("知道了"), Look::Button, Action::Dismiss),
    };
    button(&mut s, at, &answer);
    s.timer = Some((rect(ROUND, s.h - 7.0, s.w - 2.0 * ROUND, 2.0), Countdown::Toast));
    s.behind = data.waiting_toasts;
    // 按其他地方就是知道了
    s.buttons.push((rect(0.0, 0.0, s.w, s.h), Action::Dismiss));
    s
}

/// 勿擾結束或叫回小島後，一次列出錯過的。
fn missed(title: &str, list: &[(String, String)], behind: usize) -> Scene {
    const SHOWN: usize = 6;
    const LINE: f32 = 24.0;
    let mut s = Scene::new(PANEL_W, 0.0, ROUND);
    let w = s.w - 2.0 * TOAST_PAD;
    let look = (t!("看工作"), Look::Primary, Action::Open(Page::Work));
    let wide = button_width(&look.0);
    s.text(rect(TOAST_PAD, 20.0, w - wide - 12.0, 24.0), title, 15.0, true, Ink::Text, Align::Left);
    button(&mut s, rect(TOAST_PAD + w - wide, TOAST_PAD, wide, 32.0), &look);
    let mut y = 60.0;
    for (title, body) in list.iter().take(SHOWN) {
        let first = shorten(title, 13.0, w * 0.55);
        let used = text_width(&first, 13.0) + 12.0;
        s.text(rect(TOAST_PAD, y, used, LINE), first, 13.0, false, Ink::Text, Align::Left);
        s.text(rect(TOAST_PAD + used, y, w - used, LINE), shorten(body, 13.0, w - used), 13.0, false, Ink::Dim, Align::Right);
        y += LINE;
    }
    if list.len() > SHOWN {
        s.text(rect(TOAST_PAD, y, w, LINE), t!("還有 {n} 則", n = list.len() - SHOWN), 13.0, false, Ink::Dim, Align::Left);
        y += LINE;
    }
    s.h = y + 18.0;
    s.timer = Some((rect(ROUND, s.h - 7.0, s.w - 2.0 * ROUND, 2.0), Countdown::Toast));
    s.behind = behind;
    s.buttons.push((rect(0.0, 0.0, s.w, s.h), Action::Dismiss));
    s
}

/// 展開後的面板。超過 `max_height` 時，用量頁每家只留最吃緊的一組，工作頁的指令和修改少列幾行；還是放不下就用捲的。
pub fn panel(page: Page, data: &Data, clock: &Clock, max_height: f32) -> Scene {
    let tighter = match page {
        Page::Usage => 1,
        Page::Work => PREVIEW.len() - 1,
        _ => 0,
    };
    let mut s = build_panel(page, data, clock, 0);
    for tight in 1..=tighter {
        if s.h <= max_height {
            break;
        }
        s = build_panel(page, data, clock, tight);
    }
    if s.h > max_height { scrolled(s, max_height, data.touch.page) } else { s }
}

/// 每個詢問的指令或修改最多列幾行，放不下就用下一個。
const PREVIEW: [usize; 4] = [12, 9, 6, 4];

/// 分頁列和它下面固定的部分不動，其他的往上移 `by`，超出的部分由畫的人裁掉。
fn scrolled(mut s: Scene, h: f32, by: f32) -> Scene {
    const EDGE: f32 = 10.0;
    /// 剩下的不到這麼高時，固定的部分也一起捲。
    const LEAST: f32 = 120.0;
    let top = if h - EDGE - s.fixed >= LEAST { s.fixed.max(FIRST) } else { FIRST };
    let view = rect(0.0, top, s.w, h - EDGE - top);
    s.overflow = s.h - h;
    let by = by.clamp(0.0, s.overflow);
    let moved = |at: Rect| if at.y < view.y { at } else { Rect { y: at.y - by, ..at } };
    let bottom = view.y + view.h;
    let tabs = s.items.iter().take_while(|item| item.at().y < view.y).count();
    let mut n = 0;
    s.items.retain_mut(|item| {
        let at = item.at_mut();
        *at = moved(*at);
        n += 1;
        n <= tabs || (at.y < bottom && at.y + at.h > view.y)
    });
    s.clip = Some((view, tabs));
    // 沒有整個露出來的不能按，滑過的底色才不會超出去
    let fits = |old: Rect, at: Rect| old.y < view.y || (at.y >= view.y && at.y + at.h <= bottom);
    let shown = |at: Rect| {
        let top = at.y.max(view.y);
        Rect { y: top, h: (at.y + at.h).min(bottom) - top, ..at }
    };
    s.buttons.retain_mut(|(at, action)| {
        let old = std::mem::replace(at, moved(*at));
        if matches!(action, Action::Pick(..)) && old.y >= view.y {
            // 說明長的選項可能比螢幕高，露出來的部分就能按
            *at = shown(*at);
            return at.h >= CONTROL;
        }
        fits(old, *at)
    });
    s.scrolls.retain_mut(|(at, ..)| {
        let old = std::mem::replace(at, moved(*at));
        // 比螢幕高的也要能捲，不然看不完就能按允許
        *at = if old.y < view.y { *at } else { shown(*at) };
        at.h > 0.0
    });
    let visible = |at: &Rect| at.y >= view.y && at.y + at.h <= bottom;
    s.timer = s.timer.map(|(at, what)| (moved(at), what)).filter(|(at, _)| visible(at));
    s.mark = s.mark.map(|(at, what)| (moved(at), what)).filter(|(at, _)| visible(at));
    s.grid = s.grid.map(|(at, days)| (moved(at), days)).filter(|(at, _)| visible(at));
    s.complaint = s.complaint.map(moved).filter(visible);
    let track = rect(s.w - 9.0, view.y, 3.0, view.h);
    let thumb = track.h * h / s.h;
    s.items.push(Item::Fill { at: track, radius: 1.5, ink: Ink::Track });
    s.items.push(Item::Fill { at: Rect { y: track.y + (track.h - thumb) * by / s.overflow, h: thumb, ..track }, radius: 1.5, ink: Ink::Soft });
    s.h = h;
    s
}

/// `tight` 越大列得越少，見 `panel`。
fn build_panel(page: Page, data: &Data, clock: &Clock, tight: usize) -> Scene {
    if let Some(topic) = data.touch.help {
        return help::sheet(topic, data);
    }
    if data.touch.check {
        return checkup::sheet(data);
    }
    let mut s = Scene::new(PANEL_W, 0.0, ROUND);
    let w = (INNER - 4.0 * (PAGES.len() - 1) as f32) / PAGES.len() as f32;
    for (i, (target, name)) in PAGES.into_iter().enumerate() {
        let at = rect(TABS.x + i as f32 * (w + 4.0), TABS.y, w, TABS.h);
        if target == page {
            s.tab = Some(at);
        }
        s.text(at, i18n::translate(name), 14.0, target == page, if target == page { Ink::OnChosen } else { Ink::Dim }, Align::Center);
        s.buttons.push((at, Action::Open(target)));
    }
    let bottom = match page {
        Page::Usage => usage_page(&mut s, data, clock, tight > 0),
        Page::Work => work_page(&mut s, data, clock, PREVIEW[tight]),
        Page::Launch => launch_page(&mut s, data, clock),
        Page::System => system_page(&mut s, &data.system, &data.touch.ports),
        Page::Trend => trend_page(&mut s, &data.usage.trend, data.touch.month),
        Page::Activity => activity_page(&mut s, &data.usage.activity, &data.touch),
        Page::Settings => settings_page(&mut s, data),
    };
    s.h = bottom - CARD_GAP + PAD;
    s.fixed = if page == Page::Settings { FIRST + SECTIONS + CARD_GAP } else { FIRST - 4.0 };
    s
}

/// 頁首的結論和說明，回傳下一個可用的 y。
fn title(s: &mut Scene, title: impl Into<String>, why: impl Into<String>) -> f32 {
    title_beside(s, (0.0, 0.0), title, why)
}

/// 兩行的右邊各留一些寬度。
fn title_beside(s: &mut Scene, (first, second): (f32, f32), title: impl Into<String>, why: impl Into<String>) -> f32 {
    s.text(rect(LEFT, TOP, WIDE - first, 26.0), title, 18.0, true, Ink::Text, Align::Left);
    s.text(rect(LEFT, TOP + 28.0, WIDE - second, 20.0), why, 13.0, false, Ink::Dim, Align::Left);
    TOP + 60.0
}

/// `lines`：每個詢問的內容最多列幾行。
fn work_page(s: &mut Scene, data: &Data, clock: &Clock, lines: usize) -> f32 {
    let sessions = &data.sessions;
    const ASKED: usize = 2;
    let asked = sessions.approvals.listed(clock.now);
    // 要核准的另外列在前面，不必再列一次那個工作
    let list: Vec<_> = sessions.listed(clock.now).into_iter().filter(|(key, _)| !sessions.asks(key, clock.now)).collect();
    let count = |state| list.iter().filter(|(_, s)| s.state == state).count();
    let (waiting, failed) = (count(State::Waiting) + asked.len(), count(State::Failed));
    let (running, done) = (count(State::Running), count(State::Done));
    if list.is_empty() && asked.is_empty() {
        return title(s, t!("沒有進行中的工作"), t!("在 WSL 用 Claude Code、Codex 或 agy 開始工作，就會出現在這裡"));
    }
    let running_now = || t!("{n} 個執行中", n = running);
    let just_done = || t!("{n} 個剛做完", n = done);
    let stopped = || t!("{n} 個出錯停下來", n = failed);
    let rest = |parts: Vec<String>| if parts.is_empty() { t!("沒有其他工作") } else { t!("另外 {list}", list = parts.join(&t!("，"))) };
    let done_too = (done > 0).then(just_done);
    let (head, why) = if waiting > 0 {
        let parts = [(failed > 0).then(stopped), (running > 0).then(running_now), done_too];
        (t!("{n} 個在等你", n = waiting), rest(parts.into_iter().flatten().collect()))
    } else if failed > 0 {
        (stopped(), rest([(running > 0).then(running_now), done_too].into_iter().flatten().collect()))
    } else if running > 0 {
        (running_now(), rest(done_too.into_iter().collect()))
    } else {
        (just_done(), t!("沒有執行中的工作"))
    };
    let mut y = title(s, head, why);
    for one in asked.iter().take(ASKED) {
        let first = s.items.len();
        let end = approval::card(s, (LEFT, y), *one, data, clock.now, lines);
        y = backdrop(s, first, y, end);
    }
    if asked.len() > ASKED {
        s.text(rect(LEFT, y, WIDE, 20.0), t!("還有 {n} 個要核准，答完前面的就會出現", n = asked.len() - ASKED), 13.0, false, Ink::Hot, Align::Left);
        y += 20.0 + CARD_GAP;
    }
    let rows: Vec<_> = list
        .iter()
        .take([6, 3, 2][asked.len().min(ASKED)])
        .map(|(key, one)| {
            let state = match one.state {
                State::Waiting => Control::Badge(t!("等你回覆"), Ink::Hot),
                State::Failed => Control::Badge(t!("出錯了"), Ink::Hot),
                State::Running if one.is_quiet(clock.now) => Control::Badge(t!("很久沒動靜"), Ink::Dim),
                State::Running => Control::Badge(t!("執行中"), Ink::Text),
                _ => Control::Badge(t!("{ago}做完", ago = clock.ago(one.since)), Ink::Dim),
            };
            let name = if one.label().is_empty() { one.tool_name() } else { one.label() };
            Row { action: one.terminal.is_some().then(|| Action::Jump((*key).clone())), ..Row::item(name, one.detail(clock.now), state) }
        })
        .collect();
    if rows.is_empty() { y } else { group(s, y, rows) }
}

fn system_page(s: &mut Scene, system: &System, view: &PortView) -> f32 {
    let machine = system.machine.as_ref();
    let gauges = [("CPU".to_string(), machine.map(|m| m.cpu)), (t!("記憶體"), machine.map(|m| m.memory)), ("GPU".to_string(), machine.and_then(|m| m.gpu))];
    let w = (INNER - 2.0 * CARD_GAP) / 3.0;
    let mut y = FIRST;
    for (i, (name, value)) in gauges.into_iter().enumerate() {
        let (first, x, inside) = (s.items.len(), PAD + i as f32 * (w + CARD_GAP), w - 2.0 * CARD_PAD);
        s.text(rect(x + CARD_PAD, FIRST + 12.0, inside * 0.55, 24.0), name, 13.0, false, Ink::Dim, Align::Left);
        let bar = rect(x + CARD_PAD, FIRST + 46.0, inside, METER_BAR);
        if machine.is_none() {
            const NUMBER: f32 = 44.0;
            s.skeleton(rect(x + CARD_PAD + inside - NUMBER, FIRST + 16.0, NUMBER, 16.0));
            s.skeleton(bar);
        } else {
            let shown = value.map_or("—".into(), |v| format!("{v:.0}%"));
            s.text(rect(x + CARD_PAD + inside * 0.4, FIRST + 11.0, inside * 0.6, 26.0), shown, 20.0, true, Ink::Text, Align::Right);
            s.bar(bar, value.unwrap_or(0.0), Ink::Text);
        }
        y = backdrop(s, first, FIRST, FIRST + 66.0);
        if let Item::Fill { at, .. } = &mut s.items[first] {
            (at.x, at.w) = (x, w);
        }
    }
    let said = |text: String| Control::State(text, Ink::Dim);
    let wsl = |state, detail: String| Row::item("WSL", detail, state);
    let rows = match &system.wsl {
        Wsl::Asking => ["WSL", "Docker"].map(|name| Row { loading: true, ..Row::item(name, "", Control::Pending) }).into(),
        Wsl::Off => vec![wsl(said(t!("沒開")), t!("開啟 WSL 後才看得到 Docker 和連接埠"))],
        Wsl::Failed(why) => vec![wsl(Control::State(t!("讀取失敗"), Ink::Hot), why.clone())],
        Wsl::On(linux) => {
            let docker = match &linux.docker {
                Some(d) if d.running == 0 => Row::item("Docker", "", said(t!("沒有容器執行中"))),
                Some(d) => Row::item("Docker", t!("記憶體 {size}", size = gigabytes(d.memory)), said(t!("{n} 個容器執行中", n = d.running))),
                None => Row::item("Docker", t!("WSL 裡連不到 Docker"), said(t!("沒開"))),
            };
            vec![wsl(said(t!("執行中")), t!("記憶體 {size}", size = gigabytes(linux.memory_used))), docker]
        }
    };
    y = group(s, y, rows);
    // WSL 的還沒讀到，不能說沒有
    ports_card(s, y, &system.ports(), view, machine.is_none() || system.wsl == Wsl::Asking)
}

/// 被程式占用的連接埠；多的先收起來，可以搜尋號碼或程式。
fn ports_card(s: &mut Scene, top: f32, ports: &[Port], view: &PortView, reading: bool) -> f32 {
    const FEW: usize = PORT_LINES * PORTS_PER_LINE;
    const HEAD: f32 = 52.0;
    const SEARCH: f32 = 176.0;
    let first = s.items.len();
    if ports.is_empty() {
        let none = if reading { String::new() } else { t!("目前沒有程式在用") };
        let count = if reading { Control::Pending } else { Control::Buttons(Vec::new()) };
        let y = parts::draw(s, top, Row { loading: reading, ..Row::item(t!("使用中的連接埠"), none, count) }, false);
        return backdrop(s, first, top, y);
    }
    let query = view.query.trim().to_lowercase();
    let found: Vec<_> = ports.iter().filter(|port| port.port.to_string().contains(&query) || port.name.to_lowercase().contains(&query)).collect();
    let name = t!("使用中的連接埠");
    let count = if query.is_empty() { t!("{n} 個", n = ports.len()) } else { t!("找到 {n} 個", n = found.len()) };
    let w = text_width(&name, 15.0);
    s.text(rect(LEFT, top, w, HEAD), name, 15.0, true, Ink::Text, Align::Left);
    if reading {
        s.skeleton(rect(LEFT + w + 6.0, top + HEAD / 2.0 - 6.0, 40.0, 12.0));
    } else {
        s.text(rect(LEFT + w + 6.0, top, WIDE - SEARCH - w - 18.0, HEAD), count, 13.0, false, Ink::Dim, Align::Left);
    }
    parts::search(s, rect(LEFT + WIDE - SEARCH, top + 10.0, SEARCH, CONTROL), view, t!("搜尋號碼或程式"));
    hairline(s, top + HEAD);
    let y = top + HEAD + 8.0;
    // 搜尋時列出全部找到的，卡片照全部的高度，打字時才不會忽高忽低
    let searching = view.typing || !query.is_empty();
    let everything = view.all || searching;
    let shown = if everything { usize::MAX } else { FEW };
    let each = WIDE / PORTS_PER_LINE as f32;
    for (n, port) in found.iter().take(shown).enumerate() {
        const NUMBER: f32 = 48.0;
        let (x, y) = (LEFT + (n % PORTS_PER_LINE) as f32 * each, y + (n / PORTS_PER_LINE) as f32 * PORT_LINE);
        let name = if port.name.is_empty() { t!("不明") } else { port.name.clone() };
        s.text(rect(x, y, NUMBER, PORT_LINE), port.port.to_string(), 13.0, true, Ink::Text, Align::Left);
        s.text(rect(x + NUMBER, y, each - NUMBER - 12.0, PORT_LINE), name, 13.0, false, Ink::Dim, Align::Left);
    }
    if found.is_empty() {
        s.text(rect(LEFT, y, WIDE, PORT_LINE), t!("沒有符合的"), 13.0, false, Ink::Dim, Align::Left);
    }
    let lines = ports.len().min(shown).div_ceil(PORTS_PER_LINE);
    let mut end = y + lines as f32 * PORT_LINE + 8.0;
    if ports.len() > FEW && !searching {
        let more = if view.all { t!("收起") } else { t!("再列出 {n} 個", n = ports.len() - FEW) };
        end = flow(s, end, &[(more, Look::Button, Action::AllPorts(!view.all))]) + 12.0;
    }
    backdrop(s, first, top, end)
}

fn trend_page(s: &mut Scene, trend: &Trend, month: bool) -> f32 {
    const BARS: f32 = 40.0;
    const LINE: f32 = 88.0;
    /// 名稱的寬，右邊是長條。
    const NAME: f32 = 200.0;
    // 比小島舊的收集器沒有 30 天的
    let both = trend.dates.len() > trend.days.len();
    let month = month && both;
    let values = |one: &'_ TrendRow| if month { one.month.clone() } else { one.values.clone() };
    let most = trend.rows.iter().flat_map(values).fold(0.0, f64::max);
    if trend.rows.iter().flat_map(|one| one.values.iter().chain(&one.month)).all(|value| *value <= 0.0) {
        return title(s, t!("趨勢還在累積"), t!("累積一兩天就會出現"));
    }
    let count = if month { trend.dates.len() } else { trend.days.len() }.max(1);
    let choices = [(7, false), (30, true)].map(|(n, on)| (t!("{n} 天", n = n), on == month, Action::Month(on)));
    let w = if both { segment_width(&choices) } else { 0.0 };
    let top = title_beside(s, (w + 12.0, w + 12.0), t!("最近 {days} 天的用量", days = count), t!("每天用掉的每週額度，最右邊是今天"));
    if both {
        segment(s, rect(LEFT + WIDE - w, TOP + 4.0, w, CONTROL), &choices);
    }
    let each = (WIDE - NAME) / count as f32;
    let bar = (each * 0.7).min(22.0);
    let x = |i: usize| LEFT + NAME + i as f32 * each;
    let (first, mut y) = (s.items.len(), top);
    for (n, one) in trend.rows.iter().enumerate() {
        if n > 0 {
            hairline(s, y);
        }
        let change = one.change.map(|change| match change {
            more if more >= 1.0 => t!("比上週多 {n}%", n = format!("{more:.0}")),
            less if less <= -1.0 => t!("比上週少 {n}%", n = format!("{:.0}", -less)),
            _ => t!("和上週差不多"),
        });
        let unused = one.unused.map(|left| t!("上一期剩 {left}% 沒用", left = format!("{left:.0}")));
        let notes: Vec<_> = [change, unused].into_iter().flatten().collect();
        // 說明有幾行都從同一個高度開始
        let mut line = y + LINE / 2.0 - 31.0;
        s.text(rect(LEFT, line, NAME - 8.0, 22.0), &one.name, 15.0, true, Ink::Text, Align::Left);
        line += 22.0;
        for note in notes {
            s.text(rect(LEFT, line, NAME - 8.0, 20.0), note, 13.0, false, Ink::Dim, Align::Left);
            line += 20.0;
        }
        let floor = y + LINE - 14.0;
        let values = values(one);
        let peak = values.iter().copied().fold(0.0, f64::max);
        let highest = values.iter().position(|value| *value == peak);
        for (i, value) in values.iter().take(count).enumerate() {
            let (h, today) = ((BARS * (value / most.max(1.0)) as f32).max(2.0), i + 1 == count);
            let at = rect(x(i) + (each - bar) / 2.0, floor - h, bar, h);
            s.items.push(Item::Fill { at, radius: 4.0_f32.min(bar.min(h) / 2.0), ink: if today { Ink::Text } else { Ink::Heat(2) } });
            // 沒用到的日子不寫 0%，有用的才看得清楚；30 天擠不下，只寫最多的那天
            let wanted = if month { highest == Some(i) && peak >= 0.5 } else { today || *value >= 0.5 };
            if wanted {
                let wide = each.max(40.0);
                let left = (x(i) + (each - wide) / 2.0).min(LEFT + WIDE - wide);
                let ink = if today { Ink::Text } else { Ink::Dim };
                s.text(rect(left, floor - h - 20.0, wide, 18.0), format!("{value:.0}%"), 13.0, today, ink, Align::Center);
            }
        }
        y += LINE;
    }
    if month {
        // 每週標一天，從今天往回數
        for i in (0..count).rev().step_by(7) {
            let left = (x(i) + (each - 48.0) / 2.0).min(LEFT + WIDE - 48.0);
            s.text(rect(left, y - 8.0, 48.0, 20.0), &trend.dates[i], 13.0, false, Ink::Dim, Align::Center);
        }
    } else {
        for (i, day) in trend.days.iter().enumerate() {
            s.text(rect(x(i), y - 8.0, each, 20.0), short_weekday(*day), 13.0, false, Ink::Dim, Align::Center);
        }
    }
    backdrop(s, first, top, y + 20.0)
}

/// 最近的專案：接續上次的對話，或開新的；下面是自訂的捷徑。
fn launch_page(s: &mut Scene, data: &Data, clock: &Clock) -> f32 {
    let (pad, chosen) = (&data.launchpad, data.settings.launch.account.as_deref());
    let best = data.usage.recommended(clock.now, |id| pad.may_pick(id));
    let account = pad.account(chosen, best.as_deref());
    let reading = data.reading.projects && pad.projects.is_empty();
    let why = match (&data.launch_notice, account) {
        _ if reading => t!("第一次會久一點"),
        (Some(notice), _) => notice.clone(),
        (None, Some(one)) if chosen.is_none() => t!("新對話自動選帳號，現在是 {name}", name = one.name),
        (None, Some(one)) => t!("新對話會用 {name}", name = one.name),
        (None, None) => t!("沒有能從這裡啟動的帳號"),
    };
    let head = match pad.projects.is_empty() {
        true if reading => t!("正在找最近的專案"),
        true => t!("還沒有專案"),
        false => t!("最近的專案"),
    };
    let mut y = title(s, head, why);
    let with = |id: Option<&str>| {
        let mut new = data.settings.clone();
        new.launch.account = id.map(Into::into);
        Action::Set(Box::new(new))
    };
    let mut choices = vec![(t!("自動"), chosen.is_none(), with(None))];
    choices.extend(pad.usable().map(|one| (one.name.clone(), chosen == Some(one.id.as_str()), with(Some(&one.id)))));
    if choices.len() > 2 && segment_width(&choices) <= INNER {
        segment(s, rect(PAD, y, INNER, 36.0), &choices);
        y += 36.0 + CARD_GAP;
    } else if choices.len() > 2 {
        let chips: Vec<_> = choices.into_iter().map(|(name, on, action)| (name, if on { Look::Chosen } else { Look::Button }, action)).collect();
        y = flow(s, y, &chips) + CARD_GAP;
    }
    let least = [t!("切過去"), t!("繼續"), t!("新對話")].iter().map(|text| button_width(text)).fold(0.0, f32::max);
    let projects: Vec<_> = pad
        .projects
        .iter()
        .map(|one| {
            let by = pad.accounts.iter().find(|a| a.id == one.account);
            let (name, ago) = (by.map_or_else(|| t!("帳號移除了"), |a| a.name.clone()), clock.ago(one.at));
            let detail = [one.said.as_deref().unwrap_or_default(), &name, &ago].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(&t!("，"));
            let start = |account: &str, session| Action::Start(Start { project: one.id.clone(), account: account.into(), session });
            let again = match &one.open {
                Some(key) => Some((t!("切過去"), Look::Button, Action::Jump(key.clone()))),
                None => by.map(|a| (t!("繼續"), Look::Button, start(&a.id, Some(one.session.clone())))),
            };
            let new = pad.account_for(one, account).map(|a| (t!("新對話"), Look::Button, start(&a.id, None)));
            Row { least, ..Row::item(&one.name, detail, Control::Buttons([again, new].into_iter().flatten().collect())) }
        })
        .collect();
    if reading {
        y = parts::placeholder(s, y, 3);
    } else if !projects.is_empty() {
        y = group(s, y, projects);
    }
    let shortcuts = &data.settings.shortcuts;
    let detail = if shortcuts.is_empty() { t!("按「說明」，看怎麼加上程式、網址或指令") } else { t!("指令跑完會提醒") };
    let below = shortcuts.iter().enumerate().map(|(n, one)| {
        let busy = data.running.contains(&one.name);
        (if busy { format!("{}…", one.name) } else { one.name.clone() }, if busy { Look::Quiet } else { Look::Button }, Action::Shortcut(n))
    });
    let edit = Control::Buttons(vec![(t!("說明"), Look::Button, Action::Help(Some(Topic::Shortcuts))), (t!("編輯"), Look::Button, Action::EditSettings)]);
    group(s, y, vec![Row { below: below.collect(), ..Row::item(t!("自訂捷徑"), detail, edit) }])
}

/// 7 天 × 24 小時的熱力圖，下面是花最多時間的專案。
fn activity_page(s: &mut Scene, activity: &Activity, touch: &Touch) -> f32 {
    const LABEL: f32 = 24.0;
    const EACH: f32 = (WIDE - LABEL) / 24.0;
    const LEGEND: f32 = 2.0 * LEGEND_WORD + 12.0 + LEVELS;
    const LEGEND_WORD: f32 = 36.0;
    const LEVELS: f32 = 54.0;
    let Some((day, hour)) = activity.busiest() else {
        return title(s, t!("還沒有工作紀錄"), t!("AI 工作過就會出現"));
    };
    let time = |minutes: f64| span((minutes * 60.0) as i64);
    // 檔案不完整時兩邊的天數可能不同
    let days = activity.days.len().min(activity.hours.len());
    let block = touch.block.map(|(a, b)| ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))));
    let why = match block.or(touch.cell.map(|c| (c, c))) {
        Some((from, to)) if to.0 < days => {
            let minutes: f64 = activity.hours[from.0..=to.0].iter().flat_map(|row| row.iter().take(to.1 + 1).skip(from.1)).sum();
            let (first, last) = (long_weekday(activity.days[from.0]), long_weekday(activity.days[to.0]));
            let days = if from.0 == to.0 { first } else { t!("{from}到{to}", from = first, to = last) };
            let hours = t!("{from} 點到 {to} 點", from = from.1, to = to.1 + 1);
            if minutes < 1.0 {
                t!("{days} {hours}，沒有工作", days = days, hours = hours)
            } else {
                t!("{days} {hours}，跑了 {time}", days = days, hours = hours, time = time(minutes))
            }
        }
        _ => t!("{day} {from}–{to} 點最忙，拖曳看小計", day = long_weekday(day), from = hour, to = hour + 1),
    };
    let mut y = title_beside(s, (LEGEND, 0.0), t!("最近 {days} 天，AI 跑了 {time}", days = days, time = time(activity.total)), why);
    let more = text_width(&t!("多"), 13.0);
    let ends = LEFT + WIDE - more - 6.0 - LEVELS;
    s.text(rect(ends - LEGEND_WORD - 6.0, TOP + 3.0, LEGEND_WORD, 20.0), t!("少"), 13.0, false, Ink::Dim, Align::Right);
    for level in 1..=4 {
        s.items.push(Item::Fill { at: rect(ends + f32::from(level - 1) * 14.0, TOP + 7.0, 12.0, 12.0), radius: 3.0, ink: Ink::Heat(level) });
    }
    s.text(rect(ends + LEVELS + 6.0, TOP + 3.0, more, 20.0), t!("多"), 13.0, false, Ink::Dim, Align::Left);
    let (first, top) = (s.items.len(), y);
    y += 14.0;
    s.grid = Some((rect(LEFT + LABEL, y, EACH * 24.0, EACH * days as f32), days));
    for (n, (day, row)) in activity.days.iter().zip(&activity.hours).enumerate() {
        s.text(rect(LEFT, y, LABEL, EACH - CELL_GAP), short_weekday(*day), 13.0, false, Ink::Dim, Align::Left);
        let outside = |hour| block.is_some_and(|(from, to)| !(from.0..=to.0).contains(&n) || !(from.1..=to.1).contains(&hour));
        for (hour, minutes) in row.iter().enumerate().take(24) {
            let at = rect(LEFT + LABEL + hour as f32 * EACH, y, EACH - CELL_GAP, EACH - CELL_GAP);
            s.items.push(Item::Fill { at, radius: 4.0, ink: if outside(hour) { Ink::Faint(heat(*minutes)) } else { Ink::Heat(heat(*minutes)) } });
        }
        y += EACH;
    }
    for hour in [0, 6, 12, 18] {
        s.text(rect(LEFT + LABEL + hour as f32 * EACH, y + 2.0, 60.0, 20.0), t!("{hour} 點", hour = hour), 13.0, false, Ink::Dim, Align::Left);
    }
    y = backdrop(s, first, top, y + 32.0);
    if activity.projects.is_empty() {
        return y;
    }
    let (first, top) = (s.items.len(), y);
    y += 8.0;
    let most = activity.projects.iter().map(|p| p.minutes).fold(1.0, f64::max);
    for one in &activity.projects {
        s.text(rect(LEFT, y, 140.0, 28.0), &one.name, 14.0, false, Ink::Text, Align::Left);
        s.bar(rect(LEFT + 152.0, y + 11.0, 200.0, METER_BAR), one.minutes / most * 100.0, Ink::Text);
        s.text(rect(LEFT + 360.0, y, WIDE - 360.0, 28.0), time(one.minutes), 13.0, false, Ink::Dim, Align::Right);
        y += 28.0;
    }
    backdrop(s, first, top, y + 8.0)
}

/// 一小時裡跑了幾分鐘換成深淺；同時跑好幾個會超過 60。
fn heat(minutes: f64) -> u8 {
    match minutes {
        m if m <= 0.0 => 0,
        m if m <= 15.0 => 1,
        m if m <= 30.0 => 2,
        m if m < 60.0 => 3,
        _ => 4,
    }
}

fn settings_page(s: &mut Scene, data: &Data) -> f32 {
    let now = &data.settings;
    let with = |change: &dyn Fn(&mut Settings)| {
        let mut new = now.clone();
        change(&mut new);
        Action::Set(Box::new(new))
    };
    let pick = |name: String, change: &dyn Fn(&mut Settings)| {
        let action = with(change);
        let chosen = action == Action::Set(Box::new(now.clone()));
        (name, chosen, action)
    };
    let switch = |on: bool, set: &dyn Fn(&mut Settings, bool)| Control::Switch(on, with(&|s| set(s, !on)));
    let button = |name: String, action| (name, Look::Button, action);
    let open = |name: String, action| Control::Buttons(vec![button(name, action)]);
    let section = data.touch.section;
    let tabs = [(Section::General, t!("一般")), (Section::Look, t!("外觀")), (Section::Alerts, t!("提醒")), (Section::Accounts, t!("帳號"))]
        .map(|(one, name)| (name, one == section, Action::Section(one)));
    segment(s, rect(PAD, FIRST, INNER, SECTIONS), &tabs);
    let mut y = FIRST + SECTIONS + CARD_GAP;
    if let Some(why) = &data.broken {
        let edit = open(t!("開啟設定檔"), Action::EditSettings);
        y = group(s, y, vec![Row { wrong: true, ..Row::new(t!("設定檔有錯，改的設定不會存檔"), why, edit) }]);
    }
    match section {
        Section::General => {
            y = group(
                s,
                y,
                vec![
                    Row::new(t!("開機啟動"), "", Control::Switch(data.autostart, Action::Autostart(!data.autostart))),
                    Row::new(t!("保持在最上層"), t!("關掉後，展開或提醒時才浮上來"), switch(now.topmost, &|s, on| s.topmost = on)),
                    Row::new(
                        t!("有新版時通知"),
                        t!("每天向 GitHub 查一次，不會送出你的資料"),
                        switch(now.updates == Updates::Notify, &|s, on| s.updates = if on { Updates::Notify } else { Updates::Off }),
                    ),
                    Row::new(t!("在小島上核准 Claude Code"), t!("終端機同時也能回答"), switch(now.approve, &|s, on| s.approve = on)),
                    Row::new(t!("在小島上核准 Codex"), t!("沒有回答的話，終端機晚 20 秒才問"), switch(now.approve_codex, &|s, on| s.approve_codex = on)),
                ],
            );
            let automatic = (t!("自動"), now.slow_when_idle, with(&|s| (s.refresh_minutes, s.slow_when_idle) = (5, true)));
            let every = [5, 15, 30].map(|n| pick(t!("{n} 分", n = n), &|s| (s.refresh_minutes, s.slow_when_idle) = (n, false)));
            let choices = std::iter::once(automatic).chain(every).collect();
            y = group(s, y, vec![Row::new(t!("多久查一次用量"), t!("自動：閒置時改成 30 分"), Control::Pick(choices))]);
            let mut rows = Vec::new();
            let languages = i18n::languages();
            if languages.len() > 1 {
                let current = now.language.as_deref().unwrap_or(i18n::SOURCE.0);
                let choices = languages.iter().map(|(code, name)| (name.to_string(), *code == current, with(&|s| s.language = Some(code.to_string()))));
                rows.push(Row::new(t!("語言"), "", Control::Pick(choices.collect())));
            }
            let files = vec![button(t!("說明"), Action::Help(Some(Topic::default()))), button(t!("開啟設定檔"), Action::EditSettings)];
            rows.push(Row::new(t!("其他設定"), t!("終端機、捷徑、離開通知、動態"), Control::Buttons(files)));
            let copies = vec![button(t!("匯出"), Action::Export), button(t!("匯入"), Action::Import), button(t!("恢復預設"), Action::Reset)];
            rows.push(Row::new(t!("備份設定"), t!("不含帳號"), Control::Buttons(copies)));
            let log = if data.opening_log { (t!("開啟中"), Look::Quiet, Action::OpenLog) } else { button(t!("開啟日誌"), Action::OpenLog) };
            let trouble = vec![button(t!("檢查"), Action::Check(true)), log];
            rows.push(Row::new(t!("有問題時"), t!("數字沒出來、提醒沒跳，先按「檢查」"), Control::Buttons(trouble)));
            y = group(s, y, rows);
            let leave = Control::Buttons(vec![button(t!("檢查新版"), Action::CheckUpdate), button(t!("隱藏"), Action::Hide), button(t!("結束"), Action::Quit)]);
            let detail = data.looked.clone().unwrap_or_else(|| t!("隱藏後，點系統匣圖示就會回來"));
            y = group(s, y, vec![Row::new(format!("ebbisle {VERSION}"), detail, leave)]);
            let (detail, remove) = if data.removing {
                (t!("正在移除，WSL 沒開的話會先啟動它"), Control::Busy)
            } else if data.is_changing() {
                (t!("正在安裝或更新，好了再移除"), Control::Busy)
            } else {
                (t!("拿掉加在 AI 工具裡的設定，和 WSL 裡的程式"), open(t!("移除"), Action::Uninstall))
            };
            group(s, y, vec![Row::new(t!("移除 ebbisle"), detail, remove)])
        }
        Section::Look => {
            let themes = THEMES.map(|(theme, name)| pick(i18n::translate(name), &|s| s.theme = theme));
            let rests = RESTS.map(|(rest, name)| pick(i18n::translate(name), &|s| s.rest = rest));
            let motions = PRESETS.map(|(name, motion)| (i18n::translate(name), now.motion.sane() == motion, with(&|s| s.motion = motion)));
            let pills = PILLS.map(|(pill, name)| pick(i18n::translate(name), &|s| s.pill = pill));
            let mut screens = vec![pick(t!("主螢幕"), &|s| s.place.screen = MAIN.into()), pick(t!("跟著滑鼠"), &|s| s.place.screen = MOUSE.into())];
            // 主螢幕已經列了；編號照從左到右的順序
            let others = data.screens.iter().enumerate().filter(|(_, one)| !one.main).take(3);
            screens.extend(others.map(|(n, one)| pick(t!("第 {n} 個", n = n + 1), &|s| s.place.screen.clone_from(&one.id))));
            let many = data.screens.len() > 1;
            let detail = match () {
                () if !many => t!("現在只有一個螢幕"),
                () if screens.iter().all(|(_, chosen, _)| !chosen) => t!("沒有接上，先用主螢幕"),
                () => t!("從左邊數起"),
            };
            let sides =
                [(Side::Left, t!("靠左")), (Side::Center, t!("置中")), (Side::Right, t!("靠右"))].map(|(side, name)| pick(name, &|s| s.place.side = side));
            y = group(s, y, vec![Row::new(t!("在哪個螢幕"), detail, Control::Pick(screens)), Row::new(t!("位置"), "", Control::Pick(sides.into()))]);
            y = group(
                s,
                y,
                vec![
                    Row::new(t!("材質"), "", Control::Pick(themes.into())),
                    Row::new(t!("閒置時"), "", Control::Pick(rests.into())),
                    Row::new(t!("小島上顯示"), "", Control::Pick(pills.into())),
                    Row::new(t!("動態效果"), "", Control::Pick(motions.into())),
                ],
            );
            let mut pets: Vec<_> = data.pets.iter().map(|(id, name)| pick(name.clone(), &|s| s.pet = Some(id.clone()))).collect();
            pets.push(pick(t!("不顯示"), &|s| s.pet = None));
            let pet = if segment_width(&pets) <= WIDE - 100.0 {
                Row::new(t!("寵物"), "", Control::Pick(pets))
            } else {
                let below = pets.into_iter().map(|(name, on, action)| (name, if on { Look::Chosen } else { Look::Button }, action)).collect();
                Row { below, ..Row::new(t!("寵物"), "", Control::Buttons(Vec::new())) }
            };
            let files = Control::Buttons(vec![button(t!("匯入…"), Action::ImportPet), button(t!("開啟寵物資料夾"), Action::OpenPets)]);
            let own = now.feed && now.treat == Treat::Own;
            // 選過圖就直接換上，已經在用時再按就是要換一張
            let choose = if data.own_treat && !own { with(&|s| (s.feed, s.treat) = (true, Treat::Own)) } else { Action::PickTreat };
            let foods = vec![
                (t!("關"), !now.feed, with(&|s| s.feed = false)),
                (t!("跟著寵物"), now.feed && !own, with(&|s| (s.feed, s.treat) = (true, Treat::Pet))),
                (t!("自己的圖"), own, choose),
            ];
            let detail = if own { t!("再按一次換圖") } else { t!("滑鼠移到寵物上就變成食物") };
            let feed = Row::new(t!("餵食"), detail, Control::Pick(foods));
            group(s, y, vec![pet, Row::new(t!("更多寵物"), t!("也能匯入 Codex 的寵物"), files), feed])
        }
        Section::Alerts => {
            let low = [0, 10, 20, 30].map(|n| pick(if n == 0 { t!("關") } else { t!("剩 {n}%", n = n) }, &|s| s.alerts.low = n));
            y = group(
                s,
                y,
                vec![
                    Row::new(t!("AI 等你回覆時提醒"), t!("出錯停下來時也會"), switch(now.alerts.waiting, &|s, on| s.alerts.waiting = on)),
                    Row::new(t!("AI 做完時提醒"), t!("工作超過 1 分鐘才提醒"), switch(now.alerts.done, &|s, on| s.alerts.done = on)),
                    Row::new(t!("額度快用完時提醒"), t!("剩 5% 時會再提醒一次"), Control::Pick(low.into())),
                ],
            );
            let detail = match () {
                () if data.quiet && now.quiet.now => t!("開著，直到你關掉"),
                () if data.quiet => t!("到 {time}", time = now.quiet.to),
                () => t!("不跳提醒，結束後一次列出"),
            };
            let hours = |name: String, hours: [u32; 5], at: Time, set: fn(&mut Settings, Time)| {
                let choices = hours.map(|hour| pick(t!("{n} 點", n = hour), &|s| set(s, Time::at(hour))));
                let other = choices.iter().all(|(_, chosen, _)| !chosen);
                Row::new(name, if other { at.to_string() } else { String::new() }, Control::Pick(choices.into()))
            };
            let daily = t!("{from} 到 {to}", from = now.quiet.from.to_string(), to = now.quiet.to.to_string());
            let mut rows = vec![
                Row::new(t!("勿擾"), detail, Control::Switch(data.quiet, Action::Quiet(!data.quiet))),
                Row::new(t!("每天固定勿擾"), daily, switch(now.quiet.daily, &|s, on| s.quiet.daily = on)),
            ];
            // 沒有打開時，選中的時間看起來會像有作用
            if now.quiet.daily {
                rows.push(hours(t!("幾點開始"), [20, 21, 22, 23, 0], now.quiet.from, |s, at| s.quiet.from = at));
                rows.push(hours(t!("幾點結束"), [6, 7, 8, 9, 10], now.quiet.to, |s, at| s.quiet.to = at));
            }
            y = group(s, y, rows);
            if now.away.command.is_none() {
                let edit = Control::Buttons(vec![button(t!("說明"), Action::Help(Some(Topic::Away))), button(t!("開啟設定檔"), Action::EditSettings)]);
                return group(s, y, vec![Row::new(t!("離開通知"), t!("按「說明」看怎麼設定"), edit)]);
            }
            let after = [3, 5, 10, 30].map(|n| pick(t!("{n} 分", n = n), &|s| s.away.minutes = n));
            let rows = vec![
                Row::new(t!("離開通知"), t!("離開電腦時，把提醒傳到別處"), switch(now.away.on, &|s, on| s.away.on = on)),
                Row::new(t!("多久沒動作算離開"), t!("鎖定螢幕半分鐘也算"), Control::Pick(after.into())),
                Row::new(t!("試寄一則"), t!("確認收得到"), open(t!("測試"), Action::TestNotify)),
            ];
            group(s, y, rows)
        }
        Section::Accounts => {
            // 至少要留一個，全部移除就沒有東西可看了
            let remove = |one: &Account| (data.accounts.len() > 1).then(|| (t!("移除"), Look::Button, Action::RemoveAccount(one.clone())));
            let rows: Vec<_> =
                data.accounts.iter().map(|one| Row::item(&one.name, one.detail(), Control::Buttons(remove(one).into_iter().collect()))).collect();
            if !rows.is_empty() {
                y = group(s, y, rows);
            } else if data.reading.accounts {
                y = parts::placeholder(s, y, TOOLS.len());
            }
            let add = TOOLS.map(|(id, name)| button(name.to_string(), Action::AddAccount(id)));
            let hint = data.accounts_notice.clone().unwrap_or_else(|| t!("選那個帳號登入過的資料夾"));
            group(s, y, vec![Row::new(t!("加入帳號"), hint, Control::Buttons(add.into()))])
        }
    }
}

/// 收集器還沒裝好時，用量頁最上面的卡片。
fn setup_card(s: &mut Scene, y: f32, setup: &Setup) -> f32 {
    const NOTE: f32 = 22.0;
    let install = |text| Control::Buttons(vec![(text, Look::Primary, Action::Install)]);
    let row = match setup {
        Setup::Ready => return y,
        Setup::Missing => Row::item(t!("第一次使用，要先安裝"), t!("把 ebbisle 裝進 WSL，才讀得到用量"), install(t!("安裝"))),
        Setup::Old => Row::item(t!("WSL 裡的 ebbisle 要更新"), t!("設定和帳號都會留著"), install(t!("更新"))),
        Setup::Broken => {
            Row { wrong: true, ..Row::item(t!("WSL 裡的 ebbisle 壞了"), t!("重新安裝，設定和帳號都會留著"), install(t!("重新安裝"))) }
        }
        Setup::Working => Row::item(t!("安裝中"), t!("通常不到半分鐘"), Control::Busy),
        Setup::Failed(_) => Row::item(t!("沒有裝好"), "", install(t!("再試一次"))),
        Setup::Done(_) => Row::item(t!("裝好了"), "", Control::Buttons(vec![(t!("知道了"), Look::Button, Action::Installed)])),
        Setup::Partly(_) => {
            let buttons = vec![(t!("知道了"), Look::Button, Action::Installed), (t!("再試一次"), Look::Primary, Action::Install)];
            Row { wrong: true, ..Row::item(t!("有帳號沒有設定好"), t!("修好下面的問題再試一次"), Control::Buttons(buttons)) }
        }
    };
    let first = s.items.len();
    let mut end = parts::draw(s, y, row, false);
    let (notes, ink) = match setup {
        Setup::Done(notes) | Setup::Partly(notes) => (notes.as_slice(), Ink::Dim),
        Setup::Failed(why) => (std::slice::from_ref(why), Ink::Hot),
        _ => (&[][..], Ink::Dim),
    };
    if !notes.is_empty() {
        for line in notes.iter().flat_map(|note| parts::lines(note, 13.0, WIDE, usize::MAX)) {
            s.text(rect(LEFT, end - 6.0, WIDE, NOTE), line, 13.0, false, ink, Align::Left);
            end += NOTE;
        }
        end += 4.0;
    }
    backdrop(s, first, y, end)
}

/// 小島有新版時，用量頁最上面的卡片。
fn update_card(s: &mut Scene, y: f32, update: &Update) -> f32 {
    let row = match update {
        Update::None => return y,
        Update::Found(new) => {
            let buttons = vec![(t!("看改了什麼"), Look::Button, Action::OpenRelease), (t!("更新"), Look::Primary, Action::Update)];
            Row::item(t!("有新版 {version}", version = new.version), t!("現在用的是 {version}", version = VERSION), Control::Buttons(buttons))
        }
        Update::Working(new) => Row::item(t!("正在更新到 {version}", version = new.version), t!("下載好會自動重新開啟"), Control::Busy),
        Update::Failed(_, why) => {
            let buttons = vec![(t!("自己下載"), Look::Button, Action::OpenRelease), (t!("再試一次"), Look::Primary, Action::Update)];
            Row { wrong: true, ..Row::item(t!("沒有更新成功"), why, Control::Buttons(buttons)) }
        }
    };
    group(s, y, vec![row])
}

fn usage_page(s: &mut Scene, data: &Data, clock: &Clock, compact: bool) -> f32 {
    const MARK: f32 = 16.0;
    // 換字時寬度不變
    let w = button_width(&t!("重查")).max(button_width(&t!("查詢中")).max(button_width(&t!("已更新"))) + MARK);
    let again = rect(LEFT + WIDE - w, FIRST, w, CONTROL);
    const AGE: f32 = 110.0;
    let usage = &data.usage;
    let reading = usage.providers.is_empty() && (data.reading.usage || data.refreshing);
    let shows = |which: &dyn Fn(&Window) -> bool| {
        usage.providers.iter().flat_map(|p| &p.windows).any(|w| which(w) && (w.remaining().is_some() || w.remaining_amount.is_some()))
    };
    let (head_text, why) = match usage.suggestion(clock) {
        Some(said) => said,
        None if reading => (t!("正在查用量"), t!("第一次會久一點")),
        None if shows(&|w| w.model.is_none()) => (t!("現在沒辦法建議"), t!("有的額度不知道剩多少")),
        None if shows(&|_| true) => (t!("額外的額度"), t!("只有你自己查的，沒辦法建議先用哪一家")),
        None => (t!("還沒有用量資料"), t!("還沒有查到數字")),
    };
    // 問題寫在說明的位置，下面的卡片才不會被推下去
    let mut y = title_beside(s, (again.w + 12.0, AGE), head_text, data.notice.clone().unwrap_or(why));
    if data.notice.is_some()
        && let Some(Item::Text { at, ink, .. }) = s.items.last_mut()
    {
        *ink = Ink::Hot;
        s.complaint = Some(*at);
    }
    y = setup_card(s, y, &data.setup);
    y = update_card(s, y, &data.update);
    let mut says = |text: String, mark| {
        s.mark = Some((rect(again.x + 6.0, again.y + (again.h - MARK) / 2.0, MARK, MARK), mark));
        s.text(rect(again.x + MARK, again.y, again.w - MARK, again.h), text, 13.0, false, Ink::Dim, Align::Center);
    };
    if data.refreshing {
        says(t!("查詢中"), Mark::Busy);
    } else if data.refreshed {
        says(t!("已更新"), Mark::Done);
    } else {
        button(s, again, &(t!("重查"), Look::Button, Action::Refresh));
    }
    // 大家的時間都差不多，寫一次就好；特別舊的才另外標
    let newest = usage.providers.iter().filter_map(|p| p.as_of).max();
    // 等久了就說等多久，分得出是慢還是卡住
    let age = if data.refreshing && data.waited >= 2 { Some(t!("已等 {n} 秒", n = data.waited)) } else { newest.map(|at| clock.age(at)) };
    if let Some(age) = age {
        s.text(rect(LEFT + WIDE - AGE, TOP + 28.0, AGE, 20.0), age, 13.0, false, Ink::Dim, Align::Right);
    }
    if reading {
        return parts::placeholder(s, y, 3);
    }
    let pools = usage.pools();
    // 建議先用的排最上面
    let first = usage.best_pool(clock.now);
    let mut providers: Vec<_> = usage.providers.iter().collect();
    providers.sort_by_key(|p| first.as_ref().is_none_or(|(id, _)| *id != p.id));
    for provider in providers {
        let mut mine: Vec<&Pool> = pools.iter().filter(|p| p.provider.id == provider.id).collect();
        mine.sort_by_key(|p| first.as_ref().is_none_or(|(id, group)| *id != p.provider.id || group.as_deref() != p.group));
        let all = mine.len();
        if compact {
            // 不知道剩多少的排後面；使用者自己查的額度照樣列出
            mine.sort_by(|a, b| a.lowest().unwrap_or(101.0).total_cmp(&b.lowest().unwrap_or(101.0)));
            let mut first = true;
            mine.retain(|pool| std::mem::take(&mut first) || pool.windows.iter().any(|w| w.model.is_some()));
        }
        let hidden = all - mine.len();
        let old = provider.oldest().filter(|at| newest.is_some_and(|newest| newest - at > STALE)).map(|at| clock.age(at)).unwrap_or_default();
        if mine.is_empty() {
            let (first, top) = (s.items.len(), y);
            y = head(s, y, &provider.name, String::new());
            y = error(s, y, provider.error.as_deref());
            y = backdrop(s, first, top, y + 10.0);
        }
        for (i, pool) in mine.iter().enumerate() {
            let (first, top) = (s.items.len(), y);
            let more = if hidden > 0 && i == 0 { t!("另 {n} 組剩較多", n = hidden) } else { String::new() };
            let aside: Vec<_> = [more, old.clone()].into_iter().filter(|part| !part.is_empty()).collect();
            y = head(s, y, &pool.title(), aside.join(&t!("，")));
            if i == 0 {
                y = error(s, y, provider.error.as_deref());
            }
            let as_of = |window: &Window| window.read_at(provider).unwrap_or(clock.now);
            for pair in pool.windows.chunks(2) {
                let half = (WIDE - GAP) / 2.0;
                // 一格放不下的話，一項佔一整行
                let beside = pair.iter().all(|window| below_width(window, as_of(window), clock) <= half);
                for (n, window) in pair.iter().enumerate() {
                    let (x, w) = if beside { (LEFT + n as f32 * (half + GAP), half) } else { (LEFT, WIDE) };
                    meter(s, rect(x, y, w, 0.0), window, provider.error.is_some() || window.error.is_some(), as_of(window), clock);
                    if !beside || n + 1 == pair.len() {
                        y += METER;
                    }
                }
            }
            y = backdrop(s, first, top, y);
        }
    }
    // 額度自己有列出來時，原因寫在它下面
    if let Some(why) = usage.extra_error.as_deref().filter(|_| !usage.providers.iter().flat_map(|p| &p.windows).any(|w| w.error.is_some())) {
        let (first, top) = (s.items.len(), y);
        y = head(s, y, &t!("額外的額度"), String::new());
        y = error(s, y, Some(why));
        y = backdrop(s, first, top, y + 10.0);
    }
    y
}

/// 比最新的那家舊這麼多，就另外標出來。
const STALE: i64 = 10 * 60;
/// 一項額度的高度，含下面的留白。
const METER: f32 = 68.0;
const METER_BAR: f32 = 6.0;

fn head(s: &mut Scene, y: f32, name: &str, age: String) -> f32 {
    let aside = text_width(&age, 13.0).min(WIDE / 2.0);
    s.text(rect(LEFT, y + 10.0, WIDE - aside - 12.0, 22.0), name, 15.0, true, Ink::Text, Align::Left);
    s.text(rect(LEFT + WIDE - aside, y + 10.0, aside, 22.0), age, 13.0, false, Ink::Dim, Align::Right);
    y + 36.0
}

fn error(s: &mut Scene, y: f32, message: Option<&str>) -> f32 {
    let Some(message) = message else { return y };
    const BUTTON: f32 = 24.0;
    let check = (t!("檢查"), Look::Button, Action::Check(true));
    let w = button_width(&check.0);
    s.text(rect(LEFT, y - 4.0, WIDE - w - 12.0, 20.0), message, 13.0, false, Ink::Hot, Align::Left);
    button(s, rect(LEFT + WIDE - w, y - 6.0, w, BUTTON), &check);
    y + 20.0
}

/// 一項額度：上面是名稱和剩多少，中間是進度條，下面是重置時間和要注意的事。
/// `old`：這次沒有查到，數字是上次的。
fn meter(s: &mut Scene, at: Rect, window: &Window, old: bool, as_of: i64, clock: &Clock) {
    const NUMBER: f32 = 20.0;
    let Rect { x, y, w, .. } = at;
    let ink = if old {
        Ink::Dim
    } else if window.is_tight(as_of, clock.now) {
        Ink::Hot
    } else {
        Ink::Text
    };
    s.text(rect(x, y + 3.0, w * 0.5, 22.0), window.split_label().1, 13.0, false, Ink::Dim, Align::Left);
    let value = match (window.remaining(), window.remaining_amount) {
        (Some(left), _) => Some(format!("{left:.0}%")),
        (None, amount) => amount.map(|amount| format!("{amount:.0}")),
    };
    if let Some(value) = &value {
        // 粗體等寬數字每個 0.555 em，百分號 0.84 em
        let wide = value.chars().map(|c| if c == '%' { 0.84 } else { 0.555 }).sum::<f32>() * NUMBER + 5.0;
        let left = if old { t!("上次剩") } else { t!("剩") };
        s.text(rect(x + w * 0.4, y + 3.0, w * 0.6 - wide, 22.0), left, 13.0, false, Ink::Dim, Align::Right);
        s.text(rect(x + w * 0.4, y, w * 0.6, 26.0), value, NUMBER, true, ink, Align::Right);
    }
    s.bar(rect(x, y + 29.0, w, METER_BAR), window.remaining().unwrap_or(0.0), ink);
    let below = rect(x, y + 39.0, w, 19.0);
    let ((said, tone), resets) = below_words(window, as_of, clock);
    let tone = if old && window.error.is_none() { Ink::Dim } else { tone };
    if !said.is_empty() {
        let room = w - resets.as_ref().map_or(0.0, |resets| text_width(resets, 13.0) + 12.0);
        s.text(below, shorten(&said, 13.0, room), 13.0, false, tone, if resets.is_some() { Align::Right } else { Align::Left });
    }
    if let Some(resets) = resets {
        s.text(below, resets, 13.0, false, Ink::Dim, Align::Left);
    }
}

/// 進度條下面的字：要注意的事和重置時間。夠用的不必說。
fn below_words(window: &Window, as_of: i64, clock: &Clock) -> ((String, Ink), Option<String>) {
    let said = match window.outlook(as_of, clock.now) {
        _ if let Some(why) = &window.error => (why.clone(), Ink::Hot),
        _ if window.used_percent.is_none() && window.remaining_amount.is_none() => (t!("已重置，等下次查詢"), Ink::Dim),
        Outlook::Empty => (t!("已用完"), Ink::Hot),
        Outlook::RunsOut(t) => (t!("約 {when} 用完", when = clock.when(t)), if window.is_tight(as_of, clock.now) { Ink::Hot } else { Ink::Dim }),
        Outlook::Stale => (t!("數字較舊"), Ink::Dim),
        _ if window.resets_at.is_none() && window.used_percent == Some(0.0) => (t!("這期還沒用"), Ink::Dim),
        Outlook::Lasts | Outlook::Unknown => (String::new(), Ink::Dim),
    };
    (said, window.resets_at.map(|at| t!("{when} 重置", when = clock.when(at))))
}

fn below_width(window: &Window, as_of: i64, clock: &Clock) -> f32 {
    let ((said, _), resets) = below_words(window, as_of, clock);
    let gap = if said.is_empty() || resets.is_none() { 0.0 } else { 12.0 };
    text_width(&said, 13.0) + gap + text_width(&resets.unwrap_or_default(), 13.0)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::motion::Motion;
    use crate::usage::tests::{CLOCK, NOW, sample};

    pub fn inside(s: &Scene) {
        for (n, item) in s.items.iter().enumerate() {
            let at = item.at();
            if let Some((view, first)) = s.clip
                && n >= first
            {
                assert!(at.x >= view.x && at.x + at.w <= view.x + view.w && at.y < view.y + view.h && at.y + at.h > view.y, "{item:?} 看不到");
                continue;
            }
            assert!(at.x >= 0.0 && at.x + at.w <= s.w + 0.01 && at.y >= 0.0 && at.y + at.h <= s.h + 0.01, "{item:?} 超出 {}x{}", s.w, s.h);
        }
    }

    #[test]
    fn everything_stays_inside() {
        let mut broken = sample();
        broken.providers[0].error = Some("斷線".into());
        broken.providers[1].windows.clear();
        broken.providers[1].error = Some("尚未登入".into());
        let mut busy = crate::system::tests::sample();
        busy.machine.as_mut().unwrap().ports = (4000..4040).map(|port| crate::system::Port { port, name: String::new() }).collect();
        let full =
            |usage, system| Data { usage, notice: Some("WSL 沒開".into()), sessions: crate::sessions::tests::sample(NOW), system, ..Default::default() };
        for data in [full(sample(), crate::system::tests::sample()), full(broken, busy), Data::default()] {
            inside(&line(&data, NOW));
            for kind in [Pill::Tightest, Pill::All, Pill::Clock] {
                inside(&pill(&data, kind, &CLOCK));
            }
            for (page, _) in PAGES {
                inside(&panel(page, &data, &CLOCK, f32::MAX));
            }
        }
        inside(&toast(&Alert { title: "a".into(), body: "b".into(), about: None, mood: None }, &Data::default(), NOW, f32::MAX));
        let account =
            |n: usize| Account {
                id: format!("claude-{n}"), name: format!("Claude {n}"), place: "wsl".into(), folder: "~/很長的資料夾".repeat(9), ready: true
            };
        let mut data = Data { accounts: (0..9).map(account).collect(), ..Default::default() };
        data.settings.away.command = Some("my-notify".into());
        data.pets = (0..9).map(|n| (format!("p{n}"), "很長的寵物名稱".repeat(n))).collect();
        data.broken = Some("第 3 行附近有錯".into());
        for section in SECTIONS {
            data.touch.section = section;
            inside(&panel(Page::Settings, &data, &CLOCK, f32::MAX));
            inside(&panel(Page::Settings, &data, &CLOCK, 900.0));
        }
    }

    /// 最糟的情況：玻璃後面是全白或全黑的視窗。
    #[test]
    fn words_stand_out_on_every_theme() {
        let parts = |rgb: u32| [16, 8, 0].map(|shift| f64::from(rgb >> shift & 255) / 255.0);
        let over = |(rgb, alpha): (u32, f32), back: [f64; 3]| {
            let (top, alpha) = (parts(rgb), f64::from(alpha));
            std::array::from_fn::<_, 3, _>(|n| top[n] * alpha + back[n] * (1.0 - alpha))
        };
        let light = |color: [f64; 3]| {
            let [r, g, b] = color.map(|v| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        for theme in [Theme::Dark, Theme::Light, Theme::Liquid, Theme::Black] {
            for behind in [0x000000, 0xFFFFFF] {
                let glass = over(theme.ink(Ink::Glass), parts(behind));
                let card = over(theme.ink(Ink::Card), glass);
                let on = |ink| over(theme.ink(ink), card);
                let pairs = [
                    (Ink::Dim, glass),
                    (Ink::Text, card),
                    (Ink::Dim, card),
                    (Ink::Hot, card),
                    (Ink::Text, on(Ink::Button)),
                    (Ink::Dim, on(Ink::Badge)),
                    (Ink::Hot, on(Ink::HotSoft)),
                    (Ink::Dim, on(Ink::Groove)),
                    (Ink::OnThumb, over(theme.ink(Ink::Thumb), on(Ink::Groove))),
                    (Ink::Text, on(Ink::Thumb)),
                    (Ink::OnPrimary, on(Ink::Primary)),
                    (Ink::Added, on(Ink::Well)),
                    (Ink::Removed, on(Ink::Well)),
                ];
                let (edge, back) = (light(on(Ink::Edge)), light(card));
                assert!(edge.max(back) / edge.min(back) >= 1.8, "{theme:?} 背後是 {behind:06x} 時，看不出按鈕的框線");
                for (ink, back) in pairs {
                    let (a, b) = (light(over(theme.ink(ink), back)), light(back));
                    let contrast = a.max(b) / a.min(b);
                    assert!(contrast >= 4.5, "{theme:?} 背後是 {behind:06x} 時，{ink:?} 的對比只有 {contrast:.1}");
                }
            }
        }
    }

    const SECTIONS: [Section; 4] = [Section::General, Section::Look, Section::Alerts, Section::Accounts];

    pub fn actions(s: &Scene) -> Vec<&Action> {
        s.buttons.iter().map(|(_, action)| action).collect()
    }

    #[test]
    fn only_a_known_tab_can_be_jumped_to() {
        let data = Data { sessions: crate::sessions::tests::sample(NOW), ..Default::default() };
        let work = panel(Page::Work, &data, &CLOCK, f32::MAX);
        assert_eq!(actions(&work)[PAGES.len()..], [&Action::Jump("claude:1".into())]);
        let waiting = data.sessions.alerts(&Sessions::default(), Default::default(), NOW).pop().unwrap();
        assert_eq!(actions(&toast(&waiting, &data, NOW, f32::MAX)), [&Action::Jump("claude:1".into()), &Action::Dismiss]);
        assert_eq!(actions(&toast(&waiting, &Data::default(), NOW, f32::MAX)), [&Action::Dismiss; 2]);
    }

    #[test]
    fn every_setting_can_be_changed_with_a_click() {
        let mut data = Data::default();
        let offered = |data: &Data| -> Vec<Settings> {
            let sections = SECTIONS.map(|section| {
                let data = Data { touch: Touch { section, ..Default::default() }, ..data.clone() };
                let page = panel(Page::Settings, &data, &CLOCK, f32::MAX);
                actions(&page).into_iter().filter_map(|a| if let Action::Set(new) = a { Some((**new).clone()) } else { None }).collect::<Vec<_>>()
            });
            sections.concat()
        };
        data.pets = vec![("sage".into(), "Sage".into())];
        let new = offered(&data);
        assert!(new.iter().any(|s| s.theme == Theme::Liquid) && new.iter().any(|s| s.rest == Rest::Pill) && new.iter().any(|s| s.pill == Pill::All));
        assert!(new.iter().any(|s| s.pet.as_deref() == Some("sage")) && new.iter().any(|s| s.pet.is_none()) && new.iter().any(|s| !s.feed));
        data.own_treat = true;
        assert!(offered(&data).iter().any(|s| s.feed && s.treat == Treat::Own));
        assert!(
            new.iter().any(|s| s.alerts.low == 0) && new.iter().any(|s| !s.alerts.done) && new.iter().any(|s| s.refresh_minutes == 30 && !s.slow_when_idle)
        );
        assert!(new.iter().any(|s| s.motion == Motion::OFF) && new.iter().any(|s| s.slow_when_idle && s.refresh_minutes == 5));
        assert!(new.iter().any(|s| s.place.screen == MOUSE) && new.iter().any(|s| s.place.side == Side::Left));
        assert!(new.iter().any(|s| s.quiet.daily));
        data.settings.quiet.daily = true;
        let hours = offered(&data);
        assert!(hours.iter().any(|s| s.quiet.from == Time::at(23)) && hours.iter().any(|s| s.quiet.to == Time::at(7)));
        assert!(new.iter().all(|s| !s.away.on), "沒有指令就不能打開");
        data.settings.away.command = Some("x".into());
        assert!(offered(&data).iter().any(|s| s.away.on && s.away.command.as_deref() == Some("x")));
    }

    /// 位置和大小；內容可以不同。
    fn layout(s: &Scene) -> (f32, f32, Vec<Rect>) {
        (s.w, s.h, s.buttons.iter().map(|(at, _)| *at).collect())
    }

    #[test]
    fn changing_a_setting_moves_nothing() {
        let mut data = Data { usage: sample(), pets: vec![("captain".into(), "船長".into()), ("sage".into(), "Sage".into())], ..Default::default() };
        data.settings.away.command = Some("x".into());
        data.settings.language = Some("zh-TW".into());
        data.own_treat = true;
        for section in SECTIONS {
            data.touch.section = section;
            let page = panel(Page::Settings, &data, &CLOCK, f32::MAX);
            for action in actions(&page) {
                let Action::Set(new) = action else { continue };
                if new.quiet.daily != data.settings.quiet.daily {
                    continue; // 打開後下面多出時間，按的那個開關本身不動
                }
                let after = Data { settings: (**new).clone(), ..data.clone() };
                assert_eq!(layout(&panel(Page::Settings, &after, &CLOCK, f32::MAX)), layout(&page), "{section:?}：{new:?}");
            }
        }
    }

    #[test]
    fn checking_usage_moves_nothing() {
        let idle = Data { usage: sample(), ..Default::default() };
        let states = [
            Data { refreshing: true, ..idle.clone() },
            Data { refreshing: true, waited: 88, ..idle.clone() },
            Data { refreshed: true, ..idle.clone() },
            Data { notice: Some("WSL 沒開".into()), ..idle.clone() },
        ];
        let cards = |data: &Data| {
            let s = panel(Page::Usage, data, &CLOCK, f32::MAX);
            (s.h, s.items.iter().filter(|i| matches!(i, Item::Fill { ink: Ink::Card, .. })).map(Item::at).collect::<Vec<_>>())
        };
        for state in states {
            assert_eq!(cards(&state), cards(&idle));
        }
    }

    #[test]
    fn says_nothing_about_what_is_not_read_yet() {
        let words = |s: &Scene| s.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.clone()) } else { None }).collect::<Vec<_>>();
        let busy = Reading { usage: true, accounts: true, projects: true };
        let accounts = Touch { section: Section::Accounts, ..Default::default() };
        for page in [Page::System, Page::Usage, Page::Launch, Page::Settings] {
            let s = panel(page, &Data { reading: busy, touch: accounts.clone(), ..Default::default() }, &CLOCK, f32::MAX);
            inside(&s);
            assert!(s.items.iter().any(|i| matches!(i, Item::Fill { ink: Ink::Skeleton, .. })), "{page:?} 看不出還在讀");
            let wrong = words(&s).into_iter().find(|text| ["0 個", "—"].contains(&text.as_str()) || text.contains("沒有"));
            assert_eq!(wrong, None, "{page:?}");
            let read = panel(page, &Data { touch: accounts.clone(), ..Default::default() }, &CLOCK, f32::MAX);
            assert!(page == Page::System || !read.items.iter().any(|i| matches!(i, Item::Fill { ink: Ink::Skeleton, .. })));
        }
        let (asking, system) = (panel(Page::System, &Data::default(), &CLOCK, f32::MAX), crate::system::tests::sample());
        assert!(asking.mark.is_none(), "占位的區塊已經說了在讀，不必再轉圈");
        let done = panel(Page::System, &Data { system, ..Default::default() }, &CLOCK, f32::MAX);
        let card = |s: &Scene| s.items.iter().filter(|i| matches!(i, Item::Fill { ink: Ink::Card, .. })).nth(4).map(|i| i.at().y);
        assert_eq!(card(&asking), card(&done), "讀到之後，下面的卡片不移動");
    }

    #[test]
    fn a_notice_leads_to_where_it_is_handled() {
        let alert = Alert { title: "a".into(), body: String::new(), about: Some(About::Usage), mood: None };
        assert_eq!(actions(&toast(&alert, &Data::default(), NOW, f32::MAX)), [&Action::Open(Page::Usage), &Action::Dismiss]);
    }

    #[test]
    fn a_new_version_waits_for_a_click() {
        let new = crate::update::Release { version: "9.0.0".into(), sha256: String::new() };
        let offers = |update: Update| {
            let page = panel(Page::Usage, &Data { update, usage: sample(), ..Default::default() }, &CLOCK, f32::MAX);
            inside(&page);
            [Action::Update, Action::OpenRelease].map(|action| actions(&page).contains(&&action))
        };
        assert_eq!(offers(Update::None), [false; 2]);
        assert_eq!(offers(Update::Found(new.clone())), [true; 2]);
        assert_eq!(offers(Update::Failed(new.clone(), "x".into())), [true; 2]);
        assert_eq!(offers(Update::Working(new)), [false; 2], "不能按兩次");
    }

    #[test]
    fn every_port_can_be_found() {
        let port = |port, name: &str| Port { port, name: name.into() };
        let mut system = crate::system::tests::sample();
        system.wsl = Wsl::Off;
        system.machine.as_mut().unwrap().ports = (0..17).map(|n| port(8000 + n, "python3")).chain([port(9222, "Chrome")]).collect();
        let mut data = Data { system, ..Default::default() };
        let look = |data: &Data| {
            let s = panel(Page::System, data, &CLOCK, f32::MAX);
            inside(&s);
            let listed = s.items.iter().filter(|i| matches!(i, Item::Text { text, bold: true, .. } if text.parse::<u16>().is_ok_and(|n| n >= 8000))).count();
            (listed, s.h, actions(&s).into_iter().cloned().collect::<Vec<_>>())
        };
        let (listed, _, offered) = look(&data);
        assert!(listed == 15 && offered.contains(&Action::AllPorts(true)) && offered.contains(&Action::Search));
        data.touch.ports.all = true;
        assert!(look(&data).0 == 18 && look(&data).2.contains(&Action::AllPorts(false)));
        data.touch.ports = PortView { typing: true, ..Default::default() };
        let (listed, h, _) = look(&data);
        assert_eq!(listed, 18);
        for (query, count) in [("9222", 1), ("chro", 1), ("80", 17), ("沒有這個", 0), (" PYTHON ", 17)] {
            data.touch.ports.query = query.into();
            let (listed, now, offered) = look(&data);
            assert_eq!((listed, now), (count, h), "{query}：打字時高度不變");
            assert!(offered.contains(&Action::ClearSearch));
        }
        let mut view = PortView::default();
        view.add("92\r\n22\t");
        assert_eq!(view.query, "9222");
        view.add(&"長".repeat(99));
        assert_eq!(view.query.chars().count(), 40);
        view.add("x");
        assert!(view.query.ends_with('長'));
    }

    #[test]
    fn offers_to_install_what_is_missing() {
        let offers = |setup: Setup| {
            let page = panel(Page::Usage, &Data { setup, ..Default::default() }, &CLOCK, f32::MAX);
            inside(&page);
            [Action::Install, Action::Installed].map(|action| actions(&page).contains(&&action))
        };
        assert_eq!(offers(Setup::Ready), [false, false]);
        for setup in [Setup::Missing, Setup::Old, Setup::Broken, Setup::Failed("x".into())] {
            assert_eq!(offers(setup), [true, false]);
        }
        assert_eq!(offers(Setup::Working), [false, false], "不能按兩次");
        assert_eq!(offers(Setup::Done(vec!["Claude：已設定".into()])), [false, true]);
        assert_eq!(offers(Setup::Partly(vec!["Claude：沒有修改".into()])), [true, true]);
    }

    #[test]
    fn the_log_button_answers_at_once() {
        let says = |opening_log| {
            let scene = panel(Page::Settings, &Data { opening_log, ..Default::default() }, &CLOCK, f32::MAX);
            let has = |wanted: &str| scene.items.iter().any(|item| matches!(item, Item::Text { text, .. } if text == wanted));
            [has("開啟日誌"), has("開啟中")]
        };
        assert_eq!([says(false), says(true)], [[true, false], [false, true]]);
    }

    #[test]
    fn a_near_miss_still_counts() {
        let data = Data { usage: sample(), ..Default::default() };
        let usage = panel(Page::Usage, &data, &CLOCK, f32::MAX);
        let under = |s: &Scene, x: f32, y: f32| s.button(x, y).map(|(_, action)| action.clone());
        for (at, action) in &usage.buttons[..PAGES.len()] {
            assert_eq!(under(&usage, at.x + 5.0, 0.0).as_ref(), Some(action), "滑鼠甩到螢幕最上緣也點得到");
        }
        let settings = panel(Page::Settings, &data, &CLOCK, f32::MAX);
        let find = |wanted: &dyn Fn(&Action) -> bool| settings.buttons.iter().find(|(_, action)| wanted(action)).unwrap();
        let (at, action) = find(&|a| matches!(a, Action::Set(new) if new.refresh_minutes == 30));
        assert_eq!(under(&settings, at.x + 5.0, at.y - 7.0).as_ref(), Some(action));
        let (at, _) = find(&|a| *a == Action::Quit);
        assert_eq!(under(&settings, at.x + 5.0, at.y - 2.0), None, "結束要真的點在按鈕上");
        let (at, _) = find(&|a| *a == Action::Uninstall);
        assert_eq!(under(&settings, at.x + 5.0, at.y - 2.0), None);
    }

    #[test]
    fn removing_cannot_be_started_twice() {
        let has = |removing, setup| {
            let data = Data { removing, setup, ..Default::default() };
            let update = Update::Working(crate::update::Release { version: "9.0.0".into(), sha256: String::new() });
            let busy = Data { update, ..data.clone() };
            assert!(!actions(&panel(Page::Settings, &busy, &CLOCK, f32::MAX)).contains(&&Action::Uninstall));
            actions(&panel(Page::Settings, &data, &CLOCK, f32::MAX)).contains(&&Action::Uninstall)
        };
        assert_eq!([has(false, Setup::Ready), has(true, Setup::Ready), has(false, Setup::Working)], [true, false, false]);
    }

    #[test]
    fn a_speed_of_zero_counts_as_off() {
        let mut data = Data { touch: Touch { section: Section::Look, ..Default::default() }, ..Default::default() };
        let off = |data: &Data| {
            let page = panel(Page::Settings, data, &CLOCK, f32::MAX);
            page.items.iter().any(|i| matches!(i, Item::Text { text, bold: true, .. } if text == "關"))
        };
        assert!(!off(&data));
        data.settings.motion.speed = 0.0;
        assert!(off(&data));
    }

    #[test]
    fn the_rest_state_says_who_is_waiting() {
        let text = |sessions: &Sessions| {
            let s = waiting(sessions, NOW);
            inside(&s);
            s.items.iter().find_map(|i| if let Item::Text { text, .. } = i { Some(text.clone()) } else { None }).unwrap()
        };
        let mut sessions = crate::sessions::tests::sample(NOW);
        assert_eq!(text(&sessions), "用量收集器 在等你回覆");
        sessions = crate::sessions::tests::asking(NOW, "x");
        assert_eq!(text(&sessions), "用量收集器 在等你核准");
        let other = crate::sessions::Session { project: "很長".repeat(40), ..sessions.sessions["claude:1"].clone() };
        sessions.sessions.insert("claude:2".into(), other);
        assert_eq!(text(&sessions), "2 個在等你回覆");
        sessions.approvals = Default::default();
        sessions.sessions.remove("claude:1");
        assert!(text(&sessions).contains("很長"));
    }

    #[test]
    fn the_heat_map_answers_the_mouse() {
        let mut data = Data::default();
        data.usage.activity = Activity { days: vec![4, 5], hours: vec![vec![30.0; 24], vec![0.0; 24]], total: 720.0, ..Default::default() };
        let says = |data: &Data, words: &str| {
            let page = panel(Page::Activity, data, &CLOCK, f32::MAX);
            inside(&page);
            assert!(page.items.iter().any(|i| matches!(i, Item::Text { text, .. } if text.contains(words))), "沒有「{words}」");
            page
        };
        let page = says(&data, "拖曳看小計");
        let (at, _) = page.grid.unwrap();
        let (cell, place) = page.cell(at.x + at.w / 24.0 * 9.5, at.y + 2.0).unwrap();
        assert!(cell == (0, 9) && place.contains(at.x + at.w / 24.0 * 9.5, at.y + 2.0));
        assert_eq!(page.cell(-50.0, 9999.0).unwrap().0, (1, 0), "拖到外面就算最靠近的");
        data.touch.cell = Some(cell);
        says(&data, "週五 9 點到 10 點，跑了 30 分鐘");
        data.touch.block = Some(((1, 11), (0, 9)));
        let page = says(&data, "週五到週六 9 點到 12 點，跑了 1 小時 30 分");
        assert_eq!(page.items.iter().filter(|i| matches!(i, Item::Fill { ink: Ink::Faint(_), .. })).count(), 48 - 6);
    }

    #[test]
    fn a_project_can_be_continued_or_started_anew() {
        let mut data = Data { usage: sample(), launchpad: crate::launch::tests::sample(NOW), ..Default::default() };
        let start = |project: &str, account: &str, session: Option<&str>| {
            Action::Start(Start { project: project.into(), account: account.into(), session: session.map(Into::into) })
        };
        let page = |data: &Data| {
            let page = panel(Page::Launch, data, &CLOCK, f32::MAX);
            inside(&page);
            actions(&page).into_iter().filter(|a| matches!(a, Action::Start(_) | Action::Jump(_) | Action::Shortcut(_))).cloned().collect::<Vec<_>>()
        };
        assert_eq!(data.usage.recommended(NOW, |_| true).as_deref(), Some("agy"), "快重置、還剩很多");
        // 這裡沒有 agy 的帳號，在剩下的裡面挑
        assert_eq!(data.usage.recommended(NOW, |id| id != "agy").as_deref(), Some("codex"));
        assert_eq!(page(&data), [start("a", "codex", None), Action::Jump("claude:1".into()), start("b", "codex", None), start("b", "claude", Some("s-b"))]);
        let mut gone = data.clone();
        gone.launchpad.accounts.remove(0);
        assert!(!page(&gone).contains(&start("b", "claude", Some("s-b"))), "帳號移除了就不能繼續");
        data.settings.launch.account = Some("codex".into());
        data.settings.shortcuts = (0..9).map(|n| crate::launch::Shortcut { name: format!("捷徑 {n}"), ..Default::default() }).collect();
        data.running = vec!["捷徑 1".into()];
        let all = page(&data);
        assert!(all.contains(&start("b", "codex", None)) && all.contains(&start("b", "claude", Some("s-b"))), "接續的對話用原本的帳號");
        assert_eq!(all.iter().filter(|a| matches!(a, Action::Shortcut(_))).count(), 9);
        page(&Data::default());
    }

    #[test]
    fn a_short_screen_scrolls_the_rest() {
        let account = |n: usize| Account { id: format!("c{n}"), name: format!("Claude {n}"), place: "wsl".into(), folder: String::new(), ready: true };
        let mut data = Data { accounts: (0..5).map(account).collect(), sessions: crate::sessions::tests::asking(NOW, &"x".repeat(900)), ..Default::default() };
        data.settings.away.command = Some("x".into());
        data.touch.section = Section::Accounts;
        for page in [Page::Settings, Page::Work] {
            data.touch.page = 0.0;
            let all = actions(&panel(page, &data, &CLOCK, f32::MAX)).len();
            let first = panel(page, &data, &CLOCK, 420.0);
            inside(&first);
            assert!(first.h == 420.0 && first.overflow > 0.0 && first.buttons.len() < all);
            let last = actions(&panel(page, &data, &CLOCK, f32::MAX)).last().map(|a| (*a).clone()).unwrap();
            data.touch.page = first.overflow + 99.0;
            let end = panel(page, &data, &CLOCK, 420.0);
            inside(&end);
            assert!(actions(&end).contains(&&last) && actions(&end).contains(&&Action::Open(Page::Usage)), "捲到底看得到最後一個按鈕，分頁列還在");
        }
    }

    #[test]
    fn what_is_above_the_cards_stays_while_scrolling() {
        use crate::checkup::{Check, Checkup};
        let settings = Data::default();
        let mut checkup =
            Data { checkup: Checkup { running: false, checks: (0..9).map(|n| Check::bad(format!("{n}"), "x", true)).collect() }, ..Default::default() };
        checkup.touch.check = true;
        for (mut data, kept) in [(settings, Action::Section(Section::Look)), (checkup, Action::Install)] {
            let place = |data: &Data, height| {
                let s = panel(Page::Settings, data, &CLOCK, height);
                inside(&s);
                s.buttons.iter().find(|(_, a)| *a == kept).map(|(at, _)| *at)
            };
            let usual = place(&data, f32::MAX);
            data.touch.page = 9999.0;
            assert!(usual.is_some() && place(&data, 420.0) == usual, "{kept:?}");
            assert_eq!(place(&data, 190.0), None, "剩太少時一起捲，不然看不到內容");
        }
    }

    #[test]
    fn only_the_tabs_stay_while_usage_scrolls() {
        let mut data = Data { usage: sample(), ..Default::default() };
        let top = panel(Page::Usage, &data, &CLOCK, 300.0);
        data.touch.page = 72.0;
        let down = panel(Page::Usage, &data, &CLOCK, 300.0);
        let refresh = |s: &Scene| s.buttons.iter().any(|(_, action)| *action == Action::Refresh);
        assert!(top.overflow > 0.0 && refresh(&top) && !refresh(&down), "「重查」不能留在原位蓋住別的");
    }

    #[test]
    fn several_requests_show_as_much_as_fits() {
        let text: String = (0..9).map(|n| format!("<{n}>\n")).collect();
        let mut data = Data { sessions: crate::sessions::tests::asking(NOW, &text), ..Default::default() };
        let other = data.sessions.approvals.requests["r1"].clone();
        data.sessions.approvals.requests.insert("r2".into(), other);
        let hidden = |height| {
            let s = panel(Page::Work, &data, &CLOCK, height);
            s.scrolls.iter().filter(|(_, name, _)| name == "r1" || name == "r2").count()
        };
        let all = panel(Page::Work, &data, &CLOCK, f32::MAX).h;
        assert_eq!((hidden(f32::MAX), hidden(all - 1.0)), (0, 2), "放得下就全部寫出來，不必捲");
        assert!(panel(Page::Work, &data, &CLOCK, all - 1.0).overflow == 0.0, "少列幾行就不必捲整頁");
    }

    #[test]
    fn quiet_hours_show_only_while_they_count() {
        let says = |daily| {
            let mut data = Data { touch: Touch { section: Section::Alerts, ..Default::default() }, ..Default::default() };
            data.settings.quiet.daily = daily;
            let s = panel(Page::Settings, &data, &CLOCK, f32::MAX);
            (texts(&s).contains(&"幾點開始"), texts(&s).contains(&"22:00 到 08:00"))
        };
        assert_eq!([says(false), says(true)], [(false, true), (true, true)]);
    }

    #[test]
    fn names_in_the_trend_line_up() {
        let mut usage = sample();
        for (n, row) in usage.trend.rows.iter_mut().enumerate() {
            (row.change, row.unused) = (Some(5.0), (n % 2 == 0).then_some(12.0));
        }
        let (s, rows) = (panel(Page::Trend, &Data { usage: usage.clone(), ..Default::default() }, &CLOCK, f32::MAX), &usage.trend.rows);
        let tops: Vec<_> =
            rows.iter().filter_map(|row| s.items.iter().find(|i| matches!(i, Item::Text { text, .. } if *text == row.name))).map(|i| i.at().y).collect();
        assert!(tops.len() > 1 && tops.windows(2).all(|two| two[1] - two[0] == tops[1] - tops[0]), "{tops:?}");
    }

    #[test]
    fn the_suggested_one_comes_first() {
        let mut usage = sample();
        usage.providers.last_mut().unwrap().windows.rotate_left(2);
        let page = panel(Page::Usage, &Data { usage: usage.clone(), ..Default::default() }, &CLOCK, f32::MAX);
        let names: Vec<_> =
            page.items.iter().filter_map(|i| if let Item::Text { text, size: 15.0, bold: true, .. } = i { Some(text.as_str()) } else { None }).collect();
        assert_eq!(names[..2], ["Antigravity · Gemini", "Antigravity · Claude／GPT"], "{names:?}");
        assert_eq!(names.len(), usage.pools().len());
    }

    #[test]
    fn a_page_is_cut_between_its_cards() {
        let page = panel(Page::Settings, &Data::default(), &CLOCK, f32::MAX);
        let bands = page.bands();
        assert!(bands.len() == 6 && bands[0] == (0.0, page.fixed) && bands.last().unwrap().1 == page.h, "{bands:?}");
        assert!(bands.windows(2).all(|two| two[0].1 == two[1].0), "不能有空隙，也不能重疊");
        assert_eq!(line(&Data::default(), NOW).bands().len(), 1);
    }

    #[test]
    fn refreshing_shows_until_there_is_an_answer() {
        let mut data = Data { usage: sample(), ..Default::default() };
        let offers = |data: &Data| actions(&panel(Page::Usage, data, &CLOCK, f32::MAX)).contains(&&Action::Refresh);
        assert!(offers(&data));
        data.refreshing = true;
        assert!(!offers(&data));
        (data.refreshing, data.refreshed) = (false, true);
        assert!(!offers(&data) && panel(Page::Usage, &data, &CLOCK, f32::MAX).mark.is_some_and(|(_, mark)| mark == Mark::Done));
    }

    #[test]
    fn a_limit_of_one_model_is_shown_with_the_reason_it_is_old() {
        let mut usage = crate::usage::tests::with_model(sample(), 3.0);
        usage.providers[0].windows[0].error = Some("查額外額度的指令失敗：".repeat(9));
        let data = Data { usage, ..Default::default() };
        let scene = panel(Page::Usage, &data, &CLOCK, f32::MAX);
        inside(&scene);
        let text = |start: &str| scene.items.iter().find(|item| matches!(item, Item::Text { text, .. } if text.starts_with(start)));
        let (Some(name), Some(why)) = (text("Fable 每週"), text("查額外額度")) else { panic!("沒有顯示") };
        assert!(why.at().y > name.at().y);
        assert!(matches!(why, Item::Text { text, .. } if text.ends_with('…')), "放不下就截短");
        for kind in [Pill::All, Pill::Tightest] {
            assert_eq!(pill(&data, kind, &CLOCK), pill(&Data { usage: sample(), ..Default::default() }, kind, &CLOCK), "平時不顯示單一模型的");
        }
    }

    #[test]
    fn the_trend_can_show_a_month() {
        let mut data = Data { usage: sample(), ..Default::default() };
        let page = |data: &Data| panel(Page::Trend, data, &CLOCK, f32::MAX);
        let has = |s: &Scene, wanted: &str| s.items.iter().any(|item| matches!(item, Item::Text { text, .. } if text == wanted));
        let week = page(&data);
        assert!(has(&week, "比上週多 11%") && has(&week, "週五".trim_start_matches('週')) && actions(&week).contains(&&Action::Month(true)));
        data.touch.month = true;
        let month = page(&data);
        inside(&month);
        assert!(has(&month, "12/25") && has(&month, "11/27") && month.h == week.h);
        for (change, said) in [(-3.0, "比上週少 3%"), (0.4, "和上週差不多")] {
            data.usage.trend.rows[0].change = Some(change);
            assert!(has(&page(&data), said));
        }
        data.usage.trend.dates.clear();
        let old = page(&data);
        assert!(has(&old, "最近 7 天的用量") && !actions(&old).contains(&&Action::Month(true)), "舊的收集器只有 7 天");
    }

    #[test]
    fn offers_the_screens_that_are_connected() {
        let screen = |n: i32| Screen { id: format!("id{n}"), left: n * 100, main: n == 1, ..Default::default() };
        let mut data = Data { touch: Touch { section: Section::Look, ..Default::default() }, ..Default::default() };
        let page = |data: &Data| panel(Page::Settings, data, &CLOCK, f32::MAX);
        let says = |s: &Scene, wanted: &str| s.items.iter().any(|item| matches!(item, Item::Text { text, .. } if text == wanted));
        assert!(says(&page(&data), "現在只有一個螢幕"));
        data.screens = (0..3).map(screen).collect();
        let s = page(&data);
        assert!(says(&s, "第 1 個") && !says(&s, "第 2 個") && says(&s, "第 3 個"), "第 2 個就是主螢幕");
        assert!(actions(&s).iter().any(|a| matches!(a, Action::Set(new) if new.place.screen == "id2")));
        data.settings.place.screen = "gone".into();
        assert!(says(&page(&data), "沒有接上，先用主螢幕"));
    }

    #[test]
    fn numbers_from_last_time_look_different() {
        let inks = |error: Option<&str>, all: bool| {
            let mut usage = sample();
            let provider = &mut usage.providers[0];
            provider.windows.truncate(1);
            if all {
                provider.error = error.map(Into::into)
            } else {
                provider.windows[0].error = error.map(Into::into)
            }
            usage.providers.truncate(1);
            let s = panel(Page::Usage, &Data { usage, ..Default::default() }, &CLOCK, f32::MAX);
            let bars = s.items.iter().filter_map(|item| if let Item::Bar { ink, .. } = item { Some(*ink) } else { None }).collect::<Vec<_>>();
            (bars, texts(&s).contains(&"上次剩"))
        };
        assert!(!inks(None, false).1 && inks(None, false).0 != [Ink::Dim]);
        for all in [false, true] {
            assert_eq!(inks(Some("連不上"), all), (vec![Ink::Dim], true));
        }
    }

    #[test]
    fn a_failed_turn_is_not_waiting_for_you() {
        let mut data = Data { sessions: crate::sessions::tests::sample(NOW), ..Default::default() };
        data.sessions.sessions.get_mut("claude:1").unwrap().state = crate::sessions::State::Failed;
        let work = panel(Page::Work, &data, &CLOCK, f32::MAX);
        let said = texts(&work);
        assert!(said.contains(&"1 個出錯停下來") && said.contains(&"另外 1 個執行中，1 個剛做完") && said.contains(&"出錯了"), "{said:?}");
        assert!(!said.contains(&"等你回覆"));
    }

    #[test]
    fn everything_missed_fits_in_one_alert() {
        for n in [2, 6, 40] {
            let list = vec![("Claude Code 在等你回覆".repeat(4), "很長的專案名稱，花了 9 分鐘".repeat(4)); n];
            let alert = Alert { title: t!("錯過了 {n} 則提醒", n = n), body: String::new(), about: Some(About::Missed(list)), mood: None };
            let s = toast(&alert, &Data::default(), NOW, f32::MAX);
            inside(&s);
            assert!(s.h < 300.0 && s.items.iter().any(|item| matches!(item, Item::Text { text, .. } if text == "還有 34 則")) == (n == 40));
        }
    }

    fn texts(s: &Scene) -> Vec<&str> {
        s.items.iter().filter_map(|item| if let Item::Text { text, .. } = item { Some(text.as_str()) } else { None }).collect()
    }

    #[test]
    fn a_day_without_hours_cannot_be_pointed_at() {
        let activity = Activity { days: vec![4, 5], hours: vec![vec![30.0; 24]], ..Default::default() };
        let mut data = Data { usage: Snapshot { activity, ..Default::default() }, ..Default::default() };
        let s = panel(Page::Activity, &data, &CLOCK, f32::MAX);
        let (at, days) = s.grid.unwrap();
        assert_eq!((days, s.cell(at.x, at.y + 999.0).unwrap().0), (1, (0, 0)));
        // 上次的資料有這一天
        data.touch.cell = Some((1, 3));
        panel(Page::Activity, &data, &CLOCK, f32::MAX);
    }

    #[test]
    fn an_account_keeps_its_name_on_the_pill() {
        let mut usage = sample();
        (usage.providers[0].id, usage.providers[0].name) = ("claude-2".into(), "Claude work".into());
        let s = all(&usage, NOW);
        let names: Vec<_> = texts(&s).into_iter().map(|text| text.rsplit_once(' ').unwrap().0).collect();
        assert_eq!(names, ["Claude work", "Codex", "agy"]);
    }

    #[test]
    fn a_long_name_does_not_hide_what_it_waits_for() {
        let mut sessions = crate::sessions::tests::sample(NOW);
        sessions.sessions.get_mut("claude:1").unwrap().name = Some("把登入流程改成支援多個帳號並補上測試".repeat(2));
        let s = waiting(&sessions, NOW);
        let [text] = texts(&s)[..] else { panic!() };
        assert!(text.starts_with("把登入") && text.ends_with("… 在等你回覆") && text_width(text, 14.0) <= 300.0, "{text}");
    }

    #[test]
    fn what_went_wrong_moves_with_the_page() {
        let mut data = Data { usage: sample(), notice: Some("WSL 沒開".into()), ..Default::default() };
        let at = |data: &Data| panel(Page::Usage, data, &CLOCK, 300.0).complaint;
        let before = at(&data).unwrap();
        data.touch.page = 10.0;
        assert_eq!(at(&data).map(|now| now.y), Some(before.y - 10.0));
        data.touch.page = 200.0;
        assert_eq!(at(&data), None);
    }

    #[test]
    fn says_why_there_are_no_extra_limits() {
        let mut data = Data { usage: sample(), ..Default::default() };
        let says = |data: &Data| {
            let s = panel(Page::Usage, data, &CLOCK, f32::MAX);
            inside(&s);
            texts(&s).iter().filter(|text| **text == "連不上").count()
        };
        data.usage.extra_error = Some("連不上".into());
        assert_eq!(says(&data), 1);
        data.usage.providers[0].windows[0].error = Some("連不上".into());
        assert_eq!(says(&data), 1, "額度下面寫過了");
    }

    #[test]
    fn a_short_screen_still_lists_extra_limits() {
        let mut data = Data { usage: sample(), ..Default::default() };
        let extra = Window {
            model: Some("Gemini · Pro".into()),
            label: "Gemini · Pro 每週".into(),
            error: Some("登入過期".into()),
            ..data.usage.providers[2].windows[1].clone()
        };
        data.usage.providers[2].windows.push(extra);
        data.usage.extra_error = Some("登入過期".into());
        for height in [900.0, 600.0, 400.0] {
            data.touch.page = 0.0;
            let mut seen = String::new();
            loop {
                let s = panel(Page::Usage, &data, &CLOCK, height);
                seen += &texts(&s).join("|");
                if data.touch.page >= s.overflow {
                    break;
                }
                data.touch.page += 40.0;
            }
            assert!(seen.contains("Gemini · Pro 每週") && seen.contains("登入過期"), "{height}");
        }
    }

    #[test]
    fn only_extra_limits_are_not_no_data() {
        let mut usage = sample();
        usage.providers.truncate(1);
        usage.providers[0].windows.truncate(1);
        usage.providers[0].windows[0].model = Some("Opus".into());
        let mut data = Data { usage, ..Default::default() };
        let title = |data: &Data| {
            texts(&panel(Page::Usage, data, &CLOCK, f32::MAX))
                .iter()
                .find(|t| ["額外的額度", "現在沒辦法建議", "還沒有用量資料"].contains(t))
                .map(ToString::to_string)
        };
        assert_eq!(title(&data).as_deref(), Some("額外的額度"));
        let main = Window { model: None, used_percent: None, remaining_amount: Some(25.0), ..data.usage.providers[0].windows[0].clone() };
        data.usage.providers[0].windows = vec![main];
        assert_eq!(title(&data).as_deref(), Some("現在沒辦法建議"));
    }

    #[test]
    fn a_long_reason_can_be_read() {
        let why = "寫不進檔案：磁碟滿了。有你改過或同名的檔案換成新版了，原本的留在 WSL 的 /home/someone/.local/share/ebbisle/replaced-1".repeat(3);
        let mut s = Scene::new(PANEL_W, 0.0, ROUND);
        s.h = setup_card(&mut s, 0.0, &Setup::Failed(why.clone()));
        inside(&s);
        assert!(texts(&s).concat().replace(' ', "").contains(&why.replace(' ', "")));
    }

    #[test]
    fn darker_means_busier() {
        assert_eq!([0.0, 1.0, 15.0, 16.0, 45.0, 60.0, 180.0].map(heat), [0, 1, 1, 2, 3, 4, 4]);
        let mut activity = Activity { days: vec![4], hours: vec![vec![0.0; 24]], ..Default::default() };
        assert_eq!(activity.busiest(), None);
        activity.hours[0][14] = 30.0;
        assert_eq!(activity.busiest(), Some((4, 14)));
    }

    #[test]
    fn the_percentage_is_never_cut_off() {
        let mut usage = sample();
        let name = "很長的帳號名稱 Claude 工作用".repeat(3);
        for n in 0..8 {
            let mut account = usage.providers[0].clone();
            (account.id, account.name) = (format!("c{n}"), name.clone());
            usage.providers.push(account);
        }
        usage.providers[0].name = name;
        let data = Data { usage, ..Default::default() };
        for kind in [Pill::Tightest, Pill::All] {
            let s = pill(&data, kind, &CLOCK);
            inside(&s);
            assert!(s.w <= 540.0, "{kind:?} 寬 {}", s.w);
            for item in &s.items {
                let Item::Text { at, text, size, .. } = item else { continue };
                assert!(text_width(text, *size) <= at.w + 0.01, "{text} 會被截掉");
            }
        }
    }

    #[test]
    fn many_accounts_still_fit() {
        let mut usage = sample();
        for n in 2..5 {
            let mut account = usage.providers[0].clone();
            (account.id, account.name) = (format!("claude-{n}"), format!("Claude 第 {n} 個帳號"));
            usage.providers.push(account);
        }
        let data = Data { usage, ..Default::default() };
        let all = pill(&data, Pill::All, &CLOCK);
        inside(&all);
        assert!(all.w <= 540.0);
        assert!(panel(Page::Usage, &data, &CLOCK, 900.0).h <= 900.0);
    }

    #[test]
    fn a_long_list_is_shortened_to_fit_the_screen() {
        let mut usage = sample();
        for n in 0..3 {
            let mut extra = usage.providers[1].windows[0].clone();
            (extra.id, extra.label) = (format!("x{n}"), format!("Spark {n} · 5 小時"));
            usage.providers[1].windows.push(extra);
        }
        let data = Data { usage, ..Default::default() };
        assert!(panel(Page::Usage, &data, &CLOCK, f32::MAX).h > 700.0);
        assert!(panel(Page::Usage, &data, &CLOCK, 700.0).h <= 700.0);
    }
}
