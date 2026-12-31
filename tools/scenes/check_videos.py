"""Decode lossless board samples in move order for the Rust tracker."""
import os
from pathlib import Path
import subprocess
import tempfile

import cv2

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "tests/videos"


def prepare(folder):
    for name in ("marble", "slate"):
        video = cv2.VideoCapture(str(DATA / f"{name}.mkv"))
        labels = (DATA / f"{name}.txt").read_text().splitlines()
        if not video.isOpened() or len(labels) < 2:
            raise ValueError(f"{name} requires a readable game and move labels")
        with (folder / f"{name}.txt").open("w") as out:
            for index, label in enumerate(labels):
                ok, image = video.read()
                if not ok:
                    raise ValueError(f"{name} missing sample {index}")
                # Both 1280x720 recordings compress the 1280x1024 desktop vertically.
                image = cv2.resize(image, None, fx=1, fy=1024 / 720)
                h, w = image.shape[:2]
                print(w, h, label, file=out)
                cv2.cvtColor(image, cv2.COLOR_BGR2RGB).tofile(folder / f"{name}-{index}.rgb")
            if video.read()[0]:
                raise ValueError(f"{name} has unlabelled samples")
        video.release()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        prepare(Path(tmp))
        subprocess.run(
            [
                "cargo", "test", "--release", "--locked", "video_tracking",
                "--", "--ignored", "--nocapture",
            ],
            cwd=ROOT,
            env=dict(os.environ, CHESS_VIDEOS=tmp),
            check=True,
        )
