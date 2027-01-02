//! 小島的行為：什麼時候縮成細線、展開、提醒、隱藏。

use super::collector::{APPROVALS, Ask, Errand, LATEST, Report, SESSIONS};
use super::files::SETTINGS;
use super::pets::{self, Loaded};
use super::render::{Pose, Renderer, STACK_STEP, Swap};
use super::treat::{self, Food, Treats};
use super::update::{self, Look, Seen};
use super::window::{Started, Threads};
use super::{desktop, files, tray, window};
use ebbisle::alerts::{About, Alert, Outbox, Said};
use ebbisle::approvals::{Approval, Approvals, Choice, Stage};
use ebbisle::checkup::Checkup;
use ebbisle::i18n;
use ebbisle::launch::Launchpad;
use ebbisle::motion::{self, Lift, Motion, Squeeze, Start as Change};
use ebbisle::pet::{self, Mood};
use ebbisle::place::{MOUSE, Screen};
use ebbisle::quiet::Missed;
use ebbisle::scene::{self, Action, Cell, Countdown, Data, Ink, Page, PortView, Reading, Rect, Scene};
use ebbisle::sessions::Sessions;
use ebbisle::settings::{Rest, Settings, Theme, Treat, Updates};
use ebbisle::setup::{Setup, VERSION};
use ebbisle::system::System;
use ebbisle::update::{Checked, Release, Update};
use ebbisle::usage::{Snapshot, TIGHT};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs::File;
use std::io::ErrorKind;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{HCURSOR, IDC_ARROW, LoadCursorW, SetCursor};

/// 以下都以「幾次 tick」計，一次是 window::TICK_MS。
const OPEN_AFTER: u32 = 2;
const CLOSE_AFTER: u32 = 3;
/// 更新後開了這麼久都沒當掉，才算開得起來。
const READY_AFTER: u32 = 20;
/// 在搜尋框裡，滑鼠移開又這麼久沒打字才收起來。
const CLOSE_TYPING: u32 = 100;
/// 按了按鈕收起來之後，這段時間經過小島不展開；多半是要去點底下的視窗。
const SHY_FOR: u32 = 10;
const TOAST_FOR: u32 = 70;
/// 等著核准的提醒留久一點，要看完指令才能決定。
const ASK_FOR: u32 = 200;
/// 按鈕出現或換位置後這麼久才收答案，免得正好在點別的東西時誤按。
const STEADY: Duration = Duration::from_secs(1);
const CHECK_FULLSCREEN: u32 = 4;
/// 滑鼠在別的螢幕停這麼久，小島才跟過去。
const FOLLOW_AFTER: u32 = 4;
const REDRAW: u32 = 200;
const CHECK_SESSIONS: u32 = 7;
const REST_AFTER: u32 = 100;
const REBUILD: u32 = 33;
/// 按了「永遠允許」之後，這段時間內可以取消。
const HOLD: u32 = 20;
/// 「取消」出現在剛按的位置，倒數開始後這麼久內按的算是連點。
const TWICE: u32 = 3;
/// 送出後，結果顯示這麼久。
const DONE_FOR: u32 = 9;
/// 重查或複製的結果在按鈕上顯示這麼久。
const TICKED_FOR: u32 = 8;
/// 滑鼠滾一格捲幾行。
const LINES_PER_NOTCH: i32 = 3;
/// 捲整頁時，一行多高。
const PAGE_LINE: f32 = 24.0;
/// 連續失敗這麼多次就通知使用者（只通知一次）。
const GIVE_NOTICE: u32 = 4;
/// 展開時資料超過這個秒數就順便更新。
const REFRESH_IF_OLDER: i64 = 60;
const POKE_FOR: u32 = 13;
const BUTTON_RADIUS: f32 = 8.0;
/// 比這個高的不是按鈕，是整列。
const CAPSULE: f32 = 38.0;
/// 重查後，數字滾到新的要多久。
const ROLL: Duration = Duration::from_millis(600);
const PROJECTS: &str = "projects.json";
const READY: &str = "ready.lock";
const MISSED: &str = "missed.json";
/// 鎖定螢幕多少次 CHECK_SESSIONS 後算離開，大約半分鐘；太短的話，管理員權限的確認畫面也會算進去。
const LOCKED_LONG: u32 = 30;
/// 滑鼠在寵物上時的不透明度。
const SEE_THROUGH: f32 = 0.35;

#[derive(Clone, Copy, PartialEq)]
enum View {
    Closed,
    Panel(Page),
    Toast,
}

/// 滑鼠左鍵按著的東西。
#[derive(Clone, PartialEq)]
enum Grip {
    Nothing,
    Button(Action),
    /// 從熱力圖的這一格開始拖。
    Grid(Cell),
}

#[derive(Clone, Copy, PartialEq)]
enum Timing {
    /// 停在已經過了多久的地方。
    Paused(u32),
    /// 到這個 tick 結束。
    Until(u32),
}

/// 剛更新完，要不要接著更新 WSL 裡的；使用者按「更新」時已經同意了。
#[derive(Clone, Copy, PartialEq)]
enum Finish {
    No,
    /// 等新版取代了舊的檔案。沒有取代的話，下次開啟的舊版會配上新的收集器。
    Waiting,
    Now,
}

/// 視窗裡接得住滑鼠的範圍。
#[derive(Clone, Copy, PartialEq)]
struct Reach {
    /// 小島的大小；`None` 是全部穿過去。
    area: Option<(f32, f32)>,
    pet: bool,
    scale: f32,
}

pub struct App {
    hwnd: HWND,
    renderer: Option<Renderer>,
    /// 連續幾次建立不了繪圖裝置。
    failures: u32,
    threads: Threads,
    pub data: Data,
    /// sessions.json 和 requests.json 上次讀到的版本。
    sessions_seen: [Option<SystemTime>; 2],
    /// 已經回答、但 hook 還沒收掉的詢問。
    answered: HashSet<String>,
    /// 按了「永遠允許」、還能取消的那一個，和送出的時間。
    holding: Option<(String, u32)>,
    /// 正在送出或顯示結果的詢問；hook 收掉後仍要留在畫面上。
    kept: BTreeMap<String, Approval>,
    /// 顯示完結果就收掉的詢問，和收掉的時間。
    leaving: Vec<(String, u32)>,
    /// 核准的按鈕從什麼時候開始沒變動。
    steady: Instant,
    /// 開啟時的設定，發行版是實際的名稱；連到哪個 WSL 以它為準，重開才換。
    began: Settings,
    /// 套用過的設定檔是什麼時候改的；None 是還沒套用，要再讀一次。
    settings_seen: Option<SystemTime>,
    said: Said,
    toasts: VecDeque<Alert>,
    missed: Missed,
    /// 占著時，Codex 的 hook 知道小島能馬上回答。
    ready: Option<File>,
    /// 今天這一段固定的勿擾，使用者提早關掉了。
    awake: bool,
    outbox: Outbox,
    /// 螢幕鎖住多久了，單位是 CHECK_SESSIONS。
    locked: u32,
    /// 人不在，提醒先留著等他回來看。
    held: bool,
    view: View,
    /// 用量正從舊的數字滾到新的：舊的，和開始的時間。
    rolling: Option<(Snapshot, Instant)>,
    /// 開關、選項和進度條正從這個樣子變過去，和開始的時間。
    tween: Option<(Change, Instant)>,
    /// 上次離開用量頁時的數字，下次從那裡開始動。
    glimpsed: Option<Snapshot>,
    /// 重查從什麼時候開始。
    asked: Option<Instant>,
    /// 按著或剛放開的按鈕。
    squeeze: Option<(Squeeze, Instant)>,
    /// 剛出錯的那一行從什麼時候開始晃。
    shaking: Option<Instant>,
    /// 重查的結果什麼時候收掉。
    ticked: Option<u32>,
    /// 複製的結果什麼時候收掉。
    copied: Option<u32>,
    /// 打字前在用的視窗，和上次打字的時間。
    typed: Option<(HWND, u32)>,
    started: Started,
    /// 新版已經開始取代舊的檔案。
    settled: bool,
    finish: Finish,
    /// 說明看到一半跳出提醒，看完要回到的那一頁。
    behind: Option<Page>,
    hidden: bool,
    /// 使用者把小島收起來了。
    stowed: bool,
    /// 目前是不是蓋在所有視窗上面；`None` 是要重新排一次。
    on_top: Option<bool>,
    /// 現在在哪個螢幕。
    screen: Screen,
    /// 小島中央的 x。
    middle: i32,
    /// 滑鼠到別的螢幕多久了；停一下才跟過去。
    strayed: u32,
    scale: f32,
    /// 目前小島的大小（DIP）。
    size: (f32, f32),
    /// 上次設定的滑鼠範圍；`None` 是要重新設定。
    reach: Option<Reach>,
    /// 視窗現在的範圍；小島還在縮時比 `reach` 大。連著變的時候要照這個算，不然會切到還沒縮完的小島。
    region: Option<(f32, f32)>,
    /// 什麼時候把視窗縮到這個範圍。
    shrink_at: Option<u32>,
    /// 滑鼠在小島上的位置（DIP）。
    pointer: Option<(f32, f32)>,
    grip: Grip,
    /// 滾輪還不足一行的部分；觸控板一次只送一點點。
    wheel: i32,
    /// 目前標出的按鈕，和倒數線的狀態；沒變就不必重設動畫。
    hovered: Option<(Rect, bool)>,
    timing: Option<(Rect, Timing)>,
    ticks: u32,
    /// 滑鼠停在上面（正）或離開（負）多久了。
    dwell: i32,
    /// 使用者按了按鈕才收起來的：什麼時候可以再展開；滑鼠也要先離開過。
    shy: Option<u32>,
    /// 目前的樣子維持多久了。
    since: u32,
    asked_at: i64,
    /// 上次畫的內容；沒變就不必重畫。
    drawn: Option<Scene>,
    /// 距離上次重畫多久了。
    quiet: u32,
    pet: Option<Loaded>,
    /// 畫不出寵物，正在重建繪圖裝置再試一次。
    pet_failed: bool,
    posed: Option<Pose>,
    /// 被點之後還要演多久。
    poked: u32,
    /// 滑鼠拿著食物，點擊歸寵物。
    feeding: bool,
    treats: Option<Treats>,
    pet_opacity: f32,
}

