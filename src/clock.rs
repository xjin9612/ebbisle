//! 時間的顯示。時區以「與 UTC 相差的秒數」傳入，方便測試。

use crate::i18n;

const DAY: i64 = 86_400;
const WEEKDAYS: [&str; 7] = [mark!("週一"), mark!("週二"), mark!("週三"), mark!("週四"), mark!("週五"), mark!("週六"), mark!("週日")];
/// 圖表上一格寬的寫法。
const SHORT: [&str; 7] = [mark!("一"), mark!("二"), mark!("三"), mark!("四"), mark!("五"), mark!("六"), mark!("日")];

#[derive(Clone, Copy)]
pub struct Clock {
    pub now: i64,
    pub offset: i64,
}

impl Clock {
    fn day(&self, t: i64) -> i64 {
        (t + self.offset).div_euclid(DAY)
    }

    /// 「16:20」「明天 09:00」「週二 09:00」「1/8 09:00」
    pub fn when(&self, t: i64) -> String {
        let secs = (t + self.offset).rem_euclid(DAY);
        let time = format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60);
        match self.day(t) - self.day(self.now) {
            0 => time,
            1 => t!("明天 {time}", time = time),
            2..=6 => format!("{} {time}", weekday(self.day(t))),
            _ => {
                let (month, day) = month_day(self.day(t));
                format!("{month}/{day} {time}")
            }
        }
    }

    /// 「12/25 週五」
    pub fn today(&self) -> String {
        let day = self.day(self.now);
        let (month, date) = month_day(day);
        format!("{month}/{date} {}", weekday(day))
    }

    /// 紀錄檔用的「2026-12-25 14:20:05」
    pub fn stamp(&self) -> String {
        let (day, secs) = (self.day(self.now), (self.now + self.offset).rem_euclid(DAY));
        let (year, month, date) = civil(day);
        format!("{year}-{month:02}-{date:02} {:02}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
    }

    /// 「剛剛」「5 分鐘前」
    pub fn ago(&self, t: i64) -> String {
        match (self.now - t).max(0) / 60 {
            0 => t!("剛剛"),
            n @ 1..=59 => t!("{n} 分鐘前", n = n),
            m @ 60..=2879 => t!("{n} 小時前", n = m / 60),
            m => t!("{n} 天前", n = m / 1440),
        }
    }

    /// 「剛剛更新」「5 分鐘前更新」
    pub fn age(&self, t: i64) -> String {
        t!("{ago}更新", ago = self.ago(t))
    }
}

/// 1970/1/1 起算的天數是星期幾；那天是週四。
fn weekday(day: i64) -> String {
    long_weekday((day + 3).rem_euclid(7) as usize)
}

/// `day`：週一是 0。
pub fn long_weekday(day: usize) -> String {
    i18n::translate(WEEKDAYS[day % 7])
}

pub fn short_weekday(day: usize) -> String {
    i18n::translate(SHORT[day % 7])
}

/// 一段時間的長度：「4 分鐘」「2 小時 5 分」
pub fn span(seconds: i64) -> String {
    match seconds.max(0) / 60 {
        0 => t!("不滿 1 分鐘"),
        n @ 1..=59 => t!("{n} 分鐘", n = n),
        m if m % 60 == 0 => t!("{n} 小時", n = m / 60),
        m => t!("{hours} 小時 {minutes} 分", hours = m / 60, minutes = m % 60),
    }
}

/// 由 1970/1/1 起算的天數換成月、日（Howard Hinnant 的 civil_from_days）。
fn month_day(days: i64) -> (i64, i64) {
    let (_, month, day) = civil(days);
    (month, day)
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    // 算的時候一年從 3 月開始
    let year = z.div_euclid(146_097) * 400 + yoe + i64::from(month <= 2);
    (year, month, doy - (153 * mp + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_when() {
        let now = 1_798_179_600; // 2026/12/25（五）14:20 台北
        let c = Clock { now, offset: 8 * 3600 };
        assert_eq!(c.when(now), "14:20");
        assert_eq!(c.today(), "12/25 週五");
        assert_eq!(c.stamp(), "2026-12-25 14:20:00");
        assert_eq!(Clock { now: now + 14 * DAY + 5, ..c }.stamp(), "2027-01-08 14:20:05");
        assert_eq!(Clock { now: 951_782_400, offset: 0 }.stamp(), "2000-02-29 00:00:00");
        assert_eq!((span(5), span(3600), span(7500)), ("不滿 1 分鐘".into(), "1 小時".into(), "2 小時 5 分".into()));
        assert_eq!(c.when(now + 67_200), "明天 09:00");
        assert_eq!(c.when(now + 4 * DAY), "週二 14:20");
        assert_eq!(c.when(now + 14 * DAY), "1/8 14:20");
    }

    #[test]
    fn says_how_old() {
        let c = Clock { now: 100_000, offset: 0 };
        assert_eq!(c.age(99_990), "剛剛更新");
        assert_eq!(c.age(99_700), "5 分鐘前更新");
        assert_eq!(c.age(92_000), "2 小時前更新");
    }
}
