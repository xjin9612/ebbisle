//! 權限詢問的卡片：要做什麼、完整的內容、能按的答案。

use super::*;
use crate::approvals::{Approval, Picks};

const CODE: f32 = 13.0;
const LINE: f32 = 20.0;
const BUTTON: f32 = 36.0;
/// 內嵌底色裡的左右留白。
const WELL: f32 = 12.0;
/// 選項前面的圓點或勾選框。
const TICK: f32 = 16.0;
/// 換行時往回找空白的範圍，超過就直接折斷。
const WORD: usize = 24;
/// 規則用頓號隔開，換行時一條規則盡量不拆開。
const LIST: usize = 36;
/// 標題放不下時，完整的動作最多佔幾行。
const WHAT: usize = 3;
/// 會加上的規則最多佔幾行，其他的用捲的。
const RULES: usize = 2;

/// `lines`：內容最多佔幾行。
pub(super) fn card(s: &mut Scene, (x, y): (f32, f32), (id, one): (&String, &Approval), data: &Data, now: i64, lines: usize) -> f32 {
    let w = s.w - 2.0 * x;
    let title = one.title();
    let whole = text_width(&title, 15.0) + 16.0;
    let title_w = whole.min(w * 0.6);
    s.text(rect(x, y + 12.0, title_w, 24.0), title, 15.0, true, Ink::Text, Align::Left);
    let name = data.sessions.name_of(one);
    let from = if name.is_empty() { span(now - one.at) } else { t!("已等 {span}，{name}", name = name, span = span(now - one.at)) };
    s.text(rect(x + title_w, y + 12.0, w - title_w, 24.0), from, 13.0, false, Ink::Dim, Align::Right);
    let top = y + 44.0;
    if !one.questions.is_empty() {
        return questions(s, (x, top), id, one, data);
    }
    let back = s.items.len();
    let mut y = top + 8.0;
    if whole > title_w {
        // 例如 MCP 工具的名稱；參數裡看不出是哪個工具
        y = code(s, rect(x + WELL, y, w - 2.0 * WELL, 0.0), &format!("{id}/what"), (&one.what, false, Ink::Text), WHAT, &data.touch) + 8.0;
    }
    let mut y = code(s, rect(x + WELL, y, w - 2.0 * WELL, 0.0), id, (&one.text, one.diff, Ink::Text), lines, &data.touch);
    s.items.insert(back, Item::Fill { at: rect(x, top, w, y + 8.0 - top), radius: INNER_ROUND, ink: Ink::Well });
    y += 20.0;
    if one.cut {
        s.text(rect(x, y, w, 20.0), t!("內容太長，要到終端機看完才能允許"), 13.0, false, Ink::Hot, Align::Left);
        y += 32.0;
    } else if let Some(always) = &one.always {
        s.text(rect(x, y, w, 20.0), t!("按「{label}」會加入：", label = always.label), 13.0, false, Ink::Dim, Align::Left);
        y = code(s, rect(x, y + 20.0, w, 0.0), &format!("{id}/rules"), (&always.adds, false, Ink::Dim), RULES, &data.touch) + 12.0;
    }
    if let Some(until) = one.until {
        let wait = t!("{n} 秒內沒有回答，就改在終端機問", n = until - one.at);
        s.text(rect(x, y, w, 20.0), wait, 13.0, false, Ink::Dim, Align::Left);
        y += 32.0;
    }
    answers(s, rect(x, y, w, BUTTON), id, one, data);
    y + BUTTON + 16.0
}

