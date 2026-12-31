//! 設定檔 settings.json；每一項都可省略。

use crate::launch::Shortcut;
use crate::motion::Motion;
use crate::place::Place;
use crate::quiet::Quiet;
use serde::{Deserialize, Serialize};

pub const BUILT_IN_PET: &str = "captain";

/// 材質
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    /// 液態玻璃：明亮的玻璃，邊緣有折射的光。
    Liquid,
    Black,
}

/// 平時顯示什麼
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pill {
    #[default]
    Tightest,
    All,
    Clock,
}

/// 沒動作時
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rest {
    #[default]
    Line,
    Pill,
}

/// 小島有新版時
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Updates {
    /// 每天查一次，只通知；使用者按了才更新。
    #[default]
    Notify,
    Off,
}

/// 餵寵物的東西
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Treat {
    /// 寵物自己帶的，沒有就是魚乾。
    #[default]
    Pet,
    /// 使用者選的圖。
    Own,
}

/// 哪些事要提醒
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    /// 額度剩這個百分比以下就提醒；0 是不提醒額度的事。
    pub low: u8,
    pub waiting: bool,
    pub done: bool,
}

impl Default for Alerts {
    fn default() -> Self {
        Self { low: 20, waiting: true, done: true }
    }
}

/// 離開電腦時，把提醒交給一個在 WSL 執行的指令
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Away {
    pub on: bool,
    /// 提醒的文字從標準輸入給它。
    pub command: Option<String>,
    /// 沒碰鍵盤滑鼠這麼久就算離開。
    pub minutes: u64,
}

impl Default for Away {
    fn default() -> Self {
        Self { on: false, command: None, minutes: 5 }
    }
}

/// 從「開工」頁啟動 AI
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launch {
    /// 新對話用哪個帳號的 id；`null` 就挑額度最充裕的。
    pub account: Option<String>,
    /// 開分頁的指令，後面會接上要執行的程式，例如 `wezterm-gui.exe start --`；`null` 是 Windows Terminal。
    pub terminal: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 介面語言，例如 `zh-TW`；`null` 會依 Windows 的語言選好再寫回來。收集器也讀這一項。
    pub language: Option<String>,
    pub theme: Theme,
    pub pill: Pill,
    pub rest: Rest,
    pub place: Place,
    /// 寵物的 id；`null` 就不顯示。
    pub pet: Option<String>,
    /// 滑鼠移到寵物上時變成食物，可以餵牠；關掉就讓點擊穿過去。
    pub feed: bool,
    pub treat: Treat,
    /// 指定 WSL 發行版；不填就用預設的那個。
    pub distro: Option<String>,
    /// 收集器在 WSL 裡的位置。
    pub collector: String,
    pub refresh_minutes: u64,
    /// 沒有工作在跑時，隔久一點才更新用量。
    pub slow_when_idle: bool,
    /// 在 WSL 執行、查額外額度的指令。收集器每次查用量時讀這一項。
    pub limits_command: Option<String>,
    pub alerts: Alerts,
    /// 這段時間不跳提醒。
    pub quiet: Quiet,
    /// Claude Code 要權限時，能直接在小島上回答。收集器的 hook 也讀這一項。
    pub approve: bool,
    /// Codex 要權限時也能在小島上回答。Codex 等小島時，終端機還不會問。
    pub approve_codex: bool,
    pub away: Away,
    /// 蓋在其他視窗上面。關掉後，只有展開和提醒時才會到最上面。
    pub topmost: bool,
    pub updates: Updates,
    pub launch: Launch,
    /// 互動的動態，每一項見 docs/motion.md。
    pub motion: Motion,
    pub shortcuts: Vec<Shortcut>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            theme: Theme::Dark,
            pill: Pill::Tightest,
            rest: Rest::Line,
            place: Place::default(),
            pet: Some(BUILT_IN_PET.into()),
            distro: None,
            collector: "~/.local/share/ebbisle".into(),
            refresh_minutes: 5,
            slow_when_idle: true,
            limits_command: None,
            alerts: Alerts::default(),
            quiet: Quiet::default(),
            approve: true,
            approve_codex: false,
            away: Away::default(),
            feed: true,
            treat: Treat::Pet,
            topmost: true,
            updates: Updates::Notify,
            launch: Launch::default(),
            motion: Motion::default(),
            shortcuts: Vec::new(),
        }
    }
}

impl Settings {
    /// 同樣的設定，但連到 `started` 那時的 WSL；這兩項要重開才換，不然各個功能會連到不同的地方。
    pub fn connected_as(&self, started: &Self) -> Self {
        Self { distro: started.distro.clone(), collector: started.collector.clone(), ..self.clone() }
    }

    /// 看不懂時說出在第幾行。
    pub fn parse(text: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(text).map_err(|_| t!("存檔時，編碼要選 UTF-8"))?;
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| t!("第 {line} 行附近有錯", line = error.line().max(1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_can_be_copied() {
        let example: Settings = serde_json::from_str(include_str!("../docs/settings.example.json")).unwrap();
        assert!(example.shortcuts.len() == 3 && example.away.command.is_some() && example.launch.terminal.is_some());
    }

    #[test]
    fn a_mistake_is_found_by_its_line() {
        let error = |text: &str| Settings::parse(text.as_bytes()).unwrap_err();
        assert_eq!(error("{\n  \"feed\": true\n  \"theme\": \"dark\"\n}"), "第 3 行附近有錯", "少一個逗號");
        assert_eq!(error("{\n  \"theme\": \"pink\"\n}"), "第 2 行附近有錯");
        assert_eq!(error("{\n  \"quiet\": {\n    \"from\": \"25:00\" }\n}"), "第 3 行附近有錯");
        assert_eq!(error(""), "第 1 行附近有錯");
        assert_eq!(Settings::parse("\u{feff}{}".as_bytes()), Ok(Settings::default()), "記事本存的檔案開頭有 BOM");
    }

    #[test]
    fn the_connection_changes_only_after_a_restart() {
        let started = Settings { distro: Some("Ubuntu".into()), ..Default::default() };
        let new = Settings { distro: Some("Debian".into()), collector: "~/x".into(), refresh_minutes: 9, ..Default::default() };
        let used = new.connected_as(&started);
        assert_eq!((used.distro.as_deref(), used.collector.as_str(), used.refresh_minutes), (Some("Ubuntu"), started.collector.as_str(), 9));
    }

    #[test]
    fn every_setting_is_optional() {
        let s: Settings = serde_json::from_str(r#"{"theme":"light","rest":"pill"}"#).unwrap();
        assert_eq!((s.theme, s.pill, s.rest, s.refresh_minutes), (Theme::Light, Pill::Tightest, Rest::Pill, 5));
        assert_eq!(s.pet.as_deref(), Some(BUILT_IN_PET));
        let s: Settings = serde_json::from_str(r#"{"alerts":{"done":false},"away":{"command":"x"}}"#).unwrap();
        assert_eq!((s.alerts, s.away.on, s.away.minutes), (Alerts { done: false, ..Alerts::default() }, false, 5));
        assert_eq!(serde_json::from_str::<Settings>(r#"{"pet":null}"#).unwrap().pet, None);
    }
}
