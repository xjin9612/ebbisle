//! 互動的動態：每個動作動多少、多久，和動到一半的樣子。每一項的意思和調法見 docs/motion.md。

use crate::scene::{Ink, Item, Rect, Scene};
use serde::{Deserialize, Serialize};

/// 各個動作的毫秒數，實際的時間再除以 `speed`。
pub const OPEN: i64 = 300;
pub const CLOSE: i64 = 220;
pub const MOVE: i64 = 240;
pub const FADE: i64 = 180;
pub const ENTER: i64 = 200;
pub const PRESS: i64 = 80;
pub const RELEASE: i64 = 220;
pub const SHAKE: i64 = 300;
/// 換內容時，舊的要比新的早消失，才不會疊成一團。
pub const LEAVE: i64 = 90;
/// 依序出現時，最後一張最多晚這麼久。
const LAST_CARD: f32 = 100.0;
/// 按鈕和開關只動幾像素，照比例彈會看不出來。
const SMALL: f32 = 4.0;

/// 每一項填 0 就是不要那個效果。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    /// 速度的倍數；0 是所有動作都直接到位。
    pub speed: f32,
    /// 展開時超過多少再彈回來，單位是百分比。
    pub bounce: f32,
    /// 按下按鈕時縮窄多少像素。
    pub press: f32,
    /// 分頁和分段選擇滑動時拉長的程度。
    pub stretch: f32,
    /// 換頁時內容從旁邊多少像素的地方滑進來。
    pub slide: f32,
    /// 展開時，每張卡片比上一張晚多少毫秒出現。
    pub stagger: f32,
    /// 進度條從上次看到的位置走到現在，要幾毫秒。
    pub grow: f32,
    /// 滑過的底色移到下一個按鈕要幾毫秒。
    pub glide: f32,
    /// 查詢失敗時左右晃多少像素。
    pub shake: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self { speed: 1.0, bounce: 3.0, press: 4.0, stretch: 0.6, slide: 16.0, stagger: 25.0, grow: 400.0, glide: 120.0, shake: 4.0 }
    }
}

/// 設定頁上能直接選的。
pub const PRESETS: [(&str, Motion); 4] = [
    (mark!("關"), Motion::OFF),
    (mark!("安靜"), Motion { speed: 1.4, bounce: 0.0, press: 2.0, stretch: 0.0, slide: 0.0, stagger: 0.0, grow: 0.0, glide: 0.0, shake: 0.0 }),
    (mark!("標準"), Motion { speed: 1.0, bounce: 3.0, press: 4.0, stretch: 0.6, slide: 16.0, stagger: 25.0, grow: 400.0, glide: 120.0, shake: 4.0 }),
    (mark!("活潑"), Motion { speed: 0.9, bounce: 8.0, press: 6.0, stretch: 1.0, slide: 28.0, stagger: 40.0, grow: 550.0, glide: 160.0, shake: 6.0 }),
];

impl Motion {
    pub const OFF: Self = Self { speed: 0.0, bounce: 0.0, press: 0.0, stretch: 0.0, slide: 0.0, stagger: 0.0, grow: 0.0, glide: 0.0, shake: 0.0 };

    /// 使用者填的數字收進合理的範圍；太大會慢到沒辦法用。
    pub fn sane(self) -> Self {
        let within = |value: f32, most: f32| if value.is_finite() { value.clamp(0.0, most) } else { 0.0 };
        if within(self.speed, 4.0) == 0.0 {
            return Self::OFF;
        }
        Self {
            speed: self.speed.clamp(0.25, 4.0),
            bounce: within(self.bounce, 15.0),
            press: within(self.press, 12.0),
            stretch: within(self.stretch, 2.0),
            slide: within(self.slide, 80.0),
            stagger: within(self.stagger, 100.0),
            grow: within(self.grow, 1500.0),
            glide: within(self.glide, 500.0),
            shake: within(self.shake, 12.0),
        }
    }

    pub fn is_on(&self) -> bool {
        self.speed > 0.0
    }

    /// 至少 1 毫秒：合成器的動畫不能是 0。
    pub fn ms(&self, base: i64) -> i64 {
        if self.is_on() { ((base as f32 / self.speed) as i64).max(1) } else { 1 }
    }

