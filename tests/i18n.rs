//! 介面文字都要經過 `t!`，翻譯檔要和程式一致，每種語言都要放得進版面。在一種系統上跑就夠了。

#![cfg(unix)]

use ebbisle::accounts::Account;
use ebbisle::alerts::Said;
use ebbisle::checkup::{Check, Checkup, State};
use ebbisle::clock::Clock;
use ebbisle::launch::Launchpad;
use ebbisle::scene::{self, Align, Data, Item, Page, PortView, Reading, Scene, Section, TOPICS};
use ebbisle::sessions::Sessions;
use ebbisle::settings::Pill;
use ebbisle::setup::Setup;
use ebbisle::system::{Linux, Machine, Port, System, Wsl};
use ebbisle::update::{Release, Update};
use ebbisle::usage::Snapshot;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

fn sources(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
        if entry.is_dir() {
            found.extend(sources(&entry));
        } else if entry.extension().is_some_and(|e| e == "rs") && !entry.ends_with("i18n.rs") {
            found.push(entry);
        }
    }
    found.sort();
    found
}

/// 一個字串，和它前面的程式碼（同一個檔案、不含註釋和測試）。
fn literals(file: &Path) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(file).unwrap();
    let code = text.split("#[cfg(test)]").next().unwrap();
    let (mut found, mut before, mut rest) = (Vec::new(), String::new(), code);
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else if let Some(raw) = rest.strip_prefix("r#\"") {
            let end = raw.find("\"#").unwrap();
            found.push((raw[..end].to_string(), before.clone()));
            rest = &raw[end + 2..];
        } else if rest.starts_with("'\"'") {
            rest = &rest[3..];
        } else if c == '"' {
            let mut end = 1;
            while !rest[end..].starts_with('"') {
                end += if rest[end..].starts_with('\\') { 2 } else { rest[end..].chars().next().unwrap().len_utf8() };
            }
            found.push((rest[1..end].replace("\\n", "\n"), before.clone()));
            before.push_str("\"\"");
            rest = &rest[end + 1..];
        } else {
            before.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    found
}

fn is_chinese(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{3000}'..='\u{303f}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'))
}

fn places(text: &str) -> BTreeSet<&str> {
    text.split('{').skip(1).filter_map(|part| part.split_once('}').map(|(name, _)| name)).collect()
}

/// 程式裡所有要翻譯的文字。
fn keys() -> BTreeMap<String, PathBuf> {
    let mut keys = BTreeMap::new();
    for file in sources(Path::new("src")) {
        for (text, before) in literals(&file) {
            let before = before.trim_end();
            if before.ends_with("t!(") || before.ends_with("mark!(") {
                keys.insert(text, file.clone());
            } else if is_chinese(&text) {
                // 紀錄檔是給開發者看的，不翻
                let statement = before.rsplit([';', '{']).next().unwrap();
                assert!(statement.contains("log(") || statement.contains("eprintln!("), "{}：「{text}」要放進 t!", file.display());
            }
        }
    }
    keys
}

#[test]
fn every_text_goes_through_the_catalog() {
    let keys = keys();
    assert!(keys.len() > 200, "只找到 {} 句，檢查方式可能失效了", keys.len());
    assert!(keys.keys().any(|key| key == "{n} 個執行中") && keys.contains_key("用量"));
}

#[test]
fn translations_match_the_code() {
    let keys = keys();
    let Ok(folder) = std::fs::read_dir("locales") else { return };
    for file in folder.map(|e| e.unwrap().path()) {
        let code = file.file_stem().unwrap().to_str().unwrap();
        assert!(ebbisle::i18n::LOCALES.iter().any(|(known, ..)| *known == code), "{} 還沒加進 src/i18n.rs 的 LOCALES", file.display());
        let catalog: HashMap<String, String> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        for (key, text) in &catalog {
            assert!(keys.contains_key(key), "{}：程式裡沒有「{key}」了", file.display());
            assert!(text.is_empty() || places(key) == places(text), "{}：「{key}」的 {{…}} 和翻譯不同", file.display());
        }
    }
}

#[derive(serde::Deserialize)]
struct Sample {
    usage: Snapshot,
    sessions: Sessions,
    linux: Linux,
    accounts: Vec<Account>,
    launchpad: Launchpad,
}

