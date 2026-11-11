# Builds and renders the Big Dale mascot: a RAM stick in a trucker hat,
# sweatband, aviators and a gold chain. Run headless on the render machine:
#   blender -b -P design/mascot.py -- <output-dir>
# Writes mascot.png (1024x1024, transparent background).

import math
import sys

import bmesh
import bpy
from mathutils import Euler, Quaternion, Vector

out_dir = sys.argv[sys.argv.index("--") + 1]

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
root = bpy.data.objects.new("Dale", None)
scene.collection.objects.link(root)


def material(name, color, metallic=0.0, roughness=0.5, emission=0.0):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Metallic"].default_value = metallic
    bsdf.inputs["Roughness"].default_value = roughness
    if emission:
        bsdf.inputs["Emission Color"].default_value = (*color, 1.0)
        bsdf.inputs["Emission Strength"].default_value = emission
    return mat


PCB = material("pcb", (0.02, 0.16, 0.06), roughness=0.45)
GOLD = material("gold", (1.0, 0.68, 0.22), metallic=1.0, roughness=0.22)
CHIP = material("chip", (0.015, 0.015, 0.018), roughness=0.35)
LENS = material("lens", (0.01, 0.01, 0.015), metallic=0.8, roughness=0.04)
RED = material("red", (0.62, 0.03, 0.03), roughness=0.6)
WHITE = material("white", (0.85, 0.85, 0.82), roughness=0.8)


def link(obj, mat):
    scene.collection.objects.link(obj)
    obj.parent = root
    obj.data.materials.append(mat)
    return obj


def box(name, size, loc, mat, bevel=0.0):
    mesh = bpy.data.meshes.new(name)
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=Vector(size), verts=bm.verts)
    bm.to_mesh(mesh)
    bm.free()
    obj = link(bpy.data.objects.new(name, mesh), mat)
    obj.location = loc
    if bevel:
        mod = obj.modifiers.new("bevel", "BEVEL")
        mod.width = bevel
        mod.segments = 3
    return obj


def torus(name, major, minor, loc, rot, mat, scale=(1, 1, 1), arc=2 * math.pi):
    mesh = bpy.data.meshes.new(name)
    bm = bmesh.new()
    segs, ring = 32, 12
    closed = arc >= 2 * math.pi
    count = segs if closed else segs + 1
    verts = []
    for i in range(count):
        a = arc * i / segs
        row = []
        for j in range(ring):
            b = 2 * math.pi * j / ring
            r = major + minor * math.cos(b)
            row.append(bm.verts.new((r * math.cos(a), r * math.sin(a), minor * math.sin(b))))
        verts.append(row)
    for i in range(segs):
        n = (i + 1) % count
        for j in range(ring):
            bm.faces.new((verts[i][j], verts[n][j], verts[n][(j + 1) % ring], verts[i][(j + 1) % ring]))
    if not closed:
        for row in (verts[0], verts[-1]):
            bm.faces.new(row)
    bm.to_mesh(mesh)
    bm.free()
    for poly in mesh.polygons:
        poly.use_smooth = True
    obj = link(bpy.data.objects.new(name, mesh), mat)
    obj.location = loc
    obj.rotation_mode = "QUATERNION"
    obj.rotation_quaternion = rot
    obj.scale = scale
    return obj


def cylinder(name, radius, depth, loc, rot, mat, scale=(1, 1, 1)):
    mesh = bpy.data.meshes.new(name)
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=48, radius1=radius, radius2=radius, depth=depth)
    bm.to_mesh(mesh)
    bm.free()
    for poly in mesh.polygons:
        poly.use_smooth = True
    obj = link(bpy.data.objects.new(name, mesh), mat)
    obj.location = loc
    obj.rotation_euler = rot
    obj.scale = scale
    return obj


# The stick: standing upright, contacts at the bottom like feet.
H, W, T = 3.4, 0.95, 0.08
box("pcb", (W, T, H), (0, 0, H / 2), PCB, bevel=0.01)
for i in range(18):
    x = -W / 2 + 0.07 + i * (W - 0.14) / 17
    box(f"pin{i}", (0.03, T + 0.006, 0.2), (x, 0, 0.1), GOLD)
for i, z in enumerate((0.55, 1.08, 1.61)):
    box(f"chip{i}", (0.66, 0.04, 0.4), (0, -T / 2 - 0.02, z), CHIP, bevel=0.008)

# Aviators.
face_y = -T / 2 - 0.05
for side in (-1, 1):
    cylinder(f"lens{side}", 0.17, 0.02, (side * 0.21, face_y, 2.72),
             (math.radians(90), 0, 0), LENS, scale=(1.15, 0.82, 1))
    torus(f"frame{side}", 0.175, 0.012, (side * 0.21, face_y, 2.72),
          Euler((math.radians(90), 0, 0)).to_quaternion(), GOLD, scale=(1.15, 0.82, 1))
cylinder("bridge", 0.01, 0.08, (0, face_y, 2.8), (0, math.radians(90), 0), GOLD)

# Horseshoe mustache: the top half of a fat ring, facing the camera.
torus("stache", 0.17, 0.045, (0, face_y - 0.01, 2.36),
      Euler((math.radians(90), 0, 0)).to_quaternion(), CHIP, scale=(1.25, 1, 1.1), arc=math.pi)

