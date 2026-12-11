"""Export an editable stair landing and quarter-turn assembly as static GLBs."""

from pathlib import Path
import sys
from tempfile import TemporaryDirectory

import bpy

def export_mesh(scene_name, part_names, stock_path, exact_placement):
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
    from prepare_mesh import exact_placement, prepare_mesh

    with TemporaryDirectory() as temporary:
        landing = Path(temporary) / "stair-landing.glb"
        assembly = Path(temporary) / "stairs-quarter-turn.glb"
        export_mesh("Landing", ("Landing piece",), landing, exact_placement)
        export_mesh(
            "Quarter turn", ("Lower flight", "Corner landing", "Upper flight"),
            assembly, exact_placement,
        )
        prepared_landing = prepare_mesh(landing.read_bytes())
        prepared_assembly = prepare_mesh(assembly.read_bytes())

    destination.mkdir()
    (destination / landing.name).write_bytes(prepared_landing)
    (destination / assembly.name).write_bytes(prepared_assembly)


if __name__ == "__main__":
    main()