    /// 小東西彈的幅度，單位是百分比。
    fn small(&self) -> f32 {
        (self.bounce * SMALL).min(25.0)
    }

    /// 第幾張卡片要晚多久出現；一共 `count` 張。
    pub fn delay(&self, n: usize, count: usize) -> i64 {
        let each = self.stagger.min(LAST_CARD.max(self.stagger) / count.max(1) as f32);
        self.ms((each * n as f32) as i64)
    }

    fn part(&self, elapsed: f32, base: i64) -> f32 {
        if self.is_on() { (elapsed / self.ms(base) as f32).clamp(0.0, 1.0) } else { 1.0 }
    }
}

/// 起步快、越接近越慢。
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

/// 從 0 到 1，中途超過 `over` 百分比再回來。
pub fn spring(t: f32, over: f32) -> f32 {
    use std::f32::consts::PI;
    if over <= 0.0 || t <= 0.0 || t >= 1.0 {
        return ease(t);
    }
    let log = (over / 100.0).ln();
    let damping = -log / (PI * PI + log * log).sqrt();
    // 到終點時只差不到 0.5%
    let decay = 5.3;
    let swing = decay / damping * (1.0 - damping * damping).sqrt();
    1.0 - (-decay * t).exp() * ((swing * t).cos() + decay / swing * (swing * t).sin())
}

/// 滑動時前緣和後緣各走了多少；前緣快一點，看起來就拉長了。
pub fn edges(t: f32, stretch: f32) -> (f32, f32) {
    (ease(t * (1.0 + stretch)), ease(t))
}

fn mix(from: f32, to: f32, part: f32) -> f32 {
    from + (to - from) * part
}

fn slide(from: Rect, to: Rect, part: f32) -> Rect {
    Rect { x: mix(from.x, to.x, part), y: mix(from.y, to.y, part), w: mix(from.w, to.w, part), h: mix(from.h, to.h, part) }
}

fn is_thumb(item: &Item) -> bool {
    matches!(item, Item::Fill { ink: Ink::Thumb, .. })
}

/// 畫的是同一樣東西，只是可能換了位置。
fn same(a: &Item, b: &Item) -> bool {
    match (a, b) {
        (Item::Text { text, size, bold, .. }, Item::Text { text: other, size: s, bold: b, .. }) => text == other && size == s && bold == b,
        (Item::Fill { ink, .. }, Item::Fill { ink: other, .. }) => ink == other,
        // 指令的每一行都在固定的位置，捲動時直接換字
        (Item::Code { .. }, _) => false,
        _ => alike(a, b),
    }
}

fn alike(a: &Item, b: &Item) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

fn close(a: Rect, b: Rect) -> bool {
    (a.x - b.x).abs() < 0.5 && (a.y - b.y).abs() < 0.5
}

/// 一起移動的一組：卡片裡的一列、卡片的底色，或不在卡片裡的全部。
struct Group<'a> {
    kind: Kind,
    /// 名稱，用來認出是同一組。
    name: &'a str,
    x: f32,
    y: f32,
    items: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Outside,
    Card,
    /// 第幾張卡片的一列。
    Row(usize),
}

