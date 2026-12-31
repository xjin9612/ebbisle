//! 設定檔的說明：每一項填什麼、不填會怎樣，和能直接複製的範例。

use super::*;
use serde_json::Value;

/// 說明的分頁。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Topic {
    #[default]
    Terminal,
    Shortcuts,
    Away,
    Limits,
    Motion,
    Look,
    Other,
}

pub const TOPICS: [(Topic, &str); 7] = [
    (Topic::Terminal, mark!("終端機")),
    (Topic::Shortcuts, mark!("捷徑")),
    (Topic::Away, mark!("離開通知")),
    (Topic::Limits, mark!("額度")),
    (Topic::Motion, mark!("動態")),
    (Topic::Look, mark!("外觀")),
    (Topic::Other, mark!("其他")),
];

/// 一項設定：在檔案裡的位置、填什麼、不填會怎樣。`None` 就寫出預設值。
type Field = (&'static str, &'static str, Option<&'static str>);

const TERMINAL: &[Field] = &[
    ("launch.terminal", mark!("開新分頁的指令"), Some("Windows Terminal")),
    ("launch.account", mark!("新對話用的帳號，「開工」頁也能選"), Some(mark!("自動選"))),
];
const SHORTCUTS: &[Field] = &[
    ("name", mark!("按鈕上的名稱"), Some(mark!("一定要填"))),
    ("open", mark!("要打開的程式、資料夾或網址"), Some(mark!("和 run 二選一"))),
    ("args", mark!("打開程式時附加的選項"), Some(mark!("不附加"))),
    ("run", mark!("要在 WSL 跑的指令，跑完會提醒"), Some(mark!("和 open 二選一"))),
    ("folder", mark!("指令在哪個資料夾跑"), Some(mark!("WSL 個人資料夾"))),
];
const AWAY: &[Field] = &[
    ("away.on", mark!("離開電腦時，把提醒傳到別處"), None),
    ("away.command", mark!("負責傳送的指令，會收到提醒的文字"), Some(mark!("不傳送"))),
    ("away.minutes", mark!("幾分鐘沒動作算離開"), None),
];
const LIMITS: &[Field] = &[
    ("limits_command", mark!("查額外額度的指令，在 WSL 執行"), Some(mark!("不查"))),
    ("refresh_minutes", mark!("幾分鐘查一次用量"), None),
    ("slow_when_idle", mark!("閒置時改成 30 分鐘查一次"), None),
    ("alerts.low", mark!("剩百分之幾時提醒，0 是不提醒"), None),
];
const MOTION: &[Field] = &[
    ("motion.speed", mark!("整體速度，2 是兩倍快，0 是不動"), None),
    ("motion.bounce", mark!("展開時彈多大，0 到 15"), None),
    ("motion.press", mark!("按下按鈕時縮多少，0 到 12"), None),
    ("motion.stretch", mark!("換分頁時，底色拉多長，0 到 2"), None),
    ("motion.slide", mark!("換頁時從多遠滑進來，0 到 80"), None),
    ("motion.stagger", mark!("卡片接連出現的間隔，0 到 100"), None),
    ("motion.grow", mark!("進度條跑多久，0 到 1500"), None),
    ("motion.glide", mark!("底色移到旁邊多久，0 到 500"), None),
    ("motion.shake", mark!("查詢失敗時晃多大，0 到 12"), None),
];
const LOOK: &[Field] = &[
    ("language", mark!("zh-TW 中文、en 英文"), Some(mark!("依 Windows"))),
    ("theme", mark!("dark 深色、light 淺色、liquid 液態、black 純黑"), None),
    ("rest", mark!("閒置時：line 細線、pill 維持原樣"), None),
    ("place.screen", mark!("main 主螢幕、mouse 跟著滑鼠，或螢幕的代號"), None),
    ("place.side", mark!("left 靠左、center 置中、right 靠右"), None),
    ("pill", mark!("tightest 最快用完、all 全部、clock 時間"), None),
    ("pet", mark!("寵物的代號，填 null 就不顯示"), None),
    ("feed", mark!("滑鼠移到寵物上，變成食物"), None),
    ("treat", mark!("pet 跟著寵物、own 自己的圖"), None),
];
const OTHER: &[Field] = &[
    ("alerts.waiting", mark!("AI 等你回覆時提醒"), None),
    ("alerts.done", mark!("AI 做完時提醒"), None),
    ("quiet.now", mark!("勿擾，直到關掉"), None),
    ("quiet.daily", mark!("每天固定勿擾"), None),
    ("quiet.from", mark!("每天幾點開始勿擾"), None),
    ("quiet.to", mark!("每天幾點結束勿擾"), None),
    ("approve", mark!("在小島上核准 Claude Code"), None),
    ("approve_codex", mark!("在小島上核准 Codex"), None),
    ("topmost", mark!("保持在最上層"), None),
    ("updates", mark!("新版：notify 通知、off 不查"), None),
    ("distro", mark!("用哪個 WSL，例如 Ubuntu"), Some(mark!("WSL 預設的"))),
    ("collector", mark!("ebbisle 在 WSL 的位置"), None),
];

fn fields(topic: Topic) -> &'static [Field] {
    match topic {
        Topic::Terminal => TERMINAL,
        Topic::Shortcuts => SHORTCUTS,
        Topic::Away => AWAY,
        Topic::Limits => LIMITS,
        Topic::Motion => MOTION,
        Topic::Look => LOOK,
        Topic::Other => OTHER,
    }
}

