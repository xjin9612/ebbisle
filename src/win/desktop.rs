//! 向 Windows 問的事：時區、螢幕、滑鼠、全螢幕、開機啟動。

use std::path::{Path, PathBuf};

use ebbisle::clock::Clock;
use ebbisle::place::Screen;
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow,
};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
use windows::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, OpenInputDesktop};
use windows::Win32::System::SystemInformation::{GetTickCount, OSVERSIONINFOW};
use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    EDD_GET_DEVICE_INTERFACE_NAME, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowRect, IDNO, IDOK, IDYES, IsIconic, IsWindowVisible, MB_DEFBUTTON2, MB_DEFBUTTON3, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION,
    MB_ICONWARNING, MB_OKCANCEL, MB_YESNOCANCEL, MONITORINFOF_PRIMARY, MessageBoxW, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW, WS_CAPTION,
    WS_EX_TRANSPARENT,
};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("ebbisle");
/// GetTimeZoneInformation 的回傳值：目前是日光節約時間。
const DAYLIGHT: u32 = 2;

pub fn clock() -> Clock {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut zone = TIME_ZONE_INFORMATION::default();
    let kind = unsafe { GetTimeZoneInformation(&mut zone) };
    let extra = if kind == DAYLIGHT { zone.DaylightBias } else { zone.StandardBias };
    Clock { now, offset: -i64::from(zone.Bias + extra) * 60 }
}

/// Windows 的介面語言，例如 `zh-TW`；問不到就是空的。
pub fn language() -> String {
    // 依喜好排列，用 0 隔開
    let (mut count, mut names) = (0, [0u16; 512]);
    let mut size = names.len() as u32;
    let _ = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(names.as_mut_ptr())), &mut size) };
    String::from_utf16_lossy(names.split(|c| *c == 0).next().unwrap_or_default())
}

/// Windows 設定裡的「動畫效果」有沒有開。
pub fn animations() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default()) };
    on.as_bool()
}

/// 接著的螢幕，從左到右。
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        // 呼叫 EnumDisplayMonitors 的人給的，那時還在
        unsafe { (*(found.0 as *mut Vec<HMONITOR>)).push(monitor) };
        BOOL(1)
    }
    let mut monitors: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM((&raw mut monitors) as isize)) };
    let mut screens: Vec<_> = monitors.into_iter().map(screen).collect();
    screens.sort_by_key(|one| (one.left, one.top));
    screens
}

fn screen(monitor: HMONITOR) -> Screen {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let (mut x, mut y) = (96, 96);
    // 每次開機編號會變的 \\.\DISPLAY1 不能存，換成螢幕自己的代號
    let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(monitor, (&raw mut info).cast());
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        let _ = EnumDisplayDevicesW(PCWSTR(info.szDevice.as_ptr()), 0, &mut device, EDD_GET_DEVICE_INTERFACE_NAME);
    }
    let RECT { left, top, right, bottom } = info.monitorInfo.rcMonitor;
    let text = |units: &[u16]| String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default());
    let id = Some(text(&device.DeviceID)).filter(|id| !id.is_empty()).unwrap_or_else(|| text(&info.szDevice));
    Screen { id, left, top, right, bottom, main: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0, scale: x as f32 / 96.0 }
}

pub fn cursor() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at).ok()? };
    Some((at.x, at.y))
}

/// 正在拖曳東西時不要展開。
pub fn dragging() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0 }
}

/// 左鍵正按著，或上次問過之後按過。
pub fn clicked() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) != 0 }
}

/// 幾秒沒碰鍵盤滑鼠了。
pub fn idle() -> u64 {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { if GetLastInputInfo(&mut last).as_bool() { u64::from(GetTickCount().wrapping_sub(last.dwTime)) / 1000 } else { 0 } }
}

/// 螢幕鎖住了；出現管理員權限的確認畫面時也算。
pub fn locked() -> bool {
    unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS).map(|desktop| CloseDesktop(desktop)).is_err() }
}

/// Windows 自己的桌面、工作列、開始功能表、工作檢視，會蓋滿螢幕但不是全螢幕程式。
const SHELL: [&str; 7] =
    ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame"];