/// 設定，和設定檔哪裡寫錯了；寫錯就用上次的，不動那個檔案。
/// 還沒選過語言就依 Windows 選好再寫回去，收集器才知道。
pub fn load_settings() -> (Settings, Option<String>) {
    let (found, broken) = match files::settings() {
        Ok(Ok(found)) => (found, None),
        Ok(Err(why)) => (files::load(files::USED), Some(why)),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            // 先建立設定檔：下面寫不進去時，有檔案才會再試
            let new = with_language(Settings::default());
            files::save(SETTINGS, &new);
            (new, None)
        }
        Err(error) => (files::load(files::USED), Some(t!("讀不到檔案：{error}", error = error))),
    };
    let undecided = broken.is_none() && found.language.is_none();
    let settings = with_language(found);
    if broken.is_none()
        && let Err(why) = files::save_settings(&settings, undecided)
    {
        files::log(&why);
        // 收集器還在用舊的，小島也先用舊的
        return (with_language(files::load(files::USED)), Some(why));
    }
    (settings, broken)
}

fn with_language(mut settings: Settings) -> Settings {
    settings.language.get_or_insert_with(|| i18n::nearest(&desktop::language()).into());
    settings
}

/// 幾次 tick 是幾秒，不滿一秒算一秒。
fn seconds(ticks: u32) -> u32 {
    (ticks * window::TICK_MS).div_ceil(1000)
}

impl App {
    pub fn new(hwnd: HWND, settings: Settings, began: Settings, broken: Option<String>, started: Started, threads: Threads) -> Self {
        i18n::set(settings.language.as_deref());
        let sessions_seen = [SESSIONS, APPROVALS].map(files::modified);
        let settings_seen = if broken.is_none() { files::modified(SETTINGS) } else { None };
        let mut app = Self {
            hwnd,
            pet: load_pet(&settings),
            pet_failed: false,
            posed: None,
            poked: 0,
            feeding: false,
            treats: None,
            pet_opacity: 1.0,
            renderer: None,
            failures: 0,
            threads,
            data: Data {
                quiet: settings.quiet.is_on(&desktop::clock(), false),
                usage: files::load(LATEST),
                sessions: load_sessions(),
                launchpad: files::read::<Launchpad>(PROJECTS).filter(|pad| pad.is_from(&began)).unwrap_or_default(),
                settings,
                broken,
                reading: Reading { usage: true, ..Default::default() },
                ..Default::default()
            },
            began,
            sessions_seen,
            answered: HashSet::new(),
            holding: None,
            kept: BTreeMap::new(),
            leaving: Vec::new(),
            steady: Instant::now(),
            settings_seen,
            said: files::load("alerts.json"),
            toasts: VecDeque::new(),
            missed: files::load(MISSED),
            ready: None,
            awake: false,
            outbox: Outbox::default(),
            locked: 0,
            held: false,
            view: View::Closed,
            rolling: None,
            tween: None,
            glimpsed: None,
            asked: None,
            squeeze: None,
            shaking: None,
            ticked: None,
            copied: None,
            typed: None,
            started,
            settled: false,
            finish: if started == Started::Updated { Finish::Waiting } else { Finish::No },
            behind: None,
            hidden: false,
            stowed: false,
            on_top: None,
            screen: Screen::default(),
            middle: 0,
            strayed: 0,
            scale: 1.0,
            size: (0.0, 0.0),
            reach: None,
            region: None,
            shrink_at: None,
            pointer: None,
            grip: Grip::Nothing,
            wheel: 0,
            hovered: None,
            timing: None,
            ticks: 0,
            dwell: 0,
            shy: None,
            since: 0,
            asked_at: 0,
            drawn: None,
            quiet: 0,
        };
        app.place();
        app.warn_broken();
        app.greet();
        app
    }

    /// 依螢幕的大小和縮放擺好視窗，並重建繪圖。
    pub fn place(&mut self) {
        let place = &self.data.settings.place;
        self.data.screens = desktop::screens();
        if let Some(screen) = place.screen(&self.data.screens, desktop::cursor()) {
            (self.screen, self.scale) = (screen.clone(), screen.scale);
        }
        (self.middle, self.strayed) = (window::place(self.hwnd, place, &self.screen), 0);
        // 整個小島換了位置，按鈕也跟著換了
        self.protect_answers();
        self.reach = None;
        self.posed = None;
        self.on_top = None;
        self.show(true);
        self.follow_layer();
    }

    /// 答案的按鈕換了位置：一秒內不收，按著還沒放開的也不算。
    fn protect_answers(&mut self) {
        self.steady = Instant::now();
        if matches!(self.grip, Grip::Button(Action::Answer(..) | Action::Pick(..))) {
            self.grip = Grip::Nothing;
        }
    }

    /// 跟著滑鼠時，滑鼠在別的螢幕停一下就搬過去；正在看的時候不動。
    fn follow_mouse(&mut self) {
        let place = &self.data.settings.place;
        let away = place.screen == MOUSE && place.screen(&self.data.screens, desktop::cursor()).is_some_and(|one| one.id != self.screen.id);
        self.strayed = if away && self.view == View::Closed { self.strayed + 1 } else { 0 };
        if self.strayed > FOLLOW_AFTER {
            self.place();
        }
    }

    pub fn stowed(&self) -> bool {
        self.stowed
    }

    /// 收起或叫回小島。
    pub fn stow(&mut self, on: bool) {
        self.stowed = on;
        self.follow_ready();
        if on {
            self.change(View::Closed);
            tray::notify(self.hwnd, &t!("小島隱藏了。按系統匣圖示，或再開一次程式，就會回來"));
        }
        window::set_visible(self.hwnd, !on && !self.hidden);
        self.on_top = None;
        self.follow_layer();
    }

    /// 使用者又開了一次程式。
    pub fn call_back(&mut self) {
        self.stow(false);
        self.toasts.push_back(Alert { title: t!("ebbisle 在這裡"), body: t!("已經在執行了"), about: None, mood: Some(Mood::Poke) });
    }

    /// 沒有設定蓋在最上面時，展開和提醒才到最上面。
    fn follow_layer(&mut self) {
        let top = self.data.settings.topmost || self.view != View::Closed;
        if self.on_top != Some(top) {
            window::set_layer(self.hwnd, top);
            self.on_top = Some(top);
        }
    }

    pub fn report(&mut self, report: Report) {
        match &report {
            Report::Fresh(_) | Report::Failed(_) => self.data.reading.usage = false,
            Report::Accounts(_) => self.data.reading.accounts = false,
            Report::Projects(_) => self.data.reading.projects = false,
            _ => {}
        }
        match report {
            Report::Fresh(usage) => {
                let old = usage.still_old(&desktop::clock());
                if self.data.refreshing {
                    (self.data.refreshed, self.ticked) = (true, Some(self.ticks.wrapping_add(TICKED_FOR)));
                }
                self.refreshed(t!("用量已更新"), if old.is_empty() { t!("都是最新的") } else { old.join(&t!("，")) });
                files::save(LATEST, &usage);
                self.tell_refilled(&usage);
                let old = std::mem::replace(&mut self.data.usage, usage);
                self.data.notice = None;
                if self.view == View::Panel(Page::Usage) && !self.stowed && self.motion().is_on() {
                    self.rolling = Some((old, Instant::now()));
                    window::start_frames(self.hwnd);
                }
                let alerts = self.said.check(&self.data.usage, self.data.settings.alerts.low, &desktop::clock());
                files::save("alerts.json", &self.said);
                self.tell(alerts);
            }
            Report::Setup(new) => self.set_up(new),
            Report::Update(seen) => self.seen(seen),
            Report::Failed(reason) => {
                if self.data.refreshing && self.motion().shake > 0.0 {
                    self.shaking = Some(Instant::now());
                    window::start_frames(self.hwnd);
                }
                self.refreshed(t!("沒有查到用量"), reason.clone());
                self.data.notice = Some(reason);
            }
            Report::Machine(machine) => self.data.system.machine = Some(machine),
            Report::Wsl(wsl) => self.data.system.wsl = wsl,
            Report::Accounts(Ok(accounts)) => (self.data.accounts, self.data.accounts_notice) = (accounts, None),
            Report::Accounts(Err(why)) => self.data.accounts_notice = Some(why),
            Report::Projects(Ok(pad)) => {
                let pad = Launchpad { from: (self.began.distro.clone(), self.began.collector.clone()), ..pad };
                files::save(PROJECTS, &pad);
                (self.data.launchpad, self.data.launch_notice) = (pad, None);
            }
            Report::Projects(Err(why)) => self.data.launch_notice = Some(why),
            Report::Ran(name, result) => {
                self.data.running.retain(|one| *one != name);
                let said = match result {
                    Ok(None) => None,
                    Ok(Some(line)) => Some((t!("{name} 跑完了", name = name), line, Some(Mood::Done))),
                    Err(why) => Some((t!("{name} 失敗了", name = name), why, None)),
                };
                self.toasts.extend(said.map(|(title, body, mood)| Alert { title, body, about: None, mood }));
            }
            Report::Checked(checks) => self.data.checkup = Checkup { running: false, checks },
            Report::Removed(..) => self.data.removing = false,
            Report::LogOpened => self.data.opening_log = false,
            Report::Said(alert) => self.toasts.push_back(alert),
            Report::Answered(id, true) => {
                if let Some(Stage::Sending(choice)) = self.data.touch.answers.get(&id).copied() {
                    self.data.touch.answers.insert(id.clone(), Stage::Done(choice));
                    self.leaving.push((id, self.ticks.wrapping_add(DONE_FOR)));
                }
            }
            Report::Answered(id, false) => {
                self.data.touch.answers.remove(&id);
                self.kept.remove(&id);
                // 重讀檔案，看它是不是還在等
                self.sessions_seen = Default::default();
            }
        }
        self.show(false);
    }

