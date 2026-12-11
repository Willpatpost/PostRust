"""Export the two stair flights from the open Blender file to a new directory."""

from pathlib import Path
from tempfile import TemporaryDirectory
import sys

import bpy


def export_flight(scene_name, stock_path):
    scene = bpy.data.scenes[scene_name]
    bpy.context.window.scene = scene
    flight = scene.objects[scene_name]
    bpy.ops.object.select_all(action="DESELECT")
    flight.select_set(True)
    bpy.context.view_layer.objects.active = flight

    # Both flights share the editable tread. Apply the Array to a private
    # copy in this Blender process so the other flight still uses one tread.
    flight.data = flight.data.copy()
    if bpy.ops.object.modifier_apply(modifier="Tread array") != {"FINISHED"}:
        raise RuntimeError(f"Could not apply the tread Array in {scene_name}.")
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
        raise RuntimeError(f"Could not export the flight in {scene_name}.")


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

    prepared = {}
    with TemporaryDirectory() as temporary:
        for scene_name, filename in (
            ("Three steps", "stairs-three.glb"),
            ("Five steps", "stairs-five.glb"),
        ):
            stock_path = Path(temporary) / filename
            export_flight(scene_name, stock_path)
            prepared[filename] = prepare_mesh(stock_path.read_bytes())

    destination.mkdir()
    for filename, content in prepared.items():
        (destination / filename).write_bytes(content)


if __name__ == "__main__":
    main()
