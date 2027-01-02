//! 額度提醒：同一個視窗裡，快用完和剩 5% 時各提醒一次；每週額度快浪費掉時也提醒一次。
//! 人不在時，提醒先收在 Outbox，離開後一起寄出去。

use crate::clock::Clock;
use crate::pet::Mood;
use crate::sessions::{Sessions, State};
use crate::settings::Away;
use crate::usage::{Outlook, Snapshot, TIGHT};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const LAST: f64 = 5.0;
const SAME_RESET: i64 = 300;
/// 太舊的資料不提醒，那可能是昨天的事。
const TOO_OLD: i64 = 15 * 60;
/// 重置超過這麼久才發現（例如剛開機），就不必再說。
const JUST_RESET: i64 = 3600;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    pub title: String,
    pub body: String,
    /// 額度提醒沒有。
    pub about: Option<About>,
    /// 顯示這則提醒時，寵物演什麼；沒有就照平時的樣子。
    pub mood: Option<Mood>,
}

/// 提醒說的是什麼；事情過了就不必再提醒。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum About {
    /// 哪個工作的哪個狀態。
    Session(String, State),
    /// 等著核准的哪一件事。
    Approval(String),
    /// 要到用量頁處理的事，例如安裝和更新。
    Usage,
    /// 勿擾或隱藏時錯過的：每一則的標題和內容，急的在前。
    Missed(Vec<(String, String)>),
}

/// 已經提醒過什麼。存檔保留，重開程式才不會再提醒一次。
#[derive(Default, Serialize, Deserialize)]
pub struct Said(BTreeMap<String, (i64, f64)>);

impl Said {
    /// `low` 是剩多少百分比以下算快用完；0 就完全不提醒。
    pub fn check(&mut self, usage: &Snapshot, low: u8, clock: &Clock) -> Vec<Alert> {
        if low == 0 {
            return Vec::new();
        }
        let mut alerts = self.running_low(usage, low.into(), clock);
        alerts.extend(self.going_to_waste(usage, clock));
        alerts
    }

    fn running_low(&mut self, usage: &Snapshot, low: f64, clock: &Clock) -> Vec<Alert> {
        let mut alerts = Vec::new();
        for p in &usage.providers {
            for w in &p.windows {
                let Some(as_of) = w.read_at(p).filter(|at| clock.now - at <= TOO_OLD) else { continue };
                let Some(left) = w.remaining() else { continue };
                let key = format!("{}/{}", p.id, w.id);
                let reset = w.resets_at.unwrap_or(0);
                let Some(level) = [LAST, low].into_iter().find(|l| left <= *l) else {
                    // 真的補回來了才算過去；只是把門檻調低的話，調回來不能再說一次
                    if self.0.get(&key).is_some_and(|(_, said)| left > *said) {
                        self.0.remove(&key);
                    }
                    continue;
                };
                let before = self.0.get(&key).copied().filter(|(r, _)| same_period(*r, reset, as_of));
                let period = match (reset, before) {
                    (0, Some((r, _))) => r,
                    (0, None) => -(as_of + w.minutes.unwrap_or(7 * 24 * 60) * 60),
                    _ => reset,
                };
                // 「快用完」和「最後 5%」各說一次；改了門檻也不算新的
                if let Some((_, said)) = before.filter(|(_, said)| level > LAST || *said <= LAST) {
                    self.0.insert(key, (period, said));
                    continue;
                }
                self.0.insert(key, (period, level));
                let mood = if left > 0.0 { Mood::Low } else { Mood::Empty };
                let resets = w.resets_at.map(|at| clock.when(at));
                let body = match (w.outlook(as_of, clock.now), resets) {
                    (Outlook::Empty, Some(reset)) => t!("已經用完，{reset} 重置", reset = reset),
                    (Outlook::Empty, None) => t!("已經用完"),
                    (Outlook::RunsOut(t), Some(reset)) => t!("約 {when} 用完，{reset} 重置", when = clock.when(t), reset = reset),
                    (Outlook::RunsOut(t), None) => t!("約 {when} 用完", when = clock.when(t)),
                    (_, Some(reset)) => t!("{when} 重置", when = reset),
                    (_, None) => String::new(),
                };
                alerts.push(Alert {
                    title: t!("{name} {limit}額度剩 {left}%", name = p.name, limit = w.label.replace(" · ", " "), left = format!("{left:.0}")),
                    body,
                    about: None,
                    mood: Some(mood),
                });
            }
        }
        alerts
    }