/// 小島所在的螢幕，最前面的視窗是不是全螢幕。一般最大化的視窗有標題列，不算。
pub fn fullscreen(own: HWND, screen: &Screen) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.is_invalid() || front == own || !IsWindowVisible(front).as_bool() {
            return false;
        }
        let mut name = [0u16; 64];
        let length = GetClassNameW(front, &mut name) as usize;
        if SHELL.contains(&String::from_utf16_lossy(&name[..length]).as_str()) {
            return false;
        }
        if MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) != MonitorFromWindow(own, MONITOR_DEFAULTTONEAREST) {
            return false;
        }
        let mut rect = RECT::default();
        let covers = GetWindowRect(front, &mut rect).is_ok()
            && rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom;
        let caption = GetWindowLongW(front, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        covers && !caption
    }
}

/// 這個位置有沒有別的視窗蓋在 `own` 上面。滑鼠會穿過去的視窗不算。
pub fn covered(own: HWND, (x, y): (i32, i32)) -> bool {
    let mut above = own;
    unsafe {
        while let Ok(window) = GetWindow(above, GW_HWNDPREV) {
            above = window;
            let mut rect = RECT::default();
            let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
            if IsWindowVisible(window).as_bool()
                && !IsIconic(window).as_bool()
                && cloaked == 0
                && style & WS_EX_TRANSPARENT.0 == 0
                && GetWindowRect(window, &mut rect).is_ok()
                && (rect.left..rect.right).contains(&x)
                && (rect.top..rect.bottom).contains(&y)
            {
                return true;
            }
        }
    }
    false
}

/// 第一個 Windows 11 的版本號。Windows 10 不管怎麼設定，都不會模糊我們背後的畫面。
const WINDOWS_11: u32 = 22000;

/// 小島背後有沒有模糊：要 Windows 11，而且開著「透明效果」。
pub fn blur() -> bool {
    build() >= WINDOWS_11 && transparency()
}

/// Windows 的組建編號。
pub fn build() -> u32 {
    let mut version = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    let _ = unsafe { RtlGetVersion(&mut version) };
    version.dwBuildNumber
}

fn transparency() -> bool {
    let (mut on, mut size) = (1u32, size_of::<u32>() as u32);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("EnableTransparency"), RRF_RT_REG_DWORD, None, Some((&raw mut on).cast()), Some(&mut size)) };
    read.is_err() || on != 0
}

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, RRF_RT_REG_SZ, None, None, None).is_ok() }
}

/// 本來就沒有也算拿掉了。
pub fn remove_autostart() -> bool {
    let done = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME) };
    done.is_ok() || done == ERROR_FILE_NOT_FOUND
}

/// 寫在目前使用者的 Run 機碼：一般權限，不用管理員。
pub fn set_autostart(on: bool) {
    if !on {
        remove_autostart();
        return;
    }
    let Some(exe) = super::update::usual_path() else { return };
    if !register(RUN_KEY, &exe) {
        super::files::log("設定開機啟動失敗");
    }
}

/// 小島搬過位置：開機啟動改成現在的路徑。原本的檔案還在時不動，另外開一份不會搶走它。
pub fn follow_autostart() {
    if let Some(exe) = super::update::usual_path()
        && follow(RUN_KEY, &exe)
    {
        super::files::log("小島搬過位置，開機啟動改成現在的路徑");
    }
}

fn follow(key: PCWSTR, exe: &Path) -> bool {
    let Some(old) = registered(key) else { return false };
    // 問不出來時當作還在
    matches!(old.try_exists(), Ok(false)) && register(key, exe)
}

fn register(key: PCWSTR, exe: &Path) -> bool {
    let value: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, RUN_NAME, REG_SZ.0, Some(value.as_ptr().cast()), (value.len() * 2) as u32).is_ok() }
}

/// 開機時會開啟的檔案；內容不是小島寫的格式就是 `None`。
fn registered(key: PCWSTR) -> Option<PathBuf> {
    let mut value = [0u16; 1024];
    let mut size = size_of_val(&value) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, RUN_NAME, RRF_RT_REG_SZ, None, Some(value.as_mut_ptr().cast()), Some(&mut size)).ok().ok()? };
    let value = String::from_utf16(value.split(|c| *c == 0).next()?).ok()?;
    Some(value.strip_prefix('"')?.strip_suffix('"')?.into())
}

