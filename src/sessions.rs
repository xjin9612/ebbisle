//! AI 的工作狀態。收集器的 hook 會把 sessions.json 寫到小島的資料夾。

use crate::alerts::{About, Alert};
use crate::approvals::{Approval, Approvals};
use crate::clock::span;
use crate::pet::Mood;
use crate::settings::Alerts;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 一來一往很短的對話，做完不必提醒。
const WORTH_TELLING: i64 = 60;
const KEEP_DONE: i64 = 3600;
/// 執行中卻這麼久沒動靜，可能是終端機被關掉了：先標示，再久就不列。
const QUIET: i64 = 30 * 60;
const LOST: i64 = 3 * 3600;
const STILL_WAITING: i64 = 12 * 3600;
/// 等超過這麼久，展開時就不再直接跳到工作頁。
const URGENT: i64 = 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Waiting,
    /// 出錯停下來了，例如額度用完。
    Failed,
    Running,
    Done,
    #[serde(other)]
    Idle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub tool: String,
    pub project: String,
    /// 對話的名稱；使用者取的，或工具自動產生的。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub state: State,
    /// 為什麼出錯，是工具給的代號；有的工具沒有說。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    pub since: i64,
    pub turn_started: i64,
    /// 最後一次有動靜的時間。
    #[serde(default)]
    pub seen: i64,
    /// 帳號的名稱；沒有設定多個帳號時不會有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// 在 WSL 的哪個終端機分頁，只有收集器看得懂；沒有就切不過去。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sessions {
    pub sessions: BTreeMap<String, Session>,
    /// 等著核准的事。來自另一個檔案，由讀的人放進來。
    #[serde(skip)]
    pub approvals: Approvals,
}

impl Session {
    /// 要顯示的工具或帳號名稱。
    pub fn tool_name(&self) -> &str {
        if let Some(account) = &self.account {
            return account;
        }
        match self.tool.as_str() {
            "claude" => "Claude Code",
            "codex" => "Codex",
            "agy" => "Antigravity",
            other => other,
        }
    }

    /// 最能認出是哪個工作的字：對話的名稱，沒有就用專案。
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.project)
    }

    /// 名稱和專案都有時，兩個都寫。
    fn place(&self) -> String {
        match &self.name {
            Some(name) if !self.project.is_empty() => t!("{name}（{project}）", name = name, project = self.project),
            _ => self.label().into(),
        }
    }

    pub fn is_quiet(&self, now: i64) -> bool {
        self.state == State::Running && now - self.since.max(self.seen) > QUIET
    }

    /// 剛開始等你，還沒久到可以不管。
    pub fn is_urgent(&self, now: i64) -> bool {
        self.state == State::Waiting && now - self.since < URGENT
    }

    fn why(&self) -> String {
        match self.failure.as_deref().unwrap_or_default() {
            "rate_limit" => t!("額度用完，或請求太多"),
            "authentication_failed" | "oauth_org_not_allowed" | "cloud_credential_error" => t!("登入失效"),
            "account_on_hold" | "billing_error" => t!("帳單有問題"),
            "server_error" => t!("伺服器出錯"),
            "model_not_found" => t!("找不到模型"),
            "max_output_tokens" => t!("回答太長"),
            _ => t!("原因要到終端機看"),
        }
    }

    pub fn detail(&self, now: i64) -> String {
        // 名稱當標題時，專案寫在這裡
        let name = match &self.name {
            Some(_) if !self.project.is_empty() => t!("{tool}，{project}", tool = self.tool_name(), project = self.project),
            _ => self.tool_name().into(),
        };
        match self.state {
            State::Waiting => t!("{name}，已等 {span}", name = name, span = span(now - self.since)),
            State::Failed => t!("{name}，{why}", name = name, why = self.why()),
            State::Running => t!("{name}，跑了 {span}", name = name, span = span(now - self.turn_started)),
            State::Done | State::Idle => t!("{name}，花了 {span}", name = name, span = span(self.since - self.turn_started)),
        }
    }
}