    /// 這裡不管資料多舊：沒在用才會浪費，而沒在用就不會有新讀數。
    fn going_to_waste(&mut self, usage: &Snapshot, clock: &Clock) -> Vec<Alert> {
        let mut alerts = Vec::new();
        for pool in usage.pools() {
            // 讀不到用量的不提；同一組裡有別項快用完，叫你去用它就矛盾了
            if pool.provider.error.is_some() || pool.lowest().is_none_or(|left| left <= TIGHT) {
                continue;
            }
            for w in pool.windows.iter().filter(|w| w.going_to_waste(clock.now)) {
                let (left, reset) = (w.remaining().unwrap_or(0.0), w.resets_at.unwrap_or(0));
                let said = self.0.insert(format!("{}/{}/waste", pool.provider.id, w.id), (reset, 0.0));
                if said.is_some_and(|(r, _)| (r - reset).abs() <= SAME_RESET) {
                    continue;
                }
                let old = w.read_at(pool.provider).filter(|at| clock.now - at > TOO_OLD).map(|at| t!("（{age}）", age = clock.age(at))).unwrap_or_default();
                let title = t!("{name} {limit}額度還剩 {left}%", name = pool.provider.name, limit = w.label.replace(" · ", " "), left = format!("{left:.0}"));
                alerts.push(Alert {
                    title, body: t!("{when} 重置，先用掉{old}", when = clock.when(reset), old = old), about: None, mood: Some(Mood::Hurry)
                });
            }
        }
        alerts
    }
}

impl Said {
    /// 快用完的額度重新補滿了。
    pub fn refilled(&mut self, before: &Snapshot, after: &Snapshot, now: i64) -> Vec<Alert> {
        let mut alerts = Vec::new();
        for old in &before.providers {
            let Some(new) = after.providers.iter().find(|p| p.id == old.id) else { continue };
            for w in &old.windows {
                let Some(reset) = w.resets_at.filter(|r| (0..JUST_RESET).contains(&(now - r))) else { continue };
                let was_tight = w.remaining().is_some_and(|left| left <= TIGHT);
                let full = new.windows.iter().any(|n| n.id == w.id && n.remaining().map_or(n.reset, |left| left > TIGHT));
                if !was_tight || !full {
                    continue;
                }
                // 還沒查到新的就重開時，會從檔案讀到同一份重置前的數字
                let said = self.0.insert(format!("{}/{}/reset", old.id, w.id), (reset, 0.0));
                if said.is_none_or(|(r, _)| (r - reset).abs() > SAME_RESET) {
                    let title = t!("{name} {limit}額度重置了", name = old.name, limit = w.label.replace(" · ", " "));
                    alerts.push(Alert { title, body: t!("可以繼續用了"), about: None, mood: Some(Mood::Reset) });
                }
            }
        }
        alerts
    }
}

/// `as_of` 的讀數和提醒過的是不是同一個週期。`reset` 是 0 表示不知道重置時間。
/// `said` 是提醒時記的重置時間；那時不知道的話記成負的，是最晚會在什麼時候重置。
fn same_period(said: i64, reset: i64, as_of: i64) -> bool {
    match (said, reset) {
        (said, 0) => as_of < said.abs(),
        (said, reset) if said < 0 => as_of < -said && reset <= -said,
        (said, reset) => (said - reset).abs() <= SAME_RESET,
    }
}

/// 還沒讓使用者看到的提醒。
#[derive(Default)]
pub struct Outbox(Vec<Alert>);