# Sweatband: white with a red stripe.
box("band", (W + 0.04, T + 0.05, 0.2), (0, 0, 3.12), WHITE, bevel=0.02)
box("stripe", (W + 0.05, T + 0.06, 0.05), (0, 0, 3.12), RED)

# Trucker hat: half-sphere crown, flat brim pushed forward.
mesh = bpy.data.meshes.new("crown")
bm = bmesh.new()
bmesh.ops.create_uvsphere(bm, u_segments=48, v_segments=24, radius=1.0)
geom = bm.verts[:] + bm.edges[:] + bm.faces[:]
bmesh.ops.bisect_plane(bm, geom=geom, plane_co=(0, 0, 0), plane_no=(0, 0, 1), clear_inner=True)
bm.to_mesh(mesh)
bm.free()
for poly in mesh.polygons:
    poly.use_smooth = True
crown = link(bpy.data.objects.new("crown", mesh), RED)
crown.location = (0, 0, 3.2)
crown.scale = (0.56, 0.42, 0.5)
cylinder("brim", 0.42, 0.035, (0, -0.48, 3.22), (math.radians(-8), 0, 0), RED, scale=(1.0, 0.75, 1))

curve = bpy.data.curves.new("hattext", "FONT")
curve.body = "BD"
curve.align_x = "CENTER"
curve.align_y = "CENTER"
curve.size = 0.22
curve.extrude = 0.03
txt = link(bpy.data.objects.new("hattext", curve), GOLD)
txt.location = (0, -0.385, 3.42)
txt.rotation_euler = (math.radians(90 - 30), 0, 0)

# Gold chain: alternating links along a sagging curve, plus a pendant.
links = 26
for i in range(links):
    t = i / (links - 1)
    x = -0.4 + 0.8 * t
    z = 2.36 - 0.62 * math.sin(math.pi * t)
    dz = -0.62 * math.pi * math.cos(math.pi * t) / 0.8
    tangent = Vector((1, 0, dz)).normalized()
    base = Euler((math.radians(90), 0, 0)).to_quaternion()
    align = Vector((1, 0, 0)).rotation_difference(tangent)
    twist = Quaternion(tangent, math.radians(90 if i % 2 else 0))
    torus(f"link{i}", 0.032, 0.009, (x, -T / 2 - 0.09, z), twist @ align @ base, GOLD, scale=(1.5, 1, 1))
cylinder("pendant", 0.14, 0.03, (0, -T / 2 - 0.11, 1.56), (math.radians(90), 0, 0), GOLD)
curve = bpy.data.curves.new("pendtext", "FONT")
curve.body = "$"
curve.align_x = "CENTER"
curve.align_y = "CENTER"
curve.size = 0.2
curve.extrude = 0.01
mark = link(bpy.data.objects.new("pendtext", curve), CHIP)
mark.location = (0, -T / 2 - 0.13, 1.56)
mark.rotation_euler = (math.radians(90), 0, 0)

root.rotation_euler = (0, 0, math.radians(-18))

# Shadow catcher keeps a soft contact shadow on a transparent render.
plane = bpy.data.meshes.new("floor")
bm = bmesh.new()
bmesh.ops.create_grid(bm, x_segments=1, y_segments=1, size=6)
bm.to_mesh(plane)
bm.free()
floor = bpy.data.objects.new("floor", plane)
scene.collection.objects.link(floor)
floor.is_shadow_catcher = True

# Lights: warm key, red rim, cool fill.
def light(name, kind, energy, color, loc, size=1.0):
    data = bpy.data.lights.new(name, kind)
    data.energy = energy
    data.color = color
    if kind == "AREA":
        data.size = size
    obj = bpy.data.objects.new(name, data)
    scene.collection.objects.link(obj)
    obj.location = loc
    track = obj.constraints.new("TRACK_TO")
    track.target = root
    return obj


target = bpy.data.objects.new("target", None)
target.location = (0, 0, 1.9)
scene.collection.objects.link(target)
for obj in (
    light("key", "AREA", 900, (1.0, 0.92, 0.8), (-4, -6, 6), size=4),
    light("rim", "AREA", 1200, (1.0, 0.2, 0.15), (5, 4, 4), size=3),
    light("fill", "AREA", 250, (0.6, 0.75, 1.0), (6, -5, 1.5), size=5),
):
    obj.constraints["Track To"].target = target

cam_data = bpy.data.cameras.new("cam")
cam_data.lens = 85
cam = bpy.data.objects.new("cam", cam_data)
scene.collection.objects.link(cam)
cam.location = (0, -10.5, 2.6)
cam.constraints.new("TRACK_TO").target = target
scene.camera = cam

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.05, 0.05, 0.06, 1)
world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
scene.world = world

scene.render.engine = "CYCLES"
prefs = bpy.context.preferences.addons["cycles"].preferences
prefs.compute_device_type = "OPTIX"
prefs.get_devices()
for device in prefs.devices:
    device.use = True
scene.cycles.device = "GPU"
scene.cycles.samples = 256
scene.cycles.use_denoising = True
scene.render.film_transparent = True
scene.view_settings.view_transform = "AgX"
scene.render.resolution_x = 1024
scene.render.resolution_y = 1024
scene.render.image_settings.file_format = "PNG"
scene.render.image_settings.color_mode = "RGBA"
scene.render.filepath = f"{out_dir}/mascot.png"
bpy.ops.render.render(write_still=True)
