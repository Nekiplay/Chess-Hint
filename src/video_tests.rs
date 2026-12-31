use super::*;
use std::fs;

#[test]
#[ignore = "run python tools/scenes/check_videos.py"]
fn video_tracking() {
    let root = std::path::PathBuf::from(std::env::var("CHESS_VIDEOS").unwrap());
    let mut failed = 0;
    for (name, style, plies) in [("marble", Marble, 26), ("slate", Slate, 50)] {
        let mut board = Board::default();
        let mut previous = None;
        let mut before_gap = None;
        let labels = fs::read_to_string(root.join(format!("{name}.txt"))).unwrap();
        assert_eq!(labels.lines().count(), plies + 1);
        for (i, line) in labels.lines().enumerate() {
            let mut fields = line.split_whitespace();
            let w = fields.next().unwrap().parse().unwrap();
            let h = fields.next().unwrap().parse().unwrap();
            let frame = fields.next().unwrap();
            let mv = fields.next().unwrap();
            if i > 0 {
                board.play(mv.parse().unwrap());
            } else {
                assert_eq!(mv, "-");
            }
            let full = Image {
                w,
                h,
                pixels: fs::read(root.join(format!("{name}-{i}.rgb")))
                    .unwrap()
                    .chunks_exact(3)
                    .map(|p| u32::from_be_bytes([0, p[0], p[1], p[2]]))
                    .collect(),
            };
            assert_eq!(full.pixels.len(), (w * h) as usize);
            let tag = format!("{style:?} ply {i} frame {frame} {mv}");
            let tracked = detect(&full)
                .into_iter()
                .filter(|(_, s)| *s == style)
                .max_by_key(|(r, _)| r.n)
                .and_then(|(r, _)| {
                    let mut im = Image {
                        w: r.n,
                        h: style.height(r.n),
                        pixels: vec![],
                    };
                    for y in r.y..r.y + im.h {
                        for x in r.x..r.x + r.n {
                            im.pixels.push(full.at(x, y))
                        }
                    }
                    let obs = if style == Slate {
                        slate_bases(&im)
                    } else {
                        style.color_bases(&im)
                    };
                    let expected = cells(&board).map(side);
                    // A taskbar preview obscures e1 and f1 only on the initial Slate sample.
                    let wrong: Vec<_> = (0..64)
                        .filter(|&j| {
                            obs[j] != expected[j]
                                && !(style == Slate && i == 0 && matches!(j, 60 | 61))
                        })
                        .map(|j| cozy_chess::Square::index(j ^ 56))
                        .collect();
                    if !wrong.is_empty() {
                        eprintln!("{tag}: occupancy mismatch {wrong:?}");
                        failed += 1;
                    }
                    if style == Marble && i == 26 {
                        // Lose the frames for ...h5 and g5; the rook then refills h7.
                        let resumed = style
                            .read(&im, before_gap.as_ref(), None)
                            .and_then(|a| Position::read(a, before_gap.as_ref(), None));
                        assert_eq!(
                            resumed.map(|p| p.boards),
                            Some(vec![board.clone()]),
                            "{tag}"
                        );
                    }
                    let a = style.read(&im, previous.as_ref(), None)?;
                    Position::read(a, previous.as_ref(), None)
                });
            if tracked
                .as_ref()
                .is_some_and(|p| !p.flip && p.a == cells(&board) && p.boards == [board.clone()])
            {
                if let Some(old) = &previous {
                    let (before, played, next) = old.transition(&cells(&board)).expect(&tag);
                    assert_eq!(played.to_string(), mv, "{tag}");
                    assert_eq!(before.side_to_move(), !board.side_to_move(), "{tag}");
                    assert_eq!(next, board, "{tag}");
                }
                if style == Marble && i == 23 {
                    before_gap = tracked.clone();
                }
                previous = tracked;
            } else {
                eprintln!("FAIL {tag}: missing board or incorrect position");
                failed += 1;
                // Continue diagnostics from the last labelled position only after failing.
                previous = Some(Position {
                    flip: false,
                    a: cells(&board),
                    boards: vec![board.clone()],
                });
            }
        }
        eprintln!("{style:?}: checked initial position and {plies} moves");
    }
    assert_eq!(failed, 0);
}