/// 每一頁、每一種卡片和收合的樣子。
fn scenes() -> Vec<(String, Scene)> {
    let clock = Clock { now: 1_798_179_600, offset: 8 * 3600 };
    let sample: Sample = serde_json::from_str(include_str!("../examples/sample.json")).unwrap();
    let system = System { wsl: Wsl::On(sample.linux), ..Default::default() };
    let mut data =
        Data { usage: sample.usage, sessions: sample.sessions, system, accounts: sample.accounts, launchpad: sample.launchpad, ..Default::default() };
    data.sessions.approvals = serde_json::from_str(include_str!("../examples/requests.json")).unwrap();
    for one in data.sessions.approvals.requests.values_mut() {
        // 收集器會依語言給的文字，用最長的英文
        one.always.as_mut().unwrap().label = "Allow this session".into();
        one.until = Some(one.at + 20);
    }
    let mut picking = data.clone();
    for one in picking.sessions.approvals.requests.values_mut() {
        let option = ebbisle::approvals::Answer { label: "x".into(), about: "x".into() };
        one.questions = vec![ebbisle::approvals::Question { question: "x".into(), options: vec![option], several: true }];
    }
    let picks = |picks: Vec<Vec<usize>>| picking.sessions.approvals.requests.keys().map(|id| (id.clone(), picks.clone())).collect();
    let mut chosen = picking.clone();
    chosen.touch.picks = picks(vec![vec![0]]);
    let mut found: Vec<_> = [Page::Usage, Page::Work, Page::Launch, Page::System, Page::Trend, Page::Activity]
        .map(|page| (format!("{page:?}"), scene::panel(page, &data, &clock, f32::MAX)))
        .into();
    data.touch.month = true;
    found.push(("Month".into(), scene::panel(Page::Trend, &data, &clock, f32::MAX)));
    data.touch.month = false;
    // 重置和用完的時間都很長
    let mut slow = data.clone();
    for window in slow.usage.providers.iter_mut().flat_map(|p| &mut p.windows) {
        (window.used_percent, window.minutes, window.resets_at) = (Some(70.0), Some(2 * 24 * 60), Some(clock.now + 26 * 3600));
    }
    found.push(("SlowUsage".into(), scene::panel(Page::Usage, &slow, &clock, f32::MAX)));
    for (name, data) in [("Questions", &picking), ("Picked", &chosen)] {
        found.push((name.into(), scene::panel(Page::Work, data, &clock, f32::MAX)));
    }
    for n in [2, 40] {
        let about = Some(ebbisle::alerts::About::Missed(vec![("x".into(), "x".into()); n]));
        let alert = ebbisle::alerts::Alert { title: ebbisle::t!("勿擾時有 {n} 則提醒", n = n), body: String::new(), about, mood: None };
        found.push((format!("Missed{n}"), scene::toast(&alert, &data, clock.now, f32::MAX)));
    }
    let mut extra = data.clone();
    let main = extra.usage.providers[0].windows[1].clone();
    for (model, error) in [("Fable", None), ("Opus", Some("x".to_string()))] {
        let (label, model) = (format!("{model} {}", main.label), Some(model.to_string()));
        extra.usage.providers[0].windows.push(ebbisle::usage::Window { label, model, error, ..main.clone() });
    }
    found.push(("Extra".into(), scene::panel(Page::Usage, &extra, &clock, f32::MAX)));
    for command in [None, Some("x".to_string())] {
        for section in [Section::General, Section::Look, Section::Alerts, Section::Accounts] {
            (data.touch.section, data.settings.away.command) = (section, command.clone());
            data.screens = (0..5).map(|n| ebbisle::place::Screen { id: n.to_string(), main: n == 1, ..Default::default() }).collect();
            found.push((format!("{section:?}"), scene::panel(Page::Settings, &data, &clock, f32::MAX)));
            found.push((format!("{section:?} log"), scene::panel(Page::Settings, &Data { opening_log: true, ..data.clone() }, &clock, f32::MAX)));
            for said in
                [ebbisle::t!("有新版 {version}，到「用量」頁更新", version = "10.20.3"), ebbisle::t!("連不上 GitHub"), ebbisle::t!("看不懂 GitHub 的回答")]
            {
                found.push((format!("{section:?} {said}"), scene::panel(Page::Settings, &Data { looked: Some(said), ..data.clone() }, &clock, f32::MAX)));
            }
        }
    }
    data.system.machine = Some(Machine { ports: (0..18).map(|n| Port { port: 60_000 + n, name: "webstorm64".into() }).collect(), ..Default::default() });
    for (all, query, typing) in [(false, "", false), (true, "", true), (true, "webstorm64", true), (true, "沒有", false)] {
        data.touch.ports = PortView { all, query: query.into(), typing };
        found.push((format!("Ports{query}"), scene::panel(Page::System, &data, &clock, f32::MAX)));
    }
    let new = Release { version: "10.20.30".into(), sha256: String::new() };
    for update in [Update::Found(new.clone()), Update::Working(new.clone()), Update::Failed(new, "x".into())] {
        found.push((format!("{update:?}"), scene::panel(Page::Usage, &Data { update, ..data.clone() }, &clock, f32::MAX)));
    }
    let reading = Data { reading: Reading { usage: true, accounts: true, projects: true }, ..Default::default() };
    for page in [Page::Usage, Page::Launch, Page::System] {
        found.push((format!("Reading{page:?}"), scene::panel(page, &reading, &clock, f32::MAX)));
    }
    for setup in
        [Setup::Missing, Setup::Old, Setup::Broken, Setup::Working, Setup::Done(vec!["x".into()]), Setup::Partly(vec!["x".into()]), Setup::Failed("x".into())]
    {
        found.push((format!("{setup:?}"), scene::panel(Page::Usage, &Data { setup, ..data.clone() }, &clock, f32::MAX)));
    }
    data.broken = Some(ebbisle::settings::Settings::parse(b"{").unwrap_err());
    found.push(("Broken".into(), scene::panel(Page::Settings, &data, &clock, f32::MAX)));
    for (topic, _) in TOPICS {
        data.touch.help = Some(topic);
        found.push((format!("{topic:?}"), scene::panel(Page::Settings, &data, &clock, f32::MAX)));
    }
    data.touch.help = None;
    data.touch.check = true;
    let checks = [("WSL", State::Good, "Ubuntu"), ("Antigravity usage", State::Bad, "x"), ("Codex alerts", State::Unsure, "x"), ("Codex", State::Absent, "")]
        .map(|(name, state, detail)| Check { name: name.into(), state, detail: detail.into(), fix: state == State::Bad });
    for (n, setup) in [Setup::Ready, Setup::Working, Setup::Failed("x".into())].into_iter().enumerate() {
        for (running, some) in [(true, 0), (false, 1), (false, 2), (false, 4)] {
            let checkup = Checkup { running, checks: checks[..some].to_vec() };
            found.push((
                format!("Checkup{n}{running}{some}"),
                scene::panel(Page::Settings, &Data { checkup, setup: setup.clone(), ..data.clone() }, &clock, f32::MAX),
            ));
        }
    }
    data.touch.check = false;
    found.extend([Pill::Tightest, Pill::All, Pill::Clock].map(|kind| (format!("{kind:?}"), scene::pill(&data, kind, &clock))));
    let mut alerts = Said::default().check(&data.usage, 20, &clock);
    alerts.extend(data.sessions.alerts(&Sessions::default(), Default::default(), clock.now));
    found.extend(alerts.iter().map(|alert| (alert.title.clone(), scene::toast(alert, &data, clock.now, f32::MAX))));
    found
}

