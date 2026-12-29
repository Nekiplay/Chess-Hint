"""blender -b -t 2 -P studio.py -- meshes.json chess.blend"""

import bpy, sys, json, math
from mathutils import Vector

src, out = sys.argv[-2:]
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.cycles.samples = 24
scene.cycles.use_denoising = False
scene.render.resolution_x = 1200
scene.render.resolution_y = 630
scene.render.resolution_percentage = 100
scene.world = bpy.data.worlds.new("Twilight")
scene.world.color = (0.125, 0.155, 0.235)


def mat(name, c, rough=0.32, metal=0.12):
    m = bpy.data.materials.new(name)
    m.diffuse_color = (*c, 1)
    m.roughness = rough
    m.metallic = metal
    return m


ebony = mat("Obsidian", (0.014, 0.011, 0.018), 0.28, 0.22)
gold = mat("Champagne", (0.81, 0.52, 0.245), 0.26, 0.42)
walnut = mat("Rosewood", (0.134, 0.049, 0.034))
cream = mat("Ivory", (0.91, 0.795, 0.66))
frame = mat("Mahogany", (0.052, 0.018, 0.015))


def cube(name, loc, dimensions, m, bevel=0):
    bpy.ops.mesh.primitive_cube_add(size=1, location=loc)
    ob = bpy.context.object
    ob.name = name
    ob.dimensions = dimensions
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    ob.data.materials.append(m)
    if bevel:
        mod = ob.modifiers.new("Edge", "BEVEL")
        mod.width = bevel
        mod.segments = 3


cube("Board", (0, 0, -0.19), (8.86, 8.86, 0.34), frame, 0.064)
cube("Inlay", (0, 0, -0.027), (8.055, 8.055, 0.028), gold)
cube(
    "Table",
    (0, 0, -0.43),
    (200, 200, 0.14),
    mat("Midnight", (0.032, 0.046, 0.09), 0.65),
)
models = {}
for letter, (v, f) in json.load(open(src)).items():
    mesh = bpy.data.meshes.new(letter)
    mesh.from_pydata(v, [], f)
    mesh.update()
    mesh.materials.append(ebony)
    for face in mesh.polygons:
        face.use_smooth = True
    models[letter] = mesh
for y, row in enumerate(
    ["rnbqkbnr", "pppppppp"] + ["........"] * 4 + ["PPPPPPPP", "RNBQKBNR"]
):
    for x, p in enumerate(row):
        sq = "abcdefgh"[x] + str(8 - y)
        a, b = x - 3.5, 3.5 - y
        cube(
            sq,
            (a, b, -0.011),
            (0.999, 0.999, 0.022),
            [cream, walnut][(x + y) % 2],
            0.004,
        )
        if p == ".":
            continue
        ob = bpy.data.objects.new(p + " " + sq, models[p.lower()])
        scene.collection.objects.link(ob)
        ob.location = (a, b, 0)
        ob.material_slots[0].link = "OBJECT"
        ob.material_slots[0].material = gold if p.isupper() else ebony
        if p.lower() == "n":
            ob.rotation_euler.z = 0.46 * (1 if p.isupper() else -1) + (
                math.pi if x > 4 else 0
            )
for loc, power, size, col in [
    ((4, 1, 8), 1150, 5, (1, 0.86, 0.72)),
    ((-6, -3, 6), 940, 4, (0.74, 0.81, 1)),
    ((0, 6, 4), 620, 4, (1, 0.85, 0.67)),
]:
    bpy.ops.object.light_add(type="AREA", location=loc)
    lamp = bpy.context.object
    lamp.data.energy = power
    lamp.data.size = size
    lamp.data.color = col
    lamp.rotation_euler = (-Vector(loc)).to_track_quat("-Z", "Y").to_euler()
for idx, (name, loc, lens) in enumerate(
    [
        ("Low • Black", (0, 11.8, 3.18), 30),
        ("Overhead", (0, -0.01, 17), 37),
        ("Three quarter", (5, -10, 9), 32),
        ("Front", (0, -10, 10), 34),
    ]
):
    bpy.ops.object.camera_add(location=loc)
    cam = bpy.context.object
    cam.name = name
    cam.rotation_euler = (
        (Vector((0, 0, 0.36)) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    )
    cam.data.lens = lens
    scene.timeline_markers.new(name, frame=idx + 1).camera = cam
    if not idx:
        scene.camera = cam
# Separate editable copies for the brown/green 2D palettes and slate camera.
for name, light, dark, white, black, height in [
    (
        "Slate",
        (0.85, 0.76, 0.72),
        (0.14, 0.125, 0.18),
        (0.74, 0.59, 0.37),
        (0.009, 0.009, 0.012),
        0.82,
    ),
    (
        "Green",
        (0.84, 0.84, 0.59),
        (0.16, 0.33, 0.09),
        (0.99, 0.88, 0.57),
        (0.049, 0.044, 0.038),
        0.69,
    ),
    (
        "Brown",
        (0.87, 0.64, 0.40),
        (0.45, 0.22, 0.11),
        (0.96, 0.93, 0.87),
        (0.009, 0.009, 0.009),
        0.91,
    ),
]:
    variant = bpy.data.scenes.new(name)
    variant.world = scene.world
    variant.render.engine = "CYCLES"
    variant.cycles.use_denoising = False
    variant.cycles.samples = 12
    palette = {
        cream: mat(name + " Light", light),
        walnut: mat(name + " Dark", dark),
        gold: mat(name + " White", white),
        ebony: mat(name + " Black", black),
    }
    for ob in scene.objects:
        item = ob.copy()
        variant.collection.objects.link(item)
        if ob.type == "CAMERA" and ob.name == "Front":
            variant.camera = item
        if ob.type != "MESH":
            continue
        for slot in item.material_slots:
            original = slot.material
            slot.link = "OBJECT"
            slot.material = palette.get(original, original)
        if ob.data.name in models:
            item.scale.z = height
            if name == "Green":
                item.data = ob.data.copy()
                for face in item.data.polygons:
                    face.use_smooth = False
                mod = item.modifiers.new("Facets", "DECIMATE")
                mod.ratio = 0.22
                item.material_slots[0].link = "OBJECT"
                item.material_slots[0].material = palette[ob.material_slots[0].material]
    variant.use_fake_user = True
scene.frame_end = 4
scene.frame_set(1)
bpy.ops.wm.save_as_mainfile(filepath=out)
scene.render.filepath = out + ".png"
bpy.ops.render.render(write_still=True)