pub fn confirm(question: &str) -> bool {
    unsafe { MessageBoxW(None, &HSTRING::from(question), w!("ebbisle"), MB_OKCANCEL | MB_ICONQUESTION) == IDOK }
}

/// 可能有害的事：預設停在取消。
pub fn consent(question: &str) -> bool {
    unsafe { MessageBoxW(None, &HSTRING::from(question), w!("ebbisle"), MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2) == IDOK }
}

/// 放進剪貼簿；別的程式正佔著就會失敗。
pub fn copy(owner: HWND, text: &str) -> bool {
    let text: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return false;
        }
        let put = || -> windows::core::Result<()> {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
            let place = GlobalLock(memory);
            if place.is_null() {
                let error = windows::core::Error::from_thread();
                let _ = GlobalFree(Some(memory));
                return Err(error);
            }
            std::ptr::copy_nonoverlapping(text.as_ptr(), place.cast(), text.len());
            let _ = GlobalUnlock(memory);
            // 成功後這塊記憶體就歸剪貼簿管
            SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0))).map(|_| ()).inspect_err(|_| _ = GlobalFree(Some(memory)))
        };
        let done = put().is_ok();
        let _ = CloseClipboard();
        done
    }
}

/// 剪貼簿裡的文字；不是文字或別的程式正佔著就是空的。
pub fn pasted(owner: HWND) -> String {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return String::new();
        }
        let read = || {
            let memory = HGLOBAL(GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()?.0);
            let place = GlobalLock(memory).cast::<u16>();
            if place.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(place, GlobalSize(memory) / 2);
            let text = String::from_utf16_lossy(all.split(|unit| *unit == 0).next().unwrap_or_default());
            let _ = GlobalUnlock(memory);
            Some(text)
        };
        let text = read().unwrap_or_default();
        let _ = CloseClipboard();
        text
    }
}

/// 「是」是 `true`，「否」是 `false`，取消是 `None`；預設停在取消。
pub fn choose(question: &str) -> Option<bool> {
    match unsafe { MessageBoxW(None, &HSTRING::from(question), w!("ebbisle"), MB_YESNOCANCEL | MB_ICONWARNING | MB_DEFBUTTON3) } {
        IDYES => Some(true),
        IDNO => Some(false),
        _ => None,
    }
}

pub fn inform(message: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("ebbisle"), MB_ICONINFORMATION) };
}

pub fn complain(message: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("ebbisle"), MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteKeyW;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, CreateWindowStationW, SetProcessWindowStation, SetThreadDesktop};
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WS_POPUP};

    /// 用自己的機碼，不動使用者的開機啟動。
    #[test]
    fn autostart_follows_a_moved_island() {
        let id = std::process::id();
        let name = HSTRING::from(format!(r"Software\ebbisle-test-{id}"));
        let key = PCWSTR(name.as_ptr());
        let folder = std::env::temp_dir().join(format!("ebbisle 搬家 {id}"));
        let (old, new) = (folder.join("old.exe"), folder.join("new.exe"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&old, "").unwrap();

        let off = follow(key, &new);
        let on = register(key, &old);
        let stays = !follow(key, &new) && registered(key).as_ref() == Some(&old);
        let follows = std::fs::remove_file(&old).is_ok() && follow(key, &new) && registered(key).as_ref() == Some(&new);

        let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key) };
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(!off, "沒開的不能自己打開");
        assert!(on && stays, "原本的還在，不能搶走");
        assert!(follows);
    }

    /// 用自己的剪貼簿，不動使用者的。整個程式都會換過去，所以要單獨執行：cargo test pastes -- --ignored
    #[test]
    #[ignore = "要單獨執行"]
    fn pastes_what_was_copied() {
        const ALL: u32 = 0x1000_0000;
        let owner = unsafe {
            SetProcessWindowStation(CreateWindowStationW(None, 0, ALL, None).unwrap()).unwrap();
            SetThreadDesktop(CreateDesktopW(w!("test"), None, None, DESKTOP_CONTROL_FLAGS(0), ALL, None).unwrap()).unwrap();
            CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap()
        };
        assert_eq!(pasted(owner), "", "空的剪貼簿");
        assert!(copy(owner, "9222\n連接埠"));
        assert_eq!(pasted(owner), "9222\r\n連接埠");
    }
}
