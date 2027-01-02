//! 收集器給的用量、用完時間的預測，以及現在該用哪一家。

use crate::clock::Clock;
use serde::{Deserialize, Serialize};

pub const TIGHT: f64 = 20.0;
const HALF: f64 = 50.0;
const HOUR: i64 = 3600;
/// 每週額度在這段時間內重置、又剩很多，就值得先用掉。
const EXPIRES_SOON: i64 = 24 * HOUR;
const WORTH_USING: f64 = 30.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// 收集器的版本。
    #[serde(default)]
    pub version: Option<String>,
    /// 它是哪一次建置的小島裝的；手動安裝的是空的。
    #[serde(default)]
    pub build: Option<String>,
    pub providers: Vec<Provider>,
    #[serde(default)]
    pub trend: Trend,
    #[serde(default)]
    pub activity: Activity,
    /// 使用者查額外額度的指令，這次為什麼沒有查到。
    #[serde(default)]
    pub extra_error: Option<String>,
}

/// 最近幾天，AI 在哪些時段工作。時間都是分鐘，同時跑的會加在一起。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    /// 星期幾，週一是 0。
    pub days: Vec<usize>,
    /// 每天 24 格。
    pub hours: Vec<Vec<f64>>,
    pub projects: Vec<Share>,
    pub total: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Share {
    pub name: String,
    pub minutes: f64,
}

impl Activity {
    /// 最忙的那一格：哪一天、幾點。
    pub fn busiest(&self) -> Option<(usize, usize)> {
        let cells = self.days.iter().zip(&self.hours).flat_map(|(day, row)| row.iter().enumerate().map(move |(hour, m)| (day, hour, *m)));
        cells.filter(|c| c.2 > 0.0).max_by(|a, b| a.2.total_cmp(&b.2)).map(|(day, hour, _)| (*day, hour))
    }
}

