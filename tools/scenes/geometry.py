"""Procedural chess set. One unit is one square. Local Z points up."""

import math as m
import json
import sys


def piece(kind, sides=32):
    vertices, faces = [], []

    def loft(rows, n=sides, offset=(0, 0), aspect=1):
        for i, row in enumerate(rows):
            z, r, *center = row
            x, y = center or (0, 0)
            k = len(vertices)
            for j in range(n):
                a = j * 2 * m.pi / n
                vertices.append(
                    (
                        offset[0] + x + r * m.cos(a),
                        offset[1] + y + r * aspect * m.sin(a),
                        z,
                    )
                )
                if i:
                    p = k + j
                    q = k + (j + 1) % n
                    faces.extend([(p - n, q - n, p), (q - n, q, p)])

    def bead(z, r, x=0, y=0):
        loft(
            [
                (z - r * m.cos(i * m.pi / 10), r * m.sin(i * m.pi / 10))
                for i in range(11)
            ],
            16,
            (x, y),
        )

    def box(x, y, z, w, d, h, a=0):
        k = len(vertices)
        for t in [-1, 1]:
            for i, j in [(-1, -1), (1, -1), (1, 1), (-1, 1)]:
                vertices.append(
                    (
                        x + (i * w * m.cos(a) - j * d * m.sin(a)) / 2,
                        y + (i * w * m.sin(a) + j * d * m.cos(a)) / 2,
                        z + t * h / 2,
                    )
                )
        for i, j, l, o in [
            (3, 2, 1, 0),
            (4, 5, 6, 7),
            (0, 1, 5, 4),
            (1, 2, 6, 5),
            (2, 3, 7, 6),
            (3, 0, 4, 7),
        ]:
            faces.extend([(k + i, k + j, k + l), (k + l, k + o, k + i)])

    radius = dict(p=0.30, r=0.368, b=0.35, n=0.365, q=0.39, k=0.405)[kind]
    base = [
        (0, 0),
        (0, radius * 0.92),
        (0.04, radius),
        (0.092, radius),
        (0.124, radius * 0.955),
        (0.144, radius * 0.86),
        (0.163, radius * 0.88),
        (0.185, radius * 0.81),
    ]
    if kind == "r":
        loft(
            base
            + [
                (0.26, 0.227),
                (0.71, 0.185),
                (0.75, 0.225),
                (0.78, 0.223),
                (0.815, 0.268),
                (0.91, 0.268),
                (0.918, 0.17),
                (0.86, 0.17),
                (0.86, 0),
            ]
        )
        for i in range(6):
            a = i * m.pi / 3
            box(0.22 * m.cos(a), 0.22 * m.sin(a), 0.953, 0.095, 0.135, 0.10, a)
    elif kind == "n":
        loft(base + [(0.24, 0.272), (0.27, 0.29), (0.30, 0.27), (0.30, 0)])
        loft(
            [
                (0.28, 0.266),
                (0.4, 0.26, -0.033, 0),
                (0.62, 0.205, -0.085, 0),
                (0.83, 0.145, -0.097, 0),
                (0.955, 0.148, -0.032, 0),
                (1.095, 0.071, 0.013, 0),
                (1.105, 0, 0.01, 0),
            ],
            aspect=0.73,
        )
        loft(
            [
                (0.70, 0, 0.30, 0),
                (0.736, 0.091, 0.304, 0),
                (0.81, 0.145, 0.263, 0),
                (0.87, 0.211, 0.158, 0),
                (1.0, 0.181, 0.065, 0),
                (1.074, 0.12, 0.021, 0),
                (1.089, 0, 0.021, 0),
            ],
            aspect=0.65,
        )
        for sign in [-1, 1]:
            loft([(1.0, 0.059), (1.20, 0.005, -0.05, 0)], 8, (-0.056, sign * 0.066))
            bead(0.969, 0.028, 0.118, sign * 0.112)
        for i in range(7):
            bead(0.54 + 0.072 * i, 0.077, -0.273 + 0.004 * i * i, 0)
    else:
        z = dict(p=0.54, b=0.92, q=1.09, k=1.18)[kind]
        body = base + [
            (0.25, radius * 0.61),
            (0.33, radius * 0.46),
            (z * 0.77, radius * 0.32),
            (z - 0.075, 0.141),
            (z - 0.048, 0.188),
            (z - 0.015, 0.192),
            (z, 0.145),
            (z + 0.026, 0.16),
            (z + 0.046, 0.125),
            (z + 0.046, 0),
        ]
        loft(body)
        if kind == "p":
            bead(z + 0.163, 0.168)
        elif kind == "b":
            loft(
                [
                    (z, 0.08),
                    (z + 0.11, 0.167),
                    (z + 0.185, 0.16),
                    (z + 0.286, 0.105),
                    (z + 0.386, 0.015),
                ]
            )
            bead(z + 0.388, 0.038)
        elif kind == "q":
            loft(
                [
                    (z, 0.105),
                    (z + 0.185, 0.146),
                    (z + 0.276, 0.221),
                    (z + 0.27, 0.158),
                    (z + 0.234, 0),
                ]
            )
            for j in range(8):
                a = j * m.pi / 4
                x, y = 0.194 * m.cos(a), 0.194 * m.sin(a)
                loft([(z + 0.246, 0.055), (z + 0.352, 0.018)], 8, (x, y))
                bead(z + 0.36, 0.031, x, y)
            bead(z + 0.295, 0.081)
        else:
            loft(
                [
                    (z, 0.10),
                    (z + 0.16, 0.172),
                    (z + 0.26, 0.235),
                    (z + 0.3, 0.20),
                    (z + 0.312, 0.095),
                    (z + 0.35, 0.067),
                    (z + 0.35, 0),
                ]
            )
            box(0, 0, z + 0.437, 0.065, 0.067, 0.21)
            box(0, 0, z + 0.465, 0.208, 0.067, 0.06)
    return vertices, faces


if __name__ == "__main__":
    with open(sys.argv[1], "w") as f:
        json.dump({k: piece(k) for k in "pnbrqk"}, f)
