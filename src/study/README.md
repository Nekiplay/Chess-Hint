# ChessHint Study

A separate local chess board and completed-game review interface. It does not import the desktop-overlay modules, capture external windows, hook global input, or control another game. The existing Rust application and its build remain unchanged.

## Run (Windows or Linux)

From the repository root:

```powershell
python -m pip install -r src/study/requirements.txt
python src/study/app.py
```

Install a local UCI Stockfish executable from the official Stockfish distribution. Select it with **Stockfish executable**; if it is in PATH it is found automatically. The studio never downloads or starts an engine until asked to analyze. There is no network integration.

- Open an existing PGN, import a FEN, or play a legal move on the studio's own board. Dragging only displays a ghost and floating piece; no move is committed before legal release. Illegal releases leave the position unchanged. Pawn promotion is selectable.
- The move panel navigates the game. A new move can form a variation; PGN export follows the selected branch. Committed moves are atomically saved to `last.pgn` in `%LOCALAPPDATA%/ChessHintStudy` (Linux: `~/.local/share/ChessHintStudy`). Use **Last game** to reopen it. The studio never records an external match. 
- **Analyze position** displays the white-perspective engine evaluation below the board and up to two plies of the principal variation. Captures in those plies are listed. **Preview continuation** shows the result without committing moves. **Play best locally** plays a legal engine move exclusively in this board.
- Six board palettes, two piece-font styles, 2D, front, side and diagonal stylized 3D viewpoints; camera rotation and board flipping. Pieces are projected geometry and glyphs, not an external-screen classifier. Golden Walnut uses warm wood, gold trim and cream/dark-brown pieces; Graphite uses a grey/violet board with ivory/black pieces. These are original stylized reference themes, not copies of screenshot assets. This module does not perform screenshot recognition or training.
- Local window-only keyboard shortcuts can be reassigned, including combinations. English/Russian switch in the top right. Settings are persisted separately.
- **Review game** evaluates each played move compared with the engine's best root score from the same side's perspective. The labels use 50/100/200 centipawn loss thresholds for inaccuracy/mistake/blunder; the mate-score convention is 10,000. Average centipawn loss and a clearly labeled local linear accuracy estimate are calculated independently for each side. Opening = up to move 10 unless endgame; endgame = ≤ 2,600 centipawns of non-pawn, non-king material on both sides; otherwise middlegame. This is a training metric, not official Lichess/Chess.com accuracy or Elo.
- The tactic panel shows geometric forks, pins, relative pins, skewers, and legal candidate fork moves. Select one to highlight the relevant squares. These patterns do not prove a forced material win.

Example positions (load with Import FEN):
- Initial position: `rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1`
- After 1.e3 d5, with a white pawn still on d2: `rnbqkbnr/ppp1pppp/8/3p4/8/4P3/PPPP1PPP/RNBQKBNR w KQkq d6 0 2`

## Checks

```powershell
python -m pip install pytest
python -m pytest src/study/test_study.py -q
```

On Linux without a display set `QT_QPA_PLATFORM=offscreen`. Tests cover PGN branches, legal moves, side-perspective score calculations, tactical examples, projected square mapping and drag release. A real Stockfish installation is a separate integration check.
