//! 「開工」頁：最近的專案，和使用者自訂的捷徑。

use crate::accounts::Account;
use crate::settings::Settings;
use serde::{Deserialize, Serialize};

/// 收集器回報的內容；存一份檔案，WSL 沒開時也看得到上次的。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launchpad {
    /// 在新分頁裡啟動 AI 的程式，WSL 的路徑。
    pub launcher: String,
    pub accounts: Vec<Account>,
    pub projects: Vec<Project>,
    /// 是哪個發行版和收集器給的。
    pub from: (Option<String>, String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub at: i64,
    /// 最近一次的對話，和它的帳號。
    pub account: String,
    pub session: String,
    /// 對話的名稱。
    pub said: Option<String>,
    /// 對話還開著時，是 sessions.json 裡的哪一個。
    pub open: Option<String>,
}

/// 開新分頁要做的事。
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub project: String,
    pub account: String,
    /// 接續的對話；`None` 是新對話。
    pub session: Option<String>,
}

/// 設定檔裡的一個捷徑：`open` 和 `run` 填一個。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcut {
    pub name: String,
    /// 在 Windows 開啟的程式、檔案、資料夾或網址。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
    /// 給 `open` 的參數。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    /// 在 WSL 執行的指令，跑完會提醒。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// `run` 在哪個資料夾執行。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

impl Launchpad {
    /// 現在連的是不是同一個收集器；上次存的可能是改設定之前的，那裡的程式和專案都不能用。
    /// `settings` 的發行版要先換成實際的名稱；不知道是哪個就當作不同。
    pub fn is_from(&self, settings: &Settings) -> bool {
        settings.distro.is_some() && self.from == (settings.distro.clone(), settings.collector.clone())
    }

    /// 能選來開新對話的帳號。裝在 Windows 的只用在它自己開過的專案，見 `account_for`。
    pub fn usable(&self) -> impl Iterator<Item = &Account> {
        self.accounts.iter().filter(|one| one.place == "wsl")
    }

    /// 自動選帳號時能不能選它：啟動得了的。
    pub fn may_pick(&self, id: &str) -> bool {
        self.usable().any(|one| one.id == id && one.ready)
    }

    /// 這個專案的新對話用哪個帳號：上次用的裝在 Windows 就照舊，不然用 `usual`。
    pub fn account_for<'a>(&'a self, project: &Project, usual: Option<&'a Account>) -> Option<&'a Account> {
        self.accounts.iter().find(|one| one.id == project.account && one.place != "wsl").or(usual)
    }

    /// 新對話要用哪個帳號：指定的，不然是額度最充裕的，再不然是第一個有安裝的。
    pub fn account(&self, chosen: Option<&str>, best: Option<&str>) -> Option<&Account> {
        let named = |id: Option<&str>| self.usable().find(|one| Some(one.id.as_str()) == id);
        named(chosen).or_else(|| named(best)).or_else(|| self.usable().find(|one| one.ready))
    }
}

/// 把指令切成一個個參數，雙引號裡的空白不切。
pub fn words(command: &str) -> Vec<String> {
    let (mut words, mut quoted) = (vec![String::new()], false);
    for c in command.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => words.push(String::new()),
            c => words.last_mut().unwrap().push(c),
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// WSL 的路徑寫進 shell 指令時的樣子：空白和特殊符號照原樣，開頭的 `~` 還是家目錄。
pub fn quoted(path: &str) -> String {
    let safe = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    match path.strip_prefix("~/") {
        Some(rest) => format!("~/{}", safe(rest)),
        None if path == "~" => path.into(),
        None => safe(path),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample(now: i64) -> Launchpad {
        let account = |id: &str, name: &str, place: &str| Account { id: id.into(), name: name.into(), place: place.into(), folder: String::new(), ready: true };
        let project = |id: &str, name: &str, said: Option<&str>, open: Option<&str>| Project {
            id: id.into(),
            name: name.into(),
            at: now - 7200,
            account: "claude".into(),
            session: format!("s-{id}"),
            said: said.map(Into::into),
            open: open.map(Into::into),
        };
        Launchpad {
            launcher: "/home/me/.local/share/ebbisle/ebbisle/launch.py".into(),
            accounts: vec![account("claude", "Claude", "wsl"), account("codex", "Codex", "wsl"), account("codex-2", "Codex Windows", "windows")],
            from: (Some("Ubuntu".into()), "~/.local/share/ebbisle".into()),
            projects: vec![project("a", "用量收集器", Some("開發1號"), Some("claude:1")), project("b", "官網", None, None)],
        }
    }

    #[test]
    fn picks_an_account_that_can_be_started_here() {
        let pad = sample(0);
        let id = |chosen, best| pad.account(chosen, best).map(|one| one.id.as_str());
        assert_eq!(id(Some("codex"), Some("claude")), Some("codex"));
        assert_eq!(id(None, Some("codex")), Some("codex"));
        assert_eq!(id(Some("移除了"), Some("codex-2")), Some("claude"), "裝在 Windows 的不會自動選");
        assert!(Launchpad::default().account(None, None).is_none());
        let mut some = sample(0);
        some.accounts[0].ready = false;
        assert_eq!(some.account(None, None).map(|one| one.id.as_str()), Some("codex"), "沒裝的不會自動選");
        assert_eq!(some.account(Some("claude"), None).map(|one| one.id.as_str()), Some("claude"), "自己選的照舊");
        assert_eq!(["claude", "codex", "codex-2"].map(|id| some.may_pick(id)), [false, true, false]);
        some.accounts[1].ready = false;
        assert!(some.account(None, None).is_none(), "都啟動不了就不選");
        let mut project = pad.projects[0].clone();
        let new = |project: &Project| pad.account_for(project, pad.account(Some("codex"), None)).map(|one| one.id.as_str());
        assert_eq!(new(&project), Some("codex"));
        project.account = "codex-2".into();
        assert_eq!(new(&project), Some("codex-2"), "用裝在 Windows 的工具開過的，照舊用它");
    }

    #[test]
    fn a_saved_list_belongs_to_one_collector() {
        let (pad, here) = (sample(0), Settings { distro: Some("Ubuntu".into()), ..Default::default() });
        assert!(pad.is_from(&here) && !Launchpad::default().is_from(&here) && !Launchpad::default().is_from(&Settings::default()));
        assert!(!pad.is_from(&Settings { distro: Some("Debian".into()), ..here.clone() }) && !pad.is_from(&Settings { collector: "~/x".into(), ..here }));
    }

    #[cfg(unix)]
    #[test]
    fn the_shell_reads_a_path_as_it_is() {
        for (path, expected) in [("~/a b", "/me/a b"), ("~", "/me"), ("/x/$(id);y", "/x/$(id);y"), ("/it's", "/it's")] {
            let script = format!("printf %s {}", quoted(path));
            let out = std::process::Command::new("sh").args(["-c", &script]).env("HOME", "/me").output().unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
        }
    }

    #[test]
    fn splits_a_terminal_command() {
        assert_eq!(words(r#""C:\Program Files\WezTerm\wezterm-gui.exe"  start --"#), [r"C:\Program Files\WezTerm\wezterm-gui.exe", "start", "--"]);
        assert!(words("  ").is_empty());
    }
}