fn lead(topic: Topic) -> String {
    match topic {
        Topic::Terminal => t!("「開工」頁想用別的終端機時才需要"),
        Topic::Shortcuts => t!("「開工」頁下面的按鈕，要幾個就寫幾個"),
        Topic::Away => t!("把提醒傳到手機等地方，怎麼傳由你的指令決定"),
        Topic::Limits => t!("官方工具沒給的額度，由你的指令來查，例如 Fable"),
        Topic::Motion => t!("「外觀」的選項都不合意時再調，時間 1000 是 1 秒"),
        Topic::Look => t!("在「設定」頁就能改，不必動檔案"),
        Topic::Other => t!("只有最後兩項要在這裡改，改完要重開程式"),
    }
}

/// 能蓋掉設定檔裡同名那一段的範例。
pub fn example(topic: Topic) -> String {
    match topic {
        Topic::Terminal => r#""launch": {
  "terminal": "wezterm-gui.exe start --"
}"#
        .into(),
        Topic::Shortcuts => {
            let names = [t!("測試站"), t!("工作資料夾"), t!("跑測試")];
            format!(
                r#""shortcuts": [
  {{ "name": "{}", "open": "https://example.com" }},
  {{ "name": "{}", "open": "D:\\work" }},
  {{ "name": "{}", "run": "npm test",
    "folder": "~/work/app" }}
]"#,
                names[0], names[1], names[2]
            )
        }
        Topic::Away => r#""away": {
  "on": true,
  "command": "~/bin/my-notify",
  "minutes": 5
}"#
        .into(),
        Topic::Limits => r#""limits_command": "~/bin/my-limits""#.into(),
        Topic::Motion => r#""motion": {
  "speed": 1, "bounce": 3, "press": 4,
  "stretch": 0.6, "slide": 16, "stagger": 25,
  "grow": 400, "glide": 120, "shake": 4
}"#
        .into(),
        Topic::Look => r#""theme": "liquid",
"rest": "pill",
"pill": "all""#
            .into(),
        Topic::Other => r#""distro": "Ubuntu""#.into(),
    }
}

/// 先轉成文字再讀：直接轉的話，0.6 會變成 0.6000000238。
fn defaults() -> Value {
    serde_json::to_string(&Settings::default()).and_then(|text| serde_json::from_str(&text)).unwrap_or_default()
}

/// 不填時的值，寫法和設定檔裡一樣。
fn unset(defaults: &Value, (key, _, said): &Field) -> String {
    let value = || key.split('.').fold(defaults, |value, part| &value[part]);
    said.map_or_else(
        || match value() {
            Value::Bool(true) => t!("true（開）"),
            Value::Bool(false) => t!("false（關）"),
            Value::String(text) => text.clone(),
            other => other.to_string().trim_end_matches(".0").into(),
        },
        i18n::translate,
    )
}