    /// 剛更新完，或上次查到的新版還沒換。
    fn greet(&mut self) {
        let said = match self.started {
            Started::Normally | Started::Updated => None,
            Started::Restored => Some((t!("沒有更新成功"), t!("已經換回原本的版本"))),
        };
        self.toasts.extend(said.map(|(title, body)| Alert { title, body, about: None, mood: None }));
        let known: Checked = files::load(update::STATE);
        if let Some(new) = known.latest.filter(Release::is_new) {
            self.data.update = match self.started {
                Started::Restored => Update::Failed(new, t!("新版開不起來，已經換回原本的版本")),
                _ => Update::Found(new),
            };
        }
    }

    /// 新版有沒有取代舊的檔案；`None` 是沒有東西要取代。
    pub fn replaced(&mut self, done: Option<bool>) {
        self.finish = Finish::No;
        let Some(done) = done else { return };
        let (title, body) = if done {
            (t!("更新好了"), t!("現在是 {version}", version = VERSION))
        } else {
            (t!("新版沒有換上去"), t!("舊的檔案換不掉，下次開啟還是舊版，到時再更新一次"))
        };
        self.toasts.push_back(Alert { title, body, about: None, mood: None });
        if done && self.data.setup == Setup::Old {
            self.install();
        } else if done {
            self.finish = Finish::Now;
        }
        self.show(false);
    }

    fn seen(&mut self, seen: Seen) {
        match seen {
            Seen::Ready => window::replace(self.hwnd),
            Seen::Failed(release, why) => {
                if self.view != View::Panel(Page::Usage) {
                    self.toasts.push_back(Alert { title: t!("沒有更新成功"), body: why.clone(), about: Some(About::Usage), mood: None });
                }
                self.data.update = Update::Failed(release, why);
            }
            Seen::Latest { found, asked } => {
                if asked {
                    let said = match &found {
                        Ok(new) if new.is_new() => t!("有新版 {version}，到「用量」頁更新", version = new.version),
                        Ok(_) => t!("已經是最新版"),
                        Err(why) => why.clone(),
                    };
                    if self.view == View::Panel(Page::Settings) {
                        self.data.looked = Some(said);
                    } else if self.stowed {
                        tray::notify(self.hwnd, &said);
                    } else {
                        self.toasts.push_back(Alert { title: said, body: String::new(), about: None, mood: None });
                    }
                }
                if let Ok(new) = found
                    && !matches!(self.data.update, Update::Working(_))
                {
                    self.found(new, asked);
                }
            }
        }
    }

    /// 查到最新版；同一版只跳出來說一次。
    fn found(&mut self, new: Release, asked: bool) {
        if !new.is_new() {
            self.data.update = Update::None;
            return;
        }
        let mut known: Checked = files::load(update::STATE);
        if known.told != new.version {
            known.told.clone_from(&new.version);
            files::save(update::STATE, &known);
            if !asked && self.view != View::Panel(Page::Usage) {
                let title = t!("有新版 {version}", version = new.version);
                self.raise(vec![Alert { title, body: t!("現在用的是 {version}", version = VERSION), about: Some(About::Usage), mood: None }]);
            }
        }
        self.data.update = Update::Found(new);
    }

    pub fn check_update(&mut self) {
        self.data.looked = Some(t!("查詢中"));
        let _ = self.threads.updates.send(Look::Now);
        self.show(false);
    }

    pub fn update(&mut self, new: Release) {
        if self.data.removing {
            return;
        }
        self.data.update = Update::Working(new.clone());
        let _ = self.threads.updates.send(Look::Install(new));
        self.show(false);
    }

    /// 收集器有沒有裝好。
    fn set_up(&mut self, new: Setup) {
        if !self.data.setup.gives_way(&new) {
            return;
        }
        match self.finish {
            Finish::Now if new == Setup::Old => {
                self.finish = Finish::No;
                return self.install();
            }
            Finish::Waiting if new == Setup::Old => {
                self.data.setup = new;
                return;
            }
            _ => {}
        }
        let (title, body) = match &new {
            Setup::Missing => (t!("第一次使用，要先安裝"), t!("按一下就裝好")),
            Setup::Old => (t!("WSL 裡的 ebbisle 要更新"), t!("設定和帳號都會留著")),
            Setup::Broken => (t!("WSL 裡的 ebbisle 壞了"), t!("重新安裝就會好")),
            Setup::Done(_) => (t!("裝好了"), t!("看看還要做什麼")),
            Setup::Partly(_) => (t!("有帳號沒有設定好"), t!("看看哪裡要修")),
            Setup::Failed(why) => (t!("沒有裝好"), why.clone()),
            Setup::Ready | Setup::Working => Default::default(),
        };
        // 檢查頁自己會寫
        let seen = self.view == View::Panel(Page::Usage) || self.data.touch.check;
        if !title.is_empty() && !seen {
            self.toasts.push_back(Alert { title, body, about: Some(About::Usage), mood: None });
        }
        let done = matches!(new, Setup::Done(_) | Setup::Partly(_));
        self.data.setup = new;
        if done && self.data.touch.check {
            self.check_up();
        } else if done {
            self.refresh();
        }
    }

    /// 搜尋框收到一個字；其他時候鍵盤不會送到這裡。
    pub fn typed(&mut self, key: char) {
        const CTRL_V: char = '\u{16}';
        let ports = &mut self.data.touch.ports;
        if !ports.typing {
            return;
        }
        match key {
            '\u{8}' => _ = ports.query.pop(),
            // Esc 先清掉，再按一次就離開
            '\u{1b}' if ports.query.is_empty() => self.stop_typing(true),
            '\u{1b}' => ports.query.clear(),
            '\r' | '\n' => self.stop_typing(true),
            CTRL_V => ports.add(&desktop::pasted(self.hwnd)),
            key => ports.add(key.encode_utf8(&mut [0; 4])),
        }
        self.typed = self.typed.map(|(window, _)| (window, self.ticks));
        self.show(false);
    }

    /// 不再收鍵盤的字。`back`：把鍵盤還給原本的視窗；使用者自己點了別的視窗時不必。
    pub fn stop_typing(&mut self, back: bool) {
        self.data.touch.ports.typing = false;
        if let Some((window, _)) = self.typed.take().filter(|_| back) {
            window::give_focus(self.hwnd, window);
        }
    }

    pub fn left_focus(&mut self) {
        if self.data.touch.ports.typing {
            self.stop_typing(false);
            self.show(false);
        }
    }

    /// 重新檢查一次；上次的結果先留著。
    fn check_up(&mut self) {
        if !std::mem::replace(&mut self.data.checkup.running, true) {
            self.errand(Errand::Check);
        }
    }

    pub fn install(&mut self) {
        if self.data.removing {
            return;
        }
        self.data.setup = Setup::Working;
        self.errand(Errand::Install);
        self.show(false);
    }

    pub fn uninstall(&mut self, purge: bool) {
        if self.data.removing || self.data.is_changing() {
            return;
        }
        self.data.removing = true;
        self.errand(Errand::Uninstall(purge));
        self.show(false);
    }

    pub fn refresh(&mut self) {
        let _ = self.threads.asks.send(Ask::Now);
        (self.data.refreshing, self.data.refreshed, self.data.waited, self.asked) = (true, false, 0, Some(Instant::now()));
        self.show(false);
    }

    /// 使用者按的重查有結果了；沒在看用量頁就跳出來說。
    fn refreshed(&mut self, title: String, body: String) {
        if !std::mem::take(&mut self.data.refreshing) {
            return;
        }
        if self.view != View::Panel(Page::Usage) {
            self.toasts.push_back(Alert { title, body, about: None, mood: None });
        }
    }

    /// 加進提醒；設定了離開時的通知，也留一份等著寄。
    fn tell(&mut self, alerts: Vec<Alert>) {
        if self.away_command() {
            self.outbox.add(&alerts);
        }
        self.raise(alerts);
    }

    /// 自己發生的事：勿擾和隱藏時先收著。
    fn raise(&mut self, mut alerts: Vec<Alert>) {
        if self.stowed {
            alerts.retain(Alert::is_about_work);
            return self.keep_for_later(alerts);
        }
        if self.data.quiet { self.keep_for_later(alerts) } else { self.toasts.extend(alerts) }
    }

    fn keep_for_later(&mut self, alerts: Vec<Alert>) {
        if !alerts.is_empty() {
            self.missed.add(alerts);
            files::save(MISSED, &self.missed);
        }
    }

