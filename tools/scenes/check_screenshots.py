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


def prepare_photos(folder):
    photos = DATA / "perspective"
    labels = json.loads((DATA / "perspective.json").read_text())
    if not labels or set(labels) != {p.name for p in photos.iterdir() if p.is_file()}:
        raise ValueError("Photo files and perspective.json must match")
    for name, (size, corners) in labels.items():
        frame = cv2.imread(str(photos / name))
        if (
            frame is None
            or list(frame.shape[1::-1]) != size
            or np.shape(corners) != (4, 2)
        ):
            raise ValueError(name)
        with (folder / name).open("wb") as file:
            np.array([size, *corners], dtype="<i4").tofile(file)
            cv2.cvtColor(frame, cv2.COLOR_BGR2RGB).tofile(file)


with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryDirectory() as photos:
    prepare_photos(Path(photos))
    renderer = Renderer()
    cases = json.loads((DATA / "cases.json").read_text())
    for name, case in cases.items():
        if "render" in case:
            for flip in (False, True):
                save(
                    Path(tmp) / f"{name}-render-{int(flip)}",
                    case,
                    scene(renderer, case, flip),
                    flip,
                )
        elif not any(
            (DATA / (name + ext)).exists() for ext in (".png", ".jpg", ".jpeg")
        ):
            raise FileNotFoundError(name)
    for path in DATA.iterdir():
        if path.suffix.lower() in (".png", ".jpg", ".jpeg"):
            case = cases[path.stem]
            save(
                Path(tmp) / path.name,
                case,
                cv2.cvtColor(cv2.imread(str(path)), cv2.COLOR_BGR2RGB),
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
