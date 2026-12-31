//! 把各種狀態畫成一張 SVG，不用 Windows 也能看版面：cargo run --example preview -- [語言] > preview.svg

use ebbisle::accounts::Account;
use ebbisle::alerts::{Alert, Said};
use ebbisle::checkup::Check;
use ebbisle::clock::Clock;
use ebbisle::launch::{Launchpad, Shortcut};
use ebbisle::scene::{self, Align, Data, Ink, Item, Page, Scene, Section, TOPICS};
use ebbisle::sessions::Sessions;
use ebbisle::settings::{Pill, Theme};
use ebbisle::setup::Setup;
use ebbisle::system::{Linux, Machine, System, Wsl};
use ebbisle::usage::Snapshot;
use serde::Deserialize;

#[derive(Deserialize)]
struct Sample {
    usage: Snapshot,
    sessions: Sessions,
    linux: Linux,
    accounts: Vec<Account>,
    launchpad: Launchpad,
}

const COLUMN: f32 = 530.0;

fn main() {
    ebbisle::i18n::set(std::env::args().nth(1).as_deref());
    let clock = Clock { now: 1_798_179_600, offset: 8 * 3600 };
    let sample: Sample = serde_json::from_str(include_str!("sample.json")).unwrap();
    let mut alerts: Vec<Alert> = Said::default().check(&sample.usage, 20, &clock);
    alerts.extend(sample.sessions.alerts(&Sessions::default(), Default::default(), clock.now));
    let machine = Machine { cpu: 12.0, memory: 56.0, gpu: Some(6.0), ports: Vec::new() };
    let system = System { machine: Some(machine), wsl: Wsl::On(sample.linux) };
    let mut data =
        Data { usage: sample.usage, sessions: sample.sessions, system, accounts: sample.accounts, launchpad: sample.launchpad, ..Default::default() };
    data.settings.shortcuts = ["VS Code", "測試站", "跑測試"].map(|name| Shortcut { name: name.into(), ..Default::default() }).into();
    let mut asking = data.clone();
    asking.sessions.approvals = serde_json::from_str(include_str!("requests.json")).unwrap();
    data.settings.away.command = Some("my-notify".into());
    let page = |page| scene::panel(page, &data, &clock, f32::MAX);
    let mut small = vec![scene::line(&data, clock.now), scene::waiting(&asking.sessions, clock.now)];
    small.extend([Pill::Tightest, Pill::All, Pill::Clock].map(|kind| scene::pill(&data, kind, &clock)));
    small.extend(alerts.iter().map(|a| scene::toast(a, &data, clock.now, f32::MAX)));
    small.extend(asking.sessions.alerts(&data.sessions, Default::default(), clock.now).iter().map(|a| scene::toast(a, &asking, clock.now, f32::MAX)));
    let section = |section| {
        let mut data = data.clone();
        data.touch.section = section;
        data.pets = [("captain", "船長阿浮"), ("sage", "Sage")].map(|(id, name)| (id.into(), name.into())).into();
        scene::panel(Page::Settings, &data, &clock, f32::MAX)
    };
    let help = |topic| {
        let mut data = data.clone();
        data.touch.help = Some(topic);
        scene::panel(Page::Settings, &data, &clock, f32::MAX)
    };
    let mut checkup = data.clone();
    checkup.touch.check = true;
    checkup.checkup.checks = vec![
        Check::good("WSL", "Ubuntu"),
        Check::good("WSL 裡的 ebbisle", "0.3.0"),
        Check::good("把工作狀態傳給小島", ""),
        Check::good("Claude 的用量", "2 分鐘前更新"),
        Check::good("Claude 的提醒", "剛剛收到消息"),
        Check::bad("Codex 的用量", "尚未登入，請執行 codex login", false),
        Check::bad("Codex 的提醒", "設定不見了，或和現在的版本不同", true),
        Check {
            name: "Antigravity 的提醒".into(), detail: "最近 7 天沒有消息。用一次再檢查，就知道有沒有設定好".into(), ..Default::default()
        },
    ];
    let checkup = scene::panel(Page::Settings, &checkup, &clock, f32::MAX);
    let notes = ["Claude：已設定", "Codex：已設定，請開 Codex 執行一次 /hooks 信任它", "Antigravity：沒有安裝，略過"].map(String::from);
    let setups =
        [Setup::Missing, Setup::Old, Setup::Broken, Setup::Working, Setup::Done(notes.into()), Setup::Failed("WSL 裡沒有 Python，請先安裝 python3".into())];
    let setups = setups.map(|setup| {
        let known = if setup == Setup::Missing { Default::default() } else { data.usage.clone() };
        scene::panel(Page::Usage, &Data { setup, usage: known, ..data.clone() }, &clock, f32::MAX)
    });
    let columns = [
        (Theme::Dark, small),
        (Theme::Dark, vec![page(Page::Usage)]),
        (Theme::Light, vec![page(Page::Work), scene::panel(Page::Work, &asking, &clock, f32::MAX), page(Page::System)]),
        (Theme::Liquid, vec![page(Page::Launch), page(Page::Usage)]),
        (Theme::Black, vec![page(Page::Trend), page(Page::Activity)]),
        (
            Theme::Dark,
            vec![
                page(Page::Settings),
                section(Section::Look),
                section(Section::Alerts),
                section(Section::Accounts),
                scene::panel(Page::System, &Data::default(), &clock, f32::MAX),
                scene::panel(Page::Trend, &Data::default(), &clock, f32::MAX),
            ],
        ),
        (Theme::Dark, TOPICS.map(|(topic, _)| help(topic)).into_iter().chain([checkup]).collect()),
        (Theme::Liquid, setups.into()),
    ];
    let height = columns.iter().map(|(_, c)| c.iter().map(|s| s.h + 24.0).sum::<f32>()).fold(0.0, f32::max);
    println!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{height}"><rect width="100%" height="100%" fill="#5d9a98"/>"##,
        COLUMN * columns.len() as f32
    );
    for (i, (theme, scenes)) in columns.iter().enumerate() {
        let mut y = 0.0;
        for s in scenes {
            draw(s, *theme, i as f32 * COLUMN + (COLUMN - s.w) / 2.0, y);
            y += s.h + 24.0;
        }
    }
    println!("</svg>");
}

