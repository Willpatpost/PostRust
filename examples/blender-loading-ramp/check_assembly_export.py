"""Check the File > Export assembly operator against stairs and a loading platform."""

from collections import Counter
import json
from math import radians
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory

import bpy

example = Path(__file__).resolve().parent
sys.path.insert(0, str(example))
import prepare_mesh


def open_parts(source, scene_name, names):
    assert bpy.ops.wm.open_mainfile(filepath=str(source)) == {"FINISHED"}
    scene = bpy.data.scenes[scene_name]
    bpy.context.window.scene = scene
    bpy.ops.object.select_all(action="DESELECT")
    parts = [scene.objects[name] for name in names]
    for part in parts:
        part.select_set(True)
    bpy.context.view_layer.objects.active = parts[-1]
    return parts


def arrays_and_placement(raw):
    """Compare the admitted layout by triangle positions, independent of export order."""
    json_size, = struct.unpack_from("<I", raw, 12)
    doc = json.loads(raw[20:20 + json_size])
    primitive, = doc["meshes"][0]["primitives"]
    binary_start = 28 + json_size

    def read(accessor_id, fmt):
        accessor = doc["accessors"][accessor_id]
        view = doc["bufferViews"][accessor["bufferView"]]
        offset = binary_start + view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        stride = view.get("byteStride", struct.calcsize(fmt))
        return [struct.unpack_from(fmt, raw, offset + i * stride) for i in range(accessor["count"])]

    vertices = read(primitive["attributes"]["POSITION"], "<3f")
    index_type = doc["accessors"][primitive["indices"]]["componentType"]
    indices = [value for value, in read(primitive["indices"], {5123: "<H", 5125: "<I"}[index_type])]
    triangles = Counter(
        tuple(sorted(vertices[index] for index in indices[start:start + 3]))
        for start in range(0, len(indices), 3)
    )
    bounds = tuple((min(axis), max(axis)) for axis in zip(*vertices))
    return triangles, bounds


def source_state(parts):
    bpy.context.view_layer.update()
    return (
        bpy.context.window.scene,
        bpy.context.window.view_layer,
        bpy.context.view_layer.objects.active,
        set(bpy.context.selected_objects),
        set(bpy.data.scenes),
        set(bpy.data.objects),
        set(bpy.data.meshes),
        [(part.data, part.matrix_world.copy(), tuple(part.modifiers)) for part in parts],
    )


def export(path):
    return bpy.ops.export_scene.postrust_static_mesh(filepath=str(path), assembly=True)


def refusal(path, parts, reason):
    before = path.read_bytes()
    state = source_state(parts)
    try:
        export(path)
    except RuntimeError as error:
        assert reason in str(error), str(error)
    else:
        raise AssertionError(f"Expected refusal: {reason}")
    assert path.read_bytes() == before
    assert set(path.parent.iterdir()) == {path}
    assert source_state(parts) == state


def double_export(path, parts):
    state = source_state(parts)
    assert prepare_mesh.check_selection(bpy.context, assembly=True) == []
    assert bpy.ops.export_scene.postrust_check_static_mesh(assembly=True) == {"FINISHED"}
    assert export(path) == {"FINISHED"}
    result = path.read_bytes()
    assert source_state(parts) == state
    for part in parts:
        part.select_set(False)
    for part in reversed(parts):
        part.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    reordered = source_state(parts)
    assert export(path) == {"FINISHED"}
    assert path.read_bytes() == result
    assert source_state(parts) == reordered
    return result


def check_stairs(path):
    stairs = example.parent / "blender-stair-landings"
    parts = open_parts(
        stairs / "stair-landings.blend", "Quarter turn",
        ("Lower flight", "Corner landing", "Upper flight"),
    )
    original = arrays_and_placement((stairs / "stairs-quarter-turn.glb").read_bytes())
    assert arrays_and_placement(double_export(path, parts)) == original
    upper = parts[-1]
    upper.modifiers[0].count -= 1
    edited = double_export(path, parts)
    assert arrays_and_placement(edited)[1][1][1] == 1.3125
    upper.rotation_euler.z = radians(-80)
    refusal(path, parts, "right-angle orientation and unit scale")


def check_platform(path):
    platform = example.parent / "blender-loading-platform"
    names = (
        "01 Platform deck", "02 Ramp approach", "03 Base stringers",
        "04 Left rail", "05 Right rail", "06 Raised edge markers",
    )
    parts = open_parts(platform / "loading-platform.blend", "Loading platform", names)
    exported = double_export(path, parts)
    assert exported == (platform / "loading-platform.glb").read_bytes()
    triangles, bounds = arrays_and_placement(exported)
    assert sum(triangles.values()) == 312
    assert bounds == ((-1.125, 1.125), (0, 1.15625), (-1.625, 1.625))

    rail = parts[3]
    rail.scale.x = -1
    refusal(path, parts, "right-angle orientation and unit scale")
    rail.scale.x = 1
    rail.data.uv_layers[0].name = "Different UV map"
    refusal(path, parts, "same name on every piece")
    rail.data.uv_layers[0].name = "UVMap"
    material = rail.active_material
    rail.active_material = material.copy()
    refusal(path, parts, "same single material")
    rail.active_material = material

    # A property discovered by GLB validation also leaves the destination
    # and selection untouched after the temporary scene has been used.
    surface = material.node_tree.nodes.get("Principled BSDF")
    surface.inputs["Emission Color"].default_value = (1, 0.5, 0.25, 1)
    surface.inputs["Emission Strength"].default_value = 0.5
    refusal(path, parts, "without emission")
    surface.inputs["Emission Strength"].default_value = 0.0
    assert export(path) == {"FINISHED"}
    assert path.read_bytes() == exported


prepare_mesh.register()
try:
    for check in (check_stairs, check_platform):
        with TemporaryDirectory() as directory:
            check(Path(directory) / "assembly.glb")
finally:
    prepare_mesh.unregister()
