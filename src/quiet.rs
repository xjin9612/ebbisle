//! 勿擾：這段時間不跳提醒，結束後一次列出。

use crate::alerts::{About, Alert};
use crate::clock::Clock;
use crate::pet::Mood;
use crate::sessions::{Sessions, State};
use serde::{Deserialize, Serialize};

/// 一天裡的幾點幾分，寫成「22:00」。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Time(u32);

impl Time {
    pub const fn at(hour: u32) -> Self {
        Self(hour * 60)
    }
}

impl TryFrom<String> for Time {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let number = |part: &str, most| part.parse().ok().filter(|n: &u32| *n < most && part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit()));
        let (hour, minute) = text.split_once(':').ok_or("HH:MM")?;
        Ok(Self(number(hour, 24).ok_or("HH")? * 60 + number(minute, 60).ok_or("MM")?))
    }
}

impl From<Time> for String {
    fn from(time: Time) -> Self {
        time.to_string()
    }
}

impl std::fmt::Display for Time {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

/// 勿擾的設定
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quiet {
    /// 手動打開的，直到關掉。
    pub now: bool,
    /// 每天 `from` 到 `to`；`to` 比較早就是到隔天，一樣就是整天。
    pub daily: bool,
    pub from: Time,
    pub to: Time,
}

impl Default for Quiet {
    fn default() -> Self {
        Self { now: false, daily: false, from: Time::at(22), to: Time::at(8) }
    }
}

impl Quiet {
    /// 現在是不是每天固定的時段。
    pub fn scheduled(&self, clock: &Clock) -> bool {
        let now = ((clock.now + clock.offset).rem_euclid(86_400) / 60) as u32;
        let (from, to) = (self.from.0, self.to.0);
        self.daily && if from < to { (from..to).contains(&now) } else { now >= from || now < to }
    }

    /// 現在要不要安靜；`awake` 是今天這一段固定的時間，使用者提早關掉了。
    pub fn is_on(&self, clock: &Clock, awake: bool) -> bool {
        self.now || (self.scheduled(clock) && !awake)
    }
}

/// 勿擾或隱藏時沒有跳出來的提醒。存成檔案，中途關掉小島也不會不見。
#[derive(Default, Serialize, Deserialize)]
pub struct Missed(Vec<Alert>);

impl Missed {
    pub fn add(&mut self, alerts: impl IntoIterator<Item = Alert>) {
        self.0.extend(alerts);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 看得到了：還成立的併成一則。要你處理的排前面，同一種的新的在前。
    pub fn finish(&mut self, sessions: &Sessions) -> Option<Alert> {
        self.0.retain(|alert| sessions.still_true(alert));
        let mut all = std::mem::take(&mut self.0);
        all.reverse();
        // 同一個對話只說最近的那次，例如又做了一輪才出錯
        let mut told = std::collections::HashSet::new();
        all.retain(|alert| if let Some(About::Session(key, _)) = &alert.about { told.insert(key.clone()) } else { true });
        if all.len() < 2 {
            return all.pop();
        }
        all.sort_by_key(|alert| match alert.about {
            Some(About::Approval(_) | About::Session(_, State::Waiting)) => 0,
            Some(About::Session(_, State::Failed)) => 1,
            Some(About::Session(..)) => 3,
            _ => 2,
        });
        let title = t!("錯過了 {n} 則提醒", n = all.len());
        let list = all.into_iter().map(|alert| (alert.title, alert.body)).collect();
        Some(Alert { title, body: String::new(), about: Some(About::Missed(list)), mood: None })
    }
}

impl Alert {
    /// 工作的事。處理過了就不成立，所以留多久都不會說錯；額度的會過時。
    pub fn is_about_work(&self) -> bool {
        matches!(self.about, Some(About::Session(..) | About::Approval(_)))
    }

