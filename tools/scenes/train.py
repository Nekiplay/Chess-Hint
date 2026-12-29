"""Generate labelled GPU scenes and train a small three-way occupancy MLP."""

import argparse
from pathlib import Path
import numpy as np
import cv2, chess, moderngl as gl
from geometry import piece

# top/bottom width ratio, height/width, vertical parallax, RGB materials
styles = {
    "side": (
        0.472,
        0.53,
        0.85,
        [255, 246, 225],
        [140, 100, 95],
        [220, 180, 123],
        [24, 21, 30],
    ),
    "low": (
        0.49,
        0.207,
        1.0,
        [255, 246, 225],
        [129, 89, 80],
        [220, 180, 123],
        [24, 21, 30],
    ),
    "top": (
        1.0,
        1.0,
        0.04,
        [255, 246, 230],
        [128, 88, 81],
        [220, 180, 121],
        [28, 24, 33],
    ),
    "front": (
        0.53,
        0.611,
        0.76,
        [255, 246, 225],
        [132, 92, 81],
        [215, 170, 113],
        [24, 21, 30],
    ),
    "wood": (
        0.908,
        0.843,
        0.43,
        [255, 192, 127],
        [144, 72, 33],
        [255, 227, 175],
        [67, 42, 30],
    ),
    "slate": (
        0.785,
        0.758,
        0.70,
        [235, 226, 217],
        [100, 97, 113],
        [206, 188, 153],
        [26, 25, 26],
    ),
}


class Renderer:
    def __init__(self):
        c = self.ctx = gl.create_standalone_context(backend="egl")
        self.p = c.program(
            vertex_shader="""#version 330
        uniform vec3 cam;
        uniform vec2 shift;
        uniform vec2 sun;
        uniform float rowScale;
        in vec3 point;
        in vec3 paint;
        out vec3 shade;
        out vec3 world;
        void main(){
            float z=point.z;
            float depth=1.-point.y*(1.-cam.x)/8.-z*(1.-cam.x)*cam.y/8.;
            float x=(point.x/8.-.5)*cam.x;
            float y=cam.x*(cam.y*point.y-z*cam.z)/8.;
            gl_Position=vec4(2.*x+shift.x*depth,(2.*y*rowScale-depth)+shift.y*depth,(.8-point.y*.15-z*.22)*depth,depth);
            world=point;
            shade=paint;
        }""",
            fragment_shader="""#version 330
        uniform vec2 sun;
        in vec3 world;
        in vec3 shade;
        out vec4 color;
        void main(){
            vec3 normal=normalize(cross(dFdx(world),dFdy(world)));
            vec3 light=normalize(vec3(sun,1.3));
            float k=.62+.52*max(dot(normal,light),0.);
            float shine=.33*pow(max(dot(normal,normalize(light+vec3(0,1,1))),0.),14.);
            if(world.z<=.001){k=1.+.045*sin(world.x*169.+sin(world.y*7.));shine=0.;}
            color=vec4(shade*k+shine,1.);
        }""",
        )
        self.models = {}
        for p in "pnbrqk":
            v, f = piece(p, 16)
            self.models[p] = np.array(v, dtype="f")[f].reshape(-1, 3)
        self.buf = c.buffer(reserve=8000000)
        self.vao = c.vertex_array(self.p, [(self.buf, "3f 3f", "point", "paint")])
        self.frames = {}

    def render(self, style, layout, rng, n):
        a, h, lift, *palette = styles[style]
        height = round(n * h)
        if (n, height) not in self.frames:
            self.frames[n, height] = self.ctx.simple_framebuffer((n, height))
        f = self.frames[n, height]
        f.use()
        f.clear(0.20, 0.20, 0.27, depth=1.0)
        self.ctx.enable(gl.DEPTH_TEST)
        self.p["cam"].value = (a, h, lift * rng.uniform(0.91, 1.08))
        self.p["shift"].value = (
            rng.uniform(-0.005, 0.005),
            rng.uniform(-0.004, 0.004) / h,
        )
        self.p["rowScale"].value = 1 / h
        light = rng.uniform(-1, 1, 2)
        self.p["sun"].value = tuple(light)
        colors = (
            np.clip(
                np.array(palette) * rng.uniform(0.9, 1.09, (4, 1))
                + rng.uniform(-6, 6, (4, 3)),
                0,
                255,
            )
            / 255
        )
        data = []

        def add(v, col):
            data.append(np.column_stack((v, np.broadcast_to(col, v.shape))))

        for i, p in enumerate(layout):
            y, x = divmod(i, 8)
            add(
                np.array(
                    [[0, 0, 0], [1, 0, 0], [1, 1, 0], [1, 1, 0], [0, 1, 0], [0, 0, 0]]
                )
                + [x, y, 0],
                colors[(x + y + (style == "side")) % 2],
            )
            if p == ".":
                continue
            v = (
                self.models[p.lower()]
                * np.array([1.0, 1.0, rng.uniform(0.9, 1.08)], dtype="f")
                * rng.uniform(0.91, 1.05)
            )
            v[:, :2] *= rng.uniform(0.91, 1.08)
            if p.lower() == "n" and x >= 4:
                v[:, 0] *= -1
            v += np.array([x + 0.5, y + 0.5, 0], dtype="f")
            add(v, colors[2 if p.isupper() else 3])
            # Project a contact shadow onto the board.
            rim = np.linspace(0, 2 * np.pi, 18)
            disk = np.stack(
                (0.35 * np.cos(rim), 0.31 * np.sin(rim), np.full(18, 0.0008)), axis=1
            )
            disk[:, :2] += [x + 0.5, y + 0.5] - 0.25 * light
            add(
                disk[[[0, j, j + 1] for j in range(1, 17)]].reshape(-1, 3),
                colors[(x + y + (style == "side")) % 2] * rng.uniform(0.46, 0.79),
            )
        mesh = np.ascontiguousarray(np.concatenate(data), dtype="f")
        self.buf.write(mesh)
        self.vao.render(vertices=len(mesh))
        im = np.frombuffer(f.read(), np.uint8).reshape(height, n, 3)
        return cv2.GaussianBlur(im, (3, 3), rng.uniform(0.36, 0.86))