/// 題目和選項；提醒裡放不下的，到工作頁選。
fn questions(s: &mut Scene, (x, top): (f32, f32), id: &String, one: &Approval, data: &Data) -> f32 {
    const OPTION: f32 = 36.0;
    /// 選項左緣到字：留白、圓點或勾選框，和它們之間。
    const INDENT: f32 = 12.0 + TICK + 10.0;
    let w = s.w - 2.0 * x;
    let none = Picks::new();
    let picks = data.touch.picks.get(id).unwrap_or(&none);
    let mut y = top;
    for (q, asked) in one.questions.iter().enumerate() {
        y = code(s, rect(x, y, w, 0.0), &format!("{id}/{q}"), (&asked.question, false, Ink::Text), 4, &data.touch) + 6.0;
        if asked.several {
            s.text(rect(x, y - 4.0, w, 18.0), t!("可以選好幾個"), 13.0, false, Ink::Dim, Align::Left);
            y += 18.0;
        }
        for (n, option) in asked.options.iter().enumerate() {
            let chosen = picks.get(q).is_some_and(|mine| mine.contains(&n));
            let beside = !(option.label.contains('\n') || option.about.contains('\n'))
                && text_width(&option.label, 14.0) + text_width(&option.about, 13.0) + INDENT + 26.0 <= w;
            let wrapped = |text: &str, size| match text {
                text if beside => vec![text.to_string()],
                text => text.split('\n').flat_map(|part| parts::lines(part, size, w - INDENT - 14.0, usize::MAX)).collect(),
            };
            let (labels, abouts) = (wrapped(&option.label, 14.0), wrapped(&option.about, 13.0));
            let at = rect(x, y, w, if beside { OPTION } else { (labels.len() + abouts.len()) as f32 * LINE + 16.0 });
            // 實色只留給「送出」；選中的底色比較亮，說明用淡色會看不清楚
            let soft = if chosen { Ink::Text } else { Ink::Dim };
            s.items.push(Item::Fill { at, radius: INNER_ROUND, ink: if chosen { Ink::Thumb } else { Ink::Button } });
            tick(s, (x + 12.0, y + (OPTION - TICK) / 2.0), asked.several, chosen);
            let left = x + INDENT;
            if beside {
                let used = text_width(&option.label, 14.0) + 12.0;
                s.text(rect(left, y, used, OPTION), &option.label, 14.0, true, Ink::Text, Align::Left);
                s.text(rect(left + used, y, w - INDENT - used - 14.0, OPTION), &option.about, 13.0, false, soft, Align::Right);
            } else {
                // 說明放不下一行就全部寫出來，看不到後半就選會選錯
                let texts = labels.into_iter().map(|line| (line, 14.0, true, Ink::Text)).chain(abouts.into_iter().map(|line| (line, 13.0, false, soft)));
                for (row, (line, size, bold, ink)) in texts.enumerate() {
                    s.text(rect(left, y + 8.0 + row as f32 * LINE, w - INDENT - 14.0, LINE), line, size, bold, ink, Align::Left);
                }
            }
            s.buttons.push((at, Action::Pick(id.clone(), q, n)));
            y += at.h + 6.0;
        }
        y += 18.0;
    }
    answers(s, rect(x, y, w, BUTTON), id, one, data);
    y + BUTTON + 16.0
}

/// 選項前面的記號：只能選一個的是圓的，能選好幾個的是方的。
fn tick(s: &mut Scene, (x, y): (f32, f32), several: bool, chosen: bool) {
    let at = rect(x, y, TICK, TICK);
    match (several, chosen) {
        (false, _) => {
            s.items.push(Item::Ring { at, width: 1.5, part: 1.0, ink: if chosen { Ink::Text } else { Ink::Soft } });
            if chosen {
                s.items.push(Item::Fill { at: rect(x + 4.0, y + 4.0, TICK - 8.0, TICK - 8.0), radius: TICK / 2.0 - 4.0, ink: Ink::Text });
            }
        }
        (true, false) => s.items.push(Item::Fill { at, radius: 4.0, ink: Ink::Off }),
        (true, true) => {
            s.items.push(Item::Fill { at, radius: 4.0, ink: Ink::Primary });
            s.text(at, "✓", 12.0, true, Ink::OnPrimary, Align::Center);
        }
    }
}