impl Kind {
    fn fits(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// 卡片裡用分隔線隔開的是不同列。
fn groups(scene: &Scene) -> Vec<Group<'_>> {
    let mut found = vec![Group { kind: Kind::Outside, name: "", x: 0.0, y: 0.0, items: Vec::new() }];
    let mut free: Vec<usize> = (0..scene.items.len()).collect();
    for n in 0..scene.items.len() {
        let Item::Fill { at, ink: Ink::Card, .. } = &scene.items[n] else { continue };
        let card = Lift { at: *at, scale: 1.0, dx: 0.0 };
        let inside: Vec<usize> = free.extract_if(.., |i| card.holds(scene.items[*i].at())).filter(|i| *i != n).collect();
        let place = found.len();
        found.push(Group { kind: Kind::Card, name: "", x: at.x, y: at.y, items: vec![n] });
        let mut tops = vec![at.y];
        tops.extend(inside.iter().filter_map(|i| if let Item::Fill { at, ink: Ink::Hair, .. } = &scene.items[*i] { Some(at.y) } else { None }));
        for (row, top) in tops.iter().enumerate() {
            let end = tops.get(row + 1).copied().unwrap_or(f32::MAX);
            let items: Vec<usize> = inside.iter().copied().filter(|i| (*top..end).contains(&scene.items[*i].at().y)).collect();
            // 名稱在最左上；標籤和百分比在右邊，好幾列都一樣
            let texts = items.iter().filter_map(|i| if let Item::Text { at, text, .. } = &scene.items[*i] { Some((at, text.as_str())) } else { None });
            let first = texts.min_by(|(a, _), (b, _)| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
            let name = first.map_or("", |(_, text)| text);
            found.push(Group { kind: Kind::Row(place), name, x: at.x, y: *top, items });
        }
        found[place].name = found[place + 1].name;
    }
    found[0].items = free;
    found
}

/// 新的每一組是從舊的哪一組來的。
fn sources(old: &[Group], new: &[Group]) -> Vec<Option<usize>> {
    let mut used = vec![false; old.len()];
    let mut sources: Vec<Option<usize>> = Vec::new();
    for group in new {
        let found = (0..old.len()).find(|n| !used[*n] && old[*n].kind.fits(group.kind) && old[*n].name == group.name);
        sources.push(found);
        if let Some(found) = found {
            used[found] = true;
        }
    }
    // 第一列換人的卡片，看裡面其他列原本在哪一張
    for n in 0..new.len() {
        if new[n].kind != Kind::Card || sources[n].is_some() {
            continue;
        }
        let homes = (0..new.len()).filter(|row| new[*row].kind == Kind::Row(n)).filter_map(|row| match old[sources[row]?].kind {
            Kind::Row(card) => Some(card),
            _ => None,
        });
        if let Some(card) = homes.into_iter().find(|card| !used[*card]) {
            sources[n] = Some(card);
            used[card] = true;
        }
    }
    sources
}

/// 新的每一樣東西，各是從舊的哪一樣來的。
fn origins(from: &Scene, to: &Scene) -> Vec<Option<usize>> {
    let (old, new) = (groups(from), groups(to));
    let mut origins = vec![None; to.items.len()];
    for (group, source) in new.iter().zip(sources(&old, &new)) {
        let Some(source) = source.map(|n| &old[n]) else { continue };
        let inside = |at: Rect, group: &Group| Rect { x: at.x - group.x, y: at.y - group.y, ..at };
        let mut left = source.items.clone();
        // 先認原位沒變的，再認換了位置的，最後才是原位換了內容的
        type Test = fn(&Item, &Item, bool) -> bool;
        let tests: [Test; 3] = [|a, b, here| here && same(a, b), |a, b, _| same(a, b), |a, b, here| here && alike(a, b)];
        for test in tests {
            for n in &group.items {
                if origins[*n].is_some() {
                    continue;
                }
                let item = &to.items[*n];
                let found = left.iter().position(|o| {
                    let old = &from.items[*o];
                    test(old, item, close(inside(old.at(), source), inside(item.at(), group)))
                });
                origins[*n] = found.map(|n| left.remove(n));
            }
        }
    }
    origins
}

/// 變化的起點：新畫面的每一樣東西原本在哪、有多清楚。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    /// 和新畫面的 `items` 一一對應。
    items: Vec<(Item, f32)>,
    /// 新畫面沒有的，正在消失。
    gone: Vec<(Item, f32)>,
    /// 舊的比新的高多少；多留這些地方，正在消失的才不會被切掉。
    room: f32,
    /// 進度條等內容出現了才開始動。
    enters: bool,
}

/// 同一頁的內容變了：認得的滑到新位置，新的淡入，沒了的淡出。
pub fn change(from: &Scene, to: &Scene) -> Start {
    // 螢幕放不下、要捲動的頁面，內容跟著滾輪走，不另外滑
    let scrolls = from.clip.is_some() || to.clip.is_some();
    // 小島置中，變寬時舊的內容在畫面上的位置沒有變
    let dx = (to.w - from.w) / 2.0;
    let clear = |n: usize| from.alphas.get(n).copied().unwrap_or(1.0);
    let placed = |n: usize| {
        let mut item = from.items[n].clone();
        item.at_mut().x += dx;
        (item, clear(n))
    };
    let origins = origins(from, to);
    let start = |(item, origin): (&Item, &Option<usize>)| match origin {
        Some(n) if !scrolls || from.items[*n].at() == item.at() => placed(*n),
        _ if scrolls => (item.clone(), 1.0),
        _ => (item.clone(), 0.0),
    };
    let items = to.items.iter().zip(&origins).map(start).collect();
    let gone = (0..from.items.len()).filter(|n| !scrolls && !origins.contains(&Some(*n))).map(placed).collect();
    Start { items, gone, room: (from.h - to.h).max(0.0), enters: false }
}

/// 換到另一頁或剛展開：分組的底色從原來的位置滑過來，進度條從 `seen`（上次看到的樣子）開始，沒看過就從 0。
pub fn enter(shown: Option<&Scene>, seen: Option<&Scene>, to: &Scene) -> Start {
    let origins = seen.map(|seen| origins(seen, to));
    let part_seen = |n: usize| match (seen, origins.as_ref()?[n]) {
        (Some(seen), Some(old)) => {
            if let Item::Bar { part, .. } = &seen.items[old] {
                Some(*part)
            } else {
                None
            }
        }
        _ => None,
    };
    let thumb = shown.and_then(|old| old.items.iter().find(|item| is_thumb(item) && item.at().y < old.fixed));
    let start = |(n, item): (usize, &Item)| match item {
        Item::Bar { at, ink, .. } => Item::Bar { at: *at, part: part_seen(n).unwrap_or(0.0), ink: *ink },
        new if is_thumb(new) && new.at().y < to.fixed => thumb.unwrap_or(new).clone(),
        new => new.clone(),
    };
    Start { items: to.items.iter().enumerate().map(|one| (start(one), 1.0)).collect(), enters: true, ..Default::default() }
}

impl Start {
    /// 和 `to` 一樣，不需要動。
    pub fn is_still(&self, to: &Scene) -> bool {
        // 原位換字不算動
        let moves = |((old, clear), new): (&(Item, f32), &Item)| {
            *clear < 1.0
                || old.at() != new.at()
                || match (old, new) {
                    (Item::Switch { on, .. }, Item::Switch { on: new, .. }) => on != new,
                    (Item::Bar { part, .. }, Item::Bar { part: new, .. }) | (Item::Ring { part, .. }, Item::Ring { part: new, .. }) => part != new,
                    _ => false,
                }
        };
        self.gone.is_empty() && !self.items.iter().zip(&to.items).any(moves)
    }