const LINE: f32 = 26.0;
const CODE_LINE: f32 = 20.0;
/// 範例上面那一列。
const EXAMPLE: f32 = 48.0;
const WELL: f32 = 12.0;

/// 卡片要多高才放得下最長的那一頁；每頁一樣高，換頁時才不會忽高忽低。
fn tallest() -> f32 {
    let height = |topic| 12.0 + LINE * (fields(topic).len() + 2) as f32 + EXAMPLE + CODE_LINE * example(topic).lines().count() as f32 + 2.0 * WELL + CARD_PAD;
    TOPICS.map(|(topic, _)| height(topic)).into_iter().fold(0.0, f32::max)
}

/// 蓋在面板上的說明。
pub(super) fn sheet(topic: Topic, data: &Data) -> Scene {
    let mut s = Scene::new(PANEL_W, 0.0, ROUND);
    let close = (t!("關閉"), Look::Button, Action::Help(None));
    let w = button_width(&close.0);
    s.text(rect(LEFT, TABS.y, WIDE - w - 12.0, TABS.h), t!("設定檔說明"), 18.0, true, Ink::Text, Align::Left);
    button(&mut s, rect(LEFT + WIDE - w, TABS.y + 2.0, w, CONTROL), &close);
    let tabs = TOPICS.map(|(one, name)| (i18n::translate(name), one == topic, Action::Help(Some(one))));
    segment(&mut s, rect(PAD, FIRST, INNER, SECTIONS), &tabs);
    let top = FIRST + SECTIONS + CARD_GAP;
    s.fixed = top;
    let first = s.items.len();
    let mut y = top + 12.0;
    s.text(rect(LEFT, y, WIDE, LINE), lead(topic), 14.0, true, Ink::Text, Align::Left);
    y += LINE;
    let defaults = defaults();
    let rows: Vec<_> = fields(topic).iter().map(|one| (one.0, i18n::translate(one.1), unset(&defaults, one))).collect();
    let head = ("", t!("填什麼"), t!("不填時"));
    let keys = rows.iter().map(|(key, ..)| text_width(key, 13.0)).fold(0.0, f32::max) + 16.0;
    let last = rows.iter().map(|(.., unset)| text_width(unset, 13.0)).fold(text_width(&head.2, 13.0), f32::max);
    for (n, (key, what, unset)) in std::iter::once(&head).chain(&rows).enumerate() {
        let ink = if n == 0 { Ink::Dim } else { Ink::Text };
        s.text(rect(LEFT, y, keys, LINE), *key, 13.0, false, Ink::Text, Align::Left);
        s.text(rect(LEFT + keys, y, WIDE - keys - last - 12.0, LINE), what, 13.0, false, ink, Align::Left);
        s.text(rect(LEFT + WIDE - last, y, last, LINE), unset, 13.0, false, Ink::Dim, Align::Right);
        y += LINE;
        if n == 0 {
            hairline(&mut s, y - 1.0);
        }
    }
    let code = example(topic);
    let copy = [t!("複製"), t!("已複製"), t!("再試一次")];
    let w = copy.iter().map(|text| button_width(text)).fold(0.0, f32::max);
    let said = match data.touch.copied {
        None => &copy[0],
        Some(true) => &copy[1],
        Some(false) => &copy[2],
    };
    s.text(rect(LEFT, y + 8.0, WIDE - w - 12.0, CONTROL), t!("範例，複製後蓋掉設定檔裡同名的那段"), 13.0, false, Ink::Dim, Align::Left);
    button(&mut s, rect(LEFT + WIDE - w, y + 8.0, w, CONTROL), &(said.clone(), Look::Button, Action::Copy(code.clone())));
    y += EXAMPLE;
    // 內容短的頁面，剩下的地方都給範例
    let bottom = top + tallest();
    s.items.push(Item::Fill { at: rect(LEFT, y, WIDE, bottom - CARD_PAD - y), radius: INNER_ROUND, ink: Ink::Well });
    y += WELL;
    for line in code.lines() {
        s.items.push(Item::Code { at: rect(LEFT + WELL, y, WIDE - 2.0 * WELL, CODE_LINE), text: line.into(), size: 13.0, ink: Ink::Text });
        y += CODE_LINE;
    }
    let y = backdrop(&mut s, first, top, bottom);
    let open = Control::Buttons(vec![(t!("開啟設定檔"), Look::Button, Action::EditSettings)]);
    let last = data.broken.as_ref().map_or_else(
        || Row::new(t!("存檔就生效"), t!("每一項都可以不填"), Control::Buttons(Vec::new())),
        |why| Row { wrong: true, ..Row::new(t!("設定檔有錯，還沒套用"), why, Control::Buttons(Vec::new())) },
    );
    let bottom = group(&mut s, y, vec![Row { control: open, ..last }]);
    s.h = bottom - CARD_GAP + PAD;
    s
}