/// 按鈕那一列；按過之後改成顯示進度。
fn answers(s: &mut Scene, row: Rect, id: &String, one: &Approval, data: &Data) {
    let Rect { x, y, w, h } = row;
    let wide = |text: &str| text_width(text, 14.0) + 32.0;
    let right = |s: &mut Scene, text: String, action| {
        let each = wide(&text);
        button(s, rect(x + w - each, y, each, h), &(text, Look::Button, action));
    };
    let status = |s: &mut Scene, mark: Option<Mark>, text: String| {
        const SIZE: f32 = 20.0;
        // 一次只畫得出一個圖示；另一張卡片只寫字
        let mark = mark.filter(|_| s.mark.is_none());
        let indent = if mark.is_some() { SIZE + 8.0 } else { 0.0 };
        s.mark = mark.map(|mark| (rect(x, y + (h - SIZE) / 2.0, SIZE, SIZE), mark)).or(s.mark);
        s.text(rect(x + indent, y, w - 100.0 - indent, h), text, 14.0, true, Ink::Text, Align::Left);
    };
    let always = one.always.as_ref().map_or_else(|| t!("永遠允許"), |always| always.label.clone());
    match data.touch.answers.get(id) {
        Some(Stage::Holding(_)) => {
            // 「取消」蓋住剛按的位置，要反悔時不必移動滑鼠
            let covered = (wide(&t!("允許一次")) + 8.0 + wide(&always)).min(w * 0.55);
            button(s, rect(x, y, covered, h), &(t!("取消"), Look::Button, Action::Undo(id.clone())));
            let (left, room) = (x + covered + 16.0, w - covered - 16.0);
            s.text(rect(left, y, room, h - 4.0), t!("{n} 秒後{what}", n = data.touch.hold, what = always), 14.0, true, Ink::Text, Align::Left);
            s.timer = Some((rect(left, y + h - 3.0, room, 3.0), Countdown::Hold));
        }
        Some(Stage::Sending(_)) => status(s, Some(Mark::Busy), t!("送出中")),
        Some(Stage::Done(Choice::Once)) => status(s, Some(Mark::Done), t!("已允許這一次")),
        Some(Stage::Done(Choice::Always)) => status(s, Some(Mark::Done), t!("已允許，規則也送出了")),
        Some(Stage::Done(Choice::Deny)) => status(s, Some(Mark::Done), t!("已拒絕")),
        Some(Stage::Done(Choice::Picked)) => status(s, Some(Mark::Done), t!("已回答")),
        None => {
            let (jump, mut left) = (t!("切過去"), x);
            let jumps = data.sessions.can_jump(&one.session);
            if !one.questions.is_empty() {
                let ready = data.touch.picks.get(id).is_some_and(|picks| one.is_answered(picks));
                if ready {
                    let send = (t!("送出"), Look::Primary, Action::Answer(id.clone(), Choice::Picked));
                    button(s, rect(x, y, wide(&send.0), h), &send);
                } else {
                    s.text(rect(x, y, w - 120.0, h), t!("選好再送出，或到終端機回答"), 13.0, false, Ink::Dim, Align::Left);
                }
                if jumps {
                    right(s, jump, Action::Jump(one.session.clone()));
                }
                return;
            }
            let choices = [
                (!one.cut).then(|| (t!("允許一次"), Look::Primary, Choice::Once)),
                one.always.as_ref().filter(|_| !one.cut).map(|_| (always.clone(), Look::Button, Choice::Always)),
                Some((t!("拒絕"), Look::Button, Choice::Deny)),
            ];
            // 一次只有一張在倒數；按鈕留在原位但不能按，旁邊的才不會移到滑鼠底下
            let holding = data.touch.answers.values().any(|stage| matches!(stage, Stage::Holding(_)));
            // 放不下時一起縮窄，按鈕不可以疊在一起
            let choices: Vec<_> = choices.into_iter().flatten().collect();
            let room = w - 8.0 * choices.len() as f32 - if jumps { wide(&jump) } else { 0.0 };
            let shrink = (room / choices.iter().map(|(text, ..)| wide(text)).sum::<f32>()).min(1.0);
            for (text, look, choice) in choices {
                let each = wide(&text) * shrink;
                if holding && choice == Choice::Always {
                    s.text(rect(left, y, each, h), text, 14.0, false, Ink::Dim, Align::Center);
                } else {
                    button(s, rect(left, y, each, h), &(text, look, Action::Answer(id.clone(), choice)));
                }
                left += each + 8.0;
            }
            if jumps {
                right(s, jump, Action::Jump(one.session.clone()));
            }
        }
    }
}

