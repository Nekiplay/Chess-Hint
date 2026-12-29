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
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "--study-menu") {
        study::run_menu(args.iter().any(|arg| arg == "training"));
        return;
    }
    if args.iter().any(|arg| arg == "--study") {
        study::run();
        return;
    }
    #[cfg(windows)]
    win::run();
    #[cfg(not(windows))]
    study::run();
}