    /// 過了 `elapsed` 毫秒的樣子。
    pub fn between(&self, to: &Scene, elapsed: f32, motion: &Motion) -> Scene {
        let mut now = to.clone();
        let time = motion.part(elapsed, MOVE);
        let part = ease(time);
        let (lead, trail) = edges(time, motion.stretch);
        let wait = if self.enters { motion.ms(ENTER) as f32 } else { 0.0 };
        let grown = ease(motion.part((elapsed - wait).max(0.0), motion.grow as i64));
        for (item, (old, _)) in now.items.iter_mut().zip(&self.items) {
            let (from, to) = (old.at(), item.at());
            let at = if is_thumb(item) {
                let (left, right) = if to.x >= from.x { (trail, lead) } else { (lead, trail) };
                let x = mix(from.x, to.x, left);
                Rect { x, w: mix(from.x + from.w, to.x + to.w, right) - x, ..slide(from, to, part) }
            } else {
                slide(from, to, part)
            };
            *item.at_mut() = at;
            match (item, old) {
                (Item::Switch { on, .. }, Item::Switch { on: old, .. }) => *on = mix(*old, *on, spring(time, motion.small())),
                (Item::Bar { part, .. }, Item::Bar { part: old, .. }) => *part = mix(*old, *part, grown),
                (Item::Ring { part, .. }, Item::Ring { part: old, .. }) => *part = mix(*old, *part, grown),
                _ => {}
            }
        }
        if !self.gone.is_empty() || self.items.iter().any(|(_, clear)| *clear < 1.0) {
            // 等別的讓出位置才出現，字才不會疊在一起
            let appears = ease((time * 1.6 - 0.6).max(0.0));
            now.alphas = self.items.iter().map(|(_, clear)| mix(*clear, 1.0, appears)).collect();
            let fading = 1.0 - motion.part(elapsed, LEAVE);
            for (item, clear) in self.gone.iter().filter(|_| fading > 0.0) {
                now.items.push(item.clone());
                now.alphas.push(clear * fading);
            }
        }
        now.room = self.room;
        now
    }

