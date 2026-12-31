//! 介面文字。程式裡直接寫繁體中文，它同時是翻譯檔的 key；翻譯檔在 locales/<語言>.json。
//!
//! 一句話要整句放進 `t!`，不要用好幾段拼：其他語言的語序不同。

use std::collections::HashMap;
use std::sync::RwLock;

/// 有翻譯檔的語言：代碼、選單上的名稱、內容。
pub const LOCALES: &[(&str, &str, &str)] = &[("en", "English", include_str!("../locales/en.json"))];
/// 程式裡寫的語言。
pub const SOURCE: (&str, &str) = ("zh-TW", "繁體中文");

/// `None` 就用原文。
static CURRENT: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

/// `t!("還有 {n} 個", n = 3)`：翻成目前的語言，再填入數值。
#[macro_export]
macro_rules! t {
    ($text:literal) => { $crate::i18n::translate($text) };
    ($text:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::fill(&$crate::i18n::translate($text), &[$((stringify!($name), $value.to_string())),+])
    };
}

/// 常數裡的文字：先標記，用的時候再交給 `translate`。
#[macro_export]
macro_rules! mark {
    ($text:literal) => {
        $text
    };
}

/// 能選的語言：代碼和名稱。
pub fn languages() -> Vec<(&'static str, &'static str)> {
    std::iter::once(SOURCE).chain(LOCALES.iter().map(|(code, name, _)| (*code, *name))).collect()
}

/// Windows 的介面語言（例如 `zh-HK`、`en-US`）該用哪一種；沒有對應的就用英文。
pub fn nearest(system: &str) -> &'static str {
    let short = |code: &'static str| code.split('-').next().unwrap_or(code);
    let wanted = system.split('-').next().unwrap_or(system);
    languages().into_iter().map(|(code, _)| code).find(|code| short(code).eq_ignore_ascii_case(wanted)).unwrap_or("en")
}

/// 換語言；沒有這個語言就用原文。
pub fn set(code: Option<&str>) {
    let found = LOCALES.iter().find(|(known, ..)| Some(*known) == code);
    use_catalog(found.and_then(|(.., json)| serde_json::from_str(json).ok()));
}

fn use_catalog(catalog: Option<HashMap<String, String>>) {
    if let Ok(mut current) = CURRENT.write() {
        *current = catalog;
    }
}

/// 還沒翻的（沒有這個 key 或是空的）用原文。
pub fn translate(text: &str) -> String {
    let current = CURRENT.read().ok();
    let found = current.as_ref().and_then(|c| c.as_ref()?.get(text)).filter(|found| !found.is_empty());
    found.cloned().unwrap_or_else(|| text.into())
}

/// 這句話在每一種語言的寫法。
pub fn everywhere(text: &str) -> Vec<String> {
    let translated = LOCALES.iter().filter_map(|(.., json)| serde_json::from_str::<HashMap<String, String>>(json).ok()?.remove(text));
    std::iter::once(text.to_string()).chain(translated.filter(|found| !found.is_empty())).collect()
}

/// 只換一次，數值裡剛好有大括號也不會再被換掉。
pub fn fill(text: &str, values: &[(&str, String)]) -> String {
    let (mut done, mut rest) = (String::with_capacity(text.len() + 16), text);
    while let Some(start) = rest.find('{') {
        let Some(length) = rest[start..].find('}') else { break };
        let value = values.iter().find(|(name, _)| *name == &rest[start + 1..start + length]);
        done.push_str(&rest[..start]);
        // 中文和數字之間才空一格；填進來的也是中文時就不用
        if value.is_some_and(|(_, value)| value.starts_with(is_wide)) && done.strip_suffix(' ').is_some_and(|before| before.ends_with(is_wide)) {
            done.pop();
        }
        done.push_str(value.map_or(&rest[start..=start + length], |(_, value)| value));
        rest = &rest[start + length + 1..];
    }
    done + rest
}

fn is_wide(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{9fff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_any_order_and_only_once() {
        let values = [("n", "3".to_string()), ("name", "{n}".to_string())];
        assert_eq!(fill("{name} has {n} left {?}", &values), "{n} has 3 left {?}");
        assert_eq!(fill("沒關上 {n", &values), "沒關上 {n");
        assert_eq!(t!("還有 {n} 個", n = 2 + 1), "還有 3 個");
        assert_eq!(fill("跑了 {span}", &[("span", "不滿 1 分鐘".into())]), "跑了不滿 1 分鐘");
        assert_eq!(fill("used {name}", &[("name", "官網".into())]), "used 官網");
    }

    #[test]
    fn follows_the_language_of_windows() {
        assert_eq!(["zh-TW", "zh-CN", "en-GB", "ja-JP", ""].map(nearest), ["zh-TW", "zh-TW", "en", "en", "en"]);
    }

    #[test]
    fn what_is_not_translated_yet_stays_in_the_source_language() {
        // 不碰共用的狀態，其他測試同時在用
        let lookup = |json: &str, text: &str| {
            let catalog: HashMap<String, String> = serde_json::from_str(json).unwrap();
            catalog.get(text).filter(|found| !found.is_empty()).cloned().unwrap_or_else(|| text.into())
        };
        assert_eq!(lookup(r#"{"取消":"Cancel","拒絕":""}"#, "取消"), "Cancel");
        assert_eq!(lookup(r#"{"取消":"Cancel","拒絕":""}"#, "拒絕"), "拒絕");
        assert!(LOCALES.iter().all(|(.., json)| serde_json::from_str::<HashMap<String, String>>(json).is_ok()));
        assert_eq!(languages()[0], SOURCE);
    }
}
