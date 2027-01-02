//! 放在 %LOCALAPPDATA%\ebbisle 的檔案。

use super::{desktop, dialog, treat};
use ebbisle::backup::{place, remove_pets};
use ebbisle::settings::Settings;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub const SETTINGS: &str = "settings.json";
/// 正在用的設定。收集器只讀這一份，才不會採用寫錯的或還沒檢查過的。
pub const USED: &str = "settings.used.json";
/// 匯入或恢復預設之前的設定。
pub const OLD_SETTINGS: &str = "settings.before.json";
const LOG: &str = "ebbisle.log";
/// 換檔前的那一份。
const OLD_LOG: &str = "ebbisle.old.log";
const LOG_LIMIT: u64 = 256 * 1024;
const REPORT_TAIL: usize = 32 * 1024;

pub fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = base.join("ebbisle");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// 小島和收集器會寫進資料夾的檔案，包含寫到一半的暫存檔。
fn is_ours(name: &str) -> bool {
    const NAMES: [&str; 15] = [
        SETTINGS,
        USED,
        OLD_SETTINGS,
        LOG,
        OLD_LOG,
        "alerts.json",
        "missed.json",
        "projects.json",
        "ready.lock",
        "latest.json",
        "sessions.json",
        "requests.json",
        "report.txt",
        "import-commands.txt",
        "update.json",
    ];
    // 小島的是 `名稱.tmp`，收集器的是 `.名稱.程序編號.tmp`
    let whole = match name.strip_suffix(".tmp") {
        Some(rest) => match rest.strip_prefix('.').and_then(|rest| rest.rsplit_once('.')) {
            Some(("check", id)) if id.parse::<u32>().is_ok() => return true,
            Some((whole, id)) if id.parse::<u32>().is_ok() => whole,
            _ => rest,
        },
        None => name,
    };
    NAMES.contains(&whole)
}

/// 移除時刪掉小島放的。使用者自己放的留著，例如 ebbisle.exe；這時回傳資料夾。
pub fn forget() -> Option<PathBuf> {
    let dir = dir();
    remove_pets(&dir.join("pets"));
    treat::remove();
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        if is_ours(&entry.file_name().to_string_lossy()) {
            let _ = fs::remove_file(entry.path());
        }
    }
    fs::remove_dir(&dir).err().map(|_| dir)
}

/// 讀不到或格式不對就用預設值。
pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    read(name).unwrap_or_default()
}

pub fn read<T: DeserializeOwned>(name: &str) -> Option<T> {
    let text = fs::read_to_string(dir().join(name)).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).inspect_err(|error| log(&format!("{name} 格式不對，不採用：{}", wrong_at(error)))).ok()
}

pub fn path(name: &str) -> PathBuf {
    dir().join(name)
}

/// 檔案上次修改的時間，用來判斷要不要重讀。
pub fn modified(name: &str) -> Option<std::time::SystemTime> {
    fs::metadata(dir().join(name)).and_then(|m| m.modified()).ok()
}

/// 占著檔案，放開之前別的程式打不開。
pub fn occupy(name: &str) -> Option<File> {
    fs::OpenOptions::new().create(true).truncate(false).write(true).share_mode(0).open(dir().join(name)).ok()
}

/// 先寫暫存檔再換名，中途斷電也不會留下半份檔案。
pub fn save<T: Serialize>(name: &str, value: &T) {
    let (path, temp) = (dir().join(name), dir().join(format!("{name}.tmp")));
    let result = serde_json::to_string_pretty(value).map_err(std::io::Error::from).and_then(|text| {
        fs::write(&temp, text)?;
        fs::rename(&temp, &path)
    });
    if let Err(error) = result {
        log(&format!("寫不進 {name}：{error}"));
    }
}

/// 正在用的設定寫給收集器，`file` 是連設定檔一起。有一份寫不進去就都不換。
pub fn save_settings(settings: &Settings, file: bool) -> Result<(), String> {
    save_all(if file { &[SETTINGS, USED] } else { &[USED] }, settings)
}

fn save_all(names: &[&str], value: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    let files = names.iter().map(|name| (path(name), text.as_slice())).collect::<Vec<_>>();
    place(&files).map_err(|error| t!("寫不進 {path}：{error}", path = names.join(" / "), error = error))
}

pub fn log(message: &str) {
    let path = dir().join(LOG);
    if fs::metadata(&path).is_ok_and(|m| m.len() > LOG_LIMIT) {
        let _ = fs::rename(&path, dir().join(OLD_LOG));
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {message}", desktop::clock().stamp());
    }
}

/// 程式出錯會直接結束，先記下原因和位置。
pub fn log_panics() {
    std::panic::set_hook(Box::new(|why| log(&format!("當掉了：{}", why.to_string().replace('\n', " ")))));
}

pub fn about() -> String {
    format!("ebbisle {}，Windows {}", env!("CARGO_PKG_VERSION"), desktop::build())
}