/// 等寬字的內容，超過 `most` 行就能捲動，右邊有捲軸，下面註明還有幾行。
fn code(s: &mut Scene, at: Rect, name: &str, (text, diff, ink): (&str, bool, Ink), most: usize, touch: &Touch) -> f32 {
    let Rect { x, y: top, w, .. } = at;
    let all = wrap(text, diff, ink, w - 4.0);
    let last = all.len().saturating_sub(most);
    let first = touch.scrolled.get(name).copied().unwrap_or(0).min(last);
    let mut y = top;
    for (line, ink) in all.iter().skip(first).take(most) {
        s.items.push(Item::Code { at: rect(x, y, w, LINE), text: line.clone(), size: CODE, ink: *ink });
        y += LINE;
    }
    if last == 0 {
        return y;
    }
    let (track, part) = (rect(x + w + 1.0, top, 3.0, y - top), most as f32 / all.len() as f32);
    let thumb = (track.h * part).max(12.0);
    let at = track.y + (track.h - thumb) * first as f32 / last as f32;
    s.items.push(Item::Fill { at: track, radius: 1.5, ink: Ink::Track });
    s.items.push(Item::Fill { at: rect(track.x, at, track.w, thumb), radius: 1.5, ink: Ink::Soft });
    let (more, ink) = if first < last { (t!("往下捲，還有 {n} 行", n = last - first), Ink::Hot) } else { (t!("已經到底了"), Ink::Dim) };
    if first < last {
        // 墊底色，才不會看成內容的一行
        s.items.push(Item::Fill { at: rect(x - 6.0, y + 2.0, text_width(&more, 13.0) + 12.0, 20.0), radius: 4.0, ink: Ink::HotSoft });
    }
    s.text(rect(x, y + 2.0, w, 20.0), more, 13.0, false, ink, Align::Left);
    y += 24.0;
    s.scrolls.push((rect(x, top, w, y - top), name.into(), last));
    y
}

/// 依 Consolas 的字寬換行；`diff` 時新增和刪除的行各有顏色，折下來的部分也是。
fn wrap(text: &str, diff: bool, ink: Ink, width: f32) -> Vec<(String, Ink)> {
    let mut lines = Vec::new();
    for (n, paragraph) in text.lines().enumerate() {
        // 第一行是檔名
        let ink = match paragraph.as_bytes().first() {
            Some(b'+') if diff && n > 0 => Ink::Added,
            Some(b'-') if diff && n > 0 => Ink::Removed,
            _ => ink,
        };
        let (mut line, mut used) = (String::new(), 0.0);
        for c in paragraph.chars() {
            let w = CODE * em(c);
            // 留到下一行的那段再加上很寬的字，可能還是放不下
            while used + w > width && !line.is_empty() {
                // 盡量在空白後面換行；空白留在行尾，內容一字不少
                let after = |mark: char, within| line.char_indices().rev().take(within).find(|(_, c)| *c == mark).map(|(at, c)| at + c.len_utf8());
                let cut = after('、', LIST).or(after(' ', WORD)).unwrap_or(line.len());
                let rest = line.split_off(cut);
                lines.push((std::mem::replace(&mut line, rest), ink));
                used = line.chars().map(|c| CODE * em(c)).sum();
            }
            line.push(c);
            used += w;
        }
        lines.push((line, ink));
    }
    lines
}