    /// 要多久才會停。
    pub fn settle(&self, motion: &Motion) -> i64 {
        motion.ms(MOVE.max(motion.grow as i64 + if self.enters { ENTER } else { 0 }))
    }
}

/// 暫時移動一塊地方：裡面的東西以中心縮放，再往右移。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lift {
    pub at: Rect,
    pub scale: f32,
    pub dx: f32,
}

impl Lift {
    pub fn holds(&self, item: Rect) -> bool {
        const LOOSE: f32 = 0.5;
        let at = self.at;
        item.x >= at.x - LOOSE && item.y >= at.y - LOOSE && item.x + item.w <= at.x + at.w + LOOSE && item.y + item.h <= at.y + at.h + LOOSE
    }
}

/// 按著或剛放開的按鈕。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Squeeze {
    pub at: Rect,
    pub down: bool,
    /// 開始時已經縮了多少，1 是縮到底。
    pub from: f32,
}

impl Squeeze {
    /// 過了 `elapsed` 毫秒時縮了多少。
    pub fn part(&self, elapsed: f32, motion: &Motion) -> f32 {
        if self.down {
            return mix(self.from, 1.0, ease(motion.part(elapsed, PRESS)));
        }
        mix(self.from, 0.0, spring(motion.part(elapsed, RELEASE), motion.small()))
    }

    pub fn is_over(&self, elapsed: f32, motion: &Motion) -> bool {
        elapsed >= motion.ms(if self.down { PRESS } else { RELEASE }) as f32
    }

    pub fn lift(&self, elapsed: f32, motion: &Motion) -> Lift {
        Lift { at: self.at, scale: squeezed(self.at, self.part(elapsed, motion), motion), dx: 0.0 }
    }
}

/// 寬度少 `press` 像素的倍率；小按鈕最多縮 5%。
pub fn squeezed(at: Rect, part: f32, motion: &Motion) -> f32 {
    1.0 - (motion.press / at.w.max(1.0)).min(0.05) * part
}