/// 寫成檔案，用記事本打開。
pub fn show(name: &str, text: &str) -> Result<(), String> {
    let path = dir().join(name);
    fs::write(&path, text.replace('\n', "\r\n")).map_err(|error| {
        log(&format!("寫不進 {name}：{error}"));
        t!("寫不進 {path}：{error}", path = path.display(), error = error)
    })?;
    dialog::open(&path, Some("notepad.exe"))
}

/// 太大的不讀，回傳 `Err(None)`；讀不到就說明原因。
pub fn open(path: &Path, limit: usize) -> Result<Vec<u8>, Option<String>> {
    let fail = |error: std::io::Error| Some(t!("讀不到檔案：{error}", error = error));
    if fs::metadata(path).map_err(fail)?.len() > limit as u64 { Err(None) } else { fs::read(path).map_err(fail) }
}

/// 設定檔：讀不讀得到，和看不看得懂。
pub fn settings() -> std::io::Result<Result<Settings, String>> {
    let found = Settings::parse(&fs::read(dir().join(SETTINGS))?);
    Ok(found.inspect_err(|why| log(&format!("{SETTINGS} 不採用：{why}"))))
}

/// 格式錯在哪裡；serde 的訊息會引用檔案的內容，不能寫進日誌。
pub fn wrong_at(error: &serde_json::Error) -> String {
    format!("{:?}，第 {} 行第 {} 字", error.classify(), error.line(), error.column())
}

/// 小島和收集器最近的紀錄寫成一份，用記事本打開。
pub fn open_report(collector: Result<String, String>) -> Result<(), String> {
    show("report.txt", &report(collector))
}

fn report(collector: Result<String, String>) -> String {
    let mut island: Vec<u8> = [OLD_LOG, LOG].iter().filter_map(|name| fs::read(dir().join(name)).ok()).flatten().collect();
    island.drain(..island.len().saturating_sub(REPORT_TAIL));
    let island = String::from_utf8_lossy(&island);
    let collector = collector.unwrap_or_else(|why| t!("讀不到：{why}", why = why));
    let none = t!("沒有紀錄");
    let or_none = |text: &str| if text.trim().is_empty() { none.clone() } else { text.trim().to_string() };
    format!(
        "{}\n{}\n\n== {} ==\n{}\n\n== {} ==\n{}\n",
        about(),
        t!("貼到公開的地方前，先看有沒有不想公開的資料夾或名稱。"),
        t!("小島"),
        or_none(&island),
        t!("WSL"),
        or_none(&collector)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_where_it_is_wrong_without_the_content() {
        let error = serde_json::from_str::<Vec<i64>>("[1,\n\"secret\"]").unwrap_err();
        assert!(error.to_string().contains("secret") && !wrong_at(&error).contains("secret"));
        assert!(wrong_at(&error).contains("第 2 行"));
    }

    #[test]
    fn an_occupied_file_cannot_be_opened_until_it_is_let_go() {
        let name = format!("ebbisle-test-{}.lock", std::process::id());
        let held = occupy(&name).unwrap();
        assert!(File::open(dir().join(&name)).is_err() && occupy(&name).is_none());
        drop(held);
        assert!(File::open(dir().join(&name)).is_ok());
        fs::remove_file(dir().join(name)).unwrap();
    }

    #[test]
    fn removes_only_what_is_ours() {
        let ours = ["settings.json", "latest.json.tmp", ".sessions.json.12.tmp", ".check.7.tmp", "ebbisle.old.log"];
        assert!(ours.iter().all(|name| is_ours(name)));
        assert!(
            !["ebbisle.exe", "notes.txt", "my.tmp", "settings.json.bak", "settings.json.backup.tmp", ".sessions.json.old.tmp"].iter().any(|name| is_ours(name))
        );
    }

    #[test]
    fn settings_are_saved_everywhere_or_nowhere() {
        let names = ["file", "used"].map(|kind| format!("ebbisle-test-{}-{kind}.json", std::process::id()));
        let names = names.each_ref().map(String::as_str);
        let saved = || names.map(|name| fs::read_to_string(path(name)).unwrap());
        save_all(&names, &1).unwrap();
        let held = occupy(names[1]).unwrap();
        assert!(save_all(&names, &2).unwrap_err().contains(names[1]));
        drop(held);
        assert_eq!(saved(), ["1", "1"]);
        save_all(&names, &2).unwrap();
        assert_eq!(saved(), ["2", "2"]);
        names.iter().for_each(|name| fs::remove_file(path(name)).unwrap());
    }

    #[test]
    fn the_report_is_complete_without_wsl() {
        let parts = |text: String| text.split("\n== ").map(String::from).collect::<Vec<_>>();
        let [_, island, wsl] = &parts(report(Err("太久沒有回應".into())))[..] else { panic!() };
        assert!(island.starts_with("小島 ==\n") && island.lines().nth(1).is_some_and(|line| !line.is_empty()));
        assert_eq!(wsl, "WSL ==\n讀不到：太久沒有回應\n");
        assert_eq!(parts(report(Ok("hook claude: KeyError\n".into())))[2], "WSL ==\nhook claude: KeyError\n");
        assert_eq!(parts(report(Ok(String::new())))[2], "WSL ==\n沒有紀錄\n");
    }
}
