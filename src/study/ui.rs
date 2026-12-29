use super::{
    model::{self, Game, Pattern, Plan, Review},
    uci::{self, Analysis},
};
use eframe::egui::{self, Align2, Color32 as C, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Move, Piece, Position, Role, Square};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

const THEME_NAMES: [&str; 6] = [
    "Wood",
    "Slate",
    "Marble",
    "Midnight",
    "Golden Walnut",
    "Graphite",
];
const CAM_NAMES: [&str; 4] = ["2D", "Front 3D", "Side 3D", "Diagonal 3D"];
fn rgb(a: u32) -> C {
    C::from_rgb((a >> 16) as u8, (a >> 8) as u8, a as u8)
}
const THEMES: [[u32; 5]; 6] = [
    [0xf0d9b5, 0xb58863, 0x29354a, 0xf4eee0, 0x253043],
    [0xd8e0e9, 0x65768f, 0x273342, 0xfaf5e9, 0x263344],
    [0xe5e9e9, 0x8eaaa0, 0x54675f, 0xededed, 0x333333],
    [0xd3d5eb, 0x645880, 0x3e344f, 0xe9e9f4, 0x242137],
    [0xe9b77f, 0x935526, 0x704326, 0xf5dfb1, 0x38291f],
    [0xe8e1da, 0x62606e, 0x53515e, 0xe3d8ba, 0x19191c],
];
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    ru: bool,
    theme: usize,
    camera: usize,
    style: usize,
    flip: bool,
    engine: String,
    keys: [String; 5],
}
impl Default for Config {
    fn default() -> Self {
        Self {
            ru: false,
            theme: 0,
            camera: 0,
            style: 0,
            flip: false,
            engine: std::env::var("STOCKFISH").unwrap_or_else(|_| {
                if cfg!(windows) {
                    "bundled".into()
                } else {
                    "stockfish".into()
                }
            }),
            keys: [
                "Left".into(),
                "Right".into(),
                "Ctrl+Space".into(),
                "Ctrl+Enter".into(),
                "Ctrl+P".into(),
            ],
        }
    }
}
fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir)
        .join("ChessHintStudy")
}
fn engine_path(config: &str) -> Result<PathBuf, String> {
    #[cfg(windows)]
    if config == "bundled" {
        let dir = data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("stockfish-17.1.exe");
        let bytes = include_bytes!("../../vendor/stockfish.exe");
        if !std::fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64) {
            let tmp = dir.join("stockfish-17.1.tmp");
            std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
            std::fs::rename(tmp, &path).map_err(|e| e.to_string())?;
        }
        return Ok(path);
    }
    Ok(PathBuf::from(config))
}
fn save_config(c: &Config) -> Result<(), String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join("rust-settings.json"),
        serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
