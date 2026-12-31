//! 設定頁列出的帳號，以及向收集器提出的請求。格式在 collector/ebbisle/ask.py。

use crate::approvals::{Choice, Picks};
use crate::checkup::Check;
use crate::launch::Project;
use serde::{Deserialize, Serialize};

/// 能新增帳號的工具：id 和名稱。
pub const TOOLS: [(&str, &str); 3] = [("claude", "Claude"), ("codex", "Codex"), ("agy", "Antigravity")];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    #[serde(rename = "where")]
    pub place: String,
    pub folder: String,
    /// 開新分頁時啟動得了。
    #[serde(default = "yes")]
    pub ready: bool,
}

fn yes() -> bool {
    true
}

impl Account {
    /// 「WSL，~/.claude-work」
    pub fn detail(&self) -> String {
        let place = if self.place == "windows" { "Windows" } else { "WSL" };
        if self.folder.is_empty() { place.into() } else { t!("{place}，{folder}", place = place, folder = self.folder) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Request {
    Title {
        session: String,
        title: String,
    },
    Answer {
        id: String,
        choice: Choice,
        /// 要你選的才有。
        #[serde(skip_serializing_if = "Vec::is_empty")]
        picks: Picks,
    },
    Notify {
        command: String,
        text: String,
    },
    Accounts,
    Projects,
    Log,
    Check,
    Add {
        tool: String,
        folder: String,
    },
    Remove {
        id: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Reply {
    pub error: Option<String>,
    pub accounts: Option<Vec<Account>>,
    pub said: Option<String>,
    /// 帳號加入了，但它的 hook 沒有設定好。
    pub partly: bool,
    pub launcher: Option<String>,
    pub projects: Option<Vec<Project>>,
    pub log: Option<String>,
    pub checks: Option<Vec<Check>>,
}
