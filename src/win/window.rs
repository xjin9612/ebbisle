//! 視窗本身：置頂、不搶焦點，收合時滑鼠直接穿過去。

use super::app::App;
use super::collector::{self, Errand, Report};
use super::tray::{self, Command};
use super::{backup, desktop, dialog, files, pets, treat, update};
use ebbisle::i18n;
use ebbisle::place::{Place, Screen};
use ebbisle::scene::{self, Action};
use ebbisle::settings::{Settings, Treat, Updates};
use ebbisle::setup::Setup;
use ebbisle::update::Release;
use std::cell::{Cell, RefCell};
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, mpsc};
use windows::Win32::Foundation::{COLORREF, CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Input::Ime::{HIMC, ImmAssociateContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GWL_EXSTYLE, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
    GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_HAND, KillTimer, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE, MSG, PostMessageW, PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetCoalescableTimer, SetCursor,
    SetForegroundWindow, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, WM_APP, WM_CAPTURECHANGED,
    WM_CHAR, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{BOOL, Result, w};

pub const WM_TRAY: u32 = WM_APP + 1;
const WM_REPORT: u32 = WM_APP + 2;
/// 再執行一次程式時，第二個程式傳給第一個的。
const WM_CALL_BACK: u32 = WM_APP + 3;
const WM_REPLACE: u32 = WM_APP + 4;
/// 參數是有沒有取代舊的檔案：0、1，或 `NOTHING_TO_REPLACE`。
const WM_SETTLED: u32 = WM_APP + 5;
const NOTHING_TO_REPLACE: usize = 2;
pub const TICK_MS: u32 = 150;
const TICK_SLACK_MS: u32 = 50;
const TIMER: usize = 1;
/// 數字滾動時才開的計時器。
const FRAMES: usize = 2;
const FRAME_MS: u32 = 15;
/// 視窗固定用能容納最大面板的尺寸，小島在裡面變大變小。
const FRAME_W: f32 = 580.0;
const PANEL_H: f32 = 900.0;
const FRAME_H: f32 = PANEL_H + ebbisle::pet::SIZE.1 + 20.0;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static REPORTS: RefCell<Option<mpsc::Receiver<Report>>> = const { RefCell::new(None) };
    static REPLACING: Cell<bool> = const { Cell::new(false) };
    /// 移除了，關掉視窗後說一聲：要不要連設定和紀錄一起刪，和 WSL 裡沒有清掉的。
    static GOODBYE: RefCell<Option<(bool, Vec<String>)>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
}

pub fn run() -> Result<()> {
    unsafe {
        let started = Started::now();
        let (mut only, mut taken) = alone()?;
        // 剛更新完時，舊版正在離開
        for _ in 0..100 {
            if !taken || started == Started::Normally {
                break;
            }
            let _ = CloseHandle(only);
            std::thread::sleep(std::time::Duration::from_millis(100));
            (only, taken) = alone()?;
        }
        if taken {
            // 已經在執行了，把它叫出來
            if let Ok(hwnd) = FindWindowW(w!("Ebbisle"), None) {
                let _ = PostMessageW(Some(hwnd), WM_CALL_BACK, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        files::log(&format!("啟動 {}", files::about()));
        desktop::follow_autostart();
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        // 合成器需要這個執行緒有 DispatcherQueue
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?;
        let hwnd = create()?;
        let (settings, broken) = super::app::load_settings();
        // WSL 預設的發行版可能中途換掉，所以現在就決定是哪一個，重開才換
        let connected = Settings { distro: collector::distro(&settings).ok(), ..settings.clone() };
        let threads = start_threads(hwnd, &connected);
        APP.set(Some(App::new(hwnd, settings, connected, broken, started, threads)));
        if started != Started::Updated {
            tray::add(hwnd);
        }
        set_visible(hwnd, true);
        SetCoalescableTimer(Some(hwnd), TIMER, TICK_MS, None, TICK_SLACK_MS);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        files::log("結束");
        if REPLACING.get() {
            APP.set(None);
            let _ = CloseHandle(only);
            update::hand_over();
        }
        if let Some((purge, left)) = GOODBYE.take() {
            APP.set(None);
            say_goodbye(purge, left);
            // 其他執行緒還在查用量，會再寫檔案
            std::process::exit(0);
        }
        Ok(())
    }
}

/// 同一時間只能開一個；回傳是不是已經有了。
fn alone() -> Result<(HANDLE, bool)> {
    unsafe {
        let only = CreateMutexW(None, true, w!("Local\\ebbisle"))?;
        Ok((only, GetLastError() == ERROR_ALREADY_EXISTS))
    }
}

/// 這次是怎麼開啟的。
#[derive(Clone, Copy, PartialEq)]
pub enum Started {
    Normally,
    /// 剛換成新版。
    Updated,
    /// 新版開不起來，換回來的。
    Restored,
}

impl Started {
    fn now() -> Self {
        match std::env::args().nth(1).as_deref() {
            Some(update::UPDATED) => Self::Updated,
            Some(update::RESTORED) => Self::Restored,
            _ => Self::Normally,
        }
    }
}

/// 關掉視窗，換上旁邊的新版。
pub fn replace(hwnd: HWND) {
    let _ = unsafe { PostMessageW(Some(hwnd), WM_REPLACE, WPARAM(0), LPARAM(0)) };
}

/// 剛更新完，取代舊的檔案。Windows 依檔案路徑記住圖示要不要顯示，所以取代後才放系統匣圖示。
pub fn settle(hwnd: HWND) {
    let target = hwnd.0 as isize;
    update::settle(move |replaced| {
        let said = replaced.map_or(NOTHING_TO_REPLACE, usize::from);
        let _ = unsafe { PostMessageW(Some(HWND(target as _)), WM_SETTLED, WPARAM(said), LPARAM(0)) };
    });
}

/// App 用來指揮背景執行緒的把手。
pub struct Threads {
    pub asks: mpsc::Sender<collector::Ask>,
    pub errands: mpsc::Sender<(Settings, collector::Errand)>,
    /// 系統頁第幾次打開；關著是 0。
    pub system_open: Arc<AtomicU32>,
    pub system: std::thread::Thread,
    pub updates: mpsc::Sender<update::Look>,
    /// 給另外開的執行緒回報結果。
    pub report: Arc<dyn Fn(Report) + Send + Sync>,
}

fn start_threads(hwnd: HWND, settings: &Settings) -> Threads {
    let (asks, inbox) = mpsc::channel();
    let (outbox, reports) = mpsc::channel();
    REPORTS.set(Some(reports));
    let target = hwnd.0 as isize;
    let report = move |report| {
        let _ = outbox.send(report);
        let _ = unsafe { PostMessageW(Some(HWND(target as _)), WM_REPORT, WPARAM(0), LPARAM(0)) };
    };
    let system_open = Arc::new(AtomicU32::new(0));
    let (usage_settings, usage_report) = (settings.clone(), report.clone());
    std::thread::spawn(move || collector::run(usage_settings, &inbox, usage_report));
    let (errands, waiting) = mpsc::channel();
    let errand_report = report.clone();
    std::thread::spawn(move || collector::run_errands(&waiting, errand_report));
    let (update_report, others) = (report.clone(), Arc::new(report.clone()));
    let (system_settings, open) = (settings.clone(), system_open.clone());
    let system = std::thread::spawn(move || collector::watch_system(&system_settings, &open, report)).thread().clone();
    let (updates, looks) = mpsc::channel();
    let daily = settings.updates == Updates::Notify;
    std::thread::spawn(move || update::run(daily, &looks, |seen| update_report(Report::Update(seen))));
    Threads { asks, errands, system_open, system, updates, report: others }
}

fn create() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(handle),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("Ebbisle"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        // 要有 LAYERED，TRANSPARENT 才能讓滑鼠穿過去
        let style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let hwnd = CreateWindowExW(style, w!("Ebbisle"), w!("ebbisle"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None)?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        // 只搜尋號碼和程式名稱；開著中文輸入法也能直接打英文和數字
        ImmAssociateContext(hwnd, HIMC::default());
        // 桌面程式要先登記，合成器才會給背後的模糊畫面；Windows 10 沒有這項，失敗就算了
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), size_of::<BOOL>() as u32);
        Ok(hwnd)
    }
}

pub fn width(scale: f32) -> i32 {
    (FRAME_W * scale) as i32
}

/// 面板最高能多高（DIP）。
pub fn max_height(screen: &Screen) -> f32 {
    PANEL_H.min((screen.bottom - screen.top) as f32 / screen.scale - 8.0)
}

/// 回傳小島的中央在哪。
pub fn place(hwnd: HWND, place: &Place, screen: &Screen) -> i32 {
    let w = width(screen.scale);
    let h = ((FRAME_H * screen.scale) as i32).min(screen.bottom - screen.top);
    let x = place.left(screen, FRAME_W, scene::PANEL_W);
    let _ = unsafe { SetWindowPos(hwnd, None, x, screen.top, w, h, SWP_NOACTIVATE | SWP_NOZORDER) };
    x + w / 2
}

pub fn set_visible(hwnd: HWND, visible: bool) {
    let _ = unsafe { ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// 蓋在所有視窗上面，或退到正在用的視窗後面。
pub fn set_layer(hwnd: HWND, top: bool) {
    let put = |after| unsafe {
        let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
    };
    if top {
        return put(HWND_TOPMOST);
    }
    put(HWND_NOTOPMOST);
    let front = unsafe { GetForegroundWindow() };
    if !front.is_invalid() && front != hwnd {
        put(front);
    }
}

/// 開始收鍵盤的字；回傳原本在用的視窗。平時小島不搶焦點，只有使用者點了搜尋框才會。
pub fn take_focus(hwnd: HWND) -> HWND {
    unsafe {
        let before = GetForegroundWindow();
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        before
    }
}

/// 把鍵盤還給 `before`；使用者已經換到別的視窗就不動。
pub fn give_focus(hwnd: HWND, before: HWND) {
    unsafe {
        if GetForegroundWindow() == hwnd && before != hwnd && !before.is_invalid() {
            let _ = SetForegroundWindow(before);
        }
    }
}

pub fn start_frames(hwnd: HWND) {
    unsafe { SetTimer(Some(hwnd), FRAMES, FRAME_MS, None) };
}

pub fn stop_frames(hwnd: HWND) {
    let _ = unsafe { KillTimer(Some(hwnd), FRAMES) };
}

/// 寵物擺盪時會超出格子的寬度，多留一點。
const PET_W: f32 = ebbisle::pet::SIZE.0 + 44.0;

/// `area` 是能點的範圍（DIP）；`None` 時整個視窗都讓滑鼠穿過去。
/// 範圍以外不會顯示，所以有寵物時要連牠一起算進去。
pub fn set_interactive(hwnd: HWND, area: Option<(f32, f32)>, pet: bool, scale: f32) {
    unsafe {
        let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let through = WS_EX_TRANSPARENT.0 as isize;
        let new = if area.is_some() { old & !through } else { old | through };
        if new != old {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new);
        }
        let region = area.map(|(w, h)| {
            let (w, h) = ((w * scale).ceil() as i32, (h * scale).ceil() as i32);
            let left = (width(scale) - w) / 2;
            let region = CreateRectRgn(left - 1, 0, left + w + 1, h + 1);
            if pet {
                let (middle, half) = (width(scale) / 2, (PET_W / 2.0 * scale) as i32);
                let hanging = CreateRectRgn(middle - half, h, middle + half, h + ((FRAME_H - PANEL_H) * scale) as i32);
                CombineRgn(Some(region), Some(region), Some(hanging), RGN_OR);
                let _ = DeleteObject(hanging.into());
            }
            region
        });
        if SetWindowRgn(hwnd, region, true) == 0
            && let Some(region) = region
        {
            // 失敗時區域仍歸我們管；寧可不能點，也不要整個視窗擋住底下的程式
            let _ = DeleteObject(region.into());
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, old | through);
        }
    }
}

/// 選單等會自己跑訊息迴圈的狀況下，App 可能正被借用；那時略過這次就好。
fn with_app(action: impl FnOnce(&mut App)) {
    APP.with(|app| {
        if let Ok(mut app) = app.try_borrow_mut()
            && let Some(app) = app.as_mut()
        {
            action(app);
        }
    });
}

fn take_reports(hwnd: HWND) {
    let mut removed = None;
    with_app(|app| {
        REPORTS.with_borrow(|reports| {
            for report in reports.iter().flat_map(|r| r.try_iter()) {
                if let Report::Removed(purge, done) = &report {
                    removed = Some((*purge, done.clone()));
                }
                app.report(report);
            }
        });
    });
    if let Some((purge, done)) = removed {
        finish_uninstall(hwnd, purge, done);
    }
}

/// 說明會拿掉什麼，使用者選了才移除。
fn uninstall() {
    let question = t!(
        "移除 ebbisle？\n\n會拿掉加在 Claude Code、Codex、Antigravity 設定檔裡的內容、WSL 裡的程式和開機啟動。\n\n設定、帳號、用量紀錄，和匯入的寵物與食物圖要一起刪除嗎？\n\n是：一起刪除\n否：留著，重裝後接著用\n取消：不移除"
    );
    if let Some(purge) = desktop::choose(&question) {
        with_app(|app| app.uninstall(purge));
    }
}

/// WSL 裡的處理完了，接著是 Windows 這邊。
fn finish_uninstall(hwnd: HWND, purge: bool, done: std::result::Result<Vec<String>, String>) {
    let left = match done {
        Ok(left) => left,
        Err(why) => {
            let anyway = t!("WSL 裡的沒有移除：\n{why}\n\n修好再試一次比較好。要先只移除 Windows 這邊嗎？加在 AI 工具設定檔裡的內容可能還留著。", why = why);
            if !desktop::consent(&anyway) {
                return;
            }
            Vec::new()
        }
    };
    let stuck = (!desktop::remove_autostart()).then(|| t!("開機啟動沒有拿掉，請到 Windows 的「設定」→「應用程式」→「啟動」關掉 ebbisle。"));
    GOODBYE.set(Some((purge, left.into_iter().chain(stuck).collect())));
    quit(hwnd);
}

/// 視窗關了才刪設定和紀錄，占著的檔案才放開了。
fn say_goodbye(purge: bool, left: Vec<String>) {
    let mut said = vec![t!("ebbisle 移除了。")];
    said.extend(left);
    if let Some(folder) = purge.then(files::forget).flatten() {
        said.push(t!("{folder} 還在，裡面有不是小島放的檔案，或是沒有權限刪除。", folder = folder.display()));
    }
    if let Some(exe) = update::usual_path() {
        said.push(t!("按「確定」後，就可以刪除 {exe}。", exe = exe.display()));
    }
    desktop::inform(&said.join("\n\n"));
}

fn open_menu(hwnd: HWND) {
    let (mut stowed, mut quiet) = (false, false);
    with_app(|app| (stowed, quiet) = (app.stowed(), app.data.quiet));
    match tray::menu(hwnd, stowed, quiet) {
        Some(Command::Quiet) => with_app(|app| app.set_quiet(!quiet)),
        Some(Command::Hide) => with_app(|app| app.stow(!stowed)),
        Some(Command::CheckUpdate) => with_app(App::check_update),
        Some(Command::Quit) => quit(hwnd),
        None => {}
    }
}

/// 選一隻寵物匯入並換上。
fn import_pet() {
    match dialog::pick_pet().map(|path| pets::import(&path)) {
        Some(Ok(pet)) => with_app(|app| {
            app.set(Settings { pet: Some(pet), ..app.data.settings.clone() });
            app.reload_pet();
        }),
        Some(Err(why)) => desktop::complain(&t!("沒有匯入：{why}", why = why)),
        None => {}
    }
}

/// 選一張圖當食物，並換上。
fn import_treat() {
    match dialog::pick_treat().map(|path| treat::import(&path)) {
        Some(Ok(())) => with_app(|app| {
            app.set(Settings { feed: true, treat: Treat::Own, ..app.data.settings.clone() });
            app.reload_pet();
        }),
        Some(Err(why)) => desktop::complain(&t!("沒有換：{why}", why = why)),
        None => {}
    }
}

/// 說明會改什麼，使用者同意才裝。
fn install() {
    let (mut setup, mut folder) = (Setup::Missing, String::new());
    with_app(|app| (setup, folder) = (app.data.setup.clone(), app.connected().collector));
    let question = match setup {
        Setup::Old | Setup::Broken => t!("更新 WSL 裡的 ebbisle？\n設定、帳號和你自己加的檔案都會留著。"),
        // 從檢查頁按的
        Setup::Ready | Setup::Done(_) | Setup::Partly(_) => t!("重新安裝 WSL 裡的 ebbisle？\n不見的設定會補回去，原有內容都保留，改之前會先備份。"),
        _ => t!(
            "把 ebbisle 裝進 WSL？\n\n會放在 {folder}，並在 Claude Code、Codex、Antigravity 的設定檔加上幾行，小島才知道用量和工作狀態。\n只改有裝的，原有內容都保留，改之前會先備份。",
            folder = folder
        ),
    };
    if desktop::confirm(&question) {
        with_app(App::install);
    }
}

fn update_now() {
    let mut new = None;
    with_app(|app| new = app.data.update.release().cloned());
    let Some(new) = new else { return };
    let question = t!(
        "更新到 {version}？\n\n會從 GitHub 下載並核對檔案，換好後自動重新開啟，再更新 WSL 裡的部分。\n設定和帳號都會留著；新版開不起來會換回現在的版本。",
        version = new.version
    );
    if desktop::confirm(&question) {
        with_app(|app| app.update(new));
    }
}

fn export_settings() {
    let (mut settings, mut broken) = (Settings::default(), false);
    with_app(|app| (settings, broken) = (app.data.settings.clone(), app.data.broken.is_some()));
    let done = if broken { Err(t!("設定檔有錯，先修好才能匯出")) } else { backup::export(&settings) };
    match done {
        Ok(true) => with_app(|app| app.tell_done(t!("設定匯出了"), t!("裡面有你的捷徑和指令，公開前先看過"))),
        Ok(false) => {}
        Err(why) => desktop::complain(&t!("沒有匯出：{why}", why = why)),
    }
}

fn import_settings() {
    let mut here = Settings::default();
    with_app(|app| here = app.data.settings.clone());
    match backup::import(&here) {
        Ok(Some(new)) => replace_settings(new, mark!("設定匯入了")),
        Ok(None) => {}
        Err(why) => desktop::complain(&t!("沒有匯入：{why}", why = why)),
    }
}

fn reset_settings() {
    let mut here = Settings::default();
    with_app(|app| here = app.data.settings.clone());
    if desktop::confirm(&t!("恢復成預設的設定？\n捷徑和離開通知也會清掉。帳號、開機啟動、WSL 的設定和匯入的寵物不動。"))
    {
        let new = ebbisle::backup::reset(&here);
        match backup::put(&new, Vec::new()) {
            Ok(()) => replace_settings(new, mark!("恢復成預設了")),
            Err(why) => desktop::complain(&why),
        }
    }
}

/// 檔案已經換好了，套用到畫面上。
fn replace_settings(new: Settings, said: &str) {
    with_app(|app| {
        app.replace(new);
        // 語言可能跟著換了，現在才翻
        app.tell_done(i18n::translate(said), t!("想改回來，匯入 settings.before.json"));
    });
}

fn quit(hwnd: HWND) {
    let _ = unsafe { DestroyWindow(hwnd) };
}

/// 不能佔著 App 做的動作，例如要先問使用者的。
fn ask_then_do(hwnd: HWND, action: Action) {
    match action {
        Action::Quit => quit(hwnd),
        Action::Uninstall => uninstall(),
        Action::ImportPet => import_pet(),
        Action::OpenPets => tell_trouble(pets::open_folder()),
        Action::AddAccount(tool) => {
            let mut settings = Settings::default();
            with_app(|app| settings = app.connected());
            let start = collector::distro(&settings).map(|distro| format!(r"\\wsl.localhost\{distro}\home")).unwrap_or_default();
            if let Some(folder) = dialog::pick_folder(&t!("選這個帳號登入過的資料夾，例如 .claude-work"), &start) {
                let folder = folder.to_string_lossy().into_owned();
                with_app(|app| app.errand(Errand::Add { tool: tool.into(), folder }));
            }
        }
        Action::RemoveAccount(account) => {
            if desktop::confirm(&t!("移除「{name}」？\n小島不再顯示它的用量和工作，加在它設定檔裡的內容也會拿掉。登入狀態和檔案不會動。", name = account.name))
            {
                with_app(|app| app.errand(Errand::Remove(account.id.clone())));
            }
        }
        Action::Install => install(),
        Action::Update => update_now(),
        Action::OpenRelease => {
            let mut page = None;
            with_app(|app| page = app.data.update.release().map(Release::page));
            tell_trouble(page.map_or(Ok(()), |page| dialog::launch(&page, "")));
        }
        Action::PickTreat => import_treat(),
        Action::Export => export_settings(),
        Action::Import => import_settings(),
        Action::Reset => reset_settings(),
        Action::EditSettings => {
            with_app(App::spell_out_settings);
            tell_trouble(dialog::open(&files::dir().join(files::SETTINGS), Some("notepad.exe")));
        }
        _ => {}
    }
}

fn tell_trouble(done: std::result::Result<(), String>) {
    if let Err(why) = done {
        desktop::complain(&why);
    }
}

/// 滑鼠訊息裡的座標，可能是負的。
fn point(lparam: LPARAM) -> (i32, i32) {
    let at = lparam.0 as u32;
    (i32::from(at as i16), i32::from((at >> 16) as i16))
}

unsafe extern "system" fn handle(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TIMER if wparam.0 == FRAMES => with_app(App::frame),
        WM_TIMER => with_app(App::tick),
        WM_REPORT => take_reports(hwnd),
        WM_TRAY if matches!(lparam.0 as u32 & 0xFFFF, WM_RBUTTONUP | WM_CONTEXTMENU | WM_LBUTTONUP) => {
            // 隱藏時按左鍵就是要叫回來
            let mut back = false;
            with_app(|app| {
                back = app.stowed() && lparam.0 as u32 & 0xFFFF == WM_LBUTTONUP;
                if back {
                    app.stow(false);
                }
            });
            if !back {
                open_menu(hwnd);
            }
        }
        WM_CALL_BACK => with_app(App::call_back),
        WM_REPLACE => {
            REPLACING.set(true);
            quit(hwnd);
        }
        WM_SETTLED => {
            tray::add(hwnd);
            with_app(|app| app.replaced((wparam.0 != NOTHING_TO_REPLACE).then_some(wparam.0 == 1)));
        }
        WM_MOUSEMOVE => with_app(|app| app.moved(point(lparam))),
        WM_LBUTTONDOWN => {
            // 拖到小島外面放開也要知道
            unsafe { SetCapture(hwnd) };
            with_app(|app| app.pressed(point(lparam)));
        }
        WM_LBUTTONUP => {
            let mut later = None;
            with_app(|app| later = app.released(point(lparam)));
            // 這裡會立刻收到 WM_CAPTURECHANGED，所以排在後面
            let _ = unsafe { ReleaseCapture() };
            if let Some(action) = later {
                ask_then_do(hwnd, action);
            }
        }
        WM_CAPTURECHANGED => with_app(App::let_go),
        WM_CHAR => with_app(|app| char::from_u32(wparam.0 as u32).into_iter().for_each(|key| app.typed(key))),
        WM_KILLFOCUS => with_app(App::left_focus),
        WM_MOUSEWHEEL => {
            let mut frame = RECT::default();
            let _ = unsafe { GetWindowRect(hwnd, &mut frame) };
            let (x, y) = point(lparam);
            with_app(|app| app.wheel((x - frame.left, y - frame.top), i32::from((wparam.0 >> 16) as i16)));
        }
        WM_SETCURSOR => {
            let (mut hand, mut treat) = (false, None);
            with_app(|app| (hand, treat) = (app.on_button(), app.treat()));
            unsafe { SetCursor(treat.or_else(|| LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok())) };
            return LRESULT(1);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => with_app(App::place),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_DESTROY => {
            let _ = unsafe { KillTimer(Some(hwnd), TIMER) };
            tray::remove(hwnd);
            unsafe { PostQuitMessage(0) };
        }
        m if m == TASKBAR_CREATED.with(|id| *id) => tray::add(hwnd),
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}
