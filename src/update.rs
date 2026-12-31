//! 小島自己的新版：GitHub 上最新的是哪一版、從哪裡下載、檔案的指紋。

use crate::setup::{VERSION, is_older};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const REPO: &str = "https://github.com/xjin9612/ebbisle";
/// 問最新版本的網址；不附任何使用者的資料。
pub const LATEST: &str = "https://api.github.com/repos/xjin9612/ebbisle/releases/latest";
/// zip 裡的執行檔。
pub const PROGRAM: &str = "ebbisle/ebbisle.exe";
pub const MAX_ZIP: usize = 64 * 1024 * 1024;
const EVERY: i64 = 24 * 3600;
/// 沒查到時，過這麼久再試。
const RETRY: i64 = 6 * 3600;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    /// zip 的 SHA-256，小寫的十六進位。
    pub sha256: String,
}

impl Release {
    /// 更新說明的網頁。
    pub fn page(&self) -> String {
        format!("{REPO}/releases/tag/v{}", self.version)
    }

    pub fn download(&self) -> String {
        format!("{REPO}/releases/download/v{0}/{1}", self.version, Self::file(&self.version))
    }

    fn file(version: &str) -> String {
        format!("ebbisle-v{version}.zip")
    }

    pub fn is_new(&self) -> bool {
        is_older(VERSION, &self.version)
    }
}

/// 讀 GitHub 的回答。網址由版本號自己組，不用回答裡給的，才不會被帶到別的地方。
pub fn read(answer: &[u8]) -> Option<Release> {
    #[derive(Deserialize)]
    struct Answer {
        tag_name: String,
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        digest: Option<String>,
    }
    let answer: Answer = serde_json::from_slice(answer).ok()?;
    let version = answer.tag_name.strip_prefix('v')?.to_string();
    if version.split('.').count() != 3 || !version.split('.').all(|part| part.parse::<u32>().is_ok()) {
        return None;
    }
    let file = Release::file(&version);
    let sha256 = answer.assets.into_iter().find(|one| one.name == file)?.digest?.strip_prefix("sha256:")?.to_lowercase();
    (sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit())).then_some(Release { version, sha256 })
}

/// 執行檔平常的名稱，和更新時新版暫用的名稱，都在同一個資料夾。
pub struct Places {
    pub now: PathBuf,
    pub new: PathBuf,
}

impl Places {
    /// `updated`：這是剛下載的新版，用暫用的名稱開著。
    pub fn of(exe: &Path, updated: bool) -> Option<Self> {
        let name = exe.file_stem()?.to_str()?;
        let name = name.strip_suffix(".new").filter(|_| updated).unwrap_or(name);
        Some(Self { now: exe.with_file_name(format!("{name}.exe")), new: exe.with_file_name(format!("{name}.new.exe")) })
    }
}

/// 上次查的結果，存成檔案。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checked {
    pub at: i64,
    pub latest: Option<Release>,
    /// 已經通知過的版本，同一版只通知一次。
    pub told: String,
}

impl Checked {
    /// 還要幾秒才該再查。`tried` 是這次開啟後查過的時間；檔案寫不進去時，只有它知道查過了。
    pub fn wait(&self, now: i64, tried: i64) -> i64 {
        // 時鐘往回調過的話，不要等到天荒地老
        (self.at.max(tried) + EVERY - now).clamp(0, EVERY)
    }

    pub fn failed(&mut self, now: i64) {
        self.at = now - EVERY + RETRY;
    }
}

/// 更新走到哪一步。
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Update {
    #[default]
    None,
    Found(Release),
    Working(Release),
    Failed(Release, String),
}

impl Update {
    pub fn release(&self) -> Option<&Release> {
        match self {
            Self::None => None,
            Self::Found(one) | Self::Working(one) | Self::Failed(one, _) => Some(one),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, file: &str, digest: &str) -> Option<Release> {
        read(format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"other.txt","digest":null}},{{"name":"{file}","digest":{digest}}}]}}"#).as_bytes())
    }

    #[test]
    fn only_trusts_a_complete_answer() {
        let digest = format!("\"sha256:{}\"", "Ab".repeat(32));
        let one = answer("v9.0.1", "ebbisle-v9.0.1.zip", &digest).unwrap();
        assert_eq!((one.version.as_str(), one.sha256.as_str()), ("9.0.1", "ab".repeat(32).as_str()));
        assert_eq!(one.download(), "https://github.com/xjin9612/ebbisle/releases/download/v9.0.1/ebbisle-v9.0.1.zip");
        assert!(one.is_new() && one.page().ends_with("/v9.0.1"));
        for (tag, file, digest) in [
            ("v9.0.1", "ebbisle-v9.0.0.zip", digest.as_str()),
            ("v9.0.1", "ebbisle-v9.0.1.zip", "null"),
            ("v9.0.1", "ebbisle-v9.0.1.zip", "\"sha256:abc\""),
            ("v9.0/../x", "ebbisle-v9.0/../x.zip", digest.as_str()),
            ("9.0.1", "ebbisle-v9.0.1.zip", digest.as_str()),
        ] {
            assert_eq!(answer(tag, file, digest), None, "{tag} {file} {digest}");
        }
        assert_eq!(read(b"<html>"), None);
    }

    #[test]
    fn knows_its_usual_name() {
        let of = |name: &str, updated| Places::of(&Path::new("a.new").join(name), updated).map(|place| (place.now, place.new)).unwrap();
        let both = |now: &str, new: &str| (Path::new("a.new").join(now), Path::new("a.new").join(new));
        for updated in [false, true] {
            assert_eq!(of("ebbisle.exe", updated), both("ebbisle.exe", "ebbisle.new.exe"));
        }
        assert_eq!(of("ebbisle.new.exe", true), both("ebbisle.exe", "ebbisle.new.exe"));
        assert_eq!(of("mine.new.exe", false), both("mine.new.exe", "mine.new.new.exe"), "使用者自己取的名稱");
    }

    #[test]
    fn asks_once_a_day() {
        let mut state = Checked { at: 1_000_000, ..Default::default() };
        assert_eq!((state.wait(1_000_000, 0), state.wait(1_000_000 + EVERY, 0), state.wait(0, 0)), (EVERY, 0, EVERY));
        state.failed(2_000_000);
        assert_eq!(state.wait(2_000_000, 0), RETRY);
        assert_eq!(Checked::default().wait(2_000_000, state.at), RETRY, "沒有存進檔案");
    }
}
