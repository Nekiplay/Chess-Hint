use super::*;
use std::fs;

#[test]
#[ignore = "run python tools/scenes/check_screenshots.py"]
fn full_frames() {
    let root = std::env::var("CHESS_SCREENSHOTS").unwrap();
    let mut count = 0;
    let mut failed = 0;
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        eprintln!("Checking {:?}", path.file_name().unwrap());
        count += 1;
        let label = fs::read_to_string(path.join("label")).unwrap();
        let mut lines = label.lines();
        let meta: Vec<_> = lines.next().unwrap().split_whitespace().collect();
        let [w, h, x, y, n] = std::array::from_fn(|i| meta[i].parse::<i32>().unwrap());
        let flip = meta[6] == "1";
        let target: Board = lines.next().unwrap().parse().unwrap();
        let before = lines.next().unwrap();
        let last = lines.next().unwrap();
        let full = Image {
            w,
            h,
            pixels: fs::read(path.join("screen.rgb"))
                .unwrap()
                .chunks_exact(3)
                .map(|p| u32::from_be_bytes([0, p[0], p[1], p[2]]))
                .collect(),
        };
        assert_eq!(full.pixels.len(), (w * h) as usize);
        let Some((r, style)) = detect(&full).into_iter().max_by_key(|(r, _)| r.n) else {
            eprintln!("board missing");
            failed += 1;
            continue;
        };
        eprintln!("{style:?} {r:?}");
        if format!("{style:?}") != meta[5]
            || [r.x - x, r.y - y, r.n - n].iter().any(|d| d.abs() > n / 55)
        {
            failed += 1;
            continue;
        }
        let mut im = Image {
            w: r.n,
            h: style.height(r.n),
            pixels: vec![],
        };
        for row in r.y..r.y + im.h {
            for col in r.x..r.x + r.n {
                im.pixels.push(full.at(col, row))
            }
        }
        let mut expected = cells(&target);
        if flip {
            expected.reverse()
        }
        let mut ok = true;
        if matches!(style, Slate | Marble) {
            let obs = if style == Slate {
                slate_bases(&im)
            } else {
                style.color_bases(&im)
            };
            let mask = if flip { 7 } else { 56 };
            let wrong: Vec<_> = (0..64)
                .filter(|&i| obs[i] != side(expected[i]))
                .map(|i| cozy_chess::Square::index(i ^ mask).to_string())
                .collect();
            let marks = highlights(&im);
            eprintln!("base mismatches {wrong:?}, highlights {marks:?}");
            ok &= wrong.is_empty();
            if style == Slate && last != "-" {
                let mv: cozy_chess::Move = last.parse().unwrap();
                ok &= marks.len() == 2
                    && marks.contains(&(mv.from as usize ^ mask))
                    && marks.contains(&(mv.to as usize ^ mask));
            }
        }
        eprintln!("score {}", style.score(&full, r));
        let cold = style.read(&im, None, None);
        eprintln!("cold {:?}", cold.map(|a| crate::position::placement(&a)));
        ok &= cold == Some(expected) || (meta[7] == "1" && cold.is_none());
        if meta[7] == "1" {
            assert_ne!(before, "-");
            ok &= style.read(&im, None, Some(&target)) == Some(expected);
        } else if let Some(raw) = cold {
            ok &= Position::read(raw, None, None).is_some_and(|p| {
                p.a == cells(&target)
                    && p.flip == flip
                    && (if p.boards.len() == 1 {
                        p.boards.first().cloned()
                    } else {
                        recorded_opening(p.a, p.flip, &im, style)
                    })
                    .is_some_and(|b| b.side_to_move() == target.side_to_move())
            });
        }
        if before != "-" {
            let b: Board = before.parse().unwrap();
            let mut next = b.clone();
            next.play(last.parse().unwrap());
            assert_eq!(cells(&next), cells(&target));
            let old = Position {
                a: cells(&b),
                flip,
                boards: vec![b],
            };
            let raw = style.read(&im, Some(&old), None);
            let tracked = raw.and_then(|a| Position::read(a, Some(&old), None));
            let valid = tracked.is_some_and(|p| {
                p.flip == flip && p.a == cells(&target) && p.boards.contains(&next)
            });
            eprintln!("legal transition {last} {valid}");
            ok &= valid;
        }
        if !ok {
            eprintln!("FAILED {:?}", path.file_name().unwrap());
            failed += 1
        }
    }
    assert!(count > 0);
    assert_eq!(failed, 0, "failed frames out of {count}");
}

// Compare playing surfaces, ignoring frames, clocks and off-board pieces.
// Corners may lie outside the photograph. Match cyclically for rotated views.
#[test]
#[ignore = "run python tools/scenes/check_screenshots.py"]
fn perspective_photos() {
    let root = std::env::var("CHESS_PHOTOS").unwrap();
    let mut misses = Vec::new();
    let strict = std::env::var_os("STRICT_PHOTOS").is_some();
    let mut total = 0;
    let mut recognized = 0;
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let data = fs::read(&path).unwrap();
        let (header, bytes) = data.split_at(40);
        let mut fields = header
            .chunks_exact(4)
            .map(|p| i32::from_le_bytes(p.try_into().unwrap()));
        let mut value = || fields.next().unwrap();
        let (w, h) = (value(), value());
        let corners: [(i32, i32); 4] = std::array::from_fn(|_| (value(), value()));
        let im = Image {
            w,
            h,
            pixels: bytes
                .chunks_exact(3)
                .map(|p| u32::from_be_bytes([0, p[0], p[1], p[2]]))
                .collect(),
        };
        assert_eq!(im.pixels.len(), (w * h) as usize);
        let board = detect(&im).into_iter().max_by_key(|(r, _)| r.n);
        let name = path.file_name().unwrap().to_str().unwrap();
        total += 1;
        eprintln!("{name} {board:?}");
        // Only a missing detection is expected for these four cases.
        // A wrong board or an unlisted miss must always fail.
        let known_miss = matches!(
            name,
            "mobile.webp" | "walnut.jpg" | "showroom.webp" | "captured.jpg"
        );
        if board.is_none() && known_miss && !strict {
            eprintln!("::warning::Board not detected in {name}");
            continue;
        }
        let matched = board.is_some_and(|(r, style)| {
            let points =
                [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].map(|(u, v)| style.point(r.n, u, v));
            (0..4).any(|shift| {
                points.iter().enumerate().all(|(i, &(x, y))| {
                    let (a, b) = corners[(i + shift) % 4];
                    (r.x + x - a).abs().max((r.y + y - b).abs()) <= w.max(h) / 25
                })
            })
        });
        if !matched {
            misses.push(name.to_string());
        } else {
            recognized += 1;
            if known_miss {
                eprintln!("::notice::Remove {name} from the known misses");
            }
        }
    }
    assert!(total > 0);
    eprintln!("Photo surfaces recognized: {recognized}/{total}");
    assert!(misses.is_empty(), "missed surfaces {misses:?}");
}
