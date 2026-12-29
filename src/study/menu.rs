//! Visible control center and local study entry point. No external game input.
use super::ui::Study;
use eframe::egui;

pub struct ControlCenter {
    study: Study,
    show_study: bool,
    training: bool,
}

impl ControlCenter {
    pub fn new(cc: &eframe::CreationContext<'_>, training: bool) -> Self {
        Self {
            study: Study::new(cc),
            show_study: false,
            training,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    None,
    Study,
    Close,
}

fn controls(ctx: &egui::Context, training: bool) -> MenuAction {
    let mut action = MenuAction::None;
    egui::CentralPanel::default().show(ctx, |ui| {
        ui.add_space(12.0);
        ui.heading("ChessHint — Центр управления");
        ui.label("Распознавание внешней доски приостановлено, пока открыто окно.");
        ui.add_space(16.0);
        ui.group(|ui| {
            ui.heading("Текущие параметры");
            ui.label(if training {
                "Режим: тренировка"
            } else {
                "Режим: анализ"
            });
            ui.label("Поиск: пауза");
            ui.add_space(6.0);
            ui.label("Ранее настроенные клавиши основной программы:");
            egui::Grid::new("legacy-shortcuts").striped(true).show(ui, |ui| {
                for (key, label) in [
                    ("Ctrl+X", "Выбрать доску"),
                    ("Ctrl+Alt+F", "Ориентация"),
                    ("Ctrl+Alt+V", "Сменить режим"),
                    ("Ctrl+Alt+P", "Пауза / продолжить после закрытия панели"),
                    ("Ctrl+Alt+Q", "Выйти"),
                    ("Insert", "Открыть / закрыть центр управления"),
                ] {
                    ui.label(key);
                    ui.label(label);
                    ui.end_row();
                }
            });
        });
        ui.add_space(16.0);
        ui.group(|ui| {
            ui.heading("ChessHint Study");
            ui.label("Локальная тренировка и анализ сохранённых партий PGN/FEN.");
            ui.label("Темы доски, тактика, стратегия, статистика, настройки языка и клавиш.");
            if ui.button("Открыть Study").clicked() {
                action = MenuAction::Study;
            }
        });
        ui.add_space(12.0);
        if ui.button("Закрыть").clicked() {
            action = MenuAction::Close;
        }
    });
    action
}

impl eframe::App for ControlCenter {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.show_study {
            egui::TopBottomPanel::top("return-to-control").show(ctx, |ui| {
                if ui.button("← Центр управления").clicked() {
                    self.show_study = false;
                }
            });
            if self.show_study {
                eframe::App::update(&mut self.study, ctx, frame);
            }
            return;
        }
        match controls(ctx, self.training) {
            MenuAction::None => {}
            MenuAction::Study => {
                self.show_study = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1140.0, 820.0)));
            }
            MenuAction::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headless_control_center() {
        let ctx = egui::Context::default();
        for training in [false, true] {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 680.0),
                    )),
                    ..Default::default()
                },
                |ctx| assert!(controls(ctx, training) == MenuAction::None),
            );
            assert!(!output.shapes.is_empty());
        }
    }
}