    /// 到了時間就開始或結束勿擾。
    fn follow_quiet(&mut self) {
        let quiet = &self.data.settings.quiet;
        let clock = desktop::clock();
        self.awake &= quiet.scheduled(&clock);
        let on = quiet.is_on(&clock, self.awake);
        // 看不到的時候先留著，那時關掉小島才不會不見
        let seen = !(self.hidden || self.stowed || self.held);
        if !on && seen && !self.missed.is_empty() {
            self.toasts.extend(self.missed.finish(&self.data.sessions));
            files::save(MISSED, &self.missed);
        }
        if on == self.data.quiet {
            return;
        }
        self.data.quiet = on;
        if on {
            // 還沒輪到的也收起來；正在顯示的那則照常
            let showing = usize::from(self.view == View::Toast);
            let (later, rest) = self.toasts.drain(showing.min(self.toasts.len())..).partition::<Vec<_>, _>(Alert::can_wait);
            self.toasts.extend(rest);
            self.keep_for_later(later);
        }
        self.show(false);
    }

    pub fn set_quiet(&mut self, on: bool) {
        let mut new = self.data.settings.clone();
        new.quiet.now = on;
        if !self.change_settings(new) {
            return;
        }
        self.awake = !on;
        self.follow_quiet();
        self.follow_ready();
        self.show(false);
    }

    fn tell_refilled(&mut self, usage: &Snapshot) {
        if self.data.settings.alerts.low > 0 {
            let alerts = self.said.refilled(&self.data.usage, usage, desktop::clock().now);
            if !alerts.is_empty() {
                files::save("alerts.json", &self.said);
                self.tell(alerts);
            }
        }
    }

    fn away_command(&self) -> bool {
        self.data.settings.away.on && self.data.settings.away.command.is_some()
    }

    pub fn errand(&self, errand: Errand) {
        let _ = self.threads.errands.send((self.connected(), errand));
    }

    /// 呼叫 WSL 時用的設定。
    pub fn connected(&self) -> Settings {
        self.data.settings.connected_as(&self.began)
    }

    /// 不和其他請求一起排隊：前面的卡住時，更需要看日誌。
    fn open_log(&mut self) {
        if std::mem::replace(&mut self.data.opening_log, true) {
            return;
        }
        let (settings, report) = (self.connected(), self.threads.report.clone());
        std::thread::spawn(move || {
            super::collector::open_log(&settings);
            report(Report::LogOpened);
        });
        self.show(false);
    }

    /// 從選單換設定。
    pub fn set(&mut self, settings: Settings) {
        if self.change_settings(settings) {
            self.change(View::Closed);
        }
    }

    /// 使用者按了按鈕，收起來。滑鼠多半還在小島上，不能又當成移上來。
    fn put_away(&mut self) {
        self.shy = Some(self.ticks.wrapping_add(SHY_FOR));
        self.change(View::Closed);
    }

    /// 整份換掉，例如匯入；檔案已經換好了，寫壞的也一起換掉了。
    pub fn replace(&mut self, settings: Settings) {
        (self.data.broken, self.settings_seen) = (None, files::modified(SETTINGS));
        self.apply(settings);
        self.change(View::Closed);
        self.reload_pet();
    }

    /// 寵物或食物的檔案換了。
    pub fn reload_pet(&mut self) {
        self.treats = None;
        self.change_pet(load_pet(&self.data.settings));
    }

    fn change_pet(&mut self, pet: Option<Loaded>) {
        (self.pet, self.pet_failed, self.posed) = (pet, false, None);
        // 沒有寵物時 follow_pet 不會再畫，原本的要在這裡收掉
        if let (None, Some(renderer)) = (&self.pet, &self.renderer)
            && let Err(error) = renderer.pose(None, self.scale)
        {
            files::log(&format!("收不掉寵物：{error}"));
        }
    }

    /// 說一件剛做完的事；面板先收起來才看得到。
    pub fn tell_done(&mut self, title: String, body: String) {
        self.toasts.push_back(Alert { title, body, about: None, mood: None });
        self.change(View::Closed);
    }

    /// 要手動改時，每一項都寫出來才知道有什麼可以填。使用者剛改過的先讀進來。
    pub fn spell_out_settings(&mut self) {
        self.follow_settings();
        self.change_settings(self.data.settings.clone());
    }

    /// 寫好了才套用，小島和收集器才會用同樣的設定；寫不進去就照舊，並說明原因。
    fn change_settings(&mut self, settings: Settings) -> bool {
        // 使用者寫錯了，或剛改過還沒讀進來，就不動設定檔；他改的不能不見
        let file = self.data.broken.is_none() && files::modified(SETTINGS) == self.settings_seen;
        if let Err(why) = files::save_settings(&settings, file) {
            files::log(&why);
            self.tell_done(t!("設定沒有換"), why);
            return false;
        }
        if file {
            self.settings_seen = files::modified(SETTINGS);
        }
        self.apply(settings);
        true
    }

    /// 只套用到小島，檔案要先寫好。
    fn apply(&mut self, settings: Settings) {
        if let Some(renderer) = &mut self.renderer
            && let Err(error) = renderer.set_theme(settings.theme, desktop::blur())
        {
            files::log(&format!("換材質失敗，稍後重建：{error}"));
            self.renderer = None;
        }
        if settings.theme != self.data.settings.theme {
            self.posed = None;
        }
        i18n::set(settings.language.as_deref());
        if settings.pet != self.data.settings.pet {
            self.change_pet(load_pet(&settings));
        }
        if (&settings.pet, settings.treat) != (&self.data.settings.pet, self.data.settings.treat) {
            self.treats = None;
        }
        let _ = self.threads.asks.send(Ask::Settings(Box::new(settings.connected_as(&self.began))));
        if settings.updates != self.data.settings.updates {
            let _ = self.threads.updates.send(Look::Daily(settings.updates == Updates::Notify));
        }
        self.outbox.follow(&self.data.settings.away, &settings.away);
        let moved = settings.place != self.data.settings.place;
        self.data.settings = settings;
        self.follow_layer();
        if moved {
            self.place();
        }
    }

    /// 視窗裡的實體像素換成小島上的位置。
    fn place_of(&self, (x, y): (i32, i32)) -> (f32, f32) {
        (x as f32 / self.scale - (window::width(self.scale) as f32 / self.scale - self.size.0) / 2.0, y as f32 / self.scale)
    }

    pub fn moved(&mut self, at: (i32, i32)) {
        let (x, y) = self.place_of(at);
        self.pointer = Some((x, y));
        let cell = self.drawn.as_ref().and_then(|s| s.cell(x, y));
        let touch = &mut self.data.touch;
        match (&self.grip, cell) {
            (Grip::Grid(from), Some((cell, _))) => (touch.block, touch.cell) = ((*from != cell).then_some((*from, cell)), Some(cell)),
            (_, cell) => touch.cell = cell.filter(|(_, at)| at.contains(x, y)).map(|(cell, _)| cell),
        }
        self.show(false);
        self.follow_hover();
    }

    pub fn pressed(&mut self, at: (i32, i32)) {
        if self.feeding && self.pointer_on_pet() {
            self.poked = POKE_FOR;
            unsafe { SetCursor(self.treat().or_else(|| LoadCursorW(None, IDC_ARROW).ok())) };
            self.follow_pet();
            return;
        }
        self.moved(at);
        let (x, y) = self.place_of(at);
        let Some(scene) = &self.drawn else { return };
        // 按下就取消：等到放開，按鈕可能已經換了位置，或倒數已經結束
        if let Some((_, undo @ Action::Undo(_))) = scene.button(x, y)
            && !self.may_be_double_click()
        {
            let undo = undo.clone();
            self.grip = Grip::Nothing;
            self.act(undo);
            return;
        }
        self.grip = match (scene.button(x, y), scene.cell(x, y)) {
            // 放開時可能已經過了一秒，所以按下時就要擋
            (Some((_, Action::Answer(..) | Action::Pick(..))), _) if self.steady.elapsed() < STEADY => Grip::Nothing,
            (Some((_, action)), _) => Grip::Button(action.clone()),
            (None, Some((cell, at))) if at.contains(x, y) => Grip::Grid(cell),
            _ => Grip::Nothing,
        };
        let held = scene.button(x, y).map(|(at, _)| *at).filter(|at| matches!(self.grip, Grip::Button(_)) && at.h <= CAPSULE);
        self.data.touch.block = None;
        self.show(false);
        if let Some(at) = held {
            self.squeeze(at, true);
        }
        self.follow_hover();
    }

    fn may_be_double_click(&self) -> bool {
        self.holding.as_ref().is_some_and(|(_, at)| at.wrapping_sub(self.ticks) > HOLD - TWICE)
    }

    /// 按下時縮小，放開時彈回來；中途改變就從現在的大小接著動。
    fn squeeze(&mut self, at: Rect, down: bool) {
        let motion = self.motion();
        if motion.press <= 0.0 {
            return;
        }
        let from = self.squeeze.filter(|(old, _)| old.at == at).map_or(0.0, |(old, since)| old.part(millis(since), &motion));
        self.squeeze = Some((Squeeze { at, down, from }, Instant::now()));
        window::start_frames(self.hwnd);
    }

    fn unsqueeze(&mut self) {
        if let Some((held, _)) = self.squeeze.filter(|(held, _)| held.down) {
            self.squeeze(held.at, false);
        }
    }

    /// 使用者選的動態；Windows 關掉動畫效果時全部直接到位。
    fn motion(&self) -> Motion {
        if desktop::animations() { self.data.settings.motion.sane() } else { Motion::OFF }
    }

