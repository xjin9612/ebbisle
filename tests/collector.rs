//! 直接執行 collector/，確認它的輸出小島讀得懂。沒有 python3 的環境會略過。

#![cfg(unix)]

use ebbisle::sessions::Sessions;
use ebbisle::system::Linux;
use ebbisle::usage::Snapshot;
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn the_island_understands_the_collector() {
    let home = std::env::temp_dir().join(format!("ebbisle-test-{}", std::process::id()));
    let island = home.join("island");
    std::fs::create_dir_all(&island).unwrap();
    let run = |arguments: &[&str], input: &str| {
        let mut child = Command::new("python3")
            .args(["-m", "ebbisle"])
            .args(arguments)
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/collector"))
            .env("HOME", &home)
            .env("EBBISLE_HOME", home.join("state"))
            .env("EBBISLE_DIR", &island)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        child.stdin.take()?.write_all(input.as_bytes()).ok()?;
        String::from_utf8(child.wait_with_output().ok()?.stdout).ok()
    };
    let Some(_) = run(&["statusline"], r#"{"rate_limits":{"seven_day":{"used_percentage":40,"resets_at":4102444800}}}"#) else { return };
    let usage: Snapshot = serde_json::from_str(&run(&["--json", "--only", "claude"], "").unwrap()).unwrap();
    assert_eq!(usage.providers[0].windows[0].remaining(), Some(60.0));
    assert_eq!(usage.version.as_deref(), Some(ebbisle::setup::VERSION), "collector/ebbisle/__init__.py 的版本要和 Cargo.toml 一樣");
    assert_eq!((usage.trend.days.len(), usage.trend.rows.len()), (7, 1));
    run(&["hook", "claude"], r#"{"session_id":"s","cwd":"/w/app","hook_event_name":"UserPromptSubmit"}"#).unwrap();
    let sessions: Sessions = serde_json::from_str(&std::fs::read_to_string(island.join("sessions.json")).unwrap()).unwrap();
    assert_eq!(sessions.sessions["claude:s"].project, "app");
    let _: Linux = serde_json::from_str(&run(&["system"], "").unwrap()).unwrap();
    std::fs::remove_dir_all(home).unwrap();
}
