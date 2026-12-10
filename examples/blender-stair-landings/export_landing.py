"""Export an editable stair landing and quarter-turn assembly as static GLBs."""

from math import isclose
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

import bpy
from mathutils import Matrix


def exact_placement(part):
    placement = part.matrix_world.copy()
    rotation = placement.to_3x3()
    axes = Matrix([[round(value) for value in row] for row in rotation])
    if (
        any(axis.length_squared != 1 for axis in axes.col)
        or axes.determinant() != 1
        or any(
            not isclose(actual, exact, abs_tol=1e-6)
            for actual_axis, exact_axis in zip(rotation, axes)
            for actual, exact in zip(actual_axis, exact_axis)
        )
    ):
        raise ValueError(f"{part.name} needs an axis-aligned rotation and unit scale.")

    # Blender stores a quarter turn as a float angle. Use the exact axis
    # permutation so coincident edges stay coincident in the exported geometry.
    result = axes.to_4x4()
    result.translation = placement.translation
    return result


def export_mesh(scene_name, part_names, stock_path):
    scene = bpy.data.scenes[scene_name]
    bpy.context.window.scene = scene
    depsgraph = bpy.context.evaluated_depsgraph_get()
    meshes = []
    for name in part_names:
        part = scene.objects[name]
        mesh = bpy.data.meshes.new_from_object(part.evaluated_get(depsgraph))
        mesh.transform(exact_placement(part))
        meshes.append(mesh)

    bpy.ops.object.select_all(action="DESELECT")
    copies = []
    for mesh in meshes:
        copy = bpy.data.objects.new(stock_path.stem, mesh)
        scene.collection.objects.link(copy)
        copy.select_set(True)
        copies.append(copy)
    bpy.context.view_layer.objects.active = copies[0]
    if len(copies) > 1 and bpy.ops.object.join() != {"FINISHED"}:
        raise RuntimeError(f"Could not join the meshes in {scene_name}.")

    result = bpy.ops.export_scene.gltf(
        filepath=str(stock_path),
        export_format="GLB",
        export_yup=True,
        export_normals=True,
        export_texcoords=True,
        use_selection=True,
        use_active_scene=True,
    )
    if result != {"FINISHED"}:
        raise RuntimeError(f"Could not export {scene_name}.")


def main():
    arguments = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    if len(arguments) != 1:
        raise SystemExit("Pass one new output directory after --.")
    destination = Path(arguments[0]).resolve()
    if destination.exists():
        raise FileExistsError(f"Output directory already exists: {destination}")

    ramp_example = Path(__file__).resolve().parent.parent / "blender-loading-ramp"
    sys.path.insert(0, str(ramp_example))
    from prepare_mesh import prepare_mesh

    with TemporaryDirectory() as temporary:
        landing = Path(temporary) / "stair-landing.glb"
        assembly = Path(temporary) / "stairs-quarter-turn.glb"
        export_mesh("Landing", ("Landing piece",), landing)
        export_mesh(
            "Quarter turn", ("Lower flight", "Corner landing", "Upper flight"), assembly
        )
        prepared_landing = prepare_mesh(landing.read_bytes())
        prepared_assembly = prepare_mesh(assembly.read_bytes())

    destination.mkdir()
    (destination / landing.name).write_bytes(prepared_landing)
    (destination / assembly.name).write_bytes(prepared_assembly)


if __name__ == "__main__":
    main()
