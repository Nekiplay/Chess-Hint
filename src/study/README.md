# ChessHint Study (Rust / egui)

Local board and completed-game review mode integrated into the existing ChessHint executable. No Python, separate interpreter, or second executable is required. The Windows application opens a visible control center on Insert; it pauses the external detector and provides an entry to the local Study. It never applies screen-capture exclusion to the control center. The study has no access to the overlay's screen captures or game-control APIs.

## Run

Windows: press Insert in the main program and choose Open Study, or launch directly (use the normal ChessHint build, including the bundled Stockfish):

```powershell
.\ChessHint.exe --study
```

From the repository root, after preparing the normal Windows Stockfish asset:

```powershell
cargo run --locked --release -- --study
```

On Linux, set `STOCKFISH` to the path to a local Stockfish executable or enter its path in the study GUI; then use the same Cargo command. Windows defaults to extracting the existing bundled Stockfish. Set a different local UCI executable in the GUI if desired. The study does not download anything, access an online game, or send external input.

## Interface

- Local legal board: 2D, front, side and diagonal stylized 3D viewpoints, six palettes (including Golden Walnut and Graphite), two piece styles and flip. The reference palettes are original procedural renderings, not trained external-screen classifiers.
- Dragging renders a temporary ghost at the original cell; the position changes only on a legal release. Choose a promotion from the dialog. Import a full FEN, paste a PGN, or enter a local PGN filepath. Load and save the currently recorded main line, navigate earlier moves, or replay the last local match from `last.pgn`. Starting a different move from an earlier position replaces its later continuation in this local notebook.
- Stockfish analyzes the local board on a background worker; its white-relative evaluation appears below the board. The preview shows its move plus the next reply when available, including captures. The best-move button or local shortcut applies a move only to the studio's own board. Arrows end before the destination center and are painted under the pieces.
- Select current and potential geometric forks, pins, relative pins and skewers to highlight them. The strategy panel highlights open files, passed pawns and undeveloped minor pieces for the side to move. These are training cues, not proof of winning tactics or a guaranteed plan.
- Full recorded-game review: select white/black and opening/middlegame/endgame. Thresholds for errors are 50/100/200 centipawn loss. Accuracy is an explicitly labeled local linear estimate, not Lichess/Chess.com accuracy or Elo. The mate score convention is approximately 10,000 centipawns. Opening = up to move 10 unless endgame; endgame = ≤ 2,600 CP of combined non-pawn/non-king material.
- English/Russian flag selector, editable window-scoped key combinations. Local storage: `%LOCALAPPDATA%/ChessHintStudy` or `~/.local/share/ChessHintStudy`.

## Checks

```powershell
cargo test --locked
$env:STOCKFISH = "C:\\path\\to\\stockfish.exe"
cargo test --locked study::uci::tests::real_uci -- --ignored
```

Tests cover PGN/FEN legality, branching main line, statistics, tactics, strategic features, camera/square projection, hotkeys and headless GUI rendering. A separate UCI test verifies two-ply analysis and game review with a real Stockfish executable.