/// 最近幾天，每天用掉多少每週額度（百分比）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trend {
    /// 星期幾，週一是 0。
    pub days: Vec<usize>,
    /// 最近 30 天的日期，例如「12/25」。
    #[serde(default)]
    pub dates: Vec<String>,
    pub rows: Vec<TrendRow>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrendRow {
    pub name: String,
    pub values: Vec<f64>,
    /// 最近 30 天。
    #[serde(default)]
    pub month: Vec<f64>,
    /// 這 7 天比前 7 天多用多少每週額度；紀錄不夠久就不知道。
    #[serde(default)]
    pub change: Option<f64>,
    /// 上一期重置時還剩多少沒用。
    #[serde(default)]
    pub unused: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub as_of: Option<i64>,
    pub error: Option<String>,
    pub windows: Vec<Window>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub id: String,
    pub label: String,
    pub used_percent: Option<f64>,
    pub remaining_amount: Option<f64>,
    pub resets_at: Option<i64>,
    pub minutes: Option<i64>,
    /// 已過重置時間，數字被清掉了。
    #[serde(default)]
    pub reset: bool,
    /// 只算這個模型的額度。用完了還能用別的模型，所以不影響整個帳號能不能用。
    #[serde(default)]
    pub model: Option<String>,
    /// 和帳號的讀數時間不同時才有。
    #[serde(default)]
    pub as_of: Option<i64>,
    /// 這次沒查到的原因；數字是上次的。
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outlook {
    Empty,
    RunsOut(i64),
    Lasts,
    /// 照舊資料推算早該用完了，但沒有新讀數可以證實，多半是後來沒再用。
    Stale,
    /// 沒有重置時間，或視窗才剛開始，算出來不可靠。
    Unknown,
}

impl Provider {
    /// 帳號裡最舊的數字是什麼時候的；額外的額度另外看。
    pub fn oldest(&self) -> Option<i64> {
        self.windows.iter().filter(|w| w.model.is_none() && !w.reset).filter_map(|w| w.read_at(self)).min().or(self.as_of)
    }
}

impl Window {
    /// 這個數字是什麼時候的；`provider` 是它的帳號。
    pub fn read_at(&self, provider: &Provider) -> Option<i64> {
        self.as_of.or(provider.as_of)
    }

    pub fn remaining(&self) -> Option<f64> {
        self.used_percent.map(|u| (100.0 - u).clamp(0.0, 100.0))
    }

    /// 以這個視窗開始到 `as_of`（讀數的時間）的平均速度推算。
    pub fn outlook(&self, as_of: i64, now: i64) -> Outlook {
        if self.remaining() == Some(0.0) {
            return Outlook::Empty;
        }
        let (Some(used), Some(reset), Some(minutes)) = (self.used_percent, self.resets_at, self.minutes) else {
            return Outlook::Unknown;
        };
        let length = minutes * 60;
        let elapsed = as_of - (reset - length);
        if elapsed < length / 30 {
            return Outlook::Unknown;
        }
        let end = as_of + ((100.0 - used) * elapsed as f64 / used.max(0.001)) as i64;
        match end {
            _ if end >= reset => Outlook::Lasts,
            _ if end <= now => Outlook::Stale,
            _ => Outlook::RunsOut(end),
        }
    }

    /// 該注意了：剩不多，或剩不到一半又撐不到重置。剛開始用時推算的用完時間不準，還剩很多就不提。
    pub fn is_tight(&self, as_of: i64, now: i64) -> bool {
        let runs_out = matches!(self.outlook(as_of, now), Outlook::RunsOut(_));
        self.remaining().is_some_and(|left| left <= TIGHT || (left <= HALF && runs_out))
    }

    /// 每週額度快重置了，卻還剩很多。只算某個模型的不提：平常不用那個模型的人，每週都會被催。
    pub fn going_to_waste(&self, now: i64) -> bool {
        let weekly = self.model.is_none() && self.minutes.is_some_and(|m| m >= 2 * 24 * 60);
        weekly && self.resets_at.is_some_and(|r| r - now <= EXPIRES_SOON) && self.remaining().is_some_and(|left| left >= WORTH_USING)
    }

    /// 「Gemini · 每週」拆成（Some("Gemini"), "每週"）
    pub fn split_label(&self) -> (Option<&str>, &str) {
        if self.model.is_some() {
            return (None, &self.label); // 名稱是使用者取的
        }
        match self.label.rsplit_once(" · ") {
            Some((group, short)) => (Some(group), short),
            None => (None, &self.label),
        }
    }
}

/// 一組互相獨立的額度。多數家只有一組；Antigravity 依模型分成兩組。
pub struct Pool<'a> {
    pub provider: &'a Provider,
    pub group: Option<&'a str>,
    pub windows: Vec<&'a Window>,
}

impl Pool<'_> {
    pub fn title(&self) -> String {
        match self.group {
            Some(group) => format!("{} · {group}", self.provider.name),
            None => self.provider.name.clone(),
        }
    }

    /// 剩最少的那項；剛重置的算全滿，有任何一項不知道就不下結論。
    pub fn lowest(&self) -> Option<f64> {
        self.windows
            .iter()
            .filter(|w| w.model.is_none())
            .map(|w| if w.reset { Some(100.0) } else { w.remaining() })
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .reduce(f64::min)
    }
}

impl Snapshot {
    /// 從 `from` 變到自己的途中，走了 `part`（0 到 1）時的樣子；只有百分比會變。
    pub fn partway(&self, from: &Snapshot, part: f64) -> Snapshot {
        let mut now = self.clone();
        for provider in &mut now.providers {
            let Some(old) = from.providers.iter().find(|p| p.id == provider.id) else { continue };
            for window in &mut provider.windows {
                let old = old.windows.iter().find(|w| w.id == window.id).and_then(|w| w.used_percent);
                if let (Some(old), Some(new)) = (old, &mut window.used_percent) {
                    *new = old + (*new - old) * part;
                }
            }
        }
        now
    }

    /// 更新完之後，哪幾家的數字仍然是舊的。
    pub fn still_old(&self, clock: &Clock) -> Vec<String> {
        const OLD: i64 = 10 * 60;
        self.providers
            .iter()
            .filter_map(|p| p.oldest().filter(|at| clock.now - at > OLD).map(|at| t!("{name}：{ago}", name = p.name, ago = clock.age(at))))
            .collect()
    }

