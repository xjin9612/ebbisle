//! 切到 AI 工具所在的終端機分頁。
//!
//! WSL 裡只知道分頁的編號，Windows 只看得到標題，所以先請收集器把標題改成別人沒有用的字，找到後再改回來。
//! 一種視窗一個 `Host`：分頁各有標題的終端機要自己的實作，其他的用視窗標題找，只找得到目前顯示的分頁。

use super::collector::execute;
use ebbisle::i18n;
use ebbisle::launch::words;
use serde::Deserialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, CREATE_NO_WINDOW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationSelectionItemPattern, TreeScope_Descendants, UIA_ControlTypePropertyId,
    UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FLASHW_ALL, FLASHW_TIMERNOFG, FLASHWINFO, FlashWindowEx, GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use windows::core::{BOOL, PWSTR, Result};

const PATIENCE: Duration = Duration::from_secs(2);
/// 切過去的時候，分頁暫時的標題。
const SWITCHING: &str = mark!("切換中…");

/// 看得到標題、可以切過去的東西：一個分頁，或整個視窗。
struct Spot {
    window: HWND,
    tab: Tab,
    title: String,
}

enum Tab {
    /// 視窗只有一個標題。
    Whole,
    Element(IUIAutomationElement),
    /// WezTerm 的指令，和窗格的編號。
    WezTerm(PathBuf, u64),
}

trait Host {
    fn owns(&self, window: HWND) -> bool;
    fn spots(&self, automation: &IUIAutomation, window: HWND) -> Result<Vec<Spot>>;
}

struct WindowsTerminal;

impl Host for WindowsTerminal {
    fn owns(&self, window: HWND) -> bool {
        class(window) == "CASCADIA_HOSTING_WINDOW_CLASS"
    }

    fn spots(&self, automation: &IUIAutomation, window: HWND) -> Result<Vec<Spot>> {
        unsafe {
            let is_tab = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_TabItemControlTypeId.0))?;
            let tabs = automation.ElementFromHandle(window)?.FindAll(TreeScope_Descendants, &is_tab)?;
            let mut spots = Vec::new();
            for i in 0..tabs.Length()? {
                let tab = tabs.GetElement(i)?;
                spots.push(Spot { window, title: String::from_utf16_lossy(&tab.CurrentName()?), tab: Tab::Element(tab) });
            }
            // 設定成不顯示分頁列時一個都找不到
            if spots.is_empty() { AnyWindow.spots(automation, window) } else { Ok(spots) }
        }
    }
}

/// 分頁自己畫，Windows 看不到標題，要用它的指令問：https://wezterm.org/cli/cli/list.html
struct WezTerm;

impl Host for WezTerm {
    fn owns(&self, window: HWND) -> bool {
        program(window).is_some_and(|path| path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("wezterm-gui.exe")))
    }

    fn spots(&self, automation: &IUIAutomation, window: HWND) -> Result<Vec<Spot>> {
        let command = program(window).unwrap_or_default().with_file_name("wezterm.exe");
        let found = wezterm(&command, &["list", "--format", "json"]).map(|text| panes(&text)).unwrap_or_default();
        // 問不到時，至少找得到正在顯示的分頁
        let mut spots = AnyWindow.spots(automation, window)?;
        spots.extend(found.into_iter().map(|one| Spot { window, title: one.title, tab: Tab::WezTerm(command.clone(), one.pane_id) }));
        spots.rotate_left(1);
        Ok(spots)
    }
}

#[derive(Deserialize)]
struct Pane {
    pane_id: u64,
    title: String,
}

fn panes(text: &str) -> Vec<Pane> {
    serde_json::from_str(text).unwrap_or_default()
}

fn wezterm(command: &Path, arguments: &[&str]) -> Option<String> {
    let arguments = [&["cli"], arguments].concat();
    let (out, _, status) = execute(command.to_str()?, &arguments, None, PATIENCE).ok()?;
    status.success().then_some(out)
}

/// 沒有專屬實作的視窗。
struct AnyWindow;

impl Host for AnyWindow {
    fn owns(&self, _: HWND) -> bool {
        true
    }