/// 左右晃三下，越晃越小。
pub fn shaken(elapsed: f32, motion: &Motion) -> f32 {
    let t = motion.part(elapsed, SHAKE);
    motion.shake * (t * 3.0 * std::f32::consts::TAU).sin() * (1.0 - t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Align;

    fn row(items: Vec<Item>) -> Scene {
        Scene { items, ..Default::default() }
    }

    const PLACE: Rect = Rect { x: 10.0, y: 20.0, w: 40.0, h: 28.0 };

    fn pill(x: f32) -> Item {
        Item::Fill { at: Rect { x, ..PLACE }, radius: 6.0, ink: Ink::Thumb }
    }

    #[test]
    fn curves_start_and_end_in_place() {
        for over in [0.0, 3.0, 15.0] {
            assert_eq!((spring(0.0, over), spring(1.0, over)), (0.0, 1.0));
            let most = (0..=1000).map(|n| spring(n as f32 / 1000.0, over)).fold(0.0, f32::max);
            assert!((most - 1.0 - over / 100.0).abs() < 0.002, "要超過 {over}%，實際最高 {most}");
            assert!((spring(0.999, over) - 1.0).abs() < 0.006, "停下來時不能跳一下");
        }
    }

    fn thumb(scene: &Scene) -> Rect {
        scene.items.iter().find(|item| is_thumb(item)).unwrap().at()
    }

    #[test]
    fn a_choice_slides_and_can_turn_back() {
        let motion = Motion::default();
        let (from, to) = (row(vec![pill(10.0)]), row(vec![pill(110.0)]));
        let half = change(&from, &to).between(&to, 60.0, &motion);
        let at = thumb(&half);
        assert!(at.x > 10.0 && at.x < 110.0 && at.w > PLACE.w, "中途要拉長：{at:?}");
        assert_eq!(change(&from, &to).between(&to, 999.0, &motion), to);
        assert_eq!(thumb(&change(&half, &from).between(&from, 0.0, &motion)), at, "折返要從現在的位置開始");
        assert_eq!(change(&from, &to).between(&to, 0.0, &Motion::OFF), to);
        assert!(change(&to, &to).is_still(&to) && !change(&from, &to).is_still(&to));
    }

    #[test]
    fn switches_and_bars_move() {
        let motion = Motion { bounce: 0.0, ..Motion::default() };
        let scene = |on, part| row(vec![Item::Switch { at: PLACE, on }, Item::Bar { at: PLACE, part, ink: Ink::Text }]);
        let to = scene(1.0, 0.5);
        let half = change(&scene(0.0, 0.0), &to).between(&to, 60.0, &motion);
        let [Item::Switch { on, .. }, Item::Bar { part, .. }] = half.items[..] else { panic!() };
        assert!(on > 0.1 && on < 1.0 && part > 0.1 && part < 0.5);
    }

    fn card(y: f32, name: &str) -> [Item; 3] {
        let text = |text: &str, y| Item::Text {
            at: Rect { x: 20.0, y, w: 90.0, h: 20.0 },
            text: text.into(),
            size: 13.0,
            bold: false,
            ink: Ink::Text,
            align: Align::Left,
        };
        [Item::Fill { at: Rect { x: 10.0, y, w: 200.0, h: 50.0 }, radius: 8.0, ink: Ink::Card }, text(name, y + 4.0), text("同樣的字", y + 26.0)]
    }

    #[test]
    fn the_rest_moves_up_when_a_card_is_gone() {
        let motion = Motion::default();
        let from = Scene { h: 170.0, ..row([card(0.0, "甲"), card(60.0, "乙"), card(120.0, "丙")].concat()) };
        let to = Scene { h: 110.0, ..row([card(0.0, "乙"), card(60.0, "丙")].concat()) };
        let start = change(&from, &to);
        let first = start.between(&to, 0.0, &motion);
        let ys = |scene: &Scene| scene.items.iter().map(|item| item.at().y).collect::<Vec<_>>();
        assert_eq!(ys(&first)[..6], [60.0, 64.0, 86.0, 120.0, 124.0, 146.0], "每張卡片都從自己原本的位置出發");
        assert_eq!((first.items.len(), first.room), (9, 60.0), "甲還在淡出，下面也要留地方");
        assert!(first.alphas[..6].iter().all(|clear| *clear == 1.0) && first.alphas[6..] == [1.0; 3]);
        let later = start.between(&to, 120.0, &motion);
        assert!(later.items.len() == 6 && ys(&later)[0] > 0.0 && ys(&later)[0] < 60.0);
        let back = change(&to, &from).between(&from, 0.0, &motion);
        assert_eq!(back.alphas, [0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0], "只有新的那張淡入");
    }

    #[test]
    fn a_whole_row_moves_together() {
        let hair = |y| Item::Fill { at: Rect { x: 20.0, y, w: 180.0, h: 1.0 }, radius: 0.0, ink: Ink::Hair };
        let text = |text: &str, x, y| Item::Text {
            at: Rect { x, y, w: 40.0, h: 20.0 },
            text: text.into(),
            size: 13.0,
            bold: false,
            ink: Ink::Text,
            align: Align::Left,
        };
        let list = |names: &[&str]| {
            let mut items = vec![Item::Fill { at: Rect { x: 10.0, y: 0.0, w: 200.0, h: 50.0 * names.len() as f32 }, radius: 8.0, ink: Ink::Card }];
            for (n, name) in names.iter().enumerate() {
                let y = 50.0 * n as f32;
                items.extend((n > 0).then(|| hair(y)));
                items.extend([text("執行中", 150.0, y + 8.0), text(name, 20.0, y + 8.0)]);
            }
            row(items)
        };
        let (all, less) = (list(&["甲", "乙", "丙"]), list(&["乙", "丙"]));
        let first = change(&all, &less).between(&less, 0.0, &Motion::default());
        let ys: Vec<_> = first.items[..less.items.len()].iter().map(|item| item.at().y).collect();
        assert_eq!(ys, [0.0, 58.0, 58.0, 100.0, 108.0, 108.0], "名字、標籤和分隔線一起動");
        assert_eq!(first.items[0].at().h, 150.0, "卡片從原本的高度開始縮");
        assert!(first.alphas[..less.items.len()].iter().all(|clear| *clear == 1.0));
    }

    #[test]
    fn text_stays_put_when_the_island_gets_wider() {
        let text = |text: &str| Item::Text { at: PLACE, text: text.into(), size: 14.0, bold: true, ink: Ink::Text, align: Align::Left };
        let (from, to) = (Scene { w: 100.0, ..row(vec![text("剩 100%")]) }, Scene { w: 90.0, ..row(vec![text("剩 99%")]) });
        let first = change(&from, &to).between(&to, 0.0, &Motion::default());
        assert_eq!((first.items[0].at().x, &first.alphas), (PLACE.x - 5.0, &Vec::new()), "同一個地方的字直接換，不淡入");
    }

    #[test]
    fn bars_start_from_what_was_seen_last() {
        let bar = |part| Item::Bar { at: PLACE, part, ink: Ink::Text };
        let new = Scene { fixed: 60.0, ..row(vec![bar(0.5), pill(110.0)]) };
        let old = Scene { fixed: 60.0, ..row(vec![pill(10.0)]) };
        let motion = Motion::default();
        let first = |seen: Option<&Scene>| enter(Some(&old), seen, &new).between(&new, 0.0, &motion).items;
        assert_eq!(first(None), [bar(0.0), pill(10.0)]);
        assert_eq!(first(Some(&row(vec![bar(0.8)]))), [bar(0.8), pill(10.0)]);
        assert_eq!(enter(None, None, &new).between(&new, ENTER as f32, &motion).items[0], bar(0.0), "內容出現了才開始動");
    }

    #[test]
    fn a_button_shrinks_and_comes_back() {
        let motion = Motion::default();
        let down = Squeeze { at: PLACE, down: true, from: 0.0 };
        assert!((down.lift(999.0, &motion).scale - 0.95).abs() < 0.001 && down.is_over(80.0, &motion));
        let up = Squeeze { down: false, from: 1.0, ..down };
        assert_eq!((up.lift(0.0, &motion).scale, up.lift(999.0, &motion).scale), (0.95, 1.0));
        assert!((0..220).any(|n| up.lift(n as f32, &motion).scale > 1.0), "放開時要彈一下");
        assert!(down.lift(0.0, &motion).holds(Rect { x: 12.0, w: 9.0, ..PLACE }) && !down.lift(0.0, &motion).holds(Rect { x: 0.0, ..PLACE }));
        assert_eq!((shaken(0.0, &motion), shaken(999.0, &motion)), (0.0, 0.0));
    }

    #[test]
    fn every_move_is_short() {
        let motion = Motion::default();
        for base in [OPEN, CLOSE, MOVE, FADE, PRESS, RELEASE, SHAKE, motion.glide as i64, ENTER + motion.delay(7, 8)] {
            assert!(base <= 300, "{base} 毫秒太久");
        }
    }

    #[test]
    fn the_guide_matches_the_code() {
        let guide = include_str!("../docs/motion.md");
        let json = guide.split("```json").nth(1).unwrap().split("```").next().unwrap();
        let written: serde_json::Value = serde_json::from_str(json).unwrap();
        let names: Vec<_> = written["motion"].as_object().unwrap().keys().cloned().collect();
        assert_eq!(serde_json::from_value::<Motion>(written["motion"].clone()).unwrap(), Motion::default());
        let real = serde_json::to_value(Motion::default()).unwrap();
        let real = real.as_object().unwrap();
        assert!(real.len() == names.len() && real.keys().all(|key| names.contains(key) && guide.contains(&format!("\n| `{key}` |"))));
        let example: crate::settings::Settings = serde_json::from_str(include_str!("../docs/settings.example.json")).unwrap();
        assert_eq!(example.motion, Motion::default());
    }

    #[test]
    fn odd_numbers_are_tamed() {
        let odd: Motion = serde_json::from_str(r#"{"speed": 0.001, "bounce": 900, "press": -5}"#).unwrap();
        let sane = odd.sane();
        assert_eq!((sane.speed, sane.bounce, sane.press, sane.slide), (0.25, 15.0, 0.0, 16.0));
        assert_eq!(Motion { speed: 0.0, ..odd }.sane(), Motion::OFF);
        assert_eq!(PRESETS[2].1, Motion::default());
        assert!(PRESETS.iter().all(|(_, motion)| motion.sane() == *motion), "選單上的都要在範圍內");
    }
}