impl Outbox {
    pub fn add(&mut self, alerts: &[Alert]) {
        self.0.extend_from_slice(alerts);
    }

    /// 關掉通知或換了指令：已經收著的，使用者沒有要寄到新的地方。
    pub fn follow(&mut self, before: &Away, after: &Away) {
        if (before.on, &before.command) != (after.on, &after.command) {
            self.0.clear();
        }
    }

    /// 人在電腦前就當作看過了，只留還在等回覆的和出錯的；離開了就交出要寄的文字。
    /// `unsure`：螢幕剛鎖住，畫面上看不到，但還不算離開，先全部留著。
    pub fn collect(&mut self, away: bool, unsure: bool, sessions: &Sessions) -> Option<String> {
        if unsure && !away {
            return None;
        }
        self.0.retain(|alert| {
            sessions.still_true(alert) && (away || matches!(alert.about, Some(About::Session(_, State::Waiting | State::Failed) | About::Approval(_))))
        });
        if !away || self.0.is_empty() {
            return None;
        }
        Some(self.0.drain(..).map(|a| format!("{}\n{}", a.title, a.body)).collect::<Vec<_>>().join("\n\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::tests::{CLOCK, NOW, sample};

    #[test]
    fn a_limit_of_one_model_only_warns_when_it_is_low() {
        let check = |left| Said::default().check(&crate::usage::tests::with_model(sample(), left), 20, &CLOCK);
        let plain = Said::default().check(&sample(), 20, &CLOCK);
        assert_eq!(check(90.0), plain, "快重置也不催");
        let mut low = check(15.0);
        low.retain(|alert| !plain.contains(alert));
        assert_eq!(low.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Claude Fable 每週額度剩 15%"]);
    }

    #[test]
    fn says_each_level_once_per_window() {
        let (mut said, mut s) = (Said::default(), sample());
        let first = said.check(&s, 20, &CLOCK);
        let texts: Vec<_> = first.iter().map(|a| (a.title.as_str(), a.body.as_str())).collect();
        assert_eq!(texts, [("Claude 5 小時額度剩 18%", "約 14:59 用完，16:20 重置"), ("Antigravity Gemini 每週額度還剩 70%", "明天 09:00 重置，先用掉"),]);
        s.providers[0].windows[0].used_percent = Some(90.0);
        assert!(said.check(&s, 20, &CLOCK).is_empty());
        s.providers[0].windows[0].used_percent = Some(96.0);
        assert_eq!(said.check(&s, 20, &CLOCK).len(), 1);
        // 下一個視窗重新算
        s.providers[0].windows[0].resets_at = Some(NOW + 18_000);
        assert_eq!(said.check(&s, 20, &CLOCK).len(), 1);
    }

    #[test]
    fn changing_the_level_does_not_repeat_it() {
        let (mut said, mut s) = (Said::default(), sample());
        s.providers.truncate(1);
        s.providers[0].windows[0].used_percent = Some(85.0);
        let times = [20, 10, 20, 30, 20].map(|low| said.check(&s, low, &CLOCK).len());
        assert_eq!(times, [1, 0, 0, 0, 0]);
        s.providers[0].windows[0].used_percent = Some(91.0);
        let mut said = Said::default();
        assert_eq!([30, 20, 10, 20].map(|low| said.check(&s, low, &CLOCK).len()), [1, 0, 0, 0]);
        // 一開始不知道重置時間，後來才知道
        let (mut said, mut s2) = (Said::default(), s.clone());
        let reset = s2.providers[0].windows[0].resets_at;
        let mut times = |at: Option<i64>| {
            s2.providers[0].windows[0].resets_at = at;
            said.check(&s2, 20, &CLOCK).len()
        };
        assert_eq!([None, reset, None, reset, reset.map(|at| at + 18_000)].map(&mut times), [1, 0, 0, 0, 1]);
        let mut said = Said::default();
        // 隔了一個週期；最後 5% 那次剛好不知道重置時間
        let mut at = |now: i64, reset: Option<i64>, left: f64| {
            let window = &mut s2.providers[0].windows[0];
            (window.resets_at, window.used_percent) = (reset, Some(100.0 - left));
            s2.providers[0].as_of = Some(now);
            said.check(&s2, 20, &Clock { now, ..CLOCK }).len()
        };
        // 第一次的讀數是 14 分鐘前的，第二次剛過一個週期
        let mut slow = (Said::default(), s.clone());
        let mut late = |now: i64, as_of: i64, reset: Option<i64>| {
            slow.1.providers[0].as_of = Some(as_of);
            slow.1.providers[0].windows[0].resets_at = reset;
            slow.0.check(&slow.1, 20, &Clock { now, ..CLOCK }).len()
        };
        assert_eq!([late(NOW, NOW - 840, None), late(NOW + 17_300, NOW + 17_300, Some(NOW + 17_400))], [1, 1]);
        // 讀數還在第一次的週期內，重置時間卻晚了 2 分鐘，所以是下一期
        slow.0 = Said::default();
        let mut late = |as_of: i64, reset: Option<i64>| {
            slow.1.providers[0].as_of = Some(as_of);
            slow.1.providers[0].windows[0].resets_at = reset;
            slow.0.check(&slow.1, 20, &Clock { now: as_of, ..CLOCK }).len()
        };
        assert_eq!([late(NOW, None), late(NOW + 17_520, Some(NOW + 18_120)), late(NOW + 18_060, Some(NOW + 18_120))], [1, 1, 0]);
        let later = NOW + 86_400;
        let times = [at(NOW, None, 15.0), at(later, Some(later + 9000), 15.0), at(later, None, 4.0), at(later, Some(later + 9000), 4.0)];
        assert_eq!(times, [1, 1, 1, 0]);
        // 沒有重置時間的，補回來之後再用完還是要說
        let mut said = Said::default();
        s.providers[0].windows[0].resets_at = None;
        let mut left = |left: f64| {
            s.providers[0].windows[0].used_percent = Some(100.0 - left);
            said.check(&s, 20, &CLOCK).len()
        };
        assert_eq!([15.0, 80.0, 15.0].map(&mut left), [1, 0, 1]);
    }

    #[test]
    fn a_reset_is_told_once_even_after_a_restart() {
        let (before, now) = (sample(), NOW + 7200);
        let mut after = sample();
        after.expire(now);
        let mut said = Said::default();
        assert_eq!(said.refilled(&before, &after, now).len(), 1);
        let mut said: Said = serde_json::from_str(&serde_json::to_string(&said).unwrap()).unwrap();
        assert!(said.refilled(&before, &after, now + 60).is_empty());
    }

    #[test]
    fn weekly_counts_too_and_old_data_does_not() {
        let mut s = sample();
        s.providers.pop();
        s.providers[0].windows[1].used_percent = Some(85.0);
        assert_eq!(Said::default().check(&s, 20, &CLOCK).len(), 2);
        s.providers[0].as_of = Some(NOW - 3600);
        assert!(Said::default().check(&s, 20, &CLOCK).is_empty());
    }

    #[test]
    fn warns_about_waste_even_when_unused_for_days() {
        let mut s = sample();
        s.providers.truncate(1);
        s.providers[0].as_of = Some(NOW - 2 * 86_400);
        s.providers[0].windows[0].resets_at = Some(NOW - 86_400);
        s.providers[0].windows[1].resets_at = Some(NOW + 72_000);
        s.expire(NOW);
        let alerts = Said::default().check(&s, 20, &CLOCK);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].body, "明天 10:20 重置，先用掉（2 天前更新）");
    }

    #[test]
    fn says_how_old_the_limit_is_not_the_account() {
        let mut s = sample();
        s.providers.truncate(1);
        s.providers[0].windows[0].used_percent = Some(10.0);
        let week = &mut s.providers[0].windows[1];
        (week.as_of, week.used_percent, week.resets_at) = (Some(NOW - 86_400), Some(30.0), Some(NOW + 3600));
        let alerts = Said::default().check(&s, 5, &CLOCK);
        assert!(alerts[0].body.contains("24 小時前更新"), "{alerts:?}");
    }

    #[test]
    fn celebrates_only_what_was_nearly_used_up() {
        let (before, reset) = (sample(), NOW + 7200);
        let after = |now| {
            let mut s = sample();
            s.expire(now);
            s
        };
        let titles = |now| Said::default().refilled(&before, &after(now), now).into_iter().map(|a| a.title).collect::<Vec<_>>();
        assert!(titles(reset - 1).is_empty());
        assert_eq!(titles(reset + 5000 - 1500), ["Claude 5 小時額度重置了"], "同時重置的 Codex 還剩很多，不必說");
        assert!(titles(reset + 3600).is_empty());
        assert!(Said::default().refilled(&after(reset), &after(reset), reset).is_empty());
        // 沒經過「已重置」，直接拿到新視窗的讀數
        let mut fresh = sample();
        fresh.providers[0].windows[0].used_percent = Some(2.0);
        assert_eq!(Said::default().refilled(&before, &fresh, reset).len(), 1);
    }

    #[test]
    fn tells_you_what_you_missed_once_you_are_away() {
        let mut sessions = crate::sessions::tests::sample(NOW);
        let alerts = sessions.alerts(&Sessions::default(), Default::default(), NOW);
        let mut outbox = Outbox::default();
        outbox.add(&alerts);
        assert_eq!(outbox.collect(false, false, &sessions), None);
        assert_eq!(outbox.collect(true, false, &sessions).as_deref(), Some("Claude Code 在等你回覆\n用量收集器，已等 4 分鐘"), "做完的當時就看過了");
        assert_eq!(outbox.collect(true, false, &sessions), None, "只寄一次");
        outbox.add(&alerts);
        let away = |on, command: &str| Away { on, command: Some(command.into()), ..Default::default() };
        outbox.follow(&away(true, "a"), &Away { minutes: 9, ..away(true, "a") });
        assert!(!outbox.0.is_empty(), "只改幾分鐘不算");
        for after in [away(false, "a"), away(true, "b")] {
            outbox.add(&alerts);
            outbox.follow(&away(true, "a"), &after);
            assert_eq!(outbox.collect(true, false, &sessions), None, "關掉或換了地方，之前的就不寄");
        }
        outbox.add(&alerts);
        sessions.sessions.get_mut("claude:1").unwrap().state = State::Running;
        assert_eq!(outbox.collect(true, false, &sessions).as_deref(), Some("Antigravity 做完了\n補測試，花了 9 分鐘"));
        outbox.add(&alerts);
        assert_eq!(outbox.collect(false, true, &sessions), None);
        assert_eq!(outbox.collect(true, true, &sessions).as_deref(), Some("Antigravity 做完了\n補測試，花了 9 分鐘"), "剛鎖住時收到的也要寄");
    }

    #[test]
    fn the_level_can_be_changed_or_turned_off() {
        let mut s = sample();
        s.providers.truncate(1);
        assert!(Said::default().check(&s, 10, &CLOCK).is_empty());
        assert!(Said::default().check(&s, 0, &CLOCK).is_empty());
        s.providers[0].windows[0].used_percent = Some(91.0);
        assert_eq!(Said::default().check(&s, 10, &CLOCK).len(), 1);
    }

    #[test]
    fn does_not_suggest_what_you_cannot_use_right_now() {
        let mut s = sample();
        s.providers.truncate(1);
        s.providers[0].windows[0].used_percent = Some(100.0);
        s.providers[0].windows[1].resets_at = Some(NOW + 72_000);
        let alerts = Said::default().check(&s, 20, &CLOCK);
        assert_eq!(alerts.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Claude 5 小時額度剩 0%"]);
    }
}
