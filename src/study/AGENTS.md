# ChessHint Study development instructions

Scope: `src/study/`. Rust and egui only; keep the local mode inside the existing ChessHint executable. Do not introduce a Python runtime or separate application.

- The study is independent of the screen-overlay modules. Local training and saved-game review only; never add external screen capture, cursor hooks, global shortcuts, automated input to other applications, or anti-cheat bypass or detection logic.
- Use shakmaty and pgn-reader for legal moves, PGN, castling, promotion and en passant. Do not mutate position/history while dragging or previewing.
- Keep Stockfish UCI work off the UI thread, validate engine moves, ignore stale results and label geometric tactics and accuracy as estimates. Draw overlays inside the local board only.
- Maintain Russian/English strings and window-local shortcut conflict checks. Save settings and PGN in the local app data directory.
- Run `cargo fmt --check` for changed Rust files, `cargo test --locked`, and the ignored real UCI test using `STOCKFISH` when available. State what was actually tested; headless UI tests are not Windows interactive tests.
