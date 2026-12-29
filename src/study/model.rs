//! Local game history and training metrics; no connection to the overlay.
use pgn_reader::{BufferedReader, RawHeader, SanPlus, Skip, Visitor};
use shakmaty::{
    fen::Fen, san::San, uci::UciMove, CastlingMode, Chess, Color, EnPassantMode, Move, Position,
    Role, Square,
};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone)]
pub struct Game {
    pub positions: Vec<Chess>,
    pub moves: Vec<Move>,
    pub cursor: usize,
    pub headers: BTreeMap<String, String>,
    pub result: String,
}
impl Default for Game {
    fn default() -> Self {
        Self::from_position(Chess::default())
    }
}
impl Game {
    pub fn from_position(pos: Chess) -> Self {
        Self {
            positions: vec![pos],
            moves: Vec::new(),
            cursor: 0,
            headers: BTreeMap::new(),
            result: "*".into(),
        }
    }
    pub fn board(&self) -> &Chess {
        &self.positions[self.cursor]
    }
    pub fn fen(&self) -> String {
        fen(self.board())
    }
    pub fn set_fen(s: &str) -> Result<Self, String> {
        let fen = s.parse::<Fen>().map_err(|e| e.to_string())?;
        let p: Chess = fen
            .into_position(CastlingMode::Standard)
            .map_err(|e| e.to_string())?;
        Ok(Self::from_position(p))
    }
    pub fn push(&mut self, m: Move) -> bool {
        if !self.board().is_legal(&m) {
            return false;
        }
        let mut next = self.board().clone();
        next.play_unchecked(&m);
        self.positions.truncate(self.cursor + 1);
        self.moves.truncate(self.cursor);
        self.moves.push(m);
        self.positions.push(next);
        self.cursor += 1;
        self.result = self
            .board()
            .outcome()
            .map(|o| o.to_string())
            .unwrap_or("*".into());
        true
    }
    pub fn step(&mut self, d: i32) {
        self.cursor = (self.cursor as i32 + d).clamp(0, self.moves.len() as i32) as usize;
    }
    pub fn pgn(&self) -> String {
        let mut out = String::new();
        let escape = |s: &str| {
            s.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace(['\r', '\n'], " ")
        };
        for (k, v) in &self.headers {
            if !matches!(k.as_str(), "FEN" | "SetUp" | "Result")
                && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                out.push_str(&format!("[{k} \"{}\"]\n", escape(v)));
            }
        }
        let first = fen(&self.positions[0]);
        if first != fen(&Chess::default()) {
            out.push_str(&format!("[SetUp \"1\"]\n[FEN \"{first}\"]\n"));
        }
        out.push_str(&format!("[Result \"{}\"]\n\n", self.result));
        for (i, m) in self.moves.iter().enumerate() {
            let p = &self.positions[i];
            if p.turn() == Color::White {
                out.push_str(&format!("{}. ", p.fullmoves()));
            } else if i == 0 {
                out.push_str(&format!("{}... ", p.fullmoves()));
            }
            out.push_str(&format!(
                "{} ",
                shakmaty::san::SanPlus::from_move(p.clone(), m)
            ));
        }
        out.push_str(&self.result);
        out.push('\n');
        out
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("pgn.tmp");
        std::fs::write(&tmp, self.pgn())?;
        std::fs::rename(tmp, path)
    }
    pub fn load(text: &str) -> Result<Self, String> {
        let mut r = BufferedReader::new_cursor(text.as_bytes());
        let mut v = GameReader::default();
        r.read_game(&mut v)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "No PGN game".to_owned())?
    }
}
pub fn fen(p: &Chess) -> String {
    Fen::from_position(p.clone(), EnPassantMode::Legal).to_string()
}
pub fn uci(m: &Move) -> String {
    UciMove::from_move(m, CastlingMode::Standard).to_string()
}
pub fn parse_uci(p: &Chess, s: &str) -> Option<Move> {
    s.parse::<UciMove>().ok()?.to_move(p).ok()
}
pub fn san(p: &Chess, m: &Move) -> String {
    San::from_move(p, m).to_string()
}
pub fn endpoints(m: &Move) -> Option<(Square, Square)> {
    let s = uci(m);
    Some((s.get(0..2)?.parse().ok()?, s.get(2..4)?.parse().ok()?))
}
#[derive(Default)]
struct GameReader {
    game: Game,
    headers: BTreeMap<String, String>,
    error: Option<String>,
}
impl Visitor for GameReader {
    type Result = Result<Game, String>;
    fn begin_game(&mut self) {
        *self = Self::default();
    }
    fn header(&mut self, k: &[u8], v: RawHeader<'_>) {
        self.headers.insert(
            String::from_utf8_lossy(k).into_owned(),
            String::from_utf8_lossy(&v.decode()).into_owned(),
        );
    }
    fn end_headers(&mut self) -> Skip {
        if let Some(s) = self.headers.get("FEN") {
            match Game::set_fen(s) {
                Ok(g) => self.game = g,
                Err(e) => self.error = Some(e),
            }
        }
        Skip(false)
    }
    fn san(&mut self, s: SanPlus) {
        if self.error.is_some() {
            return;
        }
        match s.san.to_move(self.game.board()) {
            Ok(m) => {
                self.game.push(m);
            }
            Err(e) => self.error = Some(format!("Illegal PGN move: {e}")),
        }
    }
    fn begin_variation(&mut self) -> Skip {
        Skip(true)
    }
    fn outcome(&mut self, outcome: Option<shakmaty::Outcome>) {
        self.game.result = outcome.map(|o| o.to_string()).unwrap_or("*".into());
    }
    fn end_game(&mut self) -> Self::Result {
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        self.game.headers = std::mem::take(&mut self.headers);
        self.game.result = self
            .game
            .headers
            .get("Result")
            .filter(|s| matches!(s.as_str(), "1-0" | "0-1" | "1/2-1/2" | "*"))
            .cloned()
            .unwrap_or_else(|| self.game.result.clone());
        self.game.cursor = 0;
        Ok(std::mem::take(&mut self.game))
    }
}