    /// 已經重置的視窗清掉數字；資料放久了也不會拿舊值充數。
    pub fn expire(&mut self, now: i64) {
        for p in &mut self.providers {
            for w in &mut p.windows {
                let old = |m: i64| w.as_of.or(p.as_of).is_some_and(|at| now - at > m * 60);
                if w.resets_at.is_some_and(|r| r <= now) || (w.resets_at.is_none() && w.minutes.is_some_and(old)) {
                    (w.used_percent, w.remaining_amount, w.resets_at, w.reset) = (None, None, None, true);
                }
            }
        }
    }

    pub fn pools(&self) -> Vec<Pool<'_>> {
        let mut pools: Vec<Pool> = Vec::new();
        for provider in &self.providers {
            for window in &provider.windows {
                let group = window.split_label().0;
                match pools.iter_mut().find(|p| p.provider.id == provider.id && p.group == group) {
                    Some(pool) => pool.windows.push(window),
                    None => pools.push(Pool { provider, group, windows: vec![window] }),
                }
            }
        }
        // 各家給的順序不同，統一短的在前；只算某個模型的放最後
        pools.iter_mut().for_each(|pool| pool.windows.sort_by_key(|w| (w.model.is_some(), w.minutes)));
        pools
    }

    /// 最吃緊的額度：最早會用完的；都夠用就挑剩最少的。
    /// 有一項用完的那組現在不能用，看了也不能怎樣，全部都這樣才輪到它。
    pub fn tightest(&self, now: i64) -> Option<(&Provider, &Window)> {
        let mut known = Vec::new();
        for mut pool in self.pools() {
            pool.windows.retain(|w| w.model.is_none());
            let blocked = pool.windows.iter().any(|w| w.remaining() == Some(0.0));
            known.extend(pool.windows.into_iter().filter(|w| w.used_percent.is_some()).map(|w| (blocked, pool.provider, w)));
        }
        let rank = |(blocked, p, w): &(bool, &Provider, &Window)| {
            let left = (w.remaining().unwrap_or(100.0) * 100.0) as i64;
            match w.outlook(w.read_at(p).unwrap_or(now), now) {
                _ if *blocked => (2, left),
                Outlook::RunsOut(end) => (0, end),
                _ => (1, left),
            }
        };
        known.into_iter().min_by_key(rank).map(|(_, p, w)| (p, w))
    }

    /// 現在該用的帳號的 id，只從 `usable` 的裡面挑。
    pub fn recommended(&self, now: i64, usable: impl Fn(&str) -> bool) -> Option<String> {
        let pools: Vec<_> = self.pools().into_iter().filter(|pool| usable(&pool.provider.id)).collect();
        best(&pools, now).map(|(pool, _)| pool.provider.id.clone())
    }

    /// 現在該用哪個帳號的哪一組額度。
    pub fn best_pool(&self, now: i64) -> Option<(String, Option<String>)> {
        best(&self.pools(), now).map(|(pool, _)| (pool.provider.id.clone(), pool.group.map(Into::into)))
    }

    /// 現在該用哪一家，和理由。
    pub fn suggestion(&self, clock: &Clock) -> Option<(String, String)> {
        let pools = self.pools();
        match best(&pools, clock.now) {
            Some((pool, Some((reset, left, label)))) => Some((
                t!("建議先用 {pool}", pool = pool.title()),
                t!("{limit}額度剩 {left}%，{when} 重置", limit = label, when = clock.when(reset), left = format!("{left:.0}")),
            )),
            Some((pool, None)) => {
                let why = match pool.lowest()? {
                    left if left >= 100.0 => t!("額度都還沒用"),
                    left => t!("剩最多，每項都有 {left}% 以上", left = left.floor()),
                };
                Some((t!("建議先用 {pool}", pool = pool.title()), why))
            }
            None if pools.iter().any(|p| p.provider.error.is_some()) => Some((t!("現在沒辦法建議"), t!("有幾家讀不到，其他快用完了"))),
            None if pools.iter().any(|p| p.lowest().is_some()) => Some((t!("每一家都快用完了"), t!("先等最近的一次重置"))),
            None => None,
        }
    }
}

/// 快重置的額度：重置時間、剩多少、是哪一項。
type Expiring = (i64, f64, String);

