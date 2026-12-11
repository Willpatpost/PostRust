"""Exercise the File > Export operator in a factory-startup Blender session."""

from pathlib import Path
import sys
from tempfile import TemporaryDirectory

import bpy

example = Path(__file__).resolve().parent
sys.path.insert(0, str(example))
import prepare_mesh


def expect_refusal(path, reason):
    before = path.read_bytes()
    try:
        bpy.ops.export_scene.postrust_static_mesh(filepath=str(path))
    except RuntimeError as error:
        assert reason in str(error), str(error)
    else:
        raise AssertionError(f"Expected export to refuse: {reason}")
    assert path.read_bytes() == before
    assert list(path.parent.iterdir()) == [path]


def check_export(folder):
    ramp = bpy.context.active_object
    path = folder / "loading ramp.glb"
    export = bpy.ops.export_scene.postrust_static_mesh
    assert prepare_mesh.check_selection(bpy.context) == []
    assert bpy.ops.export_scene.postrust_check_static_mesh() == {"FINISHED"}
    assert export(filepath=str(path)) == {"FINISHED"}
    original = (example / "loading-ramp.glb").read_bytes()
    assert path.read_bytes() == original

    for vertex in ramp.data.vertices:
        if vertex.co.z == 0.875:
            vertex.co.z = 1.25
    ramp.data.update()
    assert export(filepath=str(path)) == {"FINISHED"}
    edited = path.read_bytes()
    assert edited != original
    assert export(filepath=str(path)) == {"FINISHED"}
    assert path.read_bytes() == edited

    ramp.location.x = 1.0
    expect_refusal(path, "Apply object transforms")
    ramp.location.x = 0.0
    extra_uv = ramp.data.uv_layers.new(name="Extra UV")
    expect_refusal(path, "exactly one UV map")
    ramp.data.uv_layers.remove(extra_uv)
    parent = bpy.data.objects.new("Parent", None)
    bpy.context.scene.collection.objects.link(parent)
    ramp.parent = parent
    expect_refusal(path, "Remove the mesh's parent")
    ramp.parent = None
    bpy.data.objects.remove(parent, do_unlink=True)
    surface = next(
        node for node in ramp.active_material.node_tree.nodes
        if node.type == "BSDF_PRINCIPLED"
    )
    surface.inputs["Alpha"].default_value = 0.5
    expect_refusal(path, "Set Alpha to 1")
    surface.inputs["Alpha"].default_value = 1.0
    ramp.active_material.use_backface_culling = False
    expect_refusal(path, "Backface Culling")
    ramp.select_set(False)
    expect_refusal(path, "Select exactly one mesh")

    ramp.select_set(True)
    ramp.active_material.use_backface_culling = True
    check_modifiers(path, ramp)


def check_modifiers(path, ramp):
    export = bpy.ops.export_scene.postrust_static_mesh
    # Offset the source geometry so its reflection is a distinct second ramp.
    for vertex in ramp.data.vertices:
        vertex.co.x += 2
    ramp.data.update()
    assert export(filepath=str(path)) == {"FINISHED"}
    single = path.read_bytes()
    source_vertices = [tuple(vertex.co) for vertex in ramp.data.vertices]
    mirror = ramp.modifiers.new("Twin ramps", "MIRROR")
    assert export(filepath=str(path)) == {"FINISHED"}
    mirrored = path.read_bytes()
    assert mirrored != single
    assert export(filepath=str(path)) == {"FINISHED"}
    assert path.read_bytes() == mirrored
    assert [tuple(vertex.co) for vertex in ramp.data.vertices] == source_vertices
    assert ramp.modifiers.get("Twin ramps") == mirror
    hidden_bevel = ramp.modifiers.new("Hidden bevel", "BEVEL")
    hidden_bevel.show_viewport = False
    assert export(filepath=str(path)) == {"FINISHED"}
    assert path.read_bytes() == mirrored
    ramp.modifiers.remove(hidden_bevel)

    ramp.shape_key_add(name="Basis")
    ramp.shape_key_add(name="Raised")
    expect_refusal(path, "without shape keys")
    ramp.shape_key_clear()
    mirror.show_viewport = False
    assert export(filepath=str(path)) == {"FINISHED"}
    assert path.read_bytes() == single
    mirror.show_viewport = True
    assert bpy.ops.object.modifier_apply(modifier=mirror.name) == {"FINISHED"}
    assert export(filepath=str(path)) == {"FINISHED"}
    assert path.read_bytes() == mirrored, "The explicit Mirror application is the reference"

    bevel = ramp.modifiers.new("Rounded edges", "BEVEL")
    bevel.width = 0.05
    bevel.segments = 2
    expect_refusal(path, "Rounded edges")
    assert bpy.ops.object.convert(target="MESH", keep_original=True) == {"FINISHED"}
    frozen = bpy.context.active_object
    assert frozen != ramp and not frozen.modifiers
    assert ramp.modifiers.get("Rounded edges") == bevel
    assert len(frozen.data.vertices) > len(ramp.data.vertices)
    assert export(filepath=str(path)) == {"FINISHED"}
    rounded = path.read_bytes()
    assert rounded != mirrored
    blend_copy = path.parent / "frozen ramp.blend"
    assert bpy.ops.wm.save_as_mainfile(filepath=str(blend_copy), copy=True) == {"FINISHED"}
    assert bpy.ops.wm.open_mainfile(filepath=str(blend_copy)) == {"FINISHED"}
    assert export(filepath=str(path)) == {"FINISHED"}
    assert path.read_bytes() == rounded, "The saved export copy must reproduce the rounded mesh"


def check_arrays(folder):
    source = example.parent / "blender-modular-stairs" / "stairs.blend"
    export = bpy.ops.export_scene.postrust_static_mesh
    for name in ("Three steps", "Five steps"):
        assert bpy.ops.wm.open_mainfile(filepath=str(source)) == {"FINISHED"}
        scene = bpy.data.scenes[name]
        bpy.context.window.scene = scene
        bpy.ops.object.select_all(action="DESELECT")
        flight = scene.objects[name]
        flight.select_set(True)
        bpy.context.view_layer.objects.active = flight
        # Give both the live and frozen witnesses a unique mesh with the same name.
        flight.data = flight.data.copy()
        modifier = flight.modifiers["Tread array"]
        path = folder / "stairs.glb"
        assert prepare_mesh.check_selection(bpy.context) == []
        assert export(filepath=str(path)) == {"FINISHED"}
        live = path.read_bytes()
        assert export(filepath=str(path)) == {"FINISHED"}
        assert path.read_bytes() == live
        modifier.use_relative_offset = True
        expect_refusal(path, "freeze the 'Tread array' modifier")
        modifier.use_relative_offset = False
        assert bpy.ops.object.modifier_apply(modifier=modifier.name) == {"FINISHED"}
        assert export(filepath=str(path)) == {"FINISHED"}
        assert path.read_bytes() == live, "The explicit Array application is the reference"


prepare_mesh.register()
try:
    with TemporaryDirectory() as directory:
        check_export(Path(directory))
    with TemporaryDirectory() as directory:
        check_arrays(Path(directory))
finally:
    prepare_mesh.unregister()