impl Sessions {
    /// 要顯示的工作：等你的排最前面，再來是出錯的、執行中、剛做完。
    pub fn shown(&self, now: i64) -> Vec<&Session> {
        self.listed(now).into_iter().map(|(_, s)| s).collect()
    }

    /// 同 `shown`，附上每個工作的 id。
    pub fn listed(&self, now: i64) -> Vec<(&String, &Session)> {
        let mut list: Vec<_> = self
            .sessions
            .iter()
            .filter(|(_, s)| match s.state {
                State::Waiting => now - s.since < STILL_WAITING,
                State::Running => now - s.since.max(s.seen) < LOST,
                State::Failed | State::Done => now - s.since < KEEP_DONE,
                State::Idle => false,
            })
            .collect();
        list.sort_by_key(|(_, s)| (s.state, -s.since));
        list
    }

    /// 有沒有剛開始等你的工作。
    pub fn needs_you(&self, now: i64) -> bool {
        !self.approvals.listed(now).is_empty() || self.shown(now).iter().any(|s| s.is_urgent(now))
    }

    /// `since` 之後有沒有工作動過；都沒動，用量就不會變。
    pub fn moved_since(&self, since: i64, now: i64) -> bool {
        self.sessions.values().any(|s| s.since.max(s.seen) >= since || (s.state == State::Running && !s.is_quiet(now)))
    }

    /// 能不能切到這個工作的終端機分頁。
    pub fn can_jump(&self, key: &str) -> bool {
        self.sessions.get(key).is_some_and(|s| s.terminal.is_some())
    }

    /// 要權限的是哪個工作。
    pub fn name_of<'a>(&'a self, one: &'a Approval) -> &'a str {
        self.sessions.get(&one.session).and_then(|s| s.name.as_deref()).unwrap_or(&one.project)
    }

    /// 這個工作有沒有能直接在小島上回答的事；過期的不算。
    pub fn asks(&self, key: &str, now: i64) -> bool {
        self.approvals.listed(now).iter().any(|(_, one)| one.session == key)
    }

    /// 和上次比，多了哪些要核准的，以及哪些工作剛變成「等你」「出錯」或「做完」。
    pub fn alerts(&self, before: &Sessions, wanted: Alerts, now: i64) -> Vec<Alert> {
        let new = self.approvals.listed(now).into_iter().filter(|(id, _)| wanted.waiting && !before.approvals.requests.contains_key(*id));
        let asked = new.map(|(id, one)| Alert { title: one.title(), body: self.name_of(one).into(), about: Some(About::Approval(id.clone())), mood: None });
        asked.chain(self.changes(before, wanted, now)).collect()
    }

    fn changes(&self, before: &Sessions, wanted: Alerts, now: i64) -> Vec<Alert> {
        self.sessions
            .iter()
            .filter_map(|(key, s)| {
                if before.sessions.get(key).is_some_and(|b| (b.state, b.since) == (s.state, s.since)) {
                    return None;
                }
                let title = match s.state {
                    State::Waiting if wanted.waiting && !self.asks(key, now) => t!("{tool} 在等你回覆", tool = s.tool_name()),
                    State::Failed if wanted.waiting => t!("{tool} 出錯停下來了", tool = s.tool_name()),
                    State::Done if wanted.done && s.since - s.turn_started >= WORTH_TELLING => t!("{tool} 做完了", tool = s.tool_name()),
                    _ => return None,
                };
                let time = match s.state {
                    State::Waiting => t!("已等 {span}", span = span(now - s.since)),
                    State::Failed => s.why(),
                    _ => t!("花了 {span}", span = span(s.since - s.turn_started)),
                };
                let body = if s.label().is_empty() { time } else { t!("{place}，{time}", place = s.place(), time = time) };
                let mood = (s.state == State::Done).then_some(Mood::Done);
                Some(Alert { title, body, about: Some(About::Session(key.clone(), s.state)), mood })
            })
            .collect()
    }

