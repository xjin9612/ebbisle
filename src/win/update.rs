//! 向 GitHub 查新版、下載、核對，再換掉自己。整個小島只有這裡連網。

use super::{desktop, files};
use ebbisle::update::{Checked, LATEST, MAX_ZIP, PROGRAM, Places, Release, read};
use ebbisle::zip::entries;
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use std::{fs, thread};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::Threading::{CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject};
use windows::core::{Error, HSTRING, PCWSTR, w};

pub const STATE: &str = "update.json";
/// 開啟新版、更新失敗後重新開啟舊版時用的參數。
pub const UPDATED: &str = "--updated";
pub const RESTORED: &str = "--restored";
/// 剛開機時先讓別的程式用網路。
const SETTLE: i64 = 60;
const HTTPS: u16 = 443;
/// 連線和每次讀取最多等多久，毫秒。
const PATIENCE: i32 = 30_000;
/// 新版要在這段時間內畫出小島。
const START: Duration = Duration::from_secs(60);
const READY: PCWSTR = w!("Local\\ebbisle-ready");

pub enum Look {
    /// 要不要每天查。
    Daily(bool),
    Now,
    Install(Release),
}

pub enum Seen {
    /// 查到的最新版；`asked` 是使用者自己按的。
    Latest { found: Result<Release, String>, asked: bool },
    /// 沒有換成。
    Failed(Release, String),
    /// 新的執行檔已經放在旁邊，可以換上了。
    Ready,
}

