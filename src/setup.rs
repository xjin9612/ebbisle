//! 收集器在 WSL 裡裝好了沒，以及安裝的進度。

/// 小島的版本；收集器要和它一樣新。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Setup {
    #[default]
    Ready,
    Missing,
    /// 裝的比小島舊。
    Old,
    /// 檔案不完整或被改壞了。
    Broken,
    /// 正在安裝。
    Working,
    /// 裝好了；每個帳號改了什麼。
    Done(Vec<String>),
    /// 裝好了，但有帳號沒有設定好。
    Partly(Vec<String>),
    Failed(String),
}

impl Setup {
    /// 現在的狀態要不要換成 `new`。安裝的過程和結果要等使用者看過，查用量時不換掉。
    pub fn gives_way(&self, new: &Self) -> bool {
        match (self, new) {
            (Self::Working, _) => matches!(new, Self::Done(_) | Self::Partly(_) | Self::Failed(_)),
            (Self::Done(_) | Self::Partly(_), _) => false,
            // 沒有裝好，後來使用者自己裝好了
            (Self::Failed(_), _) => *new == Self::Ready,
            _ => self != new,
        }
    }

    /// 照收集器回報的版本看；沒有回報就當作舊的。
    pub fn of(version: Option<&str>) -> Self {
        if version.is_none_or(|version| is_older(version, VERSION)) { Self::Old } else { Self::Ready }
    }
}

/// 版本 `a` 是不是比 `b` 舊。
pub fn is_older(a: &str, b: &str) -> bool {
    let numbers = |text: &str| text.split('.').map(|part| part.parse().unwrap_or(0)).collect::<Vec<u32>>();
    numbers(a) < numbers(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_older_one_needs_an_update() {
        assert_eq!(Setup::of(None), Setup::Old);
        assert_eq!([VERSION, "99.0.0", "0.0.9"].map(|version| Setup::of(Some(version))), [Setup::Ready, Setup::Ready, Setup::Old]);
    }

    #[test]
    fn the_result_stays_until_it_is_read() {
        let (done, failed) = (Setup::Done(Vec::new()), Setup::Failed("x".into()));
        assert!(Setup::Missing.gives_way(&Setup::Ready) && !Setup::Missing.gives_way(&Setup::Missing));
        assert!(Setup::Working.gives_way(&done) && Setup::Working.gives_way(&failed) && !Setup::Working.gives_way(&Setup::Old));
        let partly = Setup::Partly(Vec::new());
        assert!(Setup::Working.gives_way(&partly) && !partly.gives_way(&Setup::Ready));
        assert!(!done.gives_way(&Setup::Ready) && failed.gives_way(&Setup::Ready) && !failed.gives_way(&Setup::Missing));
    }
}