    /// 放開左鍵；按下和放開在同一個按鈕上才算。要開對話框的動作交回去，那時不能佔著 App。
    pub fn released(&mut self, at: (i32, i32)) -> Option<Action> {
        let (x, y) = self.place_of(at);
        let grip = std::mem::replace(&mut self.grip, Grip::Nothing);
        self.unsqueeze();
        self.follow_hover();
        let scene = self.drawn.as_ref()?;
        let under = scene.button(x, y).map(|(_, action)| action.clone());
        let dismiss = scene.buttons.iter().any(|(at, action)| *action == Action::Dismiss && at.contains(x, y));
        match (grip, under) {
            (Grip::Button(pressed), Some(action)) if pressed == action => self.act(action),
            (Grip::Nothing, None) if dismiss => {
                self.put_away();
                None
            }
            _ => None,
        }
    }

    /// 滑鼠被別的視窗拿走，這次按下就不算了。
    pub fn let_go(&mut self) {
        self.grip = Grip::Nothing;
        self.unsqueeze();
        self.follow_hover();
    }

    /// 先捲滑鼠底下的文字；那裡到底了，或不在文字上，就捲整頁。
    pub fn wheel(&mut self, at: (i32, i32), delta: i32) {
        const NOTCH: i32 = 120;
        let (x, y) = self.place_of(at);
        self.wheel += delta * LINES_PER_NOTCH;
        let lines = -(self.wheel / NOTCH);
        self.wheel %= NOTCH;
        let Some(scene) = self.drawn.as_ref().filter(|_| lines != 0) else { return };
        let touch = &mut self.data.touch;
        let text = scene.scrolls.iter().find(|(at, ..)| at.contains(x, y)).and_then(|(_, name, last)| {
            let first = touch.scrolled.get(name).copied().unwrap_or(0).min(*last);
            let new = first.saturating_add_signed(lines as isize).min(*last);
            (new != first).then(|| (name.clone(), new))
        });
        match text {
            Some((name, first)) => _ = touch.scrolled.insert(name, first),
            None => {
                let page = (touch.page + lines as f32 * PAGE_LINE).clamp(0.0, scene.overflow);
                if page != touch.page {
                    (touch.page, self.steady) = (page, Instant::now());
                }
            }
        }
        self.show(false);
    }

    /// 滑鼠是不是在能按的按鈕上。
    pub fn on_button(&self) -> bool {
        self.under_pointer().is_some()
    }

    fn under_pointer(&self) -> Option<(Rect, bool)> {
        let ((x, y), scene) = (self.pointer?, self.drawn.as_ref()?);
        match (&self.grip, scene.button(x, y)) {
            (Grip::Grid(_), _) => None,
            (_, Some((_, Action::Answer(..) | Action::Pick(..)))) if self.steady.elapsed() < STEADY => None,
            (Grip::Nothing, Some((at, _))) => Some((*at, false)),
            (Grip::Button(pressed), Some((at, action))) if pressed == action => Some((*at, true)),
            _ => None,
        }
    }

    fn follow_hover(&mut self) {
        let at = self.under_pointer();
        if at != self.hovered
            && let Some(renderer) = &self.renderer
        {
            self.hovered = at;
            // 液態玻璃的按鈕是膠囊；整列都能按的那種比較高，照樣是圓角方形
            let capsule = |at: Rect| self.data.settings.theme == Theme::Liquid && at.h <= CAPSULE;
            let radius = |at: Rect| if capsule(at) { at.h / 2.0 } else { BUTTON_RADIUS };
            let solid = at.is_some_and(|(at, _)| self.drawn.as_ref().is_some_and(|scene| scene.is_solid(at)));
            let press = at.map_or((false, false), |(at, pressed)| (pressed, at.h <= CAPSULE));
            let _ = renderer.hover(at.map(|(at, _)| (at, radius(at))), solid, press, self.left(), self.scale, &self.motion());
        }
    }

    /// 小島在視窗裡的左邊界，實體像素。
    fn left(&self) -> f32 {
        ((window::width(self.scale) as f32 - (self.size.0 * self.scale).round()) / 2.0).round()
    }

    fn act(&mut self, action: Action) -> Option<Action> {
        match action {
            Action::Dismiss => self.put_away(),
            Action::Open(page) => self.change(View::Panel(page)),
            Action::Jump(session) => {
                self.errand(Errand::Jump(session));
                self.put_away();
            }
            Action::Answer(..) | Action::Pick(..) if self.steady.elapsed() < STEADY => {}
            Action::Answer(_, Choice::Always) if self.holding.is_some() => {}
            Action::Pick(id, question, option) => {
                if let Some(one) = self.data.sessions.approvals.requests.get(&id) {
                    one.pick(self.data.touch.picks.entry(id).or_default(), question, option);
                    self.show(false);
                }
            }
            Action::Undo(_) if self.may_be_double_click() => {}
            Action::Answer(id, Choice::Always) => {
                self.data.touch.answers.insert(id.clone(), Stage::Holding(Choice::Always));
                self.holding = Some((id, self.ticks.wrapping_add(HOLD)));
                self.data.touch.hold = seconds(HOLD);
                self.show(false);
            }
            Action::Answer(id, choice) => self.send(id, choice),
            Action::Undo(id) => {
                self.data.touch.answers.remove(&id);
                (self.holding, self.steady) = (None, Instant::now());
                self.show(false);
            }
            Action::Set(settings) => {
                if self.change_settings(*settings) {
                    self.show(false);
                }
            }
            Action::Section(section) => {
                let side = if section as u8 > self.data.touch.section as u8 { 1.0 } else { -1.0 };
                (self.data.touch.section, self.data.touch.page) = (section, 0.0);
                self.draw(Swap::Slide(side));
            }
            Action::Help(to) => {
                let old = std::mem::replace(&mut self.data.touch.help, to);
                (self.data.touch.page, self.data.touch.copied) = (0.0, None);
                self.draw(match (old, to) {
                    (Some(old), Some(new)) if old != new => Swap::Slide(if new as u8 > old as u8 { 1.0 } else { -1.0 }),
                    (Some(_), Some(_)) => Swap::Nothing,
                    _ => Swap::Fade,
                });
            }
            Action::Check(on) => {
                let old = std::mem::replace(&mut self.data.touch.check, on);
                self.data.touch.page = 0.0;
                if on {
                    self.check_up();
                }
                self.draw(if old == on { Swap::Nothing } else { Swap::Fade });
            }
            Action::Copy(text) => {
                (self.data.touch.copied, self.copied) = (Some(desktop::copy(self.hwnd, &text)), Some(self.ticks.wrapping_add(TICKED_FOR)));
                self.show(false);
            }
            Action::Autostart(on) => {
                desktop::set_autostart(on);
                self.data.autostart = desktop::autostart();
                self.show(false);
            }
            Action::Refresh => self.refresh(),
            Action::Search => {
                if !self.data.touch.ports.typing {
                    self.typed = Some((window::take_focus(self.hwnd), self.ticks));
                    self.data.touch.ports.typing = true;
                }
                self.show(false);
            }
            Action::ClearSearch => {
                self.data.touch.ports.query.clear();
                self.show(false);
            }
            Action::Month(on) => {
                self.data.touch.month = on;
                self.show(true);
            }
            Action::AllPorts(all) => {
                (self.data.touch.ports.all, self.data.touch.page) = (all, 0.0);
                self.show(false);
            }
            Action::CheckUpdate => self.check_update(),
            Action::Installed => {
                self.data.setup = Setup::Ready;
                self.show(false);
            }
            Action::Start(start) => {
                self.errand(Errand::Start(start, self.data.launchpad.launcher.clone()));
                self.put_away();
            }
            Action::Shortcut(n) => {
                if let Some(one) = self.data.settings.shortcuts.get(n).filter(|one| !self.data.running.contains(&one.name)).cloned() {
                    self.data.running.push(one.name.clone());
                    self.errand(Errand::Shortcut(one, self.data.launchpad.launcher.clone()));
                    self.show(false);
                }
            }
            Action::Hide => self.stow(true),
            Action::OpenLog => self.open_log(),
            Action::Quiet(on) => self.set_quiet(on),
            Action::TestNotify => self.errand(Errand::Notify(t!("ebbisle 的測試通知"))),
            dialog => return Some(dialog),
        }
        None
    }

    fn send(&mut self, id: String, choice: Choice) {
        if let Some(one) = self.data.sessions.approvals.requests.get(&id) {
            self.kept.insert(id.clone(), one.clone());
            self.data.touch.answers.insert(id.clone(), Stage::Sending(choice));
            let picks = if choice == Choice::Picked { self.data.touch.picks.get(&id).cloned().unwrap_or_default() } else { Vec::new() };
            self.errand(Errand::Answer(id, choice, picks));
            self.show(false);
        }
    }

    /// 倒數到了，送出去。
    fn send_held(&mut self) {
        if let Some((id, _)) = self.holding.take() {
            self.send(id, Choice::Always);
        }
    }