pub fn value(r: Role) -> i32 {
    match r {
        Role::Pawn => 100,
        Role::Knight => 320,
        Role::Bishop => 330,
        Role::Rook => 500,
        Role::Queen => 900,
        Role::King => 20000,
    }
}
pub fn phase(p: &Chess) -> usize {
    let material: i32 = p
        .board()
        .iter()
        .filter(|(_, x)| !matches!(x.role, Role::Pawn | Role::King))
        .map(|(_, x)| value(x.role))
        .sum();
    if material <= 2600 {
        2
    } else if p.fullmoves().get() <= 10 {
        0
    } else {
        1
    }
}
#[derive(Clone, Debug)]
pub struct Review {
    pub side: Color,
    pub phase: usize,
    pub loss: i32,
}
#[derive(Default, Debug)]
pub struct Stats {
    pub n: usize,
    pub inaccuracy: usize,
    pub mistake: usize,
    pub blunder: usize,
    pub acpl: f32,
    pub accuracy: f32,
}
pub fn stats(entries: &[Review], side: Color, stage: Option<usize>) -> Stats {
    let mut s = Stats::default();
    for r in entries
        .iter()
        .filter(|r| r.side == side && stage.is_none_or(|x| x == r.phase))
    {
        s.n += 1;
        match r.loss {
            200.. => s.blunder += 1,
            100.. => s.mistake += 1,
            50.. => s.inaccuracy += 1,
            _ => {}
        }
        s.acpl += r.loss as f32;
        s.accuracy += 100.0 * (1.0 - (r.loss.min(300) as f32 / 300.0));
    }
    if s.n > 0 {
        s.acpl /= s.n as f32;
        s.accuracy /= s.n as f32;
    }
    s
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub kind: &'static str,
    pub source: Square,
    pub targets: Vec<Square>,
    pub candidate: Option<Move>,
}
fn sq(x: i32, y: i32) -> Option<Square> {
    if (0..8).contains(&x) && (0..8).contains(&y) {
        Some(Square::new((y * 8 + x) as u32))
    } else {
        None
    }
}
fn xy(s: Square) -> (i32, i32) {
    (s.file() as i32, s.rank() as i32)
}
fn attacks(p: &Chess, s: Square) -> Vec<Square> {
    let Some(piece) = p.board().piece_at(s) else {
        return vec![];
    };
    let (x, y) = xy(s);
    let mut out = Vec::new();
    let dirs = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (1, -1),
        (-1, 1),
        (-1, -1),
    ];
    match piece.role {
        Role::Pawn => {
            let dy = if piece.color == Color::White { 1 } else { -1 };
            for dx in [-1, 1] {
                if let Some(t) = sq(x + dx, y + dy) {
                    out.push(t);
                }
            }
        }
        Role::Knight => {
            for (dx, dy) in [
                (1, 2),
                (2, 1),
                (-1, 2),
                (-2, 1),
                (1, -2),
                (2, -1),
                (-1, -2),
                (-2, -1),
            ] {
                if let Some(t) = sq(x + dx, y + dy) {
                    out.push(t);
                }
            }
        }
        Role::King => {
            for (dx, dy) in dirs {
                if let Some(t) = sq(x + dx, y + dy) {
                    out.push(t);
                }
            }
        }
        _ => {
            for (dx, dy) in dirs {
                let diag = dx != 0 && dy != 0;
                if piece.role == Role::Bishop && !diag || piece.role == Role::Rook && diag {
                    continue;
                }
                for d in 1..8 {
                    let Some(t) = sq(x + dx * d, y + dy * d) else {
                        break;
                    };
                    out.push(t);
                    if p.board().piece_at(t).is_some() {
                        break;
                    }
                }
            }
        }
    };
    out
}
fn actual_patterns(p: &Chess) -> Vec<Pattern> {
    let mut out = Vec::new();
    for (s, piece) in p.board().iter() {
        let targets = attacks(p, s)
            .into_iter()
            .filter(|&t| {
                p.board()
                    .piece_at(t)
                    .is_some_and(|q| q.color != piece.color && value(q.role) > value(piece.role))
            })
            .collect::<Vec<_>>();
        if targets.len() > 1 {
            out.push(Pattern {
                kind: "fork",
                source: s,
                targets,
                candidate: None,
            });
        }
        if !matches!(piece.role, Role::Bishop | Role::Rook | Role::Queen) {
            continue;
        }
        let (x, y) = xy(s);
        for (dx, dy) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let diag = dx != 0 && dy != 0;
            if piece.role == Role::Bishop && !diag || piece.role == Role::Rook && diag {
                continue;
            }
            let mut hits = Vec::new();
            for d in 1..8 {
                let Some(t) = sq(x + dx * d, y + dy * d) else {
                    break;
                };
                if let Some(q) = p.board().piece_at(t) {
                    if q.color == piece.color {
                        break;
                    }
                    hits.push((t, q));
                    if hits.len() == 2 {
                        break;
                    }
                }
            }
            if hits.len() == 2 {
                let (a, q) = hits[0];
                let (b, r) = hits[1];
                let kind = if r.role == Role::King {
                    "pin"
                } else if q.role == Role::King || value(q.role) > value(r.role) {
                    "skewer"
                } else if value(r.role) > value(q.role) {
                    "relative pin"
                } else {
                    continue;
                };
                out.push(Pattern {
                    kind,
                    source: s,
                    targets: vec![a, b],
                    candidate: None,
                });
            }
        }
    }
    out
}
pub fn patterns(p: &Chess) -> Vec<Pattern> {
    let mut out = actual_patterns(p);
    for m in p.legal_moves() {
        let Some((_, to)) = endpoints(&m) else {
            continue;
        };
        let mut after = p.clone();
        after.play_unchecked(&m);
        for mut t in actual_patterns(&after)
            .into_iter()
            .filter(|t| t.kind == "fork" && t.source == to)
        {
            t.kind = "possible fork";
            t.candidate = Some(m.clone());
            out.push(t);
        }
    }
    out
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: &'static str,
    pub squares: Vec<Square>,
}
pub fn plans(p: &Chess) -> Vec<Plan> {
    let mut out = Vec::new();
    let side = p.turn();
    for file in 0..8 {
        let cells = (0..8).filter_map(|r| sq(file, r)).collect::<Vec<_>>();
        if !cells
            .iter()
            .any(|&s| p.board().piece_at(s).is_some_and(|x| x.role == Role::Pawn))
        {
            out.push(Plan {
                kind: "open file",
                squares: cells,
            });
        }
    }
    for (s, piece) in p.board().iter().filter(|(_, q)| q.color == side) {
        let (x, y) = xy(s);
        if piece.role == Role::Pawn {
            let passed = !p.board().iter().any(|(t, q)| {
                let (tx, ty) = xy(t);
                q.color != side
                    && q.role == Role::Pawn
                    && (tx - x).abs() <= 1
                    && if side == Color::White { ty > y } else { ty < y }
            });
            if passed {
                out.push(Plan {
                    kind: "passed pawn",
                    squares: vec![s],
                });
            }
        }
        if matches!(piece.role, Role::Knight | Role::Bishop)
            && y == if side == Color::White { 0 } else { 7 }
        {
            out.push(Plan {
                kind: "develop minor piece",
                squares: vec![s],
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pgn_and_fen() {
        let mut g = Game::load("[Result \"1-0\"]\n\n1. e4 e5 2. Nf3 1-0").unwrap();
        assert_eq!(g.moves.len(), 3);
        g.step(3);
        assert_eq!(
            g.board().board().piece_at(Square::F3).unwrap().role,
            Role::Knight
        );
        assert!(g.pgn().contains("1-0"));
        assert_eq!(Game::load(&g.pgn()).unwrap().moves.len(), 3);
        g.step(-1);
        let m = parse_uci(g.board(), "f1c4").unwrap();
        assert!(g.push(m));
        assert!(g.pgn().contains("Bc4"));
        assert!(!g.pgn().contains("Nf3"));
    }
    #[test]
    fn motifs() {
        let g = Game::set_fen("3r3k/5N2/8/8/8/8/8/4K3 b - - 0 1").unwrap();
        assert!(patterns(g.board())
            .iter()
            .any(|x| x.kind == "fork" && x.source == Square::F7));
        let g = Game::set_fen("4k3/4n3/8/8/8/8/8/4R1K1 w - - 0 1").unwrap();
        assert!(patterns(g.board()).iter().any(|x| x.kind == "pin"));
    }
    #[test]
    fn strategy() {
        let g = Game::set_fen("4k3/8/8/4P3/8/8/8/4K3 w - - 0 1").unwrap();
        assert!(plans(g.board()).iter().any(|p| p.kind == "passed pawn"));
        assert!(plans(g.board()).iter().any(|p| p.kind == "open file"));
    }
    #[test]
    fn metrics() {
        let r = [
            Review {
                side: Color::White,
                phase: 0,
                loss: 50,
            },
            Review {
                side: Color::White,
                phase: 1,
                loss: 100,
            },
            Review {
                side: Color::Black,
                phase: 2,
                loss: 200,
            },
        ];
        let s = stats(&r, Color::White, None);
        assert_eq!((s.inaccuracy, s.mistake, s.blunder), (1, 1, 0));
        assert_eq!(s.acpl, 75.0);
    }
}