/// 一個字最寬可能佔幾個字高。寧可多估：估少了行尾會被截掉，看不到就按了允許。
fn em(c: char) -> f32 {
    match c {
        ' '..='~' => 0.55,
        // 漢字、假名、諺文、全形標點
        '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}' => 1.1,
        '\u{a0}'..='\u{52f}' => 1.2,
        // 表情符號
        '\u{1f000}'..='\u{1faff}' => 2.1,
        '\u{fb50}'..='\u{fdff}' | '\u{10000}'.. => 14.0,
        _ => 3.0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{actions, inside};
    use super::*;
    use crate::sessions::tests::asking;
    use crate::usage::tests::{CLOCK, NOW};

    fn code(s: &Scene) -> String {
        s.items.iter().filter_map(|i| if let Item::Code { text, .. } = i { Some(text.as_str()) } else { None }).collect()
    }

    fn ask(text: &str) -> Data {
        Data { sessions: asking(NOW, text), ..Default::default() }
    }

    /// 提醒和工作頁各畫一次。
    fn show(data: &Data) -> (Scene, Scene) {
        let alert = data.sessions.alerts(&Sessions::default(), Default::default(), NOW).remove(0);
        let both = (toast(&alert, data, NOW, f32::MAX), panel(Page::Work, data, &CLOCK, f32::MAX));
        inside(&both.0);
        inside(&both.1);
        both
    }

    fn says(s: &Scene, words: &str) -> bool {
        s.items.iter().any(|i| matches!(i, Item::Text { text, .. } if text.contains(words)))
    }

    /// 兩題：第一題只能選一個，第二題可以選好幾個。
    fn asked(options: usize) -> Data {
        let mut data = ask("");
        let one = data.sessions.approvals.requests.get_mut("r1").unwrap();
        let option = |n| crate::approvals::Answer { label: format!("選項 {n} {}", "很長".repeat(n * 9)), about: "說明".repeat(n * 9) };
        let question = |several| crate::approvals::Question { question: "要用哪一個？".repeat(20), options: (0..options).map(option).collect(), several };
        (one.always, one.questions) = (None, vec![question(false), question(true)]);
        data
    }

    #[test]
    fn answers_can_be_picked_here() {
        let mut data = asked(4);
        let send = Action::Answer("r1".into(), Choice::Picked);
        let (short, work) = show(&data);
        for s in [&short, &work] {
            assert_eq!(actions(s).iter().filter(|a| matches!(a, Action::Pick(..))).count(), 8);
            assert!(!actions(s).contains(&&send) && says(s, "選好再送出") && says(s, "可以選好幾個"));
            assert!(!actions(s).iter().any(|a| matches!(a, Action::Answer(..))), "還沒選就沒有能送的");
        }
        let one = data.sessions.approvals.requests["r1"].clone();
        let picks = data.touch.picks.entry("r1".into()).or_default();
        for (q, n) in [(0, 1), (0, 3), (1, 0), (1, 2), (1, 0), (9, 9)] {
            one.pick(picks, q, n);
        }
        assert_eq!(*picks, [vec![3], vec![2]]);
        let (ready, _) = show(&data);
        assert!(actions(&ready).contains(&&send) && ready.h == short.h, "選了之後高度不變");
        one.pick(data.touch.picks.get_mut("r1").unwrap(), 1, 2);
        assert!(!actions(&show(&data).0).contains(&&send));
        let (many, work) = show(&asked(5));
        assert!(many.h < 100.0 && actions(&many).contains(&&Action::Open(Page::Work)) && actions(&work).iter().any(|a| matches!(a, Action::Pick(..))));
    }

    #[test]
    fn the_whole_name_of_a_tool_can_be_read() {
        let mut data = ask("{}");
        let one = data.sessions.approvals.requests.get_mut("r1").unwrap();
        (one.what, one.always) = ("使用 mcp__claude_ai_Gmail__send_message".into(), None);
        let (short, work) = show(&data);
        for s in [&short, &work] {
            assert_eq!(code(s), "使用 mcp__claude_ai_Gmail__send_message{}");
        }
    }

    #[test]
    fn the_whole_description_of_an_option_can_be_read() {
        let about = "Rebuild the table in place and keep the old rows; slower, but nothing is lost if it fails halfway";
        let mut data = asked(2);
        for one in &mut data.sessions.approvals.requests.get_mut("r1").unwrap().questions {
            one.options[1] = crate::approvals::Answer { label: "In place".into(), about: about.into() };
            one.options[0] = crate::approvals::Answer { label: "A".into(), about: "B".into() };
        }
        let (short, work) = show(&data);
        for s in [&short, &work] {
            let words: Vec<_> = s.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.as_str()) } else { None }).collect();
            assert!(words.join(" ").contains(about), "{words:?}");
            let picks: Vec<_> = s.buttons.iter().filter(|(_, a)| matches!(a, Action::Pick(..))).map(|(at, _)| at.h).collect();
            assert!(picks[0] < picks[1] && picks[1] < 100.0, "{picks:?}");
        }
        data.sessions.approvals.requests.get_mut("r1").unwrap().questions[0].options[0].about = "B\nC".into();
        let lines = panel(Page::Work, &data, &CLOCK, f32::MAX).items;
        assert!(lines.iter().all(|i| !matches!(i, Item::Text { text, .. } if text.contains('\n'))), "一行的高度放不下兩行");
        let long = "說明".repeat(500) + "尾句\n\n甲\n乙\n最後";
        data.sessions.approvals.requests.get_mut("r1").unwrap().questions[0].options[1].about = long.clone();
        let whole = panel(Page::Work, &data, &CLOCK, f32::MAX);
        let text: String = whole.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.as_str()) } else { None }).collect();
        assert!(text.contains(&long.replace('\n', "")));
        // 螢幕矮也按得到
        let pick = Action::Pick("r1".into(), 0, 1);
        let found = (0..80).any(|n| {
            data.touch.page = n as f32 * 24.0;
            actions(&panel(Page::Work, &data, &CLOCK, 400.0)).contains(&&pick)
        });
        assert!(found);
    }

    #[test]
    fn an_alert_taller_than_the_screen_sends_you_to_the_work_page() {
        let mut data = asked(2);
        let one = &mut data.sessions.approvals.requests.get_mut("r1").unwrap().questions;
        one.extend(one.clone());
        let alert = data.sessions.alerts(&Sessions::default(), Default::default(), NOW).remove(0);
        let whole = toast(&alert, &data, NOW, f32::MAX).h;
        assert!(whole > 617.0);
        assert_eq!(toast(&alert, &data, NOW, whole).h, whole);
        let small = toast(&alert, &data, NOW, whole - 1.0);
        assert!(small.h < 100.0 && actions(&small).contains(&&Action::Open(Page::Work)));
    }

    #[test]
    fn codex_does_not_wait_forever() {
        let mut data = Data { sessions: crate::sessions::tests::asking(NOW, "make x"), ..Default::default() };
        let one = data.sessions.approvals.requests.get_mut("r1").unwrap();
        (one.until, one.always) = (Some(one.at + 20), None);
        let s = panel(Page::Work, &data, &CLOCK, f32::MAX);
        inside(&s);
        assert!(s.items.iter().any(|item| matches!(item, Item::Text { text, .. } if text.starts_with("20 秒內"))));
        assert_eq!([14, 15].map(|later| data.sessions.approvals.listed(NOW + later).len()), [1, 0]);
    }

    #[test]
    fn notices_when_another_answer_takes_the_place() {
        let mut data = ask("make x");
        let mut other = data.sessions.approvals.requests["r1"].clone();
        (other.at, other.text) = (NOW, "rm -rf build".into());
        data.sessions.approvals.requests.get_mut("r1").unwrap().until = Some(NOW + 15);
        data.sessions.approvals.requests.insert("r2".into(), other);
        let page = |data: &Data, later| panel(Page::Work, data, &Clock { now: NOW + later, ..CLOCK }, f32::MAX);
        let before = page(&data, 14);
        assert!(!page(&data, 14).moves_answers(&before));
        assert!(page(&data, 15).moves_answers(&before), "第一個到期了，第二個移上來");
        let mut data = asked(2);
        let before = page(&data, 0);
        *data.touch.picks.entry("r1".into()).or_default() = vec![vec![0], vec![1]];
        let after = page(&data, 0);
        assert!(after.buttons.iter().any(|(_, a)| *a == Action::Answer("r1".into(), Choice::Picked)) && !after.moves_answers(&before));
    }

    #[test]
    fn offers_each_answer() {
        let answer = |choice| Action::Answer("r1".into(), choice);
        let (short, work) = show(&ask("make x"));
        let expected = [&answer(Choice::Once), &answer(Choice::Always), &answer(Choice::Deny), &Action::Jump("claude:1".into())];
        assert_eq!(actions(&short)[..4], expected);
        assert_eq!(actions(&work)[PAGES.len()..], expected, "同一個工作不會再列一次");
        assert_eq!(code(&short), "make xBash(make x)（存到這個專案，只給你用）");
        assert!(short.scrolls.is_empty() && short.timer.is_some_and(|(_, what)| what == Countdown::Toast) && work.timer.is_none());
    }

    #[test]
    fn what_cannot_be_read_cannot_be_allowed() {
        let mut data = ask("make x");
        data.sessions.approvals.requests.get_mut("r1").unwrap().cut = true;
        let (toast, work) = show(&data);
        for s in [toast, work] {
            let offered = |choice| actions(&s).contains(&&Action::Answer("r1".into(), choice));
            assert!(!offered(Choice::Once) && !offered(Choice::Always) && offered(Choice::Deny));
            assert!(says(&s, "到終端機") && actions(&s).contains(&&Action::Jump("claude:1".into())));
        }
    }

    #[test]
    fn everything_can_be_read_by_scrolling() {
        let long: String = (0..40).map(|n| format!("<{n}>\n")).collect();
        let mut data = ask(&long);
        let (first, _) = show(&data);
        let (_, name, last) = first.scrolls[0].clone();
        assert!(code(&first).contains("<9>") && !code(&first).contains("<10>") && says(&first, "還有 30 行"));
        data.touch.scrolled.insert(name, last + 5);
        let (end, _) = show(&data);
        assert!(code(&end).contains("<39>") && says(&end, "已經到底了"));
    }

    #[test]
    fn a_command_can_be_scrolled_on_a_very_short_screen() {
        let mut data = ask(&(0..40).map(|n| format!("<{n}>\n")).collect::<String>());
        let mut reached = 0;
        for page in (0..).map(|n| n as f32 * 72.0) {
            data.touch.page = page;
            let s = panel(Page::Work, &data, &CLOCK, 376.0);
            inside(&s);
            reached += s.scrolls.iter().filter(|(at, name, _)| name == "r1" && at.h >= 20.0).count();
            if page >= s.overflow {
                break;
            }
        }
        assert!(reached > 0);
    }

    #[test]
    fn an_answer_can_be_taken_back_until_it_is_sent() {
        let mut data = ask("make x");
        data.touch.hold = 3;
        let pressed = show(&data);
        let place = |s: &Scene, action: &Action| s.buttons.iter().find(|(_, a)| a == action).unwrap().0;
        let mut stage = |stage| {
            data.touch.answers.insert("r1".into(), stage);
            show(&data)
        };
        let (held, work) = stage(Stage::Holding(Choice::Always));
        assert!(says(&held, "3 秒後永遠允許") && [&held, &work].iter().all(|s| s.timer.unwrap().1 == Countdown::Hold));
        assert_eq!(actions(&held), [&Action::Undo("r1".into()), &Action::Dismiss]);
        for (before, now) in [(&pressed.0, &held), (&pressed.1, &work)] {
            let (was, undo) = (place(before, &Action::Answer("r1".into(), Choice::Always)), place(now, &Action::Undo("r1".into())));
            assert!(undo.contains(was.x + 1.0, was.y + 1.0) && undo.contains(was.x + was.w - 1.0, was.y + was.h - 1.0), "滑鼠不動就能取消");
        }
        for (after, words) in [(Stage::Sending(Choice::Once), "送出中"), (Stage::Done(Choice::Deny), "已拒絕")] {
            let (s, _) = stage(after);
            assert!(says(&s, words) && actions(&s) == [&Action::Dismiss] && s.h == held.h, "高度不變，畫面才不會跳");
        }
    }

    #[test]
    fn only_send_is_solid() {
        let mut data = ask("x");
        let question = |several| crate::approvals::Question {
            question: "哪一個？".into(),
            options: (0..3).map(|n| crate::approvals::Answer { label: format!("{n}"), about: String::new() }).collect(),
            several,
        };
        data.sessions.approvals.requests.get_mut("r1").unwrap().questions = vec![question(false), question(true)];
        data.touch.picks.insert("r1".into(), vec![vec![1], vec![0, 2]]);
        let page = panel(Page::Work, &data, &CLOCK, f32::MAX);
        inside(&page);
        let solid: Vec<_> = page.items.iter().filter_map(|i| if let Item::Fill { at, ink: Ink::Primary, .. } = i { Some(*at) } else { None }).collect();
        assert_eq!(solid.iter().filter(|at| at.w > TICK).count(), 1, "選中的項目不能和「送出」一樣");
        assert_eq!(solid.iter().filter(|at| at.w == TICK).count(), 2, "能選好幾個的打勾");
        assert_eq!(page.items.iter().filter(|i| matches!(i, Item::Ring { at, .. } if at.w == TICK)).count(), 3, "只能選一個的是圓的");
    }

    #[test]
    fn only_one_lasting_answer_counts_down_at_a_time() {
        let mut data = ask("make x");
        let other = data.sessions.approvals.requests["r1"].clone();
        data.sessions.approvals.requests.insert("r2".into(), other);
        let places = |data: &Data| {
            let page = panel(Page::Work, data, &CLOCK, f32::MAX);
            inside(&page);
            [Choice::Once, Choice::Always, Choice::Deny]
                .map(|choice| page.buttons.iter().find(|(_, a)| *a == Action::Answer("r2".into(), choice)).map(|(at, _)| *at))
        };
        let [once, always, deny] = places(&data);
        assert!(always.is_some());
        data.touch.answers.insert("r1".into(), Stage::Holding(Choice::Always));
        assert_eq!(places(&data), [once, None, deny], "其他按鈕不能換位置");
        data.touch.answers.insert("r1".into(), Stage::Sending(Choice::Always));
        assert_eq!(places(&data), [once, always, deny]);
    }

    #[test]
    fn changes_are_coloured_even_when_a_line_is_folded() {
        let lines = wrap(&format!("-a.py\n  x\n-{}\n+y", "x".repeat(90)), true, Ink::Text, 472.0);
        let inks: Vec<_> = lines.iter().map(|(_, ink)| *ink).collect();
        assert_eq!(inks, [Ink::Text, Ink::Text, Ink::Removed, Ink::Removed, Ink::Added]);
        assert!(wrap("a\n- x", false, Ink::Text, 472.0).iter().all(|(_, ink)| *ink == Ink::Text));
    }

    #[test]
    fn wide_characters_do_not_push_the_end_out_of_sight() {
        // Segoe UI Emoji 每個 1.373 em
        let real = |line: &str| line.chars().map(|c| if c.is_ascii() { 0.55 } else { 1.373 }).sum::<f32>() * CODE;
        let lines = wrap(&format!("echo {} done; rm -rf ~/x", "😀".repeat(20)), false, Ink::Text, 472.0);
        assert!(lines.len() > 1 && lines.iter().all(|(line, _)| real(line) < 476.0));
        assert_eq!(wrap("𒐫𒐫𒐫", false, Ink::Text, 472.0).len(), 2, "特別寬的字一行放不下三個");
        let whole = format!("、{}😀", "中".repeat(30));
        let lines = wrap(&whole, false, Ink::Text, 448.0);
        assert!(lines.iter().all(|(line, _)| line.chars().map(|c| CODE * em(c)).sum::<f32>() <= 448.0), "{lines:?}");
        assert_eq!(lines.into_iter().map(|(line, _)| line).collect::<String>(), whole);
    }

    #[test]
    fn many_approvals_fit() {
        let mut data = ask(&"x".repeat(9000));
        let one = data.sessions.approvals.requests["r1"].clone();
        for n in 2..9 {
            data.sessions.approvals.requests.insert(format!("r{n}"), one.clone());
        }
        inside(&panel(Page::Work, &data, &CLOCK, f32::MAX));
        let page = panel(Page::Work, &data, &CLOCK, 900.0);
        inside(&page);
        let answers = actions(&page).into_iter().filter(|a| matches!(a, Action::Answer(..))).count();
        assert!(page.h <= 900.0 && answers >= 6, "兩張卡片的按鈕不必捲動就按得到");
    }
}