#[cfg(test)]
mod tests {
    use super::super::tests::{actions, inside};
    use super::*;
    use crate::launch::Shortcut;
    use std::collections::BTreeSet;

    fn leaves(prefix: &str, value: &Value, found: &mut BTreeSet<String>) {
        match value {
            Value::Object(parts) => {
                parts.iter().for_each(|(key, value)| leaves(&if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") }, value, found))
            }
            _ => _ = found.insert(prefix.into()),
        }
    }

    /// 設定檔裡的每一項；捷徑是清單，另外列它的欄位。
    fn every_key() -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        leaves("", &serde_json::to_value(Settings::default()).unwrap(), &mut found);
        found.remove("shortcuts");
        let full = Shortcut { name: "a".into(), open: Some("a".into()), args: Some("a".into()), run: Some("a".into()), folder: Some("a".into()) };
        leaves("shortcuts", &serde_json::to_value(full).unwrap(), &mut found);
        found
    }

    fn explained() -> Vec<(String, String)> {
        let defaults = defaults();
        let name = |topic, key: &str| if topic == Topic::Shortcuts { format!("shortcuts.{key}") } else { key.to_string() };
        TOPICS.iter().flat_map(|(topic, _)| fields(*topic).iter().map(|one| (name(*topic, one.0), unset(&defaults, one)))).collect()
    }

    #[test]
    fn every_setting_is_explained() {
        assert_eq!(explained().into_iter().map(|(key, _)| key).collect::<BTreeSet<_>>(), every_key());
    }

    #[test]
    fn the_document_says_the_same() {
        let text = include_str!("../../docs/settings.md");
        for (key, unset) in explained() {
            let row = text.lines().find(|line| line.starts_with(&format!("| `{key}` |"))).unwrap_or_else(|| panic!("docs/settings.md 沒有 {key}"));
            let said = row.trim_end_matches('|').rsplit('|').next().unwrap().replace('`', "");
            assert_eq!(said.trim(), unset, "{key} 的預設值");
        }
    }

    #[test]
    fn the_examples_can_be_used() {
        let whole: Value = serde_json::from_str(include_str!("../../docs/settings.example.json")).unwrap();
        let known = serde_json::to_value(Settings::default()).unwrap();
        for (topic, _) in TOPICS {
            let text = format!("{{{}}}", example(topic));
            Settings::parse(text.as_bytes()).unwrap();
            let one: Value = serde_json::from_str(&text).unwrap();
            for (key, value) in one.as_object().unwrap() {
                assert!(known.get(key).is_some(), "沒有 {key} 這一項");
                assert_eq!(whole.get(key), Some(value), "{key} 和 settings.example.json 不同");
            }
        }
    }

    #[test]
    fn every_topic_is_as_tall_as_the_others() {
        let mut data = Data::default();
        let sheets = TOPICS.map(|(topic, _)| sheet(topic, &data));
        sheets.iter().for_each(inside);
        assert!(sheets.iter().all(|s| s.h == sheets[0].h) && sheets[0].h <= 700.0, "{}", sheets[0].h);
        let places = |s: &Scene| s.buttons.iter().map(|(at, _)| *at).collect::<Vec<_>>();
        for (copied, broken) in [(Some(true), None), (Some(false), None), (None, Some("第 3 行附近有錯".to_string()))] {
            (data.touch.copied, data.broken) = (copied, broken);
            assert_eq!(places(&sheet(Topic::Terminal, &data)), places(&sheets[0]));
        }
        assert!(actions(&sheets[0]).contains(&&Action::Help(None)) && actions(&sheets[0]).contains(&&Action::EditSettings));
    }
}
