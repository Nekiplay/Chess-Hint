"""Run full-frame camera regressions without storing generated frames."""

import json
import os
from pathlib import Path
import subprocess
import tempfile

import chess
import cv2
import numpy as np
from train import Renderer

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "tests/screenshots"


def scene(renderer, case, flip):
    w, h = case["render"]
    x, y, n = case["rect"]
    board = chess.Board(case["fen"])
    layout = "".join(
        (
            board.piece_at(i ^ (7 if flip else 56)).symbol()
            if board.piece_at(i ^ (7 if flip else 56))
            else "."
        )
        for i in range(64)
    )
    frame = np.full((h, w, 3), 40, np.uint8)
    grid = renderer.render("slate", layout, np.random.default_rng(2026), n)
    frame[y : y + len(grid), x : x + n] = grid

    def point(u, v):
        scale = 0.785 / (1 - 0.215 * v / 8)
        return round(x + n * (0.5 + (u / 8 - 0.5) * scale)), round(
            y + len(grid) * v / 8 * scale
        )

    for square in (case["last"][:2], case["last"][2:]):
        row, col = divmod(chess.parse_square(square) ^ (7 if flip else 56), 8)
        corners = [point(col + i, row + j) for i, j in [(0, 0), (1, 0), (1, 1), (0, 1)]]
        cv2.polylines(frame, [np.array(corners)], True, (255, 255, 0), 2)
    return frame


def save(folder, case, frame, flip):
    folder.mkdir()
    h, w = frame.shape[:2]
    fields = [
        w,
        h,
        *case["rect"],
        case["style"],
        int(flip),
        int(case.get("needs_history", False)),
    ]
    lines = [
        " ".join(map(str, fields)),
        case["fen"],
        case.get("before", "-"),
        case.get("last", "-"),
    ]
    (folder / "label").write_text("\n".join(lines))
    frame.tofile(folder / "screen.rgb")


def pairs(folder):
    images = {
        p
        for p in folder.iterdir()
        if p.suffix.lower() in (".png", ".jpg", ".jpeg", ".webp")
    }
    for label in sorted(folder.glob("*.json")):
        case = json.loads(label.read_text(encoding="utf-8"))
        if "image" not in case:
            if folder != DATA or "render" not in case:
                raise ValueError(f"{label}: missing image")
            yield label, case, None
            continue
        path = folder / case["image"]
        if path not in images or path.with_suffix(".json") != label:
            raise ValueError(f"{label}: expected matching image, got {path}")
        images.remove(path)
        yield label, case, path
    if images:
        raise ValueError(f"Missing JSON for {sorted(images)}")


def prepare_photos(folder):
    photos = DATA / "perspective"
    for label, case, path in pairs(photos):
        name, size, corners = path.name, case["size"], case["corners"]
        frame = cv2.imread(str(photos / name))
        if (
            frame is None
            or list(frame.shape[1::-1]) != size
            or np.shape(corners) != (4, 2)
        ):
            raise ValueError(name)
        limits = [case.get("grid", 8), round(case.get("tolerance", 0.04) * 1000)]
        with (folder / name).open("wb") as file:
            np.array([size, *corners, limits], dtype="<i4").tofile(file)
            cv2.cvtColor(frame, cv2.COLOR_BGR2RGB).tofile(file)
        # Recheck at another zoom and offset without changing the source files.
        small = cv2.resize(frame, None, fx=0.8, fy=0.8, interpolation=cv2.INTER_AREA)
        padded = cv2.copyMakeBorder(
            small, 32, 15, 51, 24, cv2.BORDER_CONSTANT, value=(40, 40, 40)
        )
        projected = np.rint(np.array(corners) * 0.8 + [51, 32])
        with (folder / ("scaled-" + name)).open("wb") as file:
            np.array([padded.shape[1::-1], *projected, limits], dtype="<i4").tofile(
                file
            )
            cv2.cvtColor(padded, cv2.COLOR_BGR2RGB).tofile(file)


with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryDirectory() as photos:
    prepare_photos(Path(photos))
    renderer = Renderer()
    for label, case, path in pairs(DATA):
        if "render" in case:
            for flip in (False, True):
                save(
                    Path(tmp) / f"{label.stem}-render-{int(flip)}",
                    case,
                    scene(renderer, case, flip),
                    flip,
                )
        if path is not None:
            frame = cv2.imread(str(path))
            if frame is None:
                raise ValueError(f"Cannot read {path}")
            save(
                Path(tmp) / path.name,
                case,
                cv2.cvtColor(frame, cv2.COLOR_BGR2RGB),
                case.get("flip", False),
            )
    subprocess.run(
        [
            "cargo",
            "test",
            "--release",
            "--locked",
            "screenshot_tests",
            "--",
            "--ignored",
            "--nocapture",
        ],
        cwd=ROOT,
        env=dict(os.environ, CHESS_SCREENSHOTS=tmp, CHESS_PHOTOS=photos),
        check=True,
    )
