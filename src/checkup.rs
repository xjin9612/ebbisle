//! 「檢查」頁：每一項設定好了沒。WSL 裡的由收集器看，格式在 collector/ebbisle/check.py。

use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Good,
    Bad,
    /// 看不出來，例如最近沒有用過。
    #[default]
    Unsure,
    /// 沒有安裝這個工具。
    Absent,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Check {
    pub name: String,
    pub state: State,
    pub detail: String,
    /// 重新安裝就會好。
    pub fix: bool,
}

impl Check {
    pub fn good(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { name: name.into(), state: State::Good, detail: detail.into(), fix: false }
    }

    pub fn bad(name: impl Into<String>, detail: impl Into<String>, fix: bool) -> Self {
        Self { name: name.into(), state: State::Bad, detail: detail.into(), fix }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checkup {
    pub running: bool,
    pub checks: Vec<Check>,
}

impl Checkup {
    pub fn count(&self, state: State) -> usize {
        self.checks.iter().filter(|one| one.state == state).count()
    }

    pub fn can_fix(&self) -> bool {
        self.checks.iter().any(|one| one.fix)
    }
}