fn tr(ru: bool, en: &'static str, other: &'static str) -> &'static str {
    if ru {
        other
    } else {
        en
    }
}
fn square_name(s: Square) -> String {
    s.to_string()
}
fn pattern_name(ru: bool, s: &'static str) -> &'static str {
    if !ru {
        return s;
    }
    match s {
        "fork" => "Вилка",
        "pin" => "Связка",
        "relative pin" => "Относительная связка",
        "skewer" => "Сквозной удар",
        "possible fork" => "Возможная вилка",
        "open file" => "Открытая вертикаль",
        "passed pawn" => "Проходная пешка",
        "develop minor piece" => "Развитие лёгкой фигуры",
        _ => s,
    }
}

#[derive(Clone, Copy)]
struct Projection {
    rect: Rect,
    angle: f32,
    elev: f32,
    scale: f32,
}
impl Projection {
    fn new(rect: Rect, camera: usize, flip: bool) -> Self {
        let (a, e) = match camera {
            1 => (0f32, 47f32),
            2 => (72., 40.),
            3 => (35., 51.),
            _ => (0., 90.),
        };
        let angle = (a + if flip { 180. } else { 0. }).to_radians();
        let elev = e.to_radians();
        let span = 8. * (angle.cos().abs() + angle.sin().abs());
        let scale = (rect.width() / (span + 1.25))
            .min(rect.height() / (span * elev.sin() + 1.4 + 1.4 * elev.cos()));
        Self {
            rect,
            angle,
            elev,
            scale,
        }
    }
    fn at(&self, x: f32, y: f32, z: f32) -> Pos2 {
        let (x, y) = (x - 4., y - 4.);
        let xx = x * self.angle.cos() - y * self.angle.sin();
        let yy = x * self.angle.sin() + y * self.angle.cos();
        self.rect.center()
            + Vec2::new(
                xx * self.scale,
                (yy * self.elev.sin() - z * self.elev.cos()) * self.scale,
            )
    }
    fn point(&self, s: Square, z: f32) -> Pos2 {
        self.at(
            s.file() as u8 as f32 + 0.5,
            7. - s.rank() as u8 as f32 + 0.5,
            z,
        )
    }
    fn tile(&self, s: Square) -> Vec<Pos2> {
        let (x, y) = (s.file() as u8 as f32, 7. - s.rank() as u8 as f32);
        vec![
            self.at(x, y, 0.),
            self.at(x + 1., y, 0.),
            self.at(x + 1., y + 1., 0.),
            self.at(x, y + 1., 0.),
        ]
    }
    fn square(&self, p: Pos2) -> Option<Square> {
        let v = (p - self.rect.center()) / self.scale;
        let yy = v.y / self.elev.sin();
        let x = v.x * self.angle.cos() + yy * self.angle.sin() + 4.;
        let y = -v.x * self.angle.sin() + yy * self.angle.cos() + 4.;
        if (0.0..8.0).contains(&x) && (0.0..8.0).contains(&y) {
            Some(Square::new((7 - y.floor() as u32) * 8 + x.floor() as u32))
        } else {
            None
        }
    }
}
fn glyph(role: Role) -> &'static str {
    match role {
        Role::Pawn => "P",
        Role::Knight => "N",
        Role::Bishop => "B",
        Role::Rook => "R",
        Role::Queen => "Q",
        Role::King => "K",
    }
}
fn draw_piece(
    p: &egui::Painter,
    pr: Projection,
    s: Square,
    piece: Piece,
    theme: [u32; 5],
    style: usize,
    camera: usize,
    ghost: bool,
    override_pos: Option<Pos2>,
) {
    let mut fill = rgb(if piece.color == Color::White {
        theme[3]
    } else {
        theme[4]
    });
    let mut ink = if piece.color == Color::White {
        rgb(0x403b37)
    } else {
        rgb(0xf0e3c9)
    };
    if ghost {
        fill = fill.gamma_multiply(0.35);
        ink = ink.gamma_multiply(0.35);
    }
    let step = pr.scale;
    let base = override_pos.unwrap_or(pr.point(s, 0.));
    let height = match piece.role {
        Role::Pawn => 0.62,
        Role::Knight => 0.86,
        Role::Bishop => 1.0,
        Role::Rook => 0.84,
        Role::Queen => 1.18,
        Role::King => 1.33,
    };
    let mut center = base;
    if camera != 0 && override_pos.is_none() {
        for (z, r) in [
            (0., 0.34),
            (0.1, 0.3),
            (0.22, 0.22),
            (0.40, 0.16),
            (0.62, 0.18),
            (0.82, 0.17),
        ] {
            let q = pr.point(s, z * height);
            p.add(Shape::ellipse_filled(
                q,
                Vec2::new(step * r, step * r * 0.49),
                fill,
            ));
            p.add(Shape::ellipse_stroke(
                q,
                Vec2::new(step * r, step * r * 0.49),
                Stroke::new(1.0_f32, ink.gamma_multiply(0.6)),
            ));
        }
        center = pr.point(s, height * 0.87);
    }
    let r = step
        * if camera == 0 || override_pos.is_some() {
            0.34
        } else {
            0.24
        };
    match style {
        0 => {
            p.circle_filled(center, r, fill);
            p.circle_stroke(center, r, Stroke::new(1.4_f32, ink));
        }
        _ => {
            p.rect_filled(
                Rect::from_center_size(center, Vec2::splat(r * 1.78)),
                3.,
                fill,
            );
            p.rect_stroke(
                Rect::from_center_size(center, Vec2::splat(r * 1.78)),
                3.,
                Stroke::new(1.3_f32, ink),
                egui::StrokeKind::Inside,
            );
        }
    }
    if style == 0 {
        draw_role(p, center, r, piece.role, ink);
    } else {
        p.text(
            center,
            Align2::CENTER_CENTER,
            glyph(piece.role),
            FontId::proportional(r * 1.35),
            ink,
        );
    }
}
fn draw_role(p: &egui::Painter, c: Pos2, r: f32, role: Role, col: C) {
    let q = |x: f32, y: f32| c + Vec2::new(x * r, y * r);
    let poly = |points: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(
            points.iter().map(|&(x, y)| q(x, y)).collect(),
            col,
            Stroke::NONE,
        ))
    };
    let base = Rect::from_min_max(q(-0.7, 0.51), q(0.7, 0.74));
    p.rect_filled(base, 1.5, col);
    match role {
        Role::Pawn => {
            p.circle_filled(q(0., -0.37), r * 0.34, col);
            poly(&[(-0.18, -0.1), (0.18, -0.1), (0.47, 0.46), (-0.47, 0.46)]);
        }
        Role::Knight => {
            poly(&[
                (-0.58, 0.46),
                (0.60, 0.46),
                (0.44, -0.16),
                (0.14, -0.59),
                (-0.25, -0.76),
                (-0.68, -0.04),
                (-0.53, 0.17),
                (-0.17, -0.04),
            ]);
            p.circle_filled(q(-0.27, -0.28), r * 0.08, C::from_gray(128));
        }
        Role::Bishop => {
            poly(&[(-0.45, 0.46), (0.45, 0.46), (0.23, -0.14), (-0.23, -0.14)]);
            poly(&[
                (0., -0.78),
                (0.43, -0.27),
                (0.18, 0.02),
                (-0.18, 0.02),
                (-0.43, -0.27),
            ]);
            p.line_segment(
                [q(-0.05, -0.48), q(0.26, -0.20)],
                Stroke::new(r * 0.09, C::from_gray(128)),
            );
        }
        Role::Rook => {
            poly(&[(-0.48, 0.46), (0.48, 0.46), (0.30, -0.32), (-0.30, -0.32)]);
            p.rect_filled(Rect::from_min_max(q(-0.54, -0.53), q(0.54, -0.19)), 1., col);
            for x in [-0.48, 0., 0.48] {
                p.rect_filled(
                    Rect::from_center_size(q(x, -0.60), Vec2::new(r * 0.23, r * 0.4)),
                    1.,
                    col,
                );
            }
        }
        Role::Queen => {
            poly(&[
                (-0.50, 0.46),
                (0.50, 0.46),
                (0.59, -0.34),
                (0.20, -0.10),
                (0., -0.58),
                (-0.20, -0.10),
                (-0.59, -0.34),
            ]);
            for (x, y) in [(-0.65, -0.41), (0., -0.65), (0.65, -0.41)] {
                p.circle_filled(q(x, y), r * 0.13, col);
            }
        }
        Role::King => {
            poly(&[(-0.50, 0.46), (0.50, 0.46), (0.22, -0.15), (-0.22, -0.15)]);
            p.rect_filled(Rect::from_min_max(q(-0.11, -0.77), q(0.11, -0.10)), 1., col);
            p.rect_filled(Rect::from_min_max(q(-0.4, -0.58), q(0.4, -0.38)), 1., col);
        }
    }
}
fn arrow(p: &egui::Painter, a: Pos2, b: Pos2, color: C, scale: f32) {
    let d = b - a;
    let len = d.length();
    if len < 5. {
        return;
    }
    let u = d / len;
    let tip = b - u * scale * 0.40;
    let w = Vec2::new(-u.y, u.x);
    p.line_segment([a + u * 5., tip - u * 10.], Stroke::new(3.2_f32, color));
    p.add(Shape::convex_polygon(
        vec![tip, tip - u * 15. + w * 6., tip - u * 15. - w * 6.],
        color,
        Stroke::NONE,
    ));
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    None,
    Best,
    Preview,
}
enum Job {
    Position {
        key: String,
        result: Result<Analysis, String>,
    },
    Review {
        key: String,
        result: Result<Vec<Review>, String>,
    },
}
pub struct Study {
    cfg: Config,
    game: Game,
    result: Option<Analysis>,
    pending: Action,
    job: Option<Receiver<Job>>,
    reviews: Vec<Review>,
    preview: bool,
    drag: Option<Square>,
    promotion: Vec<Move>,
    patterns: Vec<Pattern>,
    plans: Vec<Plan>,
    marks: Vec<Square>,
    arrows: Vec<(Square, Square, C)>,
    side: Color,
    stage: Option<usize>,
    status: String,
    path: String,
    fen_input: String,
    pg_input: String,
    binds: bool,
}
impl Study {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::from_context(&cc.egui_ctx)
    }
    fn from_context(ctx: &egui::Context) -> Self {
        let mut cfg: Config = std::fs::read(data_dir().join("rust-settings.json"))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        cfg.camera = cfg.camera.min(3);
        cfg.theme = cfg.theme.min(5);
        cfg.style = cfg.style.min(1);
        ctx.set_visuals(egui::Visuals::dark());
        let mut s = Self {
            cfg,
            game: Game::default(),
            result: None,
            pending: Action::None,
            job: None,
            reviews: Vec::new(),
            preview: false,
            drag: None,
            promotion: vec![],
            patterns: vec![],
            plans: vec![],
            marks: vec![],
            arrows: vec![],
            side: Color::White,
            stage: None,
            status: String::new(),
            path: data_dir().join("last.pgn").to_string_lossy().into_owned(),
            fen_input: String::new(),
            pg_input: String::new(),
            binds: false,
        };
        s.refresh();
        s
    }
    fn refresh(&mut self) {
        self.result = None;
        self.pending = Action::None;
        self.preview = false;
        self.drag = None;
        self.promotion.clear();
        self.marks.clear();
        self.arrows.clear();
        self.patterns = model::patterns(self.game.board());
        self.plans = model::plans(self.game.board());
    }
    fn commit(&mut self, m: Move) {
        if self.game.push(m) {
            self.reviews.clear();
            if let Err(e) = self.game.save(&data_dir().join("last.pgn")) {
                self.status = e.to_string();
            }
            self.refresh();
        }
    }
    fn jump(&mut self, i: usize) {
        self.game.cursor = i.min(self.game.moves.len());
        self.refresh();
    }
    fn step(&mut self, d: i32) {
        self.game.step(d);
        self.refresh();
    }
    fn load(&mut self, path: &Path) {
        match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|s| Game::load(&s))
        {
            Ok(g) => {
                self.game = g;
                self.reviews.clear();
                self.refresh();
            }
            Err(e) => self.status = e,
        }
    }
    fn start(&mut self, review: bool, action: Action) {
        if self.job.is_some() {
            return;
        }
        let path = match engine_path(&self.cfg.engine) {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let b = self.game.board().clone();
        let key = if review {
            self.game.pgn()
        } else {
            self.game.fen()
        };
        let positions = self.game.positions.clone();
        let moves = self.game.moves.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = action;
        self.job = Some(rx);
        std::thread::spawn(move || {
            let job = if review {
                Job::Review {
                    key,
                    result: uci::review(&path, &positions, &moves),
                }
            } else {
                Job::Position {
                    key,
                    result: uci::analyze(&path, &b),
                }
            };
            let _ = tx.send(job);
        });
        self.status = tr(self.cfg.ru, "Analyzing…", "Анализ…").into();
    }
    fn poll(&mut self) {
        let Some(rx) = &self.job else { return };
        let job = match rx.try_recv() {
            Ok(x) => x,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => {
                self.job = None;
                self.status = "Worker stopped".into();
                return;
            }
        };
        self.job = None;
        self.status.clear();
        match job {
            Job::Position { key, result } if key == self.game.fen() => match result {
                Ok(a) => {
                    let act = self.pending;
                    self.pending = Action::None;
                    self.arrows =
                        a.pv.iter()
                            .take(2)
                            .enumerate()
                            .filter_map(|(i, m)| {
                                model::endpoints(m).map(|(f, t)| {
                                    (f, t, if i == 0 { rgb(0x49d49a) } else { rgb(0x78a9ff) })
                                })
                            })
                            .collect();
                    self.result = Some(a);
                    if act == Action::Best {
                        self.best();
                    } else if act == Action::Preview {
                        self.preview = true;
                    }
                }
                Err(e) => self.status = e,
            },
            Job::Review { key, result } if key == self.game.pgn() => match result {
                Ok(r) => self.reviews = r,
                Err(e) => self.status = e,
            },
            _ => {}
        }
    }
    fn best(&mut self) {
        if let Some(m) = self.result.as_ref().and_then(|a| a.pv.first()).cloned() {
            self.commit(m);
        } else {
            self.start(false, Action::Best);
        }
    }
    fn toggle_preview(&mut self) {
        if self.result.is_some() {
            self.preview = !self.preview;
        } else {
            self.start(false, Action::Preview);
        }
    }
    fn view_board(&self) -> Chess {
        let mut p = self.game.board().clone();
        if self.preview {
            if let Some(a) = &self.result {
                for m in a.pv.iter().take(2) {
                    if p.is_legal(m) {
                        p.play_unchecked(m);
                    }
                }
            }
        }
        p
    }
    fn board_ui(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let (rect, res) = ui.allocate_exact_size(
            Vec2::new(size.x.max(300.), size.y.min(520.).max(330.)),
            egui::Sense::click_and_drag(),
        );
        let pr = Projection::new(rect, self.cfg.camera, self.cfg.flip);
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 7., rgb(0x101822));
        let theme = THEMES[self.cfg.theme];
        let frame = vec![
            pr.at(-0.34, -0.34, 0.),
            pr.at(8.34, -0.34, 0.),
            pr.at(8.34, 8.34, 0.),
            pr.at(-0.34, 8.34, 0.),
        ];
        p.add(Shape::convex_polygon(
            frame,
            rgb(theme[2]),
            if self.cfg.theme == 4 {
                Stroke::new(2_f32, rgb(0xf8cf78))
            } else {
                Stroke::NONE
            },
        ));
        for i in 0..64 {
            let s = Square::new(i);
            let light = (s.file() as u8 + s.rank() as u8) % 2 == 1;
            p.add(Shape::convex_polygon(
                pr.tile(s),
                rgb(theme[if light { 0 } else { 1 }]),
                Stroke::NONE,
            ));
        }
        for s in &self.marks {
            p.add(Shape::convex_polygon(
                pr.tile(*s),
                C::TRANSPARENT,
                Stroke::new(2.5_f32, rgb(0xffbf6a)),
            ));
        }
        for i in 0..8 {
            p.text(
                pr.at(i as f32 + 0.5, 8.18, 0.),
                Align2::CENTER_CENTER,
                ((b'a' + i) as char).to_string(),
                FontId::proportional(11.),
                C::WHITE,
            );
            p.text(
                pr.at(-0.18, i as f32 + 0.5, 0.),
                Align2::CENTER_CENTER,
                (8 - i).to_string(),
                FontId::proportional(11.),
                C::WHITE,
            );
        }
        if !self.preview {
            for &(a, b, c) in &self.arrows {
                arrow(&p, pr.point(a, 0.), pr.point(b, 0.), c, pr.scale);
            }
        }
        let b = self.view_board();
        let mut pieces = b.board().iter().collect::<Vec<_>>();
        pieces.sort_by(|(a, _), (b, _)| pr.point(*a, 0.).y.total_cmp(&pr.point(*b, 0.).y));
        for (s, piece) in pieces {
            draw_piece(
                &p,
                pr,
                s,
                piece,
                theme,
                self.cfg.style,
                self.cfg.camera,
                self.drag == Some(s),
                None,
            );
        }
        if !self.preview {
            if res.drag_started() {
                self.drag = ui
                    .input(|i| i.pointer.press_origin())
                    .and_then(|pos| pr.square(pos))
                    .filter(|&s| b.board().piece_at(s).is_some_and(|x| x.color == b.turn()));
            }
            if let Some(s) = self.drag {
                if let Some(pos) = res.interact_pointer_pos() {
                    if let Some(piece) = b.board().piece_at(s) {
                        draw_piece(
                            &p,
                            pr,
                            s,
                            piece,
                            theme,
                            self.cfg.style,
                            self.cfg.camera,
                            false,
                            Some(pos),
                        );
                    }
                }
                if res.drag_stopped() {
                    let to = res.interact_pointer_pos().and_then(|pos| pr.square(pos));
                    self.drag = None;
                    if let Some(t) = to {
                        let moves = b
                            .legal_moves()
                            .into_iter()
                            .filter(|m| model::endpoints(m) == Some((s, t)))
                            .collect::<Vec<_>>();
                        if moves.len() == 1 {
                            self.commit(moves[0].clone());
                        } else if moves.len() > 1 {
                            self.promotion = moves;
                        }
                    }
                }
            }
        }
    }
}
fn flag_button(ui: &mut egui::Ui, ru: bool, selected: bool) -> egui::Response {
    let (r, res) = ui.allocate_exact_size(Vec2::new(54., 27.), egui::Sense::click());
    let p = ui.painter_at(r);
    p.rect_filled(
        r,
        5.,
        if selected {
            rgb(0x465b73)
        } else {
            rgb(0x263344)
        },
    );
    let flag = Rect::from_min_size(r.min + Vec2::new(5., 6.), Vec2::new(23., 15.));
    if ru {
        for (i, c) in [C::WHITE, rgb(0x164caa), rgb(0xcc2739)].iter().enumerate() {
            p.rect_filled(
                Rect::from_min_size(flag.min + Vec2::new(0., i as f32 * 5.), Vec2::new(23., 5.)),
                0.,
                *c,
            );
        }
    } else {
        p.rect_filled(flag, 0., rgb(0x173b7a));
        for (a, b) in [
            (flag.left_top(), flag.right_bottom()),
            (flag.right_top(), flag.left_bottom()),
        ] {
            p.line_segment([a, b], Stroke::new(3_f32, C::WHITE));
            p.line_segment([a, b], Stroke::new(1.25_f32, rgb(0xcc2335)));
        }
        p.line_segment(
            [flag.left_center(), flag.right_center()],
            Stroke::new(5_f32, C::WHITE),
        );
        p.line_segment(
            [flag.center_top(), flag.center_bottom()],
            Stroke::new(5_f32, C::WHITE),
        );
        p.line_segment(
            [flag.left_center(), flag.right_center()],
            Stroke::new(2.5_f32, rgb(0xcc2335)),
        );
        p.line_segment(
            [flag.center_top(), flag.center_bottom()],
            Stroke::new(2.5_f32, rgb(0xcc2335)),
        );
    }
    p.text(
        r.right_center() - Vec2::new(5., 0.),
        Align2::RIGHT_CENTER,
        if ru { "RU" } else { "EN" },
        FontId::proportional(11.),
        C::WHITE,
    );
    res
}
fn parse_key(s: &str) -> Option<egui::KeyboardShortcut> {
    if s.trim().is_empty() {
        return None;
    }
    let mut m = egui::Modifiers::NONE;
    let mut key = None;
    for part in s.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => {
                m.ctrl = true;
                m.command = true;
            }
            "alt" => m.alt = true,
            "shift" => m.shift = true,
            "cmd" | "super" => {
                m.mac_cmd = true;
                m.command = true;
            }
            _ => {
                if key.is_some() {
                    return None;
                }
                key = egui::Key::from_name(part);
                if key.is_none() {
                    return None;
                }
            }
        }
    }
    Some(egui::KeyboardShortcut::new(m, key?))
}
impl Study {
    fn render(&mut self, ctx: &egui::Context) {
        self.poll();
        if self.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        let ru = self.cfg.ru;
        let t = |a, b| tr(ru, a, b);
        if !ctx.wants_keyboard_input() && !self.binds {
            let actions = self.cfg.keys.clone();
            for (i, s) in actions.iter().enumerate() {
                if let Some(k) = parse_key(s) {
                    if ctx.input_mut(|x| x.consume_shortcut(&k)) {
                        match i {
                            0 => self.step(-1),
                            1 => self.step(1),
                            2 => self.start(false, Action::None),
                            3 => self.best(),
                            4 => self.toggle_preview(),
                            _ => {}
                        }
                    }
                }
            }
        }
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(t("ChessHint Study", "Шахматная студия"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if flag_button(ui, true, ru).clicked() {
                        self.cfg.ru = true;
                        let _ = save_config(&self.cfg);
                    }
                    if flag_button(ui, false, !ru).clicked() {
                        self.cfg.ru = false;
                        let _ = save_config(&self.cfg);
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("New game", "Новая партия")).clicked() {
                    self.game = Game::default();
                    self.reviews.clear();
                    self.refresh();
                }
                if ui.button(t("Last game", "Последняя партия")).clicked() {
                    self.load(&data_dir().join("last.pgn"));
                }
                if ui.button(t("Open PGN", "Открыть PGN")).clicked() {
                    let p = PathBuf::from(&self.path);
                    self.load(&p);
                }
                if ui.button(t("Save PGN", "Сохранить PGN")).clicked() {
                    self.status = match self.game.save(Path::new(&self.path)) {
                        Ok(()) => self.path.clone(),
                        Err(e) => e.to_string(),
                    };
                }
                if ui.button(t("Shortcuts", "Клавиши")).clicked() {
                    self.binds = true;
                }
                ui.label(t("PGN path", "Путь PGN"));
                ui.text_edit_singleline(&mut self.path);
            });
            ui.horizontal(|ui| {
                ui.label("Stockfish");
                if ui.text_edit_singleline(&mut self.cfg.engine).lost_focus() {
                    let _ = save_config(&self.cfg);
                }
                ui.label("FEN");
                ui.text_edit_singleline(&mut self.fen_input);
                if ui.button(t("Import", "Импорт")).clicked() {
                    match Game::set_fen(&self.fen_input) {
                        Ok(g) => {
                            self.game = g;
                            self.reviews.clear();
                            self.refresh();
                        }
                        Err(e) => self.status = e,
                    }
                }
            });
            ui.collapsing(t("Paste PGN", "Вставить PGN"), |ui| {
                ui.text_edit_multiline(&mut self.pg_input);
                if ui.button(t("Load pasted PGN", "Загрузить PGN")).clicked() {
                    match Game::load(&self.pg_input) {
                        Ok(g) => {
                            self.game = g;
                            self.reviews.clear();
                            self.refresh();
                        }
                        Err(e) => self.status = e,
                    }
                }
            });
        });
        egui::SidePanel::right("analysis")
            .default_width(345.)
            .min_width(290.)
            .resizable(true)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.heading(t("Moves", "Ходы"));
                    egui::ScrollArea::vertical()
                        .id_salt("moves")
                        .max_height(145.)
                        .show(ui, |ui| {
                            if ui
                                .selectable_label(
                                    self.game.cursor == 0,
                                    t("Initial position", "Начальная позиция"),
                                )
                                .clicked()
                            {
                                self.jump(0);
                            }
                            let mut jump = None;
                            for (i, m) in self.game.moves.iter().enumerate() {
                                let pos = &self.game.positions[i];
                                let label = format!(
                                    "{}{} {}",
                                    pos.fullmoves(),
                                    if pos.turn() == Color::White {
                                        "."
                                    } else {
                                        "…"
                                    },
                                    model::san(pos, m)
                                );
                                if ui
                                    .selectable_label(self.game.cursor == i + 1, label)
                                    .clicked()
                                {
                                    jump = Some(i + 1);
                                }
                            }
                            if let Some(i) = jump {
                                self.jump(i);
                            }
                        });
                    if ui
                        .add_enabled(
                            self.job.is_none(),
                            egui::Button::new(t("Review game", "Разобрать партию")),
                        )
                        .clicked()
                    {
                        self.start(true, Action::None);
                    }
                    ui.separator();
                    ui.heading(t("Statistics", "Статистика"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.side, Color::White, t("White", "Белые"));
                        ui.selectable_value(&mut self.side, Color::Black, t("Black", "Чёрные"));
                    });
                    let stages = [
                        t("Opening", "Дебют"),
                        t("Middlegame", "Миттельшпиль"),
                        t("Endgame", "Эндшпиль"),
                    ];
                    egui::ComboBox::from_id_salt("stage")
                        .selected_text(
                            self.stage
                                .map(|x| stages[x])
                                .unwrap_or(t("All phases", "Все стадии")),
                        )
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.stage,
                                None,
                                t("All phases", "Все стадии"),
                            );
                            for (i, s) in stages.iter().enumerate() {
                                ui.selectable_value(&mut self.stage, Some(i), *s);
                            }
                        });
                    let stats = model::stats(&self.reviews, self.side, self.stage);
                    if stats.n == 0 {
                        ui.label(t(
                            "Review a game for metrics.",
                            "Запусти разбор для расчёта метрик.",
                        ));
                    } else {
                        egui::Grid::new("stats").striped(true).show(ui, |ui| {
                            for (a, b) in [
                                (
                                    t("Inaccuracies", "Неточности"),
                                    stats.inaccuracy.to_string(),
                                ),
                                (t("Mistakes", "Ошибки"), stats.mistake.to_string()),
                                (t("Blunders", "Зевки"), stats.blunder.to_string()),
                                (
                                    t("Average centipawn loss", "Средняя потеря сантипешек"),
                                    format!("{:.1}", stats.acpl),
                                ),
                                (
                                    t("Training accuracy", "Учебная точность"),
                                    format!("{:.1}%", stats.accuracy),
                                ),
                            ] {
                                ui.label(a);
                                ui.label(b);
                                ui.end_row();
                            }
                        });
                        ui.small(t(
                            "Local linear accuracy, not a platform's rating.",
                            "Локальная линейная метрика, не рейтинг платформы.",
                        ));
                    }
                    ui.separator();
                    ui.heading(t("Tactics", "Тактика"));
                    ui.small(t(
                        "Geometric candidates, not forced wins.",
                        "Геометрические шаблоны, не гарантируют выигрыш.",
                    ));
                    for pattern in &self.patterns {
                        let label = format!(
                            "{}: {} → {}",
                            pattern_name(ru, pattern.kind),
                            pattern.source,
                            pattern
                                .targets
                                .iter()
                                .map(|&s| square_name(s))
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                        if ui.button(label).clicked() {
                            self.marks = pattern.targets.clone();
                            self.marks.push(pattern.source);
                            self.arrows = if let Some(m) = &pattern.candidate {
                                model::endpoints(m)
                                    .map(|(a, b)| vec![(a, b, rgb(0xffbf6a))])
                                    .unwrap_or_default()
                            } else {
                                pattern
                                    .targets
                                    .iter()
                                    .map(|&s| (pattern.source, s, rgb(0xffbf6a)))
                                    .collect()
                            };
                        }
                    }
                    ui.separator();
                    ui.heading(t("Possible strategies", "Возможные стратегии"));
                    ui.small(t(
                        "Position-based training ideas.",
                        "Учебные планы по структуре позиции.",
                    ));
                    for plan in &self.plans {
                        let label = format!(
                            "{} · {}",
                            pattern_name(ru, plan.kind),
                            plan.squares
                                .first()
                                .map(|s| s.to_string())
                                .unwrap_or_default()
                        );
                        if ui.button(label).clicked() {
                            self.marks = plan.squares.clone();
                            self.arrows.clear();
                        }
                    }
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            let old = (
                self.cfg.theme,
                self.cfg.camera,
                self.cfg.style,
                self.cfg.flip,
            );
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(THEME_NAMES[self.cfg.theme])
                    .show_ui(ui, |ui| {
                        for (i, name) in THEME_NAMES.iter().enumerate() {
                            ui.selectable_value(&mut self.cfg.theme, i, *name);
                        }
                    });
                egui::ComboBox::from_id_salt("camera")
                    .selected_text(CAM_NAMES[self.cfg.camera])
                    .show_ui(ui, |ui| {
                        for (i, name) in CAM_NAMES.iter().enumerate() {
                            ui.selectable_value(&mut self.cfg.camera, i, *name);
                        }
                    });
                egui::ComboBox::from_id_salt("style")
                    .selected_text(["Classic", "Modern"][self.cfg.style])
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.cfg.style, 0, "Classic");
                        ui.selectable_value(&mut self.cfg.style, 1, "Modern");
                    });
                if ui.button("↻").clicked() {
                    self.cfg.flip = !self.cfg.flip;
                }
            });
            if old
                != (
                    self.cfg.theme,
                    self.cfg.camera,
                    self.cfg.style,
                    self.cfg.flip,
                )
            {
                let _ = save_config(&self.cfg);
            }
            self.board_ui(ui);
            if self.preview {
                ui.colored_label(
                    rgb(0x78a9ff),
                    t("Preview, no moves saved", "Предпросмотр, ходы не сохранены"),
                );
            }
            ui.group(|ui| {
                ui.label(format!(
                    "{}: {} · {}: {}",
                    t("Evaluation", "Оценка"),
                    self.result
                        .as_ref()
                        .map(|a| format!("{:+.2}", a.white_cp as f32 / 100.))
                        .unwrap_or("—".into()),
                    t("To move", "Ход"),
                    if self.game.board().turn() == Color::White {
                        t("White", "Белые")
                    } else {
                        t("Black", "Чёрные")
                    }
                ));
                if let Some(a) = &self.result {
                    let mut b = self.game.board().clone();
                    let mut caps = Vec::new();
                    let mut sans = Vec::new();
                    for m in a.pv.iter().take(2) {
                        if !b.is_legal(m) {
                            break;
                        }
                        let san = model::san(&b, m);
                        if m.is_capture() {
                            caps.push(san.clone());
                        }
                        sans.push(san);
                        b.play_unchecked(m);
                    }
                    ui.label(sans.join(" → "));
                    ui.label(format!(
                        "{}: {}",
                        t("Captures", "Взятия"),
                        if caps.is_empty() {
                            "—".into()
                        } else {
                            caps.join(", ")
                        }
                    ));
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Previous", "Назад")).clicked() {
                    self.step(-1);
                }
                if ui.button(t("Next", "Вперёд")).clicked() {
                    self.step(1);
                }
                if ui
                    .add_enabled(
                        self.job.is_none(),
                        egui::Button::new(t("Analyze", "Анализ")),
                    )
                    .clicked()
                {
                    self.start(false, Action::None);
                }
                if ui
                    .add_enabled(
                        self.job.is_none(),
                        egui::Button::new(t("Preview continuation", "Предпросмотр")),
                    )
                    .clicked()
                {
                    self.toggle_preview();
                }
                if ui
                    .add_enabled(
                        self.job.is_none(),
                        egui::Button::new(t("Play best locally", "Лучший локальный ход")),
                    )
                    .clicked()
                {
                    self.best();
                }
            });
            ui.label(&self.status);
            ui.small(t(
                "Local board only · no external capture or input",
                "Только локальная доска · без внешнего захвата и ввода",
            ));
        });
        if !self.promotion.is_empty() {
            egui::Window::new(t("Promotion", "Превращение"))
                .collapsible(false)
                .show(ctx, |ui| {
                    let mut chosen = None;
                    for m in &self.promotion {
                        if ui.button(model::uci(m)).clicked() {
                            chosen = Some(m.clone());
                        }
                    }
                    if let Some(m) = chosen {
                        self.commit(m);
                    }
                    if ui.button(t("Cancel", "Отмена")).clicked() {
                        self.promotion.clear();
                    }
                });
        }
        if self.binds {
            let mut open = true;
            egui::Window::new(t("Local shortcuts", "Локальные сочетания"))
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(t(
                        "Example: Ctrl+Space. Blank disables a binding.",
                        "Пример: Ctrl+Space. Пустое поле отключает бинд.",
                    ));
                    for (i, k) in [
                        t("Previous", "Назад"),
                        t("Next", "Вперёд"),
                        t("Analyze", "Анализ"),
                        t("Best move", "Лучший ход"),
                        t("Preview", "Предпросмотр"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.horizontal(|ui| {
                            ui.label(*k);
                            ui.text_edit_singleline(&mut self.cfg.keys[i]);
                        });
                    }
                    if ui.button(t("Save", "Сохранить")).clicked() {
                        let keys = self
                            .cfg
                            .keys
                            .iter()
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| parse_key(s))
                            .collect::<Vec<_>>();
                        if keys.iter().any(Option::is_none)
                            || keys.iter().enumerate().any(|(i, k)| keys[..i].contains(k))
                        {
                            self.status = t(
                                "Invalid or conflicting shortcut",
                                "Некорректное или повторяющееся сочетание",
                            )
                            .into();
                        } else {
                            match save_config(&self.cfg) {
                                Ok(()) => self.binds = false,
                                Err(e) => self.status = e,
                            }
                        }
                    }
                });
            if !open {
                self.binds = false;
            }
        }
    }
}
impl eframe::App for Study {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render(ctx);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headless_gui() {
        let ctx = egui::Context::default();
        let mut study = Study::from_context(&ctx);
        study.cfg.camera = 3;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1140., 820.))),
                ..Default::default()
            },
            |ctx| study.render(ctx),
        );
        assert!(!output.shapes.is_empty());
    }
    #[test]
    fn projection_round_trip() {
        for camera in 0..4 {
            for flip in [false, true] {
                let p = Projection::new(
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(700., 540.)),
                    camera,
                    flip,
                );
                for i in 0..64 {
                    let s = Square::new(i);
                    assert_eq!(p.square(p.point(s, 0.)), Some(s));
                }
            }
        }
    }
    #[test]
    fn shortcuts() {
        assert!(parse_key("Ctrl+Shift+A").is_some());
        assert!(parse_key("Ctrl+Space").is_some());
        assert!(parse_key("Ctrl+BadKey").is_none());
    }
}
