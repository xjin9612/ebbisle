//! 背景執行緒：請 WSL 裡的收集器回報用量和系統狀態。WSL 沒開時不叫醒它。

use super::update::Seen;
use super::{desktop, dialog, files, machine::Meter, terminal};
use ebbisle::accounts::{Account, Reply, Request};
use ebbisle::alerts::Alert;
use ebbisle::approvals::{Choice, Picks};
use ebbisle::checkup::Check;
use ebbisle::launch::{Launchpad, Shortcut, Start, quoted};
use ebbisle::sessions::Sessions;
use ebbisle::settings::Settings;
use ebbisle::setup::Setup;
use ebbisle::system::{Machine, Wsl};
use ebbisle::usage::Snapshot;
use ebbisle::zip::pack;
use serde::Deserialize;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::{HSTRING, PCWSTR, w};

const TIMEOUT: Duration = Duration::from_secs(90);
/// 開啟日誌時，最多等 WSL 多久。
const LOG_WAIT: Duration = Duration::from_secs(3);
/// 核准的答案最多等多久；送不出去要早點說，使用者才會去終端機回答。
const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// 收集器的檔案，建置時放進來的。
const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/collector.rs"));
const INSTALLER: &str = include_str!("../../collector/ebbisle/install.py");
/// 這個執行檔帶的收集器是哪一次建置的。
const BUILD: &str = env!("EBBISLE_BUILD");
const WSL: &str = "wsl.exe";
/// WSL 裡沒有 Python 時的結束代碼。
const NO_PYTHON: i32 = 42;
const LXSS: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";

pub enum Ask {
    /// WSL 有開才更新。
    IfRunning,
    /// 使用者按了「重查」，WSL 沒開就開。
    Now,
    Settings(Box<Settings>),
}

/// 使用者按了什麼，要請收集器做一次的事。
pub enum Errand {
    Jump(String),
    Answer(String, Choice, Picks),
    Notify(String),
    Accounts,
    Add {
        tool: String,
        folder: String,
    },
    Remove(String),
    Projects,
    Install,
    /// 移除 WSL 裡的；`true` 是連設定和紀錄一起刪。
    Uninstall(bool),
    /// 看每一項設定好了沒。
    Check,
    Start(Start, String),
    /// 捷徑，和收集器裡負責執行的程式。
    Shortcut(Shortcut, String),
}

pub enum Report {
    Fresh(Snapshot),
    /// 這次沒拿到，附上原因。
    Failed(String),
    Setup(Setup),
    Update(Seen),
    Machine(Machine),
    Wsl(Wsl),
    Accounts(Result<Vec<Account>, String>),
    /// 答案有沒有送到，附上是哪個詢問。
    Answered(String, bool),
    Projects(Result<Launchpad, String>),
    /// 捷徑的名稱；在 WSL 執行的附上最後一行輸出，或失敗的原因。
    Ran(String, Result<Option<String>, String>),
    Checked(Vec<Check>),
    /// WSL 裡的移除了，附上沒有清掉的；或失敗的原因。
    Removed(bool, Result<Vec<String>, String>),
    /// 日誌打開了，或已經說過打不開的原因。
    LogOpened,
    /// 要跳出來說的結果。
    Said(Alert),
}

const SAMPLE: Duration = Duration::from_secs(2);
const WSL_EVERY: u32 = 5;
pub const LATEST: &str = "latest.json";
pub const SESSIONS: &str = "sessions.json";
pub const APPROVALS: &str = "requests.json";
/// 沒有工作時，最久多久更新一次。
const SLOW: i64 = 30 * 60;

/// 系統頁開著時才讀；關著（`open` 是 0）就睡，等 unpark 叫醒。
pub fn watch_system(settings: &Settings, open: &AtomicU32, report: impl Fn(Report) + Sync) {
    loop {
        let visit = open.load(Ordering::Relaxed);
        if visit == 0 {
            thread::park();
            continue;
        }
        // docker stats 要一兩秒，另開執行緒才不會卡住 CPU 讀數
        thread::scope(|scope| {
            scope.spawn(|| {
                let mut round = 0;
                while open.load(Ordering::Relaxed) == visit {
                    if round % WSL_EVERY == 0 {
                        report(Report::Wsl(linux(settings)));
                    }
                    round += 1;
                    thread::sleep(SAMPLE);
                }
            });
            let mut meter = Meter::new();
            thread::sleep(Duration::from_millis(400));
            while open.load(Ordering::Relaxed) == visit {
                report(Report::Machine(meter.read()));
                thread::sleep(SAMPLE);
            }
        });
    }
}