def features(im, name):
    n = im.shape[1]
    a, h, *_ = styles[name]
    y, x = np.mgrid[:8, :8].reshape(2, 64, 1, 1) + 0.5
    scale = n * a / (1.0 - y * (1.0 - a) / 8.0) / 8.0
    dy, dx = np.mgrid[:9, :9]
    xx = n * 0.5 + scale * (x - 4 + (dx - 4) * 0.092)
    yy = scale * (y * h + (dy - 6) * 0.102)
    rgb = (
        im[
            np.clip(np.rint(yy).astype(int), 0, len(im) - 1),
            np.clip(np.rint(xx).astype(int), 0, n - 1),
        ]
        / 255.0
    )
    return np.column_stack(
        (rgb.reshape(64, -1), np.full(64, h), x.ravel() / 8, y.ravel() / 8)
    ).astype("f")


def sample(rng, ply):
    b = chess.Board()
    for _ in range(ply):
        moves = list(b.legal_moves)
        if not moves:
            break
        b.push(moves[rng.integers(len(moves))])
    s = "".join(
        b.piece_at(i ^ 56).symbol() if b.piece_at(i ^ 56) else "." for i in range(64)
    )
    return s[::-1] if rng.integers(2) else s


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=Path)
    parser.add_argument("--count", type=int, default=120)
    args = parser.parse_args()
    args.out.mkdir(exist_ok=True, parents=True)
    renderer = Renderer()
    cv2.setNumThreads(1)
    rng = np.random.default_rng(2026)
    train = []
    test = []
    for name in styles:
        for i in range(args.count + 20):
            layout = sample(rng, 0 if i % 14 == 0 else int(rng.integers(1, 65)))
            if name == "side":
                layout = "".join(np.rot90(np.array(list(layout)).reshape(8, 8)).flat)
            im = renderer.render(name, layout, rng, [384, 512, 640][i % 3])
            if i == 0:
                cv2.imwrite(str(args.out / (name + ".png")), im[:, :, ::-1])
            target = np.array(
                [0 if p == "." else 1 if p.isupper() else 2 for p in layout]
            )
            if i < args.count:
                train.append((features(im, name), target))
            else:
                test.append((features(im, name), target))
                (args.out / f"{name}-{i}-{im.shape[1]}.rgb").write_bytes(
                    layout.encode() + im.tobytes()
                )
        print(name, flush=True)
    X, Y = map(np.concatenate, zip(*train))
    from sklearn.neural_network import MLPClassifier

    net = MLPClassifier(
        (48,),
        max_iter=65,
        batch_size=256,
        random_state=33,
        learning_rate_init=0.003,
        early_stopping=True,
    )
    net.fit(X, Y)
    with open(args.out / "occupancy.bin", "wb") as file:
        for w, b in zip(net.coefs_, net.intercepts_):
            file.write(np.column_stack((w.T, b)).astype("<f4").tobytes())
    for i, name in enumerate(styles):
        x, y = map(np.concatenate, zip(*test[i * 20 : i * 20 + 20]))
        print(name, net.score(x, y))


if __name__ == "__main__":
    main()
