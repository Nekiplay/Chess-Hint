mod model;
mod uci;
mod ui;
pub fn run() {
    if let Err(e) = eframe::run_native(
        "ChessHint Study",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([1140.0, 820.0])
                .with_min_inner_size([860.0, 640.0]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(ui::Study::new(cc)))),
    ) {
        eprintln!("ChessHint Studio: {e}");
    }
}
