//! 蓋在面板上的檢查結果。

use super::parts::lines;
use super::*;
use crate::checkup::{Check, Checkup, State};

const LINE: f32 = 20.0;
/// 原因最多寫幾行。
const MOST: usize = 4;

fn summary(data: &Data) -> Row {
    let Checkup { running, .. } = data.checkup;
    let (bad, unsure) = (data.checkup.count(State::Bad), data.checkup.count(State::Unsure));
    if data.setup == Setup::Working {
        return Row::item(t!("安裝中"), t!("裝好會再檢查一次"), Control::Busy);
    }
    if running {
        return Row::item(t!("檢查中"), t!("WSL 沒開的話，會先啟動它"), Control::Busy);
    }
    // 「再檢查一次」固定在最右邊，才不會按到剛出現的「修好」
    let mut buttons = vec![(t!("再檢查一次"), Look::Button, Action::Check(true))];
    if data.checkup.can_fix() {
        buttons.insert(0, (t!("修好"), Look::Primary, Action::Install));
    }
    let buttons = Control::Buttons(buttons);
    if let Setup::Failed(why) = &data.setup {
        return Row { wrong: true, ..Row::item(t!("沒有裝好"), why, buttons) };
    }
    let by_hand = data.checkup.checks.iter().filter(|one| one.state == State::Bad && !one.fix).count();
    match (bad, unsure) {
        (0, 0) => Row::item(t!("都正常"), "", buttons),
        (0, n) => Row::item(t!("沒有要處理的"), t!("{n} 項還看不出來", n = n), buttons),
        (n, _) if data.checkup.can_fix() && by_hand > 0 => {
            Row::item(t!("{n} 項要處理", n = n), t!("「修好」會處理 {n} 項，其他的照下面寫的做", n = n - by_hand), buttons)
        }
        (n, _) if data.checkup.can_fix() => Row::item(t!("{n} 項要處理", n = n), t!("按「修好」會重新安裝並補回設定"), buttons),
        (n, _) => Row::item(t!("{n} 項要處理", n = n), t!("照下面寫的處理"), buttons),
    }
}

fn row(s: &mut Scene, y: f32, one: &Check) -> f32 {
    let (said, ink) = match one.state {
        State::Good => (t!("正常"), Ink::Dim),
        State::Bad if one.fix => (t!("可以修好"), Ink::Hot),
        State::Bad => (t!("要處理"), Ink::Hot),
        State::Unsure => (t!("看不出來"), Ink::Dim),
        State::Absent => (t!("沒有安裝"), Ink::Dim),
    };
    let w = text_width(&said, 13.0) + 20.0;
    let badge = rect(LEFT + WIDE - w, y + 7.0, w, 24.0);
    s.items.push(Item::Fill { at: badge, radius: 12.0, ink: if ink == Ink::Hot { Ink::HotSoft } else { Ink::Badge } });
    s.text(badge, said, 13.0, false, ink, Align::Center);
    s.text(rect(LEFT, y + 8.0, WIDE - w - 12.0, 22.0), parts::shorten(&one.name, 14.0, WIDE - w - 12.0), 14.0, false, Ink::Text, Align::Left);
    let mut y = y + 31.0;
    for line in lines(&one.detail, 13.0, WIDE, MOST) {
        s.text(rect(LEFT, y, WIDE, LINE), line, 13.0, false, ink, Align::Left);
        y += LINE;
    }
    y + 8.0
}

pub(super) fn sheet(data: &Data) -> Scene {
    let mut s = Scene::new(PANEL_W, 0.0, ROUND);
    let close = (t!("關閉"), Look::Button, Action::Check(false));
    let w = button_width(&close.0);
    s.text(rect(LEFT, TABS.y, WIDE - w - 12.0, TABS.h), t!("檢查"), 18.0, true, Ink::Text, Align::Left);
    button(&mut s, rect(LEFT + WIDE - w, TABS.y + 2.0, w, CONTROL), &close);
    let mut y = group(&mut s, FIRST, vec![summary(data)]);
    s.fixed = y;
    if data.checkup.checks.is_empty() {
        y = parts::placeholder(&mut s, y, 5);
    } else {
        let (first, top) = (s.items.len(), y);
        for (n, one) in data.checkup.checks.iter().enumerate() {
            if n > 0 {
                hairline(&mut s, y);
            }
            y = row(&mut s, y, one);
        }
        y = backdrop(&mut s, first, top, y);
    }
    s.h = y - CARD_GAP + PAD;
    s
}

#[cfg(test)]
mod tests {
    use super::super::tests::{actions, inside};
    use super::*;

    fn seen(checks: Vec<Check>, running: bool) -> Data {
        Data { checkup: Checkup { running, checks }, ..Default::default() }
    }

    #[test]
    fn only_offers_to_fix_what_can_be_fixed() {
        let good = Check::good("WSL", "Ubuntu");
        let bad = |fix| Check::bad("Codex", "很長的原因".repeat(40), fix);
        let offers = |data: &Data| {
            let s = sheet(data);
            inside(&s);
            actions(&s).contains(&&Action::Install)
        };
        assert!(!offers(&seen(vec![good.clone()], false)) && !offers(&seen(vec![good.clone(), bad(false)], false)));
        assert!(offers(&seen(vec![good.clone(), bad(true)], false)));
        let s = sheet(&seen(vec![bad(true), bad(false), good.clone()], false));
        let says = |wanted: &str| s.items.iter().any(|item| matches!(item, Item::Text { text, .. } if text.contains(wanted)));
        assert!(says("會處理 1 項") && says("可以修好") && says("要處理"), "分得出哪些要自己來");
        // 正在檢查或安裝時不能再按
        assert!(!offers(&seen(vec![bad(true)], true)) && !offers(&seen(Vec::new(), true)));
        assert!(!offers(&Data { setup: Setup::Working, ..seen(vec![bad(true)], false) }));
        assert!(offers(&Data { setup: Setup::Failed("x".into()), ..seen(vec![bad(true)], false) }));
    }
}
