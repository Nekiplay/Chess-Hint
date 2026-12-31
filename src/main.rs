#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
mod engine;
mod grades;
mod history;
mod learn;
mod motion;
mod occupancy;
mod perspective;
mod position;
mod studio;
mod vision;
#[cfg(windows)]
mod win;
#[cfg(windows)]
fn main() {
    win::run()
}
#[cfg(not(windows))]
fn main() {
    if let Some(p) = std::env::var_os("STOCKFISH") {
        println!("{}", studio::start(p.into()).unwrap());
        std::thread::park();
    }
    eprintln!("ChessHint desktop requires Windows 10 2004 or later.");
}
