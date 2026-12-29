#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
mod engine;
mod perspective;
mod position;
mod study;
mod vision;
#[cfg(windows)]
mod win;

fn main() {
    if std::env::args_os().skip(1).any(|arg| arg == "--study") {
        study::run();
        return;
    }
    #[cfg(windows)]
    win::run();
    #[cfg(not(windows))]
    study::run();
}