fn css(theme: Theme, ink: Ink) -> String {
    let c = theme.ink(ink);
    format!("rgba({},{},{},{})", c.0 >> 16 & 255, c.0 >> 8 & 255, c.0 & 255, c.1)
}

/// 放不下的以…結尾，和 Windows 上一樣。
fn cut(text: &str, size: f32, width: f32) -> String {
    let mut shown: Vec<char> = text.chars().collect();
    if scene::text_width(text, size) > width + 0.01 {
        while scene::text_width(&shown.iter().collect::<String>(), size) > width - size && !shown.is_empty() {
            shown.pop();
        }
        shown.push('…');
    }
    shown.into_iter().collect::<String>().replace('&', "&amp;").replace('<', "&lt;")
}

fn draw(s: &Scene, theme: Theme, x: f32, y: f32) {
    let color = |ink| css(theme, ink);
    println!(r##"<g transform="translate({x} {y})"><rect width="{}" height="{}" rx="{}" fill="{}"/>"##, s.w, s.h, s.radius, color(Ink::Glass));
    if let Some(at) = s.tab {
        println!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="8" fill="{}"/>"#, at.x, at.y, at.w, at.h, color(Ink::Chosen));
    }
    if let Some((view, _)) = s.clip {
        println!(r#"<clipPath id="v{x}-{y}"><rect y="{}" width="{}" height="{}"/></clipPath>"#, view.y, view.w, view.h);
    }
    for (n, item) in s.items.iter().enumerate() {
        if s.clip.is_some_and(|(_, first)| first == n) {
            println!(r#"<g clip-path="url(#v{x}-{y})">"#);
        }
        match item {
            Item::Fill { at, radius, ink } => {
                println!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{radius}" fill="{}"/>"#, at.x, at.y, at.w, at.h, color(*ink));
                if ink.has_edge() {
                    let (x, y, w, h) = (at.x + 0.5, at.y + 0.5, at.w - 1.0, at.h - 1.0);
                    println!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{}" fill="none" stroke="{}"/>"#, radius - 0.5, color(Ink::Edge));
                }
            }
            Item::Switch { at, on } => {
                let knob = scene::knob(*at, *on);
                let inks = if *on >= 0.5 { [Ink::Primary, Ink::OnPrimary] } else { [Ink::Off, Ink::Knob] };
                for (at, ink) in [(*at, inks[0]), (knob, inks[1])] {
                    println!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}"/>"#, at.x, at.y, at.w, at.h, at.h / 2.0, color(ink));
                }
            }
            Item::Bar { at, part, ink } => {
                for (at, ink) in [(Some(*at), Ink::Track), (scene::filled(*at, *part), *ink)] {
                    let Some(at) = at else { continue };
                    println!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}"/>"#, at.x, at.y, at.w, at.h, at.h / 2.0, color(ink));
                }
            }
            Item::Ring { at, width, part, ink } => {
                let (cx, cy, r) = (at.x + at.w / 2.0, at.y + at.h / 2.0, (at.w - width) / 2.0);
                for (part, ink) in [(1.0, Ink::Track), (*part, *ink)] {
                    println!(
                        r#"<circle cx="{cx}" cy="{cy}" r="{r}" fill="none" stroke="{}" stroke-width="{width}" pathLength="1" stroke-dasharray="{part} 1" transform="rotate(-90 {cx} {cy})"/>"#,
                        color(ink)
                    );
                }
            }
            Item::Code { at, text, size, ink } => {
                println!(
                    r#"<text x="{}" y="{}" font-size="{size}" fill="{}" font-family="Consolas, DejaVu Sans Mono, monospace" xml:space="preserve">{}</text>"#,
                    at.x,
                    at.y + at.h / 2.0 + size * 0.36,
                    color(*ink),
                    text.replace('&', "&amp;").replace('<', "&lt;")
                );
            }
            Item::Text { at, text, size, bold, ink, align } => {
                let (x, anchor) = match align {
                    Align::Left => (at.x, "start"),
                    Align::Center => (at.x + at.w / 2.0, "middle"),
                    Align::Right => (at.x + at.w, "end"),
                };
                let weight = if *bold { 600 } else { 400 };
                let text = cut(text, *size, at.w);
                println!(
                    r#"<text x="{x}" y="{}" font-size="{size}" font-weight="{weight}" fill="{}" text-anchor="{anchor}" font-family="Segoe UI, Noto Sans CJK TC, sans-serif">{text}</text>"#,
                    at.y + at.h / 2.0 + size * 0.36,
                    color(*ink)
                );
            }
        }
    }
    println!("{}</g>", if s.clip.is_some() { "</g>" } else { "" });
}
