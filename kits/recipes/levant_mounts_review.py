"""Pictures of the Levant mounts (kits/levant-mounts.md):

    <blender> -b --factory-startup -P kits/recipes/levant_mounts_review.py -- <directory>/dromedary/dromedary.glb review/levant-mounts

``dromedary.jpg``: from four sides, saddled and bare, the head from near, and the wireframe with its triangle count. ``gaits.jpg``: a
row for each gait and behaviour, eight moments of it, the animal in place over metre-wide boards."""
import math
import os
import sys
import tempfile

import bpy
import numpy as np
from mathutils import Vector

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "scripts"))
from review_wireframe import wireframe_tile  # noqa: E402

source, out = sys.argv[sys.argv.index("--") + 1:]
WIDE, TALL = 640, 460
STRIPS = ("Walk", "Trot", "Gallop", "LieDown", "Death")


def stage():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.view_settings.view_transform = "Standard"
    world = bpy.data.worlds.new("sky")
    sky = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    sky.inputs["Color"].default_value, sky.inputs["Strength"].default_value = (.56, .68, .84, 1), .8
    scene.world = world
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy, sun.data.color = 3.2, (1, .92, .78)
    sun.rotation_euler = (math.radians(42), math.radians(18), math.radians(30))
    scene.collection.objects.link(sun)
    for k in range(-12, 12):
        board = bpy.data.objects.new("ground", bpy.data.meshes.new("ground"))
        board.data.from_pydata([(-20, k, 0), (20, k, 0), (20, k + 1, 0), (-20, k + 1, 0)], [], [(0, 1, 2, 3)])
        sand = bpy.data.materials.new("sand")
        shade = 0.92 if k % 2 else 1.0
        next(n for n in sand.node_tree.nodes if n.type == "BSDF_PRINCIPLED").inputs["Base Color"].default_value = (.50 * shade, .39 * shade, .25 * shade, 1)
        board.data.materials.append(sand)
        scene.collection.objects.link(board)
    scene.camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    scene.collection.objects.link(scene.camera)
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=source)
    new = [o for o in bpy.data.objects if o not in before]
    for obj in new:
        obj.hide_render = obj.name.startswith("Icosphere")
    return scene, next(o for o in new if o.type == "ARMATURE"), {o.name: o for o in new if o.type == "MESH" and not o.hide_render}


def shoot(scene, eye, at, lens, size):
    """From ``eye`` to ``at``, both as (ahead, left, up)."""
    place = lambda p: Vector((p[1], -p[0], p[2]))  # the file's +Z is Blender's -Y
    camera = scene.camera
    camera.location = place(eye)
    camera.rotation_euler = (place(at) - place(eye)).to_track_quat("-Z", "Y").to_euler()
    camera.data.lens = lens
    scene.render.resolution_x, scene.render.resolution_y = size
    with tempfile.TemporaryDirectory() as folder:
        scene.render.filepath = os.path.join(folder, "tile.png")
        bpy.ops.render.render(write_still=True)
        image = bpy.data.images.load(scene.render.filepath)
        pixels = np.empty(size[0] * size[1] * 4, dtype=np.float32)
        image.pixels.foreach_get(pixels)
        bpy.data.images.remove(image)
    return pixels.reshape(size[1], size[0], 4)


def save(rows, name):
    sheet = np.concatenate([np.concatenate(row, 1) for row in reversed(rows)], 0)
    image = bpy.data.images.new(name, sheet.shape[1], sheet.shape[0])
    image.pixels.foreach_set(sheet.reshape(-1))
    image.filepath_raw, image.file_format = os.path.join(out, name), "JPEG"
    bpy.context.scene.render.image_settings.quality = 86
    image.save()


def play(armature, clip, share):
    action = bpy.data.actions[clip]
    armature.animation_data_create().action = action
    armature.animation_data.action_slot = action.slots[0]
    first, last = action.frame_range
    frame = first + (last - first) * share
    bpy.context.scene.frame_set(int(frame), subframe=frame % 1)


os.makedirs(out, exist_ok=True)
scene, armature, parts = stage()
for track in list(armature.animation_data.nla_tracks) if armature.animation_data else []:
    armature.animation_data.nla_tracks.remove(track)
play(armature, "Idle", 0.0)
size = (WIDE, TALL)
near = [shoot(scene, eye, at, 58, size) for eye, at in (((4.7, 4.3, 1.8), (0.35, 0, 0.98)), ((0.4, 6.6, 1.4), (0.35, 0, 0.98)), ((-4.8, 4.2, 2.3), (0.1, 0, 0.98)))]
face = shoot(scene, (2.75, 1.35, 1.72), (1.38, 0, 1.55), 58, size)
parts["tack"].hide_render = True
bare = shoot(scene, (0.4, 6.6, 1.4), (0.35, 0, 0.98), 58, size)
parts["tack"].hide_render = False
with tempfile.TemporaryDirectory() as folder:
    shoot(scene, (4.7, 4.3, 1.8), (0.35, 0, 0.98), 58, size)
    wireframe_tile(list(parts.values()), os.path.join(folder, "wire.png"))
    image = bpy.data.images.load(os.path.join(folder, "wire.png"))
    wire = np.array(image.pixels[:], dtype=np.float32).reshape(TALL, WIDE, 4)
save([near, [face, bare, wire]], "dromedary.jpg")
tile = (380, 280)
save([[(play(armature, clip, k / 8 if clip not in ("LieDown", "Death") else k / 7), shoot(scene, (0.3, 7.2, 1.35), (0.35, 0, 0.92), 52, tile))[1] for k in range(8)] for clip in STRIPS], "gaits.jpg")
