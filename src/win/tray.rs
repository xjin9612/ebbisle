//! 系統匣圖示和選單。

use super::window::WM_TRAY;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, MF_STRING, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TrackPopupMenu,
};
use windows::core::{HSTRING, PCWSTR};

#[derive(Clone, Copy)]
pub enum Command {
    /// 收起或叫回小島。
    Hide,
    /// 打開或關掉勿擾。
    Quiet,
    CheckUpdate,
    Quit,
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

pub fn add(hwnd: HWND) {
    let mut icon = data(hwnd);
    icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    icon.uCallbackMessage = WM_TRAY;
    for (to, from) in icon.szTip.iter_mut().zip("ebbisle".encode_utf16()) {
        *to = from;
    }
    unsafe {
        // build.rs 放進執行檔的 1 號圖示
        icon.hIcon = GetModuleHandleW(None).and_then(|exe| LoadIconW(Some(exe.into()), PCWSTR(1 as _))).unwrap_or_default();
        let _ = Shell_NotifyIconW(NIM_ADD, &icon);
    }
}

/// 從系統匣圖示跳一則 Windows 通知；小島畫不出來時只剩這個方法。
pub fn notify(hwnd: HWND, text: &str) {
    let mut icon = data(hwnd);
    icon.uFlags = NIF_INFO;
    for (to, from) in icon.szInfo.iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
    for (to, from) in icon.szInfoTitle.iter_mut().zip("ebbisle".encode_utf16()) {
        *to = from;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &icon);
    }
}

pub fn remove(hwnd: HWND) {
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
    }
}

/// 往上展開的選單，左下角在滑鼠的位置。只放小島隱藏或畫不出來時也用得到的，其他的在設定頁。
pub fn menu(hwnd: HWND, stowed: bool, quiet: bool) -> Option<Command> {
    let hide = if stowed { t!("叫回小島") } else { t!("隱藏小島") };
    let hush = if quiet { t!("關掉勿擾") } else { t!("打開勿擾") };
    let entries = [(Command::Hide, hide), (Command::Quiet, hush), (Command::CheckUpdate, t!("檢查新版")), (Command::Quit, t!("結束 ebbisle"))];
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        // 編號是位置加一；0 代表什麼都沒選
        for (n, (_, label)) in entries.iter().enumerate() {
            let _ = AppendMenuW(menu, MF_STRING, n + 1, &HSTRING::from(label));
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // 不先取得前景，點到別處時選單不會關
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(menu, TPM_BOTTOMALIGN | TPM_NONOTIFY | TPM_RETURNCMD, at.x, at.y, None, hwnd, None).0;
        let _ = DestroyMenu(menu);
        entries.get((picked as usize).checked_sub(1)?).map(|(command, _)| *command)
    }
}