fn linux(settings: &Settings) -> Wsl {
    match distro(settings).and_then(|d| Ok((running(&d, TIMEOUT)?, d))) {
        Ok((false, _)) => Wsl::Off,
        Ok((true, distro)) => match ask_collector(settings, &distro, "system", None, TIMEOUT).and_then(|text| parse(&text)) {
            Ok(linux) => Wsl::On(linux),
            Err(why) => Wsl::Failed(why),
        },
        Err(why) => Wsl::Failed(why),
    }
}

pub fn distro(settings: &Settings) -> Result<String, String> {
    settings.distro.clone().or_else(default_distro).ok_or(t!("找不到 WSL，請先執行 wsl --install"))
}

fn ask_collector(settings: &Settings, distro: &str, arguments: &str, input: Option<&str>, limit: Duration) -> Result<String, String> {
    let command = format!("cd {} && PYTHONUTF8=1 python3 -m ebbisle {arguments}", quoted(&settings.collector));
    wsl(&["-d", distro, "--exec", "sh", "-c", &command], input.map(str::as_bytes), limit)
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|error| {
        files::log(&format!("看不懂收集器的輸出：{}", files::wrong_at(&error)));
        unreadable()
    })
}

pub fn run(mut settings: Settings, asks: &Receiver<Ask>, report: impl Fn(Report)) {
    let mut force = false;
    loop {
        let at = desktop::clock().now;
        let result = collect(&settings, force);
        let failed = result.is_err();
        match result {
            Ok(usage) => {
                report(Report::Setup(setup_of(&usage)));
                report(Report::Fresh(usage));
            }
            Err(Trouble::Missing) => {
                report(Report::Setup(Setup::Missing));
                report(Report::Failed(missing()));
            }
            Err(Trouble::Broken(why)) => {
                report(Report::Setup(Setup::Broken));
                report(Report::Failed(why));
            }
            Err(Trouble::Off) => {
                // 從來沒拿到過用量，多半是第一次開
                if files::modified(LATEST).is_none() {
                    report(Report::Setup(Setup::Missing));
                }
                report(Report::Failed(t!("WSL 沒開，顯示上次的數字")));
            }
            Err(Trouble::Other(why)) => report(Report::Failed(why)),
        }
        force = loop {
            let every = Duration::from_secs(settings.refresh_minutes.max(1) * 60);
            match asks.recv_timeout(every) {
                Ok(Ask::Settings(new)) => settings = *new,
                Ok(ask) => break matches!(ask, Ask::Now),
                Err(RecvTimeoutError::Timeout) if !failed && settings.slow_when_idle && nothing_happened(at) => {}
                Err(RecvTimeoutError::Timeout) => break false,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        // 更新期間累積的要求併成一次
        while let Ok(more) = asks.try_recv() {
            match more {
                Ask::Now => force = true,
                Ask::IfRunning => {}
                Ask::Settings(new) => settings = *new,
            }
        }
    }
}

/// 上次更新後沒有工作動過，用量多半也沒變。沒裝 hook 就無從得知，照常更新。
fn nothing_happened(updated: i64) -> bool {
    let now = desktop::clock().now;
    now - updated < SLOW && files::read::<Sessions>(SESSIONS).is_some_and(|sessions| !sessions.moved_since(updated, now))
}

/// 依序做；要等很久，或不能等前面做完的，另開執行緒。
pub fn run_errands(errands: &Receiver<(Settings, Errand)>, report: impl Fn(Report) + Clone + Send + 'static) {
    // UI Automation 要在另外的執行緒用，才不會卡住小島
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    while let Ok((settings, errand)) = errands.recv() {
        if errand.skips_the_line() {
            let report = report.clone();
            thread::spawn(move || run_errand(&settings, errand, &report));
        } else {
            run_errand(&settings, errand, &report);
        }
    }
}

impl Errand {
    fn skips_the_line(&self) -> bool {
        matches!(self, Self::Answer(..) | Self::Notify(_) | Self::Install | Self::Uninstall(_) | Self::Check | Self::Shortcut(..))
    }
}

fn run_errand(settings: &Settings, errand: Errand, report: &impl Fn(Report)) {
    let say = |title: String, body: String| report(Report::Said(Alert { title, body, about: None, mood: None }));
    let ask = |request: Request| request_from(settings, &request);
    let title = match &errand {
        Errand::Jump(_) => t!("沒有切過去"),
        Errand::Answer(..) => t!("沒有送出答案"),
        Errand::Notify(_) => t!("通知沒有送出去"),
        Errand::Accounts => String::new(),
        Errand::Add { .. } => t!("沒有加入帳號"),
        Errand::Remove(_) => t!("沒有移除帳號"),
        Errand::Start(..) => t!("沒有開新分頁"),
        Errand::Projects | Errand::Shortcut(..) | Errand::Install | Errand::Uninstall(_) | Errand::Check => String::new(),
    };
    // 通知指令說的話可能夾帶 token，只顯示；收集器的日誌有結束代碼
    let private = matches!(errand, Errand::Notify(_));
    let result = match errand {
        Errand::Jump(session) => terminal::jump(|title| ask(Request::Title { session: session.clone(), title: title.into() }).map(|_| ())),
        Errand::Answer(id, choice, picks) => {
            let started = Instant::now();
            let request = Request::Answer { id: id.clone(), choice, picks };
            let sent = request_within(settings, &request, || ANSWER_WAIT.saturating_sub(started.elapsed())).map(|_| ());
            report(Report::Answered(id, sent.is_ok()));
            sent
        }
        Errand::Notify(text) => ask(Request::Notify { command: settings.away.command.clone().unwrap_or_default(), text }).map(|_| ()),
        Errand::Accounts => {
            report(Report::Accounts(ask(Request::Accounts).map(|reply| reply.accounts.unwrap_or_default())));
            Ok(())
        }
        Errand::Projects => {
            report(Report::Projects(ask(Request::Projects).map(|reply| Launchpad {
                launcher: reply.launcher.unwrap_or_default(),
                accounts: reply.accounts.unwrap_or_default(),
                projects: reply.projects.unwrap_or_default(),
                ..Default::default()
            })));
            Ok(())
        }
        Errand::Install => {
            let done = install(settings).inspect_err(|why| files::log(&format!("沒有裝好收集器：{why}")));
            report(Report::Setup(done.unwrap_or_else(Setup::Failed)));
            Ok(())
        }
        Errand::Uninstall(purge) => {
            report(Report::Removed(purge, uninstall(settings, purge).inspect_err(|why| files::log(&format!("沒有移除：{why}")))));
            Ok(())
        }
        Errand::Check => {
            report(Report::Checked(check(settings, report)));
            Ok(())
        }
        Errand::Start(start, launcher) => distro(settings).and_then(|distro| {
            let mut program = vec![WSL, "-d", &distro, "--exec", "python3", &launcher, &start.project, &start.account];
            program.extend(start.session.as_deref());
            terminal::open(settings.launch.terminal.as_deref(), &program)
        }),
        Errand::Shortcut(shortcut, launcher) => {
            report(Report::Ran(shortcut.name.clone(), run_shortcut(settings, &shortcut, &launcher)));
            Ok(())
        }
        Errand::Add { tool, folder } => ask(Request::Add { tool, folder }).map(|reply| {
            let title = if reply.partly { t!("帳號加入了，但提醒沒有設定好") } else { t!("加入帳號了") };
            changed(reply, title, report, &say);
        }),
        Errand::Remove(id) => ask(Request::Remove { id }).map(|reply| changed(reply, t!("移除帳號了"), report, &say)),
    };
    if let Err(why) = result {
        files::log(&if private { title.clone() } else { format!("{title}：{why}") });
        say(title, why);
    }
}

/// 把兩邊的紀錄整理成一份打開。WSL 沒有回應時，那一段寫原因，小島的照樣有。
pub fn open_log(settings: &Settings) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let started = Instant::now();
    let found = request_within(settings, &Request::Log, || LOG_WAIT.saturating_sub(started.elapsed()));
    if let Err(why) = files::open_report(found.map(|reply| reply.log.unwrap_or_default())) {
        desktop::complain(&why);
    }
}

/// 由外往內看：WSL、收集器、每個帳號。前面的壞了，後面的就不必看。
fn check(settings: &Settings, report: &impl Fn(Report)) -> Vec<Check> {
    let ours = || t!("WSL 裡的 ebbisle");
    let ready = distro(settings).and_then(|distro| wsl(&["-d", &distro, "--exec", "true"], None, TIMEOUT).map(|_| distro));
    let mut checks = match ready {
        Ok(distro) => vec![Check::good("WSL", distro)],
        Err(why) => return vec![Check::bad("WSL", why, false)],
    };
    let usage = match collect(settings, true) {
        Ok(usage) => usage,
        Err(trouble) => {
            let (setup, why, fix) = match trouble {
                Trouble::Missing => (Some(Setup::Missing), t!("還沒安裝"), true),
                Trouble::Broken(why) => (Some(Setup::Broken), why, true),
                Trouble::Off => (None, t!("WSL 沒開"), false),
                Trouble::Other(why) => (None, why, false),
            };
            if let Some(setup) = setup {
                report(Report::Setup(setup));
            }
            checks.push(Check::bad(ours(), why, fix));
            return checks;
        }
    };
    let (version, setup) = (usage.version.clone(), setup_of(&usage));
    report(Report::Setup(setup.clone()));
    report(Report::Fresh(usage));
    if setup == Setup::Old {
        checks.push(Check::bad(ours(), t!("和小島不是同一版，更新後再檢查其他的"), true));
        return checks;
    }
    checks.push(Check::good(ours(), version.unwrap_or_default()));
    match request_from(settings, &Request::Check) {
        Ok(reply) => checks.extend(reply.checks.unwrap_or_default()),
        Err(why) => checks.push(Check::bad(t!("帳號"), why, true)),
    }
    checks
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Installed {
    said: Vec<String>,
    partly: bool,
    error: Option<String>,
    why: String,
    /// 使用者改過或和新版同名的檔案，留在 WSL 的哪裡。
    kept: Option<String>,
}

fn setup_of(usage: &Snapshot) -> Setup {
    Setup::of(usage.version.as_deref(), usage.build.as_deref(), BUILD)
}

/// 在 WSL 執行安裝程式，把這個執行檔帶的收集器交給它；回傳標準輸出和標準錯誤。
fn run_installer(distro: &str, settings: &Settings, options: &str) -> Result<(String, String), String> {
    let files: Vec<_> = FILES.iter().map(|(name, data)| ((*name).to_string(), data.to_vec())).collect();
    // 先是安裝程式的長度和內容，後面接著 zip
    let input = [format!("{}\n{INSTALLER}", INSTALLER.len()).into_bytes(), pack(&files)].concat();
    let command = format!(
        "command -v python3 > /dev/null || exit {NO_PYTHON}; \
         PYTHONUTF8=1 exec python3 -c 'import sys;n=int(sys.stdin.buffer.readline());exec(sys.stdin.buffer.read(n))' {} {options}",
        quoted(&settings.collector)
    );
    let (out, err, status) = execute(WSL, &["-d", distro, "--exec", "sh", "-c", &command], Some(&input), TIMEOUT)?;
    if gave_up(status) {
        files::log(&format!("執行安裝程式時 wsl 失敗（{status}）：{}", reason(&out, &err)));
        return Err(cut_off());
    }
    if status.code() == Some(NO_PYTHON) {
        return Err(no_python());
    }
    if !err.trim().is_empty() {
        files::log(&format!("安裝程式：{}", err.trim()));
    }
    Ok((out, err))
}

#[derive(Deserialize)]
struct Removed {
    done: bool,
    said: Vec<String>,
    left: Vec<String>,
    missing: Vec<String>,
}

/// 回傳沒有清掉的，一項一句。沒有 WSL 就只剩 Windows 這邊，不算失敗。
fn uninstall(settings: &Settings, purge: bool) -> Result<Vec<String>, String> {
    let Ok(distro) = distro(settings) else { return Ok(Vec::new()) };
    let (out, err) = run_installer(&distro, settings, if purge { "--remove --purge" } else { "--remove" })?;
    let answer: Removed = serde_json::from_str(&out).map_err(|_| trouble(&err))?;
    if !answer.done {
        return Err(answer.said.join("\n"));
    }
    let left = answer.left.iter().map(|path| t!("WSL 的 {path} 還在，裡面有你自己的檔案，或是沒有權限刪除", path = path));
    Ok(answer.missing.iter().cloned().chain(left).collect())
}

/// 把這個執行檔帶的收集器放進 WSL 並設定好；回傳 `Done` 或 `Partly`。
fn install(settings: &Settings) -> Result<Setup, String> {
    let (out, _) = run_installer(&distro(settings)?, settings, &format!("--build {BUILD}"))?;
    let done: Installed = serde_json::from_str(&out).map_err(|_| crashed())?;
    let kept = done.kept.map(|folder| t!("有你改過或同名的檔案換成新版了，原本的留在 WSL 的 {folder}", folder = folder));
    let said = done.said.into_iter().chain(kept.clone()).collect();
    let failed: Result<Setup, String> = match done.error.as_deref() {
        None if done.partly => return Ok(Setup::Partly(said)),
        None => return Ok(Setup::Done(said)),
        Some("python") => Err(t!("WSL 的 Python 太舊，要 3.10 以上")),
        Some("repo") => Err(t!("那裡是開發用的資料夾，不能蓋掉")),
        Some("files") => Err(t!("寫不進檔案：{error}", error = done.why)),
        Some(_) => Err(crashed()),
    };
    failed.map_err(|why| kept.map_or(why.clone(), |kept| t!("{why}。{kept}", why = why, kept = kept)))
}

fn run_shortcut(settings: &Settings, shortcut: &Shortcut, launcher: &str) -> Result<Option<String>, String> {
    if let Some(target) = &shortcut.open {
        return dialog::launch(target, shortcut.args.as_deref().unwrap_or_default()).map(|()| None);
    }
    if shortcut.run.is_none() {
        return Err(t!("還沒寫要打開什麼，按「說明」看範例"));
    }
    let request = serde_json::to_string(shortcut).map_err(|error| error.to_string())?;
    let mut child = Command::new(WSL)
        .args(["-d", &distro(settings)?, "--exec", "python3", launcher, "--run"])
        .env("WSL_UTF8", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|error| t!("打不開 WSL：{error}", error = error))?;
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(request.as_bytes());
    }
    let (out, err) = (last_line(child.stdout.take()), last_line(child.stderr.take()));
    let status = child.wait().map_err(|error| error.to_string())?;
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() {
        return Ok(Some(out));
    }
    let why = if err.is_empty() { out } else { err };
    Err(if why.is_empty() { t!("沒有成功（代碼 {code}）", code = status.code().unwrap_or(-1)) } else { why })
}

/// 讀到結束，只留最後一行；輸出再多也不佔記憶體。
fn last_line(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    const KEEP: usize = 2048;
    thread::spawn(move || {
        let (mut tail, mut chunk) = (Vec::new(), [0; 4096]);
        let Some(mut pipe) = pipe else { return String::new() };
        while let Ok(size @ 1..) = pipe.read(&mut chunk) {
            tail.extend_from_slice(&chunk[..size]);
            tail.drain(..tail.len().saturating_sub(KEEP));
        }
        String::from_utf8_lossy(&tail).lines().rev().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().into()
    })
}

fn changed(reply: Reply, title: String, report: &impl Fn(Report), say: &impl Fn(String, String)) {
    report(Report::Accounts(Ok(reply.accounts.unwrap_or_default())));
    say(title, reply.said.unwrap_or_default());
}

fn request_from(settings: &Settings, request: &Request) -> Result<Reply, String> {
    request_within(settings, request, || TIMEOUT)
}

/// `left`：接下來那一步最多等多久。
fn request_within(settings: &Settings, request: &Request, left: impl Fn() -> Duration) -> Result<Reply, String> {
    let distro = distro(settings)?;
    if !running(&distro, left())? {
        return Err(t!("WSL 沒開"));
    }
    let request = serde_json::to_string(request).map_err(|error| error.to_string())?;
    let reply: Reply = parse(&ask_collector(settings, &distro, "ask", Some(&request), left())?)?;
    match reply.error {
        Some(why) => Err(why),
        None => Ok(reply),
    }
}

/// 用量沒拿到的原因。
enum Trouble {
    /// WSL 裡沒有收集器。
    Missing,
    /// 收集器自己當掉，或回答看不懂。
    Broken(String),
    /// WSL 沒開，不叫醒它。
    Off,
    Other(String),
}

impl From<String> for Trouble {
    fn from(why: String) -> Self {
        match why {
            why if why == missing() => Self::Missing,
            why if [crashed(), unreadable()].contains(&why) => Self::Broken(why),
            why => Self::Other(why),
        }
    }
}

fn crashed() -> String {
    t!("WSL 裡的 ebbisle 出錯了，原因在日誌")
}

/// wsl.exe 自己失敗，不是 WSL 裡的程式出錯。
fn cut_off() -> String {
    t!("WSL 沒有回應或中斷了，原因在日誌")
}

fn no_python() -> String {
    t!("WSL 裡沒有 Python，請先安裝 python3")
}

fn unreadable() -> String {
    t!("看不懂 WSL 裡的 ebbisle 的回答")
}

fn missing() -> String {
    t!("WSL 裡還沒裝好 ebbisle")
}

/// `force`：WSL 沒開就開。
fn collect(settings: &Settings, force: bool) -> Result<Snapshot, Trouble> {
    let distro = distro(settings)?;
    if !force && !running(&distro, TIMEOUT)? {
        return Err(Trouble::Off);
    }
    Ok(parse(&ask_collector(settings, &distro, "--json", None, TIMEOUT)?)?)
}

fn running(distro: &str, limit: Duration) -> Result<bool, String> {
    let (list, err, status) = execute(WSL, &["--list", "--running", "--quiet"], None, limit)?;
    if is_broken(status, &list) {
        files::log(&format!("wsl --list 失敗（{status}）：{}", reason(&list, &err)));
        return Err(cut_off());
    }
    Ok(list.lines().any(|line| line.trim() == distro))
}

/// 沒有任何發行版在執行時也會以失敗結束，但只有一句說明；真的出錯才會附 `Wsl/…` 這樣的代碼。
fn is_broken(status: ExitStatus, list: &str) -> bool {
    gave_up(status) && list.contains("Wsl/")
}

fn wsl(args: &[&str], input: Option<&[u8]>, limit: Duration) -> Result<String, String> {
    let (out, err, status) = execute(WSL, args, input, limit)?;
    if status.success() {
        return Ok(out);
    }
    let gave_up = gave_up(status);
    files::log(&format!("wsl {args:?} 失敗（{status}）：{}", if gave_up { reason(&out, &err) } else { err.trim().into() }));
    Err(if gave_up { cut_off() } else { trouble(&err) })
}

/// 結束代碼是不是 wsl.exe 自己的；Linux 的程式只會是 0 到 255。
fn gave_up(status: ExitStatus) -> bool {
    !status.code().is_some_and(|code| (0..=255).contains(&code))
}

/// wsl.exe 自己失敗的原因，它寫在標準輸出。
fn reason(out: &str, err: &str) -> String {
    const LONGEST: usize = 300;
    // 收集器的回答是 JSON，裡面有專案名稱；已經開始回答就不記
    let out = if out.trim_start().starts_with(['{', '[']) { "" } else { out };
    let words: Vec<_> = [err, out].into_iter().flat_map(str::split_whitespace).collect();
    words.join(" ").chars().take(LONGEST).collect()
}

/// 收集器失敗時，照標準錯誤看是哪一種。
fn trouble(err: &str) -> String {
    match err.trim() {
        text if text.contains("No module named") || text.contains("can't cd") => missing(),
        text if text.contains("Traceback") => crashed(),
        text if text.contains("python3") && text.contains("not found") => no_python(),
        // 收集器自己說的原因，例如帳號設定寫錯
        text => text.lines().next_back().map_or_else(crashed, Into::into),
    }
}

/// 執行 `program`，超過 `limit` 就結束它。回傳標準輸出、標準錯誤和結束狀態。
pub fn execute(program: &str, args: &[&str], input: Option<&[u8]>, limit: Duration) -> Result<(String, String, ExitStatus), String> {
    let deadline = Instant::now() + limit;
    let mut child = Command::new(program)
        .args(args)
        .env("WSL_UTF8", "1")
        // 告訴收集器小島和使用者的資料夾在哪；/p 會把路徑換成 /mnt/c/… 的寫法
        .env("EBBISLE_DIR", files::dir())
        .env("EBBISLE_USER_DIR", std::env::var_os("USERPROFILE").unwrap_or_default())
        .env("WSLENV", "EBBISLE_DIR/p:EBBISLE_USER_DIR/p")
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|error| t!("打不開 WSL：{error}", error = error))?;
    // 對方沒在讀時會塞滿管線，所以另外寫；寫完就關上，對方才知道結束了
    if let (Some(mut pipe), Some(input)) = (child.stdin.take(), input.map(<[u8]>::to_vec)) {
        thread::spawn(move || _ = pipe.write_all(&input));
    }
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                files::log(&format!("wsl {args:?} 等了 {:.0} 秒沒有結束", limit.as_secs_f32()));
                return Err(t!("WSL 太久沒有回應"));
            }
        }
    };
    Ok((out.join().unwrap_or_default(), err.join().unwrap_or_default(), status))
}