    /// 倒數到了就送出；結果顯示夠久了就收掉。
    fn follow_answers(&mut self) {
        // 倒數剛開始就按下的「取消」，一直按著就算數
        if self.holding.is_some()
            && !self.may_be_double_click()
            && let Grip::Button(undo @ Action::Undo(_)) = &self.grip
        {
            let undo = undo.clone();
            self.let_go();
            self.act(undo);
        }
        if let Some((_, at)) = self.holding {
            let left = seconds(at.wrapping_sub(self.ticks));
            if at == self.ticks {
                self.send_held();
            } else if left != std::mem::replace(&mut self.data.touch.hold, left) {
                self.show(false);
            }
        }
        let now = self.ticks;
        for (id, _) in self.leaving.extract_if(.., |(_, at)| *at == now).collect::<Vec<_>>() {
            self.data.touch.answers.remove(&id);
            self.kept.remove(&id);
            self.data.sessions.approvals.requests.remove(&id);
            self.answered.insert(id);
            self.steady = Instant::now();
            self.drop_answered_toasts();
            if self.view == View::Toast && !self.data.sessions.still_true(&self.toasts[0]) {
                self.change(View::Closed);
            } else {
                self.show(false);
            }
        }
    }

    /// 正在顯示的提醒說的詢問，按過答案了沒。
    fn answering(&self) -> bool {
        matches!(self.toasts.front(), Some(Alert { about: Some(About::Approval(id)), .. }) if self.data.touch.answers.contains_key(id))
    }

    /// 倒數線跟上實際剩下的時間。
    fn follow_timer(&mut self) {
        let line = self.drawn.as_ref().and_then(|s| s.timer);
        let (at, total) = match (line, &self.holding) {
            (Some((_, Countdown::Hold)), Some((_, at))) => (Timing::Until(*at), HOLD),
            (Some((_, Countdown::Toast)), _) if self.toast_paused() => (Timing::Paused(self.since), self.toast_time()),
            (Some((_, Countdown::Toast)), _) => (Timing::Until(self.ticks.wrapping_add(self.toast_time().saturating_sub(self.since))), self.toast_time()),
            _ => (Timing::Paused(0), 0),
        };
        let new = line.filter(|_| total > 0).map(|(place, _)| (place, at));
        let Some(renderer) = self.renderer.as_ref().filter(|_| new != self.timing) else { return };
        self.timing = new;
        let shown = new.map(|(place, at)| match at {
            Timing::Paused(past) => (place, 1.0 - past as f32 / total as f32, None),
            Timing::Until(end) => {
                let rest = end.wrapping_sub(self.ticks).min(total);
                (place, rest as f32 / total as f32, Some(i64::from(rest * window::TICK_MS)))
            }
        });
        let _ = renderer.countdown(shown, self.left(), self.scale);
    }

    /// 滑鼠停在提醒上，或正在回答時，不計時。
    fn toast_paused(&self) -> bool {
        self.dwell > 0 || self.answering()
    }

