"""Build an editable loading platform and export its selected assembly."""

from pathlib import Path
import sys

import bpy

example = Path(__file__).resolve().parent
sys.path.insert(0, str(example.parent / "blender-loading-ramp"))
import prepare_mesh


def prism(vertices, faces, x, y, bottom, top):
    """Append a four-sided solid, with the top allowed to slope along Y."""
    start = len(vertices)
    vertices.extend(
        (side_x, side_y, z)
        for levels in (bottom, top)
        for side_x, side_y, z in (
            (x[0], y[0], levels[0]),
            (x[1], y[0], levels[0]),
            (x[1], y[1], levels[1]),
            (x[0], y[1], levels[1]),
        )
    )
    faces.extend(
        tuple(start + corner for corner in face)
        for face in (
            (3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4),
            (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7),
        )
    )


def box(x, y, z):
    return x, y, (z[0], z[0]), (z[1], z[1])


def piece(scene, material, name, location, solids):
    vertices, faces = [], []
    for solid in solids:
        prism(vertices, faces, *solid)
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(vertices, [], faces)
    mesh.update()
    uv = mesh.uv_layers.new(name="UVMap")
    for face in mesh.polygons:
        for index, point in zip(face.loop_indices, ((0, 0), (1, 0), (1, 1), (0, 1))):
            uv.data[index].uv = point
    mesh.materials.append(material)
    obj = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(obj)
    obj.location = location
    obj.select_set(True)
    return obj


def build_platform():
    # This script runs in a factory-startup process for a disposable source file.
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.name = "Loading platform"
    material = bpy.data.materials.new("Ochre steel")
    material.diffuse_color = (0.52, 0.21, 0.055, 1.0)
    material.use_backface_culling = True
    material.use_nodes = True
    surface = material.node_tree.nodes.get("Principled BSDF")
    surface.inputs["Base Color"].default_value = material.diffuse_color
    surface.inputs["Metallic"].default_value = 0.28
    surface.inputs["Roughness"].default_value = 0.72

    deck = piece(scene, material, "01 Platform deck", (0, 0, 0.5), [
        box((-1.125, 1.125), (0, 1.625), (0, 0.125)),
    ])
    piece(scene, material, "02 Ramp approach", (0, -1.625, 0), [
        ((-0.875, 0.875), (0, 1.625), (0, 0.5), (0.0625, 0.625)),
    ])
    piece(scene, material, "03 Base stringers", (0, 0, 0), [
        box((x - 0.09375, x + 0.09375), (0.1875, 1.4375), (0, 0.5))
        for x in (-0.8125, 0.8125)
    ])
    for name, x in (("04 Left rail", -1.03125), ("05 Right rail", 1.03125)):
        piece(scene, material, name, (x, 0, 0.625), [
            box((-0.046875, 0.046875), (y, y + 0.09375), (0, 0.4375))
            for y in (0.125, 0.75, 1.375)
        ] + [
            box((-0.0625, 0.0625), (0.0625, 1.53125), (0.4375, 0.53125)),
        ])
    piece(scene, material, "06 Raised edge markers", (0, 0, 0.625), [
        box((x - 0.03125, x + 0.03125), (y, y + 0.125), (0, 0.046875))
        for x in (-0.921875, 0.921875)
        for y in (0, 0.25, 0.5, 0.75, 1, 1.25, 1.5)
    ])
    bpy.context.view_layer.objects.active = deck
    return scene


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    if len(args) != 1:
        raise SystemExit("Pass a new output directory after --.")
    destination = Path(args[0]).resolve()
    destination.mkdir()
    build_platform()
    source = destination / "loading-platform.blend"
    if bpy.ops.wm.save_as_mainfile(filepath=str(source)) != {"FINISHED"}:
        raise RuntimeError("Could not save the editable platform.")
    prepare_mesh.register()
    try:
        result = bpy.ops.export_scene.postrust_static_mesh(
            filepath=str(destination / "loading-platform.glb"), assembly=True
        )
        if result != {"FINISHED"}:
            raise RuntimeError("Could not export the assembled platform.")
    finally:
        prepare_mesh.unregister()


if __name__ == "__main__":
    main()