    /// 自己發生的事，勿擾時可以晚點說；使用者按了按鈕的結果不行。
    pub fn can_wait(&self) -> bool {
        matches!(self.about, Some(About::Session(..) | About::Approval(_))) || matches!(self.mood, Some(Mood::Low | Mood::Empty | Mood::Hurry | Mood::Reset))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Alerts;

    fn time(text: &str) -> Option<Time> {
        Time::try_from(text.to_string()).ok()
    }

    #[test]
    fn reads_only_times() {
        assert_eq!(time("08:05").map(String::from).as_deref(), Some("08:05"));
        assert!(["", "8", "8:00", "24:00", "12:60", "+1:00", "12:0a", "12:00:00", "一二:00"].iter().all(|bad| time(bad).is_none()));
    }

    #[test]
    fn covers_the_night_and_the_day() {
        let on = |from, to, at: i64| {
            let quiet = Quiet { daily: true, from: time(from).unwrap(), to: time(to).unwrap(), ..Default::default() };
            quiet.scheduled(&Clock { now: at * 60 - 8 * 3600, offset: 8 * 3600 })
        };
        assert_eq!([21 * 60 + 59, 22 * 60, 0, 7 * 60 + 59, 8 * 60].map(|at| on("22:00", "08:00", at)), [false, true, true, true, false]);
        assert_eq!([8 * 60, 9 * 60, 18 * 60].map(|at| on("09:00", "18:00", at)), [false, true, false]);
        assert!(on("09:00", "09:00", 0), "一樣就是整天");
        let (always, never) = (Quiet { now: true, ..Default::default() }, Quiet::default());
        let daily = Quiet { daily: true, from: Time::at(9), to: Time::at(9), ..Default::default() };
        let clock = Clock { now: 0, offset: 0 };
        assert!(!always.scheduled(&clock));
        assert_eq!([&always, &never, &daily].map(|quiet| [false, true].map(|awake| quiet.is_on(&clock, awake))), [[true, true], [false, false], [true, false]]);
    }

    #[test]
    fn what_needs_you_comes_first() {
        let now = 10_000;
        let mut sessions = crate::sessions::tests::asking(now, "make x");
        sessions.sessions.get_mut("codex:1").unwrap().state = State::Failed;
        let usage = |title: &str| Alert { title: title.into(), body: String::new(), about: None, mood: Some(Mood::Low) };
        let mut missed = Missed::default();
        missed.add(sessions.alerts(&Sessions::default(), Alerts::default(), now));
        missed.add([usage("先"), usage("後")]);
        let Some(About::Missed(list)) = missed.finish(&sessions).unwrap().about else { panic!() };
        let titles: Vec<_> = list.iter().map(|(title, _)| title.as_str()).collect();
        assert_eq!(titles, ["Claude Code 要執行指令", "Codex 出錯停下來了", "後", "先", "Antigravity 做完了"]);
    }

    #[test]
    fn an_older_failure_of_the_same_session_is_not_told() {
        let now = 10_000;
        let (mut sessions, mut missed) = (crate::sessions::tests::sample(now), Missed::default());
        for (since, why) in [(now - 50, "rate_limit"), (now, "server_error")] {
            let one = sessions.sessions.get_mut("claude:1").unwrap();
            (one.state, one.failure, one.since) = (State::Failed, Some(why.into()), since);
            missed.add(sessions.alerts(&Sessions::default(), Alerts { done: false, ..Default::default() }, now));
        }
        assert!(missed.finish(&sessions).unwrap().body.contains("伺服器出錯"));
    }

    #[test]
    fn only_news_about_work_is_kept_while_hidden() {
        let about = |about| Alert { title: String::new(), body: String::new(), about, mood: Some(Mood::Low) }.is_about_work();
        assert!(about(Some(About::Session("a".into(), State::Waiting))) && about(Some(About::Approval("r".into()))));
        assert!(!about(None) && !about(Some(About::Usage)), "額度的過幾小時就不對了");
    }

    #[test]
    fn what_was_missed_is_told_once() {
        let now = 10_000;
        let sessions = crate::sessions::tests::sample(now);
        let alerts = sessions.alerts(&Sessions::default(), Alerts::default(), now);
        assert!(alerts.iter().all(Alert::can_wait));
        let mut missed = Missed::default();
        assert_eq!(missed.finish(&sessions), None);
        missed.add(alerts.clone());
        let all = missed.finish(&sessions).unwrap();
        let Some(About::Missed(list)) = &all.about else { panic!("{all:?}") };
        assert_eq!((all.title.as_str(), list.len()), ("錯過了 2 則提醒", 2));
        assert_eq!(missed.finish(&sessions), None);
        missed.add(alerts);
        let mut missed: Missed = serde_json::from_str(&serde_json::to_string(&missed).unwrap()).unwrap();
        let mut later = sessions.clone();
        later.sessions.remove("agy:1");
        assert_eq!(missed.finish(&later).unwrap().title, "Claude Code 在等你回覆", "過去的不說，只剩一則就照原樣");
    }
}