    /// 提醒說的事還成立嗎？已經回覆的就不必再提醒。
    pub fn still_true(&self, alert: &Alert) -> bool {
        match &alert.about {
            None | Some(About::Usage | About::Missed(_)) => true,
            Some(About::Session(key, state)) => self.sessions.get(key).is_some_and(|s| s.state == *state),
            Some(About::Approval(id)) => self.approvals.requests.contains_key(id),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample(now: i64) -> Sessions {
        let one = |tool: &str, project: &str, state, since, started| Session {
            tool: tool.into(),
            project: project.into(),
            name: None,
            state,
            failure: None,
            since: now - since,
            turn_started: now - started,
            seen: now - since,
            account: None,
            terminal: (tool == "claude").then(|| "/dev/pts/1".into()),
        };
        Sessions {
            sessions: BTreeMap::from([
                ("agy:1".into(), one("agy", "補測試", State::Done, 120, 660)),
                ("claude:1".into(), one("claude", "用量收集器", State::Waiting, 240, 900)),
                ("codex:1".into(), one("codex", "元件庫重構", State::Running, 720, 720)),
            ]),
            ..Default::default()
        }
    }

    #[test]
    fn puts_what_needs_you_first() {
        let s = sample(10_000);
        let shown: Vec<_> = s.shown(10_000).iter().map(|s| s.detail(10_000)).collect();
        assert_eq!(shown, ["Claude Code，已等 4 分鐘", "Codex，跑了 12 分鐘", "Antigravity，花了 9 分鐘"]);
        assert!(s.needs_you(10_000) && !s.needs_you(10_000 + URGENT));
        assert!(s.sessions["codex:1"].is_quiet(10_000 + QUIET));
        assert_eq!(s.shown(10_000 + LOST).len(), 1, "只剩還在等你的");
        assert_eq!(s.shown(10_000 + STILL_WAITING).len(), 0);
    }

    #[test]
    fn tells_only_changes_worth_telling() {
        let now = 10_000;
        let s = sample(now);
        let titles: Vec<_> = s.alerts(&Sessions::default(), Alerts::default(), now).into_iter().map(|a| a.title).collect();
        assert_eq!(titles, ["Antigravity 做完了", "Claude Code 在等你回覆"]);
        assert!(s.alerts(&s, Alerts::default(), now).is_empty());
        assert!(s.alerts(&Sessions::default(), Alerts { waiting: false, done: false, low: 20 }, now).is_empty());
        let mut quick = Sessions::default();
        quick.sessions.insert("x".into(), Session { state: State::Done, since: now, turn_started: now - 5, ..s.sessions["agy:1"].clone() });
        assert!(quick.alerts(&Sessions::default(), Alerts::default(), now).is_empty());
    }

    #[test]
    fn a_failed_turn_says_why() {
        let now = 10_000;
        let mut s = sample(now);
        let one = s.sessions.get_mut("claude:1").unwrap();
        (one.state, one.failure, one.turn_started) = (State::Failed, Some("rate_limit".into()), now - 245);
        let alerts = s.alerts(&Sessions::default(), Alerts { done: false, ..Default::default() }, now);
        assert_eq!(
            alerts.iter().map(|a| (a.title.as_str(), a.body.as_str())).collect::<Vec<_>>(),
            [("Claude Code 出錯停下來了", "用量收集器，額度用完，或請求太多")]
        );
        assert!(s.still_true(&alerts[0]) && !s.needs_you(now), "沒有問題可以回答");
        assert!(s.alerts(&Sessions::default(), Alerts { waiting: false, done: false, low: 20 }, now).is_empty());
        let shown: Vec<_> = s.shown(now).iter().map(|s| s.detail(now)).collect();
        assert_eq!(shown[..2], ["Claude Code，額度用完，或請求太多", "Codex，跑了 12 分鐘"]);
        assert_eq!(s.shown(now + KEEP_DONE).len(), 1, "過一小時就不列");
        s.sessions.get_mut("claude:1").unwrap().failure = Some("something_new".into());
        assert_eq!(s.shown(now)[0].detail(now), "Claude Code，原因要到終端機看");
    }

    /// `sample` 裡在等你的那個，等的是一個指令。
    pub fn asking(now: i64, text: &str) -> Sessions {
        let request = serde_json::json!({
            "session": "claude:1", "account": null, "project": "用量收集器", "what": "執行指令", "text": text, "at": now - 5,
            "always": {"label": "永遠允許", "adds": format!("Bash({text})（存到這個專案，只給你用）")},
        });
        let approvals = serde_json::from_value(serde_json::json!({"requests": {"r1": request}})).unwrap();
        Sessions { approvals, ..sample(now) }
    }

    #[test]
    fn asks_once_for_each_approval() {
        let now = 10_000;
        let s = asking(now, "make x");
        let alerts = s.alerts(&Sessions::default(), Alerts { done: false, ..Default::default() }, now);
        assert_eq!(alerts.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Claude Code 要執行指令"], "不必再說一次在等你");
        assert!(s.alerts(&s, Alerts::default(), now).is_empty());
        assert!(s.still_true(&alerts[0]) && !sample(now).still_true(&alerts[0]));
        assert!(s.needs_you(now) && s.approvals.listed(now + WAIT_LIMIT).is_empty(), "hook 早就不在了");
        assert!(s.asks("claude:1", now) && !s.asks("claude:1", now + WAIT_LIMIT), "過期的詢問不能把工作蓋掉");
    }

    const WAIT_LIMIT: i64 = 3600;

    #[test]
    fn accounts_are_told_apart() {
        let json = r#"{"tool":"claude","project":"app","state":"waiting","since":0,"turn_started":0,"account":"Claude 工作"}"#;
        let one: Session = serde_json::from_str(json).unwrap();
        assert_eq!(one.detail(120), "Claude 工作，已等 2 分鐘");
    }

    #[test]
    fn sessions_in_the_same_project_are_told_apart_by_name() {
        let now = 10_000;
        let mut s = asking(now, "x");
        for one in s.sessions.values_mut() {
            one.name = Some("開發1號".into());
        }
        assert_eq!((s.sessions["codex:1"].label(), s.sessions["codex:1"].detail(now).as_str()), ("開發1號", "Codex，元件庫重構，跑了 12 分鐘"));
        let bodies: Vec<_> = s.alerts(&Sessions::default(), Alerts::default(), now).into_iter().map(|a| a.body).collect();
        assert_eq!(bodies, ["開發1號", "開發1號（補測試），花了 9 分鐘"]);
    }

    #[test]
    fn answered_questions_stop_being_true() {
        let now = 10_000;
        let mut s = sample(now);
        let alert = s.alerts(&Sessions::default(), Alerts::default(), now).pop().unwrap();
        assert!(s.still_true(&alert));
        s.sessions.get_mut("claude:1").unwrap().state = State::Running;
        assert!(!s.still_true(&alert));
    }

    #[test]
    fn knows_when_nothing_happened() {
        let (now, mut s) = (100_000, sample(100_000));
        assert!(s.moved_since(now, now), "Codex 還在跑");
        assert!(!s.moved_since(now, now + QUIET), "太久沒動靜，不算在跑");
        s.sessions.remove("codex:1");
        assert!(s.moved_since(now - 200, now) && !s.moved_since(now - 100, now));
    }

    #[test]
    fn unknown_states_do_not_break_the_file() {
        let s: Sessions = serde_json::from_str(r#"{"sessions":{"a":{"tool":"x","project":"","state":"new","since":1,"turn_started":1}}}"#).unwrap();
        assert_eq!(s.sessions["a"].state, State::Idle);
    }
}