/// 文字實際的左緣、右緣和中線。
fn extent(item: &Item) -> Option<(&str, (f32, f32, f32))> {
    let Item::Text { at, text, size, align, .. } = item else { return None };
    let w = scene::text_width(text, *size);
    let left = match align {
        Align::Left => at.x,
        Align::Center => at.x + (at.w - w) / 2.0,
        Align::Right => at.x + at.w - w,
    };
    Some((text, (left, left + w, at.y + at.h / 2.0)))
}

#[test]
fn every_language_fits_the_layout() {
    let mut cut = Vec::new();
    for (code, _) in ebbisle::i18n::languages() {
        ebbisle::i18n::set(Some(code));
        for (name, scene) in scenes() {
            for item in &scene.items {
                let (at, text, wide) = match item {
                    Item::Text { at, text, size, .. } => (at, text, scene::text_width(text, *size)),
                    // Consolas 每個字 0.55 個字級，漢字兩倍
                    Item::Code { at, text, size, .. } => (at, text, text.chars().map(|c| if c.is_ascii() { 0.55 } else { 1.1 }).sum::<f32>() * size),
                    _ => continue,
                };
                if wide > at.w + 0.01 {
                    cut.push(format!("{code} {name}：「{text}」約 {wide:.0}，只有 {:.0}", at.w));
                }
            }
            let words: Vec<_> = scene.items.iter().filter_map(extent).collect();
            for (n, (text, a)) in words.iter().enumerate() {
                let hit = words[..n].iter().find(|(_, b)| a.0 < b.1 && b.0 < a.1 && (a.2 - b.2).abs() < 14.0);
                cut.extend(hit.map(|(other, _)| format!("{code} {name}：「{text}」和「{other}」疊在一起")));
            }
            // 整列、整張都能按的除外
            let buttons: Vec<_> = scene.buttons.iter().map(|(at, _)| at).filter(|at| at.h <= 38.0 && at.w < scene.w / 2.0).collect();
            for (n, a) in buttons.iter().enumerate() {
                assert!(a.x >= 0.0 && a.x + a.w <= scene.w, "{code} {name}：按鈕超出去了 {a:?}");
                let hit = buttons[..n].iter().find(|b| a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h);
                assert!(hit.is_none(), "{code} {name}：按鈕疊在一起 {a:?} {hit:?}");
            }
        }
    }
    assert!(cut.is_empty(), "放不下：\n{}", cut.join("\n"));
}