    pub fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.view != View::Toast || !self.toast_paused() {
            self.since = self.since.saturating_add(1);
        }
        // 小島穩定地畫出來了，可以取代舊版
        if !self.settled && self.ticks >= READY_AFTER && self.started == Started::Updated && self.renderer.is_some() {
            self.settled = true;
            window::settle(self.hwnd);
        }
        self.quiet = self.quiet.saturating_add(1);
        self.follow_answers();
        let waited = self.asked.filter(|_| self.data.refreshing).map_or(0, |asked| asked.elapsed().as_secs());
        if waited != self.data.waited {
            self.data.waited = waited;
            self.show(false);
        }
        if self.ticked == Some(self.ticks) {
            (self.ticked, self.data.refreshed) = (None, false);
            self.show(false);
        }
        if self.copied == Some(self.ticks) {
            (self.copied, self.data.touch.copied) = (None, None);
            self.show(false);
        }
        if self.shrink_at == Some(self.ticks) {
            self.shrink_at = None;
            if let Some(Reach { area, pet, scale }) = self.reach {
                self.region = area;
                window::set_interactive(self.hwnd, area, pet, scale);
            }
        }
        self.follow_mouse();
        if self.ticks.is_multiple_of(CHECK_FULLSCREEN) {
            self.follow_fullscreen();
        }
        if self.ticks.is_multiple_of(CHECK_SESSIONS) {
            self.follow_sessions();
            self.follow_settings();
            // 剛開始勿擾時，要先知道才不會把提醒寄出去
            self.follow_quiet();
            self.follow_presence();
            self.follow_ready();
        }
        if self.hidden || self.stowed {
            return;
        }
        if self.renderer.is_none() && self.ticks.is_multiple_of(REBUILD) {
            self.show(true);
        }
        self.follow_pet();
        let inside = self.pointer_inside();
        if !inside && self.grip == Grip::Nothing && self.pointer.take().is_some() {
            self.data.touch.cell = None;
            self.show(false);
        }
        self.dwell = match (inside, self.dwell) {
            (true, d) if d > 0 => d.saturating_add(1),
            (true, _) => 1,
            (false, d) if d < 0 => d.saturating_sub(1),
            (false, _) => -1,
        };
        if !inside && self.shy.is_some_and(|until| self.ticks.wrapping_sub(until) < u32::MAX / 2) {
            self.shy = None;
        }
        match self.view {
            View::Closed if !self.toasts.is_empty() && !self.held => self.change(View::Toast),
            View::Closed if self.dwell >= OPEN_AFTER as i32 && self.shy.is_none() && !desktop::dragging() && self.in_sight() => self.open(),
            // 說明和檢查結果要對著別的視窗看，滑鼠移開也不收；有提醒就先讓它出來
            View::Panel(_) if self.data.touch.covered() => {
                if self.dwell < 0 && !self.toasts.is_empty() && !self.held {
                    self.change(View::Toast);
                }
            }
            View::Panel(_) if self.data.touch.ports.typing => {
                let waiting = !self.toasts.is_empty() && !self.held;
                let forgotten = self.typed.is_none_or(|(_, at)| self.ticks.wrapping_sub(at) > CLOSE_TYPING);
                if self.dwell < 0 && (waiting || forgotten) {
                    self.change(if waiting { View::Toast } else { View::Closed });
                }
            }
            // 倒數時留著，才看得到「取消」
            View::Panel(_) if self.holding.is_some() => {}
            View::Panel(_) if self.dwell <= -(CLOSE_AFTER as i32) && self.grip == Grip::Nothing => self.change(View::Closed),
            View::Toast if self.since > self.toast_time() && !self.toast_paused() => self.change(View::Closed),
            _ if self.ticks.is_multiple_of(REDRAW) && self.view != View::Toast => self.show(false),
            _ => {}
        }
        self.follow_hover();
        self.follow_timer();
        if self.view == View::Closed
            && self.quiet == REST_AFTER
            && let Some(renderer) = &self.renderer
        {
            renderer.rest();
        }
    }

    /// 沒有被別的視窗蓋住。
    fn in_sight(&self) -> bool {
        self.data.settings.topmost || desktop::cursor().is_some_and(|at| !desktop::covered(self.hwnd, at))
    }

    fn toast_time(&self) -> u32 {
        if matches!(self.toasts.front(), Some(Alert { about: Some(About::Approval(_)), .. })) { ASK_FOR } else { TOAST_FOR }
    }

    fn open(&mut self) {
        let now = desktop::clock().now;
        let oldest = self.data.usage.providers.iter().filter_map(|p| p.as_of).min().unwrap_or(0);
        if now - oldest.max(self.asked_at) > REFRESH_IF_OLDER {
            self.asked_at = now;
            let _ = self.threads.asks.send(Ask::IfRunning);
        }
        // 有工作在等，先給你看那一頁
        let page = if self.data.sessions.needs_you(now) { Page::Work } else { Page::Usage };
        self.change(View::Panel(page));
    }

    /// hook 更新了工作狀態或權限詢問就重讀，並找出要提醒的事。
    fn follow_sessions(&mut self) {
        let modified = [SESSIONS, APPROVALS].map(files::modified);
        if modified == self.sessions_seen {
            return;
        }
        self.sessions_seen = modified;
        let mut new = load_sessions();
        self.answered.retain(|id| new.approvals.requests.contains_key(id));
        new.approvals.requests.retain(|id, _| !self.answered.contains(id));
        for (id, one) in &self.kept {
            new.approvals.requests.entry(id.clone()).or_insert_with(|| one.clone());
        }
        let asked = &new.approvals.requests;
        // 還沒送出就在終端機回答了
        if self.holding.as_ref().is_some_and(|(id, _)| !asked.contains_key(id)) {
            self.holding = None;
        }
        self.data.touch.answers.retain(|id, _| asked.contains_key(id));
        self.data.touch.picks.retain(|id, _| asked.contains_key(id));
        self.data.touch.scrolled.retain(|name, _| asked.keys().any(|id| name.starts_with(id.as_str())));
        if new.approvals != self.data.sessions.approvals {
            self.steady = Instant::now();
        }
        let alerts = new.alerts(&self.data.sessions, self.data.settings.alerts, desktop::clock().now);
        self.data.sessions = new;
        self.tell(alerts);
        self.drop_answered_toasts();
        if self.view == View::Toast && !self.data.sessions.still_true(&self.toasts[0]) {
            self.change(View::Closed);
        } else if self.view != View::Toast {
            self.show(false);
        }
    }

    /// 已經回覆的就不用再提醒；正在顯示的那則留給 change 移除。
    fn drop_answered_toasts(&mut self) {
        let showing = usize::from(self.view == View::Toast);
        let sessions = &self.data.sessions;
        let later: Vec<_> = self.toasts.drain(showing..).filter(|t| sessions.still_true(t)).collect();
        self.toasts.extend(later);
    }

    /// 使用者直接改了設定檔；寫壞的不採用。
    fn follow_settings(&mut self) {
        let modified = files::modified(SETTINGS);
        if modified == self.settings_seen {
            return;
        }
        match files::settings() {
            Ok(Ok(settings)) => {
                let settings = with_language(settings);
                if let Err(why) = files::save_settings(&settings, false) {
                    if self.data.broken.as_ref() != Some(&why) {
                        files::log(&why);
                    }
                    return self.refuse(why, None);
                }
                // 說明開著時不重新淡入，不然每存一次就閃一下
                let changed = !self.data.touch.covered() || settings.theme != self.data.settings.theme;
                self.data.broken = None;
                self.apply(settings);
                self.show(changed);
            }
            Ok(Err(why)) => return self.refuse(why, modified),
            Err(error) if error.kind() == ErrorKind::NotFound => self.data.broken = None,
            // 正在存檔，下次再讀
            Err(_) => return,
        }
        self.settings_seen = modified;
    }

    /// 不套用設定檔。`seen` 是 None 會再試；再試時結果一樣就不重複說。
    fn refuse(&mut self, why: String, seen: Option<SystemTime>) {
        let told = self.settings_seen.is_none() && self.data.broken.as_ref() == Some(&why);
        self.settings_seen = seen;
        if !told {
            self.data.broken = Some(why);
            self.warn_broken();
            self.show(false);
        }
    }

    /// 設定檔寫錯了要說；正在看的那一頁已經有寫就不必。
    fn warn_broken(&mut self) {
        let Some(why) = self.data.broken.clone().filter(|_| self.view != View::Panel(Page::Settings) && self.data.touch.help.is_none()) else { return };
        self.toasts.push_back(Alert { title: t!("設定檔有錯，還沒套用"), body: why, about: None, mood: None });
    }

    /// 人離開時把還沒看到的提醒寄出去。
    fn follow_presence(&mut self) {
        let locked = desktop::locked();
        self.locked = if locked { self.locked.saturating_add(1) } else { 0 };
        let idle = self.away_command() && desktop::idle() >= self.data.settings.away.minutes.max(1) * 60;
        self.held = locked || idle;
        // 勿擾時也不寄，結束後人還沒回來才一次寄出
        if self.data.quiet {
            return;
        }
        if let Some(text) = self.outbox.collect(idle || self.locked >= LOCKED_LONG, locked, &self.data.sessions) {
            self.errand(Errand::Notify(text));
        }
    }

    /// 看不到提醒時，不能讓 Codex 等。
    fn follow_ready(&mut self) {
        let settings = &self.data.settings;
        let can = settings.approve_codex && settings.alerts.waiting && !(self.data.quiet || self.stowed || self.hidden || self.held);
        if can != self.ready.is_some() {
            self.ready = can.then(|| files::occupy(READY)).flatten();
        }
    }

    fn follow_fullscreen(&mut self) {
        let covered = desktop::fullscreen(self.hwnd, &self.screen);
        if covered != self.hidden {
            self.hidden = covered;
            self.follow_ready();
            if covered && matches!(self.view, View::Panel(_)) {
                self.change(View::Closed);
            }
            // 全螢幕期間看不到，正在顯示的提醒重新計時
            self.since = 0;
            window::set_visible(self.hwnd, !covered && !self.stowed);
            // 全螢幕程式結束後，重新排到最上層
            self.on_top = None;
            self.follow_layer();
        }
    }

    /// 滑鼠是否在小島上。細線只有幾像素高，判定範圍放寬一點。
    fn pointer_inside(&self) -> bool {
        let Some((x, y)) = desktop::cursor() else { return false };
        let slack = if self.view == View::Closed { 0.0 } else { 12.0 };
        let half = ((self.size.0 / 2.0 + slack) * self.scale) as i32;
        let height = ((self.size.1.max(6.0) + slack) * self.scale) as i32;
        (x - self.middle).abs() <= half && y >= self.screen.top && y < self.screen.top + height
    }

    fn change(&mut self, view: View) {
        if view == View::Toast && self.toasts.is_empty() {
            return;
        }
        let (mut view, mut back) = (view, false);
        if self.view == View::Panel(Page::Usage) {
            self.glimpsed = Some(self.data.usage.clone());
        }
        if self.view == View::Toast {
            self.toasts.pop_front();
            // 後面還有就直接遞補，不必收起來再展開
            if view == View::Closed && !self.toasts.is_empty() && !self.held && !self.stowed {
                view = View::Toast;
            } else if let Some(page) = self.behind.filter(|_| view == View::Closed && !self.stowed) {
                (view, back) = (View::Panel(page), true);
            }
        } else {
            self.behind = match self.view {
                View::Panel(page) if view == View::Toast && self.data.touch.covered() => Some(page),
                _ => None,
            };
        }
        if view != View::Toast {
            self.behind = None;
            // 提醒自己收掉才回到看到一半的說明；使用者按了要去別頁就不回去
            if !back {
                (self.data.touch.help, self.data.touch.check) = (None, false);
            }
        }
        self.stop_typing(true);
        self.data.touch.ports = PortView::default();
        self.data.looked = None;
        let swap = match (self.view, view) {
            (View::Panel(old), View::Panel(new)) if old != new => Swap::Slide(if new as u8 > old as u8 { 1.0 } else { -1.0 }),
            (View::Panel(_), View::Panel(_)) => Swap::Nothing,
            (View::Toast, View::Toast) => Swap::Cross,
            _ => Swap::Fade,
        };
        self.view = view;
        (self.data.touch.block, self.data.touch.page) = (None, 0.0);
        self.grip = Grip::Nothing;
        self.since = 0;
        self.steady = Instant::now();
        let system = view == View::Panel(Page::System);
        // 每次打開換一個編號，上一次還沒收掉的讀取才會知道要結束
        let visit = if system { self.ticks.max(1) } else { 0 };
        if (self.threads.system_open.swap(visit, Ordering::Relaxed) == 0) && system {
            // 上次的讀數已經舊了，從頭讀
            self.data.system = System::default();
            self.threads.system.unpark();
        }
        if view == View::Panel(Page::Settings) {
            (self.data.pets, self.data.own_treat, self.data.autostart) = (pets::list(), treat::has_own(), desktop::autostart());
            (self.data.reading.accounts, self.data.accounts_notice) = (true, None);
            self.errand(Errand::Accounts);
        }
        if view == View::Panel(Page::Launch) {
            (self.data.reading.projects, self.data.launch_notice) = (true, None);
            self.errand(Errand::Projects);
        }
        (self.squeeze, self.shaking) = (None, None);
        self.draw(swap);
        self.follow_layer();
    }

    fn scene(&mut self) -> Scene {
        let clock = desktop::clock();
        let mut usage = self.data.usage.clone();
        usage.expire(clock.now);
        self.tell_refilled(&usage);
        self.data.usage = usage;
        let height = window::max_height(&self.screen);
        if let (View::Panel(Page::Usage), Some((old, started))) = (self.view, &self.rolling) {
            let part = (started.elapsed().as_secs_f64() / ROLL.as_secs_f64()).min(1.0);
            // 越接近越慢
            let usage = self.data.usage.partway(old, 1.0 - (1.0 - part).powi(3));
            let now = Data { usage, ..self.data.clone() };
            return scene::panel(Page::Usage, &now, &clock, height);
        }
        match self.view {
            View::Panel(page) => scene::panel(page, &self.data, &clock, height),
            View::Toast => {
                self.data.waiting_toasts = self.toasts.len() - 1;
                // 顯示期間事情過了，在 follow_sessions 會收掉
                scene::toast(&self.toasts[0], &self.data, clock.now, height)
            }
            View::Closed if self.data.settings.alerts.waiting && !self.data.quiet && self.data.sessions.needs_you(clock.now) => {
                scene::waiting(&self.data.sessions, clock.now)
            }
            View::Closed => match self.data.settings.rest {
                Rest::Pill => scene::pill(&self.data, self.data.settings.pill, &clock),
                Rest::Line => scene::line(&self.data, clock.now),
            },
        }
    }

    fn show(&mut self, changed: bool) {
        self.draw(if changed { Swap::Fade } else { Swap::Nothing });
    }

    fn draw(&mut self, swap: Swap) {
        let changed = swap == Swap::Fade;
        let scene = self.scene();
        if swap != Swap::Fade && self.drawn.as_ref() == Some(&scene) {
            return;
        }
        let motion = self.motion();
        let before = self.presented(&motion);
        // 高度跟著資料變（例如多了一行錯誤）時也用動畫過去，但內容不必重新淡入
        let resized = self.size != (scene.w, scene.h);
        self.size = (scene.w, scene.h);
        self.follow_area(scene.behind, &motion);
        if self.renderer.is_none() {
            match Renderer::new(self.hwnd, self.data.settings.theme, desktop::blur()) {
                Ok(renderer) => {
                    (self.renderer, self.failures, self.posed, self.pet_opacity) = (Some(renderer), 0, None, 1.0);
                    (self.hovered, self.timing) = (None, None);
                }
                Err(error) => {
                    files::log(&format!("建立繪圖裝置失敗：{error}"));
                    self.failures += 1;
                    if self.failures == GIVE_NOTICE {
                        tray::notify(self.hwnd, &t!("小島畫不出來，會繼續重試。原因在 ebbisle.log"));
                    }
                }
            }
        }
        // 數字正在滾時，每一格都是新的內容，不再另外動
        if motion.is_on() && self.rolling.is_none() {
            let start = match swap {
                Swap::Nothing => before.map(|before| motion::change(&before, &scene)),
                Swap::Cross => None,
                // 收合時的細線也是進度條，但不必每次都長一遍
                Swap::Fade if scene.fixed == 0.0 => None,
                Swap::Fade | Swap::Slide(_) => Some(motion::enter(before.as_ref(), self.glimpse().as_ref(), &scene)),
            };
            self.tween = start.filter(|start| !start.is_still(&scene)).map(|start| (start, Instant::now()));
            if self.tween.is_some() {
                window::start_frames(self.hwnd);
            }
        }
        let shown = self.present(&scene, &motion);
        let Some(renderer) = &self.renderer else { return };
        if let Err(error) = renderer.show(&shown, window::width(self.scale) as f32, self.scale, changed || resized, swap, &motion) {
            // 顯示卡驅動重啟之類的狀況：丟掉裝置，下次 tick 重建
            files::log(&format!("繪圖失敗，稍後重建：{error}"));
            self.renderer = None;
            self.drawn = None;
            return;
        }
        let _ = renderer.sweep(&scene, self.left(), self.scale, motion.is_on());
        if self.drawn.as_ref().is_some_and(|before| scene.moves_answers(before)) {
            // 例如前一個詢問到期，後面的移了上來
            self.protect_answers();
        }
        self.drawn = Some(scene);
        self.quiet = 0;
        if swap != Swap::Nothing || resized {
            // 位置跟著換了，重設一次
            (self.hovered, self.timing) = (None, None);
            if let Some(renderer) = &self.renderer {
                let _ = renderer.forget_hover();
                let _ = renderer.countdown(None, 0.0, self.scale);
            }
        }
        self.follow_hover();
        self.follow_timer();
        self.follow_pet();
    }

    /// 決定哪裡接得住滑鼠；`behind` 是疊在後面的提醒有幾則。收合時只有餵寵物的時候才接。
    fn follow_area(&mut self, behind: usize, motion: &Motion) {
        let (w, h) = self.size;
        let area = (self.view != View::Closed || self.feeding).then_some((w, h + behind.min(2) as f32 * STACK_STEP));
        let reach = Some(Reach { area, pet: self.pet.is_some(), scale: self.scale });
        if self.reach == reach {
            return;
        }
        // 還在縮小或彈過頭時，視窗的範圍留大一點，不然會切到小島；動畫跑完才縮成剛好
        let old = self.region;
        let extra = 1.0 + motion.bounce / 100.0;
        let roomy = area.map(|new| (new.0 * extra, new.1 * extra)).map(|new| old.map_or(new, |old| (new.0.max(old.0), new.1.max(old.1))));
        self.region = roomy.or(area);
        window::set_interactive(self.hwnd, self.region, self.pet.is_some(), self.scale);
        self.reach = reach;
        self.shrink_at = roomy.filter(|roomy| Some(*roomy) != area).map(|_| self.ticks.wrapping_add(motion.ms(motion::OPEN) as u32 / window::TICK_MS + 1));
    }

    /// 照現在的進度畫出來的樣子。
    fn present(&self, scene: &Scene, motion: &Motion) -> Scene {
        let mut now = match &self.tween {
            Some((start, since)) => start.between(scene, millis(*since), motion),
            None => scene.clone(),
        };
        now.lifts.extend(self.squeeze.map(|(held, since)| held.lift(millis(since), motion)));
        now.lifts.extend(self.shaking.zip(scene.complaint).map(|(since, at)| Lift { at, scale: 1.0, dx: motion::shaken(millis(since), motion) }));
        now
    }

    /// 上次看到的用量頁。
    fn glimpse(&self) -> Option<Scene> {
        let usage = self.glimpsed.clone().filter(|_| self.view == View::Panel(Page::Usage))?;
        Some(scene::panel(Page::Usage, &Data { usage, ..self.data.clone() }, &desktop::clock(), f32::MAX))
    }

    fn presented(&self, motion: &Motion) -> Option<Scene> {
        self.drawn.as_ref().map(|scene| self.present(scene, motion))
    }

    /// 動畫的一格；都停了就不再叫醒程式。
    pub fn frame(&mut self) {
        let motion = self.motion();
        let rolls = self.rolling.is_some();
        self.rolling = self.rolling.take().filter(|(_, started)| motion.is_on() && started.elapsed() < ROLL);
        self.tween = self.tween.take().filter(|(start, since)| millis(*since) < start.settle(&motion) as f32);
        self.squeeze = self.squeeze.filter(|(held, since)| held.down || !held.is_over(millis(*since), &motion));
        self.shaking = self.shaking.filter(|since| millis(*since) < motion.ms(motion::SHAKE) as f32);
        // 一直按著時已經縮到底，不必再畫
        let pressing = self.squeeze.is_some_and(|(held, since)| !held.is_over(millis(since), &motion));
        if self.rolling.is_none() && self.tween.is_none() && !pressing && self.shaking.is_none() {
            window::stop_frames(self.hwnd);
        }
        if rolls {
            return self.show(false);
        }
        if let (Some(shown), Some(renderer)) = (self.presented(&motion), &self.renderer)
            && let Err(error) = renderer.repaint(&shown, self.scale)
        {
            files::log(&format!("繪圖失敗，稍後重建：{error}"));
            (self.renderer, self.drawn) = (None, None);
        }
    }

    /// 換上寵物現在該有的樣子；和上次一樣就不動。
    fn follow_pet(&mut self) {
        let clicked = desktop::clicked();
        self.poked = self.poked.saturating_sub(1);
        let over = self.pointer_on_pet();
        if over && clicked {
            self.poked = POKE_FOR;
        }
        // 拖著東西經過時照樣穿過去
        self.feeding = over && self.data.settings.feed && (self.feeding || !desktop::dragging()) && self.in_sight();
        if self.view == View::Closed {
            self.follow_area(0, &self.motion());
        }
        let Some(renderer) = &self.renderer else { return };
        let opacity = if over && !self.feeding && self.poked == 0 { SEE_THROUGH } else { 1.0 };
        if opacity != self.pet_opacity && renderer.fade_pet(opacity).is_ok() {
            self.pet_opacity = opacity;
        }
        let pose = self.pet.as_ref().map(|loaded| self.pose(&loaded.pet));
        if pose == self.posed && (pose.is_some() || self.pet.is_none()) {
            return;
        }
        let image = self.pet.as_ref().map(|loaded| &*loaded.image);
        if let Err(error) = renderer.pose(pose.as_ref().zip(image), self.scale) {
            self.posed = None;
            if std::mem::replace(&mut self.pet_failed, true) {
                files::log(&format!("畫不出寵物，先不顯示：{error}"));
                let _ = renderer.pose(None, self.scale);
                self.pet = None;
            } else {
                // 多半是繪圖裝置失效，寵物沒有壞；下次 tick 重建再試
                files::log(&format!("畫不出寵物，重建繪圖裝置：{error}"));
                (self.renderer, self.drawn) = (None, None);
            }
            return;
        }
        (self.posed, self.pet_failed) = (pose, false);
    }

    fn pose(&self, pet: &pet::Pet) -> Pose {
        let now = desktop::clock().now;
        let left = self.data.usage.tightest(now).and_then(|(_, w)| w.remaining());
        let toast = if self.view == View::Toast { self.toasts.front().and_then(|t| t.mood) } else { None };
        let mood = if self.poked > 0 { Mood::Poke } else { toast.unwrap_or_else(|| pet::mood(&self.data, now)) };
        let ink = if left.is_some_and(|left| left <= TIGHT) { Ink::Hot } else { Ink::Text };
        Pose {
            clip: pet.clip(mood, left, self.data.settings.language.as_deref()),
            swing: mood.swing(),
            seat: (!pet.hanging).then_some((left.unwrap_or(0.0) as u8, ink)),
        }
    }

    /// 滑鼠在寵物上時用的游標；剛餵過就剩吃完的樣子，沒有的話是一般的游標。
    pub fn treat(&mut self) -> Option<HCURSOR> {
        if !self.feeding || !self.pointer_on_pet() {
            return None;
        }
        if self.treats.as_ref().is_none_or(|treats| treats.scale != self.scale) {
            let own = if self.data.settings.treat == Treat::Own { Food::own() } else { None };
            let food = own.or_else(|| self.pet.as_ref()?.food.clone()).unwrap_or_else(Food::fish);
            let made = Treats::new(&food, self.scale).or_else(|error| {
                files::log(&format!("做不出食物的游標，改用魚乾：{error}"));
                Treats::new(&Food::fish(), self.scale)
            });
            self.treats = made.inspect_err(|error| files::log(&format!("做不出魚乾游標：{error}"))).ok();
        }
        self.treats.as_ref().and_then(|treats| if self.poked > 0 { treats.eaten } else { Some(treats.food) })
    }

    fn pointer_on_pet(&self) -> bool {
        let Some((x, y)) = desktop::cursor().filter(|_| self.pet.is_some() && !self.hidden) else { return false };
        // 格子四周多半是空的，只算中間
        let (half, top) = ((pet::SIZE.0 * 0.35 * self.scale) as i32, self.screen.top + (self.size.1 * self.scale) as i32);
        (x - self.middle).abs() <= half && y > top && y < top + (pet::SIZE.1 * 0.75 * self.scale) as i32
    }
}

fn millis(since: Instant) -> f32 {
    since.elapsed().as_secs_f32() * 1000.0
}

/// 先讀工作狀態，再讀詢問：hook 是反過來寫的，這樣看到「在等你」時一定也看得到它在問什麼。
fn load_sessions() -> Sessions {
    let sessions: Sessions = files::load(SESSIONS);
    Sessions { approvals: files::load::<Approvals>(APPROVALS), ..sessions }
}

fn load_pet(settings: &Settings) -> Option<Loaded> {
    let id = settings.pet.as_deref()?;
    pets::load(id).inspect_err(|why| files::log(&format!("載入寵物失敗：{why}"))).ok()
}