/// 快重置、還剩很多的優先；沒有就挑最充裕的。
fn best<'a, 'b>(pools: &'b [Pool<'a>], now: i64) -> Option<(&'b Pool<'a>, Option<Expiring>)> {
    // 讀不到用量的那家（例如登入過期）數字不能信，也未必能用
    let usable = || pools.iter().filter(|p| p.provider.error.is_none() && p.lowest().is_some_and(|left| left >= TIGHT));
    let expiring = |p: &Pool| {
        p.windows.iter().filter_map(|w| w.going_to_waste(now).then_some((w.resets_at?, w.remaining()?, w.split_label().1.to_string()))).min_by_key(|x| x.0)
    };
    let hurry = usable().filter_map(|p| Some((p, Some(expiring(p)?)))).min_by_key(|(_, x)| x.as_ref().map(|x| x.0));
    hurry.or_else(|| usable().max_by(|a, b| a.lowest().partial_cmp(&b.lowest()).unwrap()).map(|p| (p, None)))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn shorter_limits_come_first() {
        let mut usage = sample();
        usage.providers.iter_mut().for_each(|p| p.windows.reverse());
        assert!(usage.pools().iter().all(|pool| pool.windows.is_sorted_by_key(|w| w.minutes)));
    }

    #[test]
    fn each_limit_is_judged_by_its_own_time() {
        let mut usage = sample();
        usage.providers.truncate(1);
        // 帳號剛更新，但這一項是一小時前的
        let first = &mut usage.providers[0].windows[0];
        first.as_of = Some(NOW - HOUR);
        let alone = first.outlook(NOW - HOUR, NOW);
        let (provider, window) = usage.tightest(NOW).unwrap();
        assert_eq!(window.outlook(window.read_at(provider).unwrap(), NOW), alone);
        assert_eq!((window.read_at(provider), usage.providers[0].windows[1].read_at(provider)), (Some(NOW - HOUR), provider.as_of));
    }

    #[test]
    fn says_when_one_of_the_limits_is_still_old() {
        let (mut usage, clock) = (sample(), CLOCK);
        assert!(usage.still_old(&clock).is_empty());
        usage.providers[0].windows[1].as_of = Some(NOW - 24 * HOUR);
        assert_eq!(usage.still_old(&clock), ["Claude：24 小時前更新"]);
        usage.providers[0].windows[1].reset = true;
        assert!(usage.still_old(&clock).is_empty(), "已經重置的沒有數字，不算");
    }

    #[test]
    fn numbers_roll_from_the_old_to_the_new() {
        let (old, mut new) = (sample(), sample());
        new.providers[0].windows[0].used_percent = Some(12.0);
        new.providers[1].windows[0].id = "new".into();
        let at = |part| new.partway(&old, part).providers[0].windows[0].used_percent;
        assert_eq!((at(0.0), at(0.5), at(1.0)), (Some(82.0), Some(47.0), Some(12.0)));
        assert_eq!(new.partway(&old, 0.5).providers[1], new.providers[1], "沒有舊值的直接到位");
    }

    pub const NOW: i64 = 1_798_179_600; // 2026/12/25（五）14:20 台北
    pub const CLOCK: Clock = Clock { now: NOW, offset: 8 * HOUR };

    fn window(id: &str, label: &str, left: f64, reset: i64, minutes: i64) -> Window {
        Window {
            id: id.into(),
            label: label.into(),
            used_percent: Some(100.0 - left),
            remaining_amount: None,
            resets_at: Some(NOW + reset),
            minutes: Some(minutes),
            ..Default::default()
        }
    }

    /// 加上只算某個模型的額度。
    pub fn with_model(mut usage: Snapshot, left: f64) -> Snapshot {
        let fable = Window { model: Some("Fable".into()), as_of: Some(NOW), ..window("model:Fable", "Fable 每週", left, 20 * HOUR, 7 * 24 * 60) };
        usage.providers[0].windows.insert(0, fable);
        usage
    }

    #[test]
    fn one_model_does_not_speak_for_the_account() {
        let usage = sample();
        for left in [0.0, 100.0] {
            let more = with_model(usage.clone(), left);
            assert_eq!(more.pools()[0].windows.last().unwrap().model.as_deref(), Some("Fable"), "排在最後");
            assert_eq!(more.pools()[0].lowest(), usage.pools()[0].lowest());
            assert_eq!(more.tightest(NOW).map(|(_, w)| w), usage.tightest(NOW).map(|(_, w)| w));
            assert_eq!(more.suggestion(&CLOCK), usage.suggestion(&CLOCK));
        }
    }

    fn provider(id: &str, name: &str, age: i64, windows: Vec<Window>) -> Provider {
        Provider { id: id.into(), name: name.into(), as_of: Some(NOW - age), error: None, windows }
    }

    pub fn sample() -> Snapshot {
        Snapshot {
            extra_error: None,
            version: None,
            build: None,
            providers: vec![
                provider("claude", "Claude", 0, vec![window("five_hour", "5 小時", 18.0, 2 * HOUR, 300), window("seven_day", "每週", 60.0, 326_400, 10080)]),
                provider("codex", "Codex", 120, vec![window("codex:300", "5 小時", 72.0, 9900, 300), window("codex:10080", "每週", 80.0, 416_400, 10080)]),
                provider(
                    "agy",
                    "Antigravity",
                    120,
                    vec![
                        window("g5", "Gemini · 5 小時", 91.0, 15_600, 300),
                        window("gw", "Gemini · 每週", 70.0, 67_200, 10080),
                        window("c5", "Claude／GPT · 5 小時", 100.0, 17_000, 300),
                        window("cw", "Claude／GPT · 每週", 45.0, 300_000, 10080),
                    ],
                ),
            ],
            trend: Trend {
                days: vec![5, 6, 0, 1, 2, 3, 4],
                dates: (26..=30).map(|day| format!("11/{day}")).chain((1..=25).map(|day| format!("12/{day}"))).collect(),
                rows: [
                    ("Claude", [14.0, 8.0, 16.0, 11.0, 12.0, 10.0, 7.0]),
                    ("Codex", [4.0, 2.0, 11.0, 9.0, 6.0, 9.0, 5.0]),
                    ("Antigravity · Gemini", [3.0, 0.0, 6.0, 7.0, 5.0, 6.0, 3.0]),
                ]
                .map(|(name, values)| {
                    let month = (0..23).map(|n| f64::from(n * 5 % 13)).chain(values).collect();
                    TrendRow { name: name.into(), values: values.into(), month, change: Some(11.0), unused: Some(35.0) }
                })
                .into(),
            },
            activity: activity(),
        }
    }

    fn activity() -> Activity {
        let hours = (0..7).map(|day| (0..24).map(|hour| if (9..23).contains(&hour) { ((day * 7 + hour * 13) % 80) as f64 } else { 0.0 }).collect()).collect();
        let projects = [("ebbisle", 600.0), ("一個名字特別長的專案資料夾，長到放不下", 95.0), ("web", 4.0)];
        Activity { days: vec![5, 6, 0, 1, 2, 3, 4], hours, projects: projects.map(|(name, minutes)| Share { name: name.into(), minutes }).into(), total: 699.0 }
    }

    #[test]
    fn predicts_from_the_average_pace() {
        let s = sample();
        // 3 小時用掉 82%，剩下 18% 還能撐 39.5 分鐘
        let Outlook::RunsOut(t) = s.providers[0].windows[0].outlook(NOW, NOW) else { panic!() };
        assert_eq!(CLOCK.when(t), "14:59");
        assert_eq!(s.providers[0].windows[1].outlook(NOW, NOW), Outlook::Lasts);
    }

    #[test]
    fn a_fast_start_is_not_alarming_yet() {
        // 都撐不到重置；第 3 個夠用但剩不多，第 4 個夠用
        let tight = |left, reset| window("w", "", left, reset, 300).is_tight(NOW, NOW);
        assert_eq!([tight(62.0, 16_200), tight(45.0, 14_000), tight(15.0, 600), tight(45.0, 3600)], [false, true, true, false]);
    }

    #[test]
    fn does_not_predict_too_early_or_without_a_reset() {
        assert_eq!(window("w", "", 98.0, 300 * 60 - 60, 300).outlook(NOW, NOW), Outlook::Unknown);
        assert_eq!(Window { resets_at: None, ..window("w", "", 50.0, 0, 300) }.outlook(NOW, NOW), Outlook::Unknown);
        assert_eq!(window("w", "", 0.0, HOUR, 300).outlook(NOW, NOW), Outlook::Empty);
        assert_eq!(window("w", "", 100.0, HOUR, 300).outlook(NOW, NOW), Outlook::Lasts);
    }

    #[test]
    fn suggests_what_would_be_wasted_then_what_has_most_left() {
        let mut s = sample();
        let (who, why) = s.suggestion(&CLOCK).unwrap();
        assert_eq!((who.as_str(), why.as_str()), ("建議先用 Antigravity · Gemini", "每週額度剩 70%，明天 09:00 重置"));
        s.providers.pop();
        assert_eq!(s.suggestion(&CLOCK).unwrap().0, "建議先用 Codex");
        s.providers.pop();
        assert_eq!(s.suggestion(&CLOCK).unwrap().0, "每一家都快用完了");
        assert!(Snapshot::default().suggestion(&CLOCK).is_none());
    }

    #[test]
    fn old_readings_are_not_called_used_up() {
        // 剩 18%、照速度 39 分鐘後用完；但你改用別家，之後都沒有新讀數
        let w = &sample().providers[0].windows[0];
        assert_eq!(w.outlook(NOW, NOW + HOUR), Outlook::Stale);
        assert_eq!(window("w", "", 0.0, HOUR, 300).outlook(NOW, NOW + 600), Outlook::Empty);
    }

    #[test]
    fn a_provider_that_just_reset_can_be_suggested() {
        let mut s = sample();
        s.providers.pop();
        s.providers[1].windows[0].used_percent = Some(90.0);
        s.providers[0].windows[0].resets_at = Some(NOW - 1);
        s.expire(NOW);
        assert_eq!(s.suggestion(&CLOCK).unwrap().0, "建議先用 Claude");
    }

    #[test]
    fn a_provider_that_cannot_be_read_is_not_suggested() {
        let mut s = sample();
        s.providers.remove(2);
        s.providers.remove(0);
        s.providers[0].error = Some("尚未登入".into());
        s.expire(NOW + 30 * 86_400);
        assert_ne!(s.suggestion(&CLOCK).unwrap().0, "建議先用 Codex");
    }

    #[test]
    fn what_is_used_up_does_not_stay_the_tightest() {
        let mut s = sample();
        s.providers[0].windows[0].used_percent = Some(100.0);
        s.providers[0].windows[1].used_percent = Some(70.0);
        assert_eq!(s.tightest(NOW).unwrap().1.id, "cw", "Claude 每週還剩 30%，但現在不能用");
        s.providers.truncate(1);
        assert_eq!(s.tightest(NOW).unwrap().1.id, "five_hour");
    }

    #[test]
    fn finds_the_tightest() {
        let mut s = sample();
        assert_eq!(s.tightest(NOW).unwrap().1.id, "five_hour");
        s.providers.remove(0);
        assert_eq!(s.tightest(NOW).unwrap().1.id, "cw");
        assert!(Snapshot::default().tightest(NOW).is_none());
    }

    #[test]
    fn clears_windows_that_have_reset() {
        let mut s = sample();
        s.providers[0].windows[1].resets_at = None;
        s.expire(NOW + 2 * HOUR);
        assert_eq!(s.providers[0].windows[0].used_percent, None);
        assert!(s.providers[0].windows[1].used_percent.is_some());
        assert!(s.tightest(NOW).is_some());
    }

    #[test]
    fn reads_what_the_collector_writes() {
        let json = r#"{"schema":1,"generated_at":5,"providers":[{"id":"a","name":"A","as_of":null,"error":"尚未登入","windows":[{"id":"w","label":"5 小時","used_percent":null,"remaining_percent":null,"remaining_amount":12,"resets_at":null,"minutes":300}]}]}"#;
        let s: Snapshot = serde_json::from_str(json).unwrap();
        assert_eq!(s.providers[0].windows[0].remaining_amount, Some(12.0));
    }
}