/// 另開執行緒讀完，免得輸出塞滿管線時互相等待。
fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        // 舊版 wsl.exe 不認得 WSL_UTF8，會輸出 UTF-16
        bytes.retain(|b| *b != 0);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn default_distro() -> Option<String> {
    let id = registry(LXSS, w!("DefaultDistribution"))?;
    registry(&format!(r"{LXSS}\{id}"), w!("DistributionName"))
}

fn registry(key: &str, name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 256];
    let mut size = size_of_val(&buffer) as u32;
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), name, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) };
    read.is_ok().then(|| String::from_utf16_lossy(&buffer).trim_end_matches('\0').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 代替 wsl.exe。
    fn cmd(line: &str, limit: Duration) -> Result<(String, String, ExitStatus), String> {
        execute("cmd.exe", &["/d", "/c", line], None, limit)
    }

    #[test]
    fn a_stuck_wsl_is_ended_in_time() {
        let file = std::env::temp_dir().join(format!("ebbisle-stuck-{}", std::process::id()));
        let started = Instant::now();
        let line = format!("ping -n 3 127.0.0.1 > nul & echo x > {}", file.display());
        assert_eq!(cmd(&line, Duration::from_millis(300)).unwrap_err(), t!("WSL 太久沒有回應"));
        assert!(started.elapsed() < Duration::from_millis(1500), "{:?}", started.elapsed());
        thread::sleep(Duration::from_secs(3));
        assert!(!file.exists(), "超過時間的那個要結束掉");
    }

    #[test]
    fn a_wsl_that_does_not_read_is_ended_in_time() {
        let started = Instant::now();
        let much = vec![0; 1 << 20];
        assert!(execute("ping.exe", &["-n", "20", "127.0.0.1"], Some(&much), Duration::from_millis(300)).is_err());
        assert!(started.elapsed() < Duration::from_millis(1500), "{:?}", started.elapsed());
    }

    #[test]
    fn an_answer_does_not_wait_for_a_stuck_jump() {
        assert!(Errand::Answer("x".into(), Choice::Once, Picks::new()).skips_the_line() && Errand::Install.skips_the_line());
        assert!(!Errand::Jump("x".into()).skips_the_line(), "切過去要依序，不能同時改標題");
    }

    #[test]
    fn tells_wsl_itself_from_what_runs_in_it() {
        let code = |line| cmd(line, TIMEOUT).map(|(out, _, status)| (out.trim().to_string(), status.success(), gave_up(status))).unwrap();
        assert_eq!(code("echo hi"), ("hi".into(), true, false));
        assert_eq!(code("echo Wsl/E_FAIL & exit -1"), ("Wsl/E_FAIL".into(), false, true));
        assert_eq!(code("exit 1"), (String::new(), false, false));
        assert_eq!(code("exit 255"), (String::new(), false, false));
    }

    #[test]
    fn a_broken_wsl_is_not_the_same_as_a_closed_one() {
        let broken = |line| cmd(line, TIMEOUT).map(|(out, _, status)| is_broken(status, &out)).unwrap();
        assert!(broken("echo Wsl/Service/E_FAIL & exit -1"));
        assert!(!broken("echo There are no running distributions. & exit -1") && !broken("echo Ubuntu"));
    }

    #[test]
    fn writes_down_why_but_never_the_answer() {
        assert_eq!(reason("找不到發行版。\r\n錯誤碼： Wsl/E_FAIL\r\n", ""), "找不到發行版。 錯誤碼： Wsl/E_FAIL");
        assert_eq!(reason("\n{\"project\": \"secret\"", "lost"), "lost");
        assert_eq!(reason(&"長".repeat(9999), "").chars().count(), 300);
    }

    #[test]
    fn only_a_failure_of_the_collector_asks_to_reinstall() {
        assert!(matches!(Trouble::from(cut_off()), Trouble::Other(_)));
        assert!(matches!(Trouble::from(trouble("Traceback …\nKeyError: 1")), Trouble::Broken(_)));
        assert!(matches!(Trouble::from(trouble("No module named ebbisle")), Trouble::Missing));
        assert_eq!(trouble("accounts.json 寫錯了\n"), "accounts.json 寫錯了");
    }
}
