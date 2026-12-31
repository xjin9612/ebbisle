//! Windows 專用的部分。

mod app;
mod backup;
mod collector;
mod desktop;
mod dialog;
mod files;
mod machine;
mod pets;
mod render;
mod terminal;
mod tray;
mod treat;
mod update;
mod window;

pub fn run() {
    files::log_panics();
    if let Err(error) = window::run() {
        files::log(&format!("無法啟動：{error}"));
        desktop::complain(&t!("ebbisle 無法啟動：{error}", error = error));
        std::process::exit(1);
    }
}