    fn spots(&self, _: &IUIAutomation, window: HWND) -> Result<Vec<Spot>> {
        Ok(vec![Spot { window, tab: Tab::Whole, title: title(window) }])
    }
}

/// 由上往下問，第一個認得的負責。
const HOSTS: [&dyn Host; 3] = [&WindowsTerminal, &WezTerm, &AnyWindow];

/// `rename` 把目標分頁的標題改成指定的字。
pub fn jump(rename: impl Fn(&str) -> std::result::Result<(), String>) -> std::result::Result<(), String> {
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.map_err(|error| t!("讀不到終端機的分頁：{error}", error = error))?;
    let before = spots(&automation);
    let started = Instant::now();
    let mark = unused(&i18n::translate(SWITCHING), before.iter().map(|spot| spot.title.as_str()));
    rename(&mark)?;
    let found = loop {
        if let Some(spot) = spots(&automation).into_iter().find(|s| s.title.contains(&mark)) {
            break Some(spot);
        }
        if started.elapsed() > PATIENCE {
            break None;
        }
        thread::sleep(Duration::from_millis(30));
    };
    let shown =
        found.as_ref().ok_or(t!("找不到那個終端機視窗，可能是分頁設了固定標題")).and_then(|spot| show(spot).map_err(|_| t!("無法切換，請手動開啟終端機")));
    let original = found.and_then(|spot| before.into_iter().find(|old| same(&automation, old, &spot))).map(|old| old.title);
    // 上次沒有改回來的，不能當成原本的標題
    let original = original.filter(|title| !is_leftover(title));
    // 不知道原本的標題就清掉，讓終端機用自己的預設
    let restored = rename(&original.unwrap_or_default());
    shown.and(restored)
}

/// 用這段字當標題；已經有分頁這樣叫時加上編號，才認得出是哪一個。
fn unused<'a>(name: &str, titles: impl Iterator<Item = &'a str> + Clone) -> String {
    let taken = |mark: &String| titles.clone().any(|title| title.contains(mark.as_str()));
    let mut marks = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} {n}")));
    marks.find(|mark| !taken(mark)).unwrap_or_default()
}

/// 這是小島取的標題；上次用的可能是別的語言。
fn is_leftover(title: &str) -> bool {
    let number = |rest: &str| rest.is_empty() || rest.strip_prefix(' ').is_some_and(|n| n.parse::<u32>().is_ok());
    i18n::everywhere(SWITCHING).iter().any(|name| title.strip_prefix(name.as_str()).is_some_and(number))
}

/// 開一個新分頁執行 `program`。`custom` 是使用者指定的終端機。
pub fn open(custom: Option<&str>, program: &[&str]) -> std::result::Result<(), String> {
    let start = |first: &str, rest: &[String]| Command::new(first).args(rest).args(program).creation_flags(CREATE_NO_WINDOW.0).spawn();
    if let Some((first, rest)) = custom.map(words).as_deref().and_then(<[String]>::split_first) {
        return start(first, rest).map(drop).map_err(|error| t!("開不了 {program}：{error}", program = first, error = error));
    }
    // -w 0：開在最近用過的那個視窗
    if start("wt.exe", &["-w", "0", "new-tab"].map(String::from)).is_ok() {
        return Ok(());
    }
    // 沒有裝 Windows Terminal
    let (first, rest) = program.split_first().ok_or(t!("沒有要執行的程式"))?;
    Command::new(first).args(rest).creation_flags(CREATE_NEW_CONSOLE.0).spawn().map(drop).map_err(|error| t!("開不了終端機：{error}", error = error))
}

fn same(automation: &IUIAutomation, a: &Spot, b: &Spot) -> bool {
    match (&a.tab, &b.tab) {
        (Tab::Element(x), Tab::Element(y)) => unsafe { automation.CompareElements(x, y) }.is_ok_and(|same| same.as_bool()),
        (Tab::WezTerm(_, x), Tab::WezTerm(_, y)) => x == y,
        _ => a.window == b.window,
    }
}

