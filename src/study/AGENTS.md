# ChessHint Study development instructions

Scope: `src/study/`. Keep this module independent from the screen-overlay application and its Rust modules. It is for local training and reviewing saved games only.

- Never add screen capture, cursor hooks, global shortcuts, automated input to other applications, or anti-cheat bypass or detection logic.
- Use python-chess for legality, move parsing/PGN and chess state. Preserve castling, en passant and promotion state; never infer a committed move from drag coordinates until release.
- Keep Stockfish UCI work off the UI thread, ignore stale results for a different position or game, and label heuristic tactics and accuracy as estimates.
- Maintain Russian and English texts, accessible local shortcuts and keyboard conflict checks. Keep move history separate from engine previews.
- Store local PGNs and settings in the application data directory. Do not send game data or screenshots externally.
- Before changing behavior: run `python -m pytest src/study/test_study.py -q` (with `QT_QPA_PLATFORM=offscreen` in headless environments), and test relevant GUI interactions. Do not claim real engine integration was tested unless it was run against an actual UCI engine.
