#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
#[macro_use]
extern crate ebbisle;

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("只能在 Windows 執行；版面可以用 `cargo run --example preview` 看");
}
