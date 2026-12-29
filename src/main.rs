#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
mod engine;
mod perspective;
mod position;
mod vision;
#[cfg(windows)]
mod win;
#[cfg(windows)]
fn main() {
    win::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("ChessHint desktop requires Windows 10 2004 or later.");
}