fn show(spot: &Spot) -> Result<()> {
    let window = match &spot.tab {
        Tab::WezTerm(command, pane) => {
            let _ = wezterm(command, &["activate-pane", "--pane-id", &pane.to_string()]);
            // 不知道窗格在哪個視窗；切過去之後，那個視窗的標題會跟著變
            let started = Instant::now();
            loop {
                if let Some(found) = windows().into_iter().find(|one| title(*one).contains(&spot.title) && WezTerm.owns(*one)) {
                    break found;
                }
                if started.elapsed() > PATIENCE / 4 {
                    break spot.window;
                }
                thread::sleep(Duration::from_millis(30));
            }
        }
        _ => spot.window,
    };
    unsafe {
        if let Tab::Element(tab) = &spot.tab {
            tab.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.Select()?;
        }
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
        if GetForegroundWindow() != window {
            // 按完小島又去按了別的，Windows 就不准搶到前面；改成讓工作列閃爍
            let flash = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: window, dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 };
            let _ = FlashWindowEx(&flash);
        }
        Ok(())
    }
}

fn windows() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM((&raw mut windows) as isize)) };
    windows
}

fn spots(automation: &IUIAutomation) -> Vec<Spot> {
    let ask = |window| HOSTS.iter().find(|host| host.owns(window)).and_then(|host| host.spots(automation, window).ok());
    windows().into_iter().filter_map(ask).flatten().collect()
}

unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    if unsafe { IsWindowVisible(window) }.as_bool() {
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
    }
    true.into()
}

fn title(window: HWND) -> String {
    let mut text = [0u16; 512];
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..length as usize])
}

/// 這個視窗是哪個程式的。
fn program(window: HWND) -> Option<PathBuf> {
    let (mut id, mut path, mut length) = (0, [0u16; 1024], 1024);
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut id));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        found.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]).into())
}

fn class(window: HWND) -> String {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    #[test]
    fn the_temporary_title_belongs_to_one_tab() {
        let pick = |titles: &[&str]| unused("切換中…", titles.iter().copied());
        assert_eq!(pick(&["ebbisle", "~"]), "切換中…");
        assert_eq!(pick(&["切換中…", "~"]), "切換中… 2");
        assert_eq!(pick(&["切換中… 2 - Windows Terminal"]), "切換中… 3");
        assert!(["切換中…", "切換中… 2", "Switching…", "Switching… 13"].into_iter().all(is_leftover));
        assert!(!["", "ebbisle", "Switching… to Postgres"].into_iter().any(is_leftover));
    }

    #[test]
    fn reads_the_panes_of_wezterm() {
        let text = r#"[{"window_id":0,"tab_id":1,"pane_id":7,"workspace":"default","size":{"rows":24,"cols":80},"title":"切換中…","cwd":"file:///x","is_active":false}]"#;
        assert_eq!(panes(text).iter().map(|one| (one.pane_id, one.title.as_str())).collect::<Vec<_>>(), [(7, "切換中…")]);
        assert!(panes("no running gui").is_empty());
        assert!(windows().into_iter().filter_map(program).all(|path| path.is_absolute()));
        assert!(!windows().into_iter().any(|window| WindowsTerminal.owns(window) && WezTerm.owns(window)));
    }

    /// 要有真的終端機才能測：EBBISLE_TTY 是 WSL 裡的分頁，例如 /dev/pts/3。
    #[test]
    fn jumps_to_a_real_tab() {
        let Some(tty) = std::env::var("EBBISLE_TTY").ok().filter(|t| !t.is_empty()) else { return };
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let seen = std::cell::RefCell::new(Vec::new());
        let started = Instant::now();
        jump(|title| {
            seen.borrow_mut().push(title.to_string());
            let script = r#"printf '\033]0;%s\007' "$(cat)" > "$1""#;
            let mut child = std::process::Command::new("wsl.exe")
                .args(["--exec", "sh", "-c", script, "sh", &tty])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut child.stdin.take().unwrap(), title.as_bytes()).map_err(|e| e.to_string())?;
            child.wait().map(|_| ()).map_err(|e| e.to_string())
        })
        .unwrap();
        println!("標題依序是 {:?}，前景視窗「{}」，花了 {:?}", seen.borrow(), title(unsafe { GetForegroundWindow() }), started.elapsed());
    }
}