pub fn run(mut daily: bool, asks: &Receiver<Look>, report: impl Fn(Seen)) {
    let (mut settled, mut tried) = (false, 0);
    let check = |tried: &mut i64| {
        let (found, at) = check();
        *tried = at;
        found
    };
    loop {
        let state: Checked = files::load(STATE);
        let wait = if daily { state.wait(desktop::clock().now, tried).max(if settled { 1 } else { SETTLE }) } else { i64::MAX / 2 };
        match asks.recv_timeout(Duration::from_secs(wait as u64)) {
            Ok(Look::Daily(on)) => daily = on,
            Ok(Look::Now) => report(Seen::Latest { found: check(&mut tried), asked: true }),
            Ok(Look::Install(release)) => report(match fetch(&release) {
                Ok(()) => Seen::Ready,
                Err(why) => {
                    files::log(&format!("沒有更新到 {}：{why}", release.version));
                    Seen::Failed(release, why)
                }
            }),
            Err(RecvTimeoutError::Timeout) => {
                settled = true;
                report(Seen::Latest { found: check(&mut tried), asked: false });
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// 最新版，和算作什麼時候查的；沒查到的會早一點再查。
fn check() -> (Result<Release, String>, i64) {
    let now = desktop::clock().now;
    let found = get(LATEST, 1024 * 1024).and_then(|answer| read(&answer).ok_or_else(|| t!("看不懂 GitHub 的回答")));
    let mut state: Checked = files::load(STATE);
    match &found {
        Ok(release) => (state.at, state.latest) = (now, Some(release.clone())),
        Err(why) => {
            files::log(&format!("沒有查到新版：{why}"));
            state.failed(now);
        }
    }
    files::save(STATE, &state);
    (found, state.at)
}

/// 下載、核對指紋，把新的執行檔放在現在這個旁邊。
fn fetch(release: &Release) -> Result<(), String> {
    let zip = get(&release.download(), MAX_ZIP)?;
    if sha256(&zip) != release.sha256 {
        return Err(t!("下載的檔案和 GitHub 公布的不同，沒有使用"));
    }
    let program = entries(&zip).and_then(|list| list.iter().find(|one| one.name == PROGRAM)?.read(&zip, MAX_ZIP));
    let program = program.filter(|data| data.starts_with(b"MZ")).ok_or_else(|| t!("下載的檔案裡沒有小島"))?;
    let place = places().ok_or_else(|| t!("找不到小島自己的檔案"))?;
    fs::write(&place.new, program).map_err(|error| t!("寫不進檔案：{error}", error = error))
}

fn sha256(data: &[u8]) -> String {
    let mut sum = [0u8; 32];
    let done = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut sum) };
    if done.is_ok() { sum.iter().map(|b| format!("{b:02x}")).collect() } else { String::new() }
}

struct Http(*mut c_void);

impl Http {
    fn new(handle: *mut c_void) -> Result<Self, String> {
        if handle.is_null() { Err(offline(&Error::from_thread())) } else { Ok(Self(handle)) }
    }
}

impl Drop for Http {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn offline(error: &Error) -> String {
    files::log(&format!("連不上 GitHub：{error}"));
    t!("連不上 GitHub")
}

/// 只接受 https。轉址由系統處理，它不會轉到沒有加密的網址。
fn get(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    let (host, path) = url.strip_prefix("https://").and_then(|rest| rest.split_once('/')).ok_or_else(|| t!("連不上 GitHub"))?;
    let (host, path) = (HSTRING::from(host), HSTRING::from(format!("/{path}")));
    let fail = |error: Error| offline(&error);
    unsafe {
        // GitHub 規定要有 User-Agent
        let session = Http::new(WinHttpOpen(w!("ebbisle"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(session.0, PATIENCE, PATIENCE, PATIENCE, PATIENCE).map_err(fail)?;
        let server = Http::new(WinHttpConnect(session.0, &host, HTTPS, 0))?;
        let request = Http::new(WinHttpOpenRequest(server.0, w!("GET"), &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(fail)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(fail)?;
        let (mut status, mut size, mut index) = (0u32, size_of::<u32>() as u32, 0);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        WinHttpQueryHeaders(request.0, what, None, Some((&raw mut status).cast()), &mut size, &mut index).map_err(fail)?;
        if status != 200 {
            return Err(t!("GitHub 沒有給檔案（代碼 {code}）", code = status));
        }
        let (mut all, mut chunk) = (Vec::new(), vec![0u8; 64 * 1024]);
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read).map_err(fail)?;
            if read == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&chunk[..read as usize]);
            if all.len() > limit {
                return Err(t!("GitHub 給的檔案太大"));
            }
        }
    }
}

fn places() -> Option<Places> {
    let updated = std::env::args().nth(1).as_deref() == Some(UPDATED);
    Places::of(&std::env::current_exe().ok()?, updated)
}

/// 小島平常的路徑；剛更新完時，和這次開啟的檔案名稱不同。
pub fn usual_path() -> Option<PathBuf> {
    places().map(|place| place.now)
}

/// 視窗已經關了才呼叫：開啟旁邊的新版，等它畫出小島才離開；開不起來就刪掉它，重新開啟自己。
pub fn hand_over() {
    let Some(place) = places() else { return };
    let ready = unsafe { CreateEventW(None, true, false, READY) };
    let child = Command::new(&place.new).arg(UPDATED).spawn();
    let good = match (&ready, child) {
        (Ok(ready), Ok(mut child)) => wait(*ready, &mut child),
        _ => false,
    };
    if let Ok(ready) = ready {
        let _ = unsafe { CloseHandle(ready) };
    }
    if good {
        files::log("新版開好了");
        return;
    }
    files::log("新版開不起來，重新開啟原本的版本");
    let _ = Command::new(&place.now).arg(RESTORED).spawn();
    let _ = patiently(|| fs::remove_file(&place.new));
}

/// 防毒軟體可能正在掃描，或舊版還沒完全結束，多試幾次。
fn patiently(mut work: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..40 {
        if work().is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(250));
    }
    work()
}

fn wait(ready: HANDLE, child: &mut Child) -> bool {
    let started = Instant::now();
    while started.elapsed() < START {
        if unsafe { WaitForSingleObject(ready, 200) } == WAIT_OBJECT_0 {
            return true;
        }
        if !matches!(child.try_wait(), Ok(None)) {
            return false;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// 新版畫出小島了：請舊版離開，再取代它的檔案。沒有取代也不影響這次使用，下次開啟的會是舊版。
/// `done` 收到有沒有取代；`None` 是沒有東西要取代。
pub fn settle(done: impl FnOnce(Option<bool>) + Send + 'static) {
    unsafe {
        if let Ok(ready) = OpenEventW(EVENT_MODIFY_STATE, false, READY) {
            let _ = SetEvent(ready);
            let _ = CloseHandle(ready);
        }
    }
    thread::spawn(move || {
        // 使用者自己加了參數開啟平常的檔案時，旁邊的不是這次核對過的
        let place = places().filter(|place| std::env::current_exe().is_ok_and(|exe| exe == place.new));
        done(place.map(|place| {
            let replaced = patiently(|| fs::rename(&place.new, &place.now));
            replaced.inspect_err(|error| files::log(&format!("新版沒有取代舊的檔案：{error}"))).is_ok()
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_changed_file() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_ne!(sha256(b"abd"), sha256(b"abc"));
    }

    #[test]
    fn never_leaves_https() {
        assert!(get("http://github.com/x", 10).is_err());
    }

    /// 真的連到 GitHub，手動執行：cargo test -- --ignored
    #[test]
    #[ignore = "要連網"]
    fn the_published_release_can_be_checked() {
        let release = read(&get(LATEST, 1024 * 1024).unwrap()).unwrap();
        let zip = get(&release.download(), MAX_ZIP).unwrap();
        assert_eq!(sha256(&zip), release.sha256);
        assert!(entries(&zip).unwrap().iter().any(|one| one.name == PROGRAM));
    }
}
