"""Prepare a single, untransformed Blender mesh for PostRust's static importer."""

import argparse
import json
from math import isclose, isfinite
from pathlib import Path
import struct
from tempfile import TemporaryDirectory

bl_info = {
    "name": "PostRust Static Mesh",
    "author": "PostRust contributors",
    "version": (1, 3, 0),
    "blender": (4, 5, 0),
    "location": "File > Export",
    "description": "Export a static mesh or assembly for the PostRust editor",
    "category": "Import-Export",
}


def prepare_mesh(raw, *, assembly=False):
    if len(raw) < 20 or struct.unpack_from("<4sII", raw) != (b"glTF", 2, len(raw)):
        raise ValueError("Expected a complete Blender glTF 2.0 binary (.glb).")
    json_size, kind = struct.unpack_from("<I4s", raw, 12)
    end = 20 + json_size
    if kind != b"JSON" or json_size % 4 or end + 8 > len(raw):
        raise ValueError("Expected a padded JSON chunk followed by a BIN chunk.")
    bin_size, kind = struct.unpack_from("<I4s", raw, end)
    if kind != b"BIN\0" or bin_size % 4 or end + 8 + bin_size != len(raw):
        raise ValueError("Expected one complete BIN chunk.")
    doc = json.loads(raw[20:end])

    # Removing this wrapper preserves placement only for one root at identity.
    scenes = doc["scenes"]
    nodes = doc["nodes"]
    if not (
        doc["scene"] == 0
        and len(scenes) == 1
        and set(scenes[0]) <= {"nodes", "name"}
        and scenes[0]["nodes"] == [0]
        and len(nodes) == 1
        and set(nodes[0]) <= {"mesh", "name"}
        and nodes[0]["mesh"] == 0
        and len(doc["meshes"]) == 1
    ):
        raise ValueError(
            "Export only one mesh. Apply object transforms in Blender "
            "and remove parenting before exporting."
        )
    primitives = doc["meshes"][0]["primitives"]
    if len(primitives) != 1 or len(doc.get("materials", [])) > 1:
        raise ValueError("Use one mesh primitive and at most one material.")
    primitive = primitives[0]
    if not isinstance(primitive, dict):
        raise ValueError("Expected a glTF mesh primitive.")
    if primitive.get("mode", 4) != 4 or "targets" in primitive:
        raise ValueError("Export static triangle faces without shape keys.")
    if set(primitive["attributes"]) != {"POSITION", "NORMAL", "TEXCOORD_0"}:
        raise ValueError("Export positions, normals and exactly one UV map.")
    for key in ("animations", "skins", "textures", "images", "extensionsUsed", "extensionsRequired"):
        if doc.get(key):
            raise ValueError(f"The PostRust static mesh profile does not support {key}.")
    for material in doc.get("materials", []):
        if not isinstance(material, dict):
            raise ValueError("Expected a glTF material.")
        if material.get("doubleSided"):
            raise ValueError("Enable Backface Culling on the material in Blender.")
        if material.get("alphaMode", "OPAQUE") != "OPAQUE" or "emissiveFactor" in material:
            raise ValueError("Use an opaque material without emission.")
    del doc["scene"], doc["scenes"], doc["nodes"]
    doc["asset"].pop("generator", None)
    if assembly:
        # The temporary mesh may get a Blender name suffix in the open file.
        doc["meshes"][0].pop("name", None)
    encoded = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode("utf-8")
    encoded += b" " * (-len(encoded) % 4)
    binary_chunk = raw[end:]
    return (
        struct.pack("<4sII", b"glTF", 2, 20 + len(encoded) + len(binary_chunk))
        + struct.pack("<I4s", len(encoded), b"JSON")
        + encoded
        + binary_chunk
    )


def read_prepared_mesh(path, *, assembly=False):
    # The editor's admitted-mesh envelope accepts at most 64 MiB.
    limit = 64 * 1024 * 1024
    with path.open("rb") as source:
        raw = source.read(limit + 1)
    if len(raw) > limit:
        raise ValueError("This example accepts stock GLBs up to 64 MiB.")
    return prepare_mesh(raw, assembly=assembly)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Blender's stock GLB export")
    parser.add_argument("output", type=Path, help="a new GLB path for import")
    args = parser.parse_args()
    try:
        prepared = read_prepared_mesh(args.source)
        output = args.output.open("xb")
        try:
            with output:
                output.write(prepared)
        except OSError:
            args.output.unlink(missing_ok=True)
            raise
    except (OSError, ValueError, KeyError, IndexError, TypeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


# The same file is installable in Blender and runnable with standard Python.
try:
    import bpy
except ModuleNotFoundError as error:
    if error.name != "bpy":
        raise
    bpy = None

if bpy is not None:
    from bpy_extras.io_utils import ExportHelper
    from mathutils import Matrix

    def visible_modifiers(mesh_object):
        return [modifier for modifier in mesh_object.modifiers if modifier.show_viewport]

    def fixed_array(modifier):
        return (
            modifier.fit_type == "FIXED_COUNT"
            and modifier.use_constant_offset
            and not modifier.use_relative_offset
            and not modifier.use_object_offset
            and not modifier.use_merge_vertices
            and modifier.start_cap is None
            and modifier.end_cap is None
        )

    def exact_placement(mesh_object):
        placement = mesh_object.matrix_world
        if not all(isfinite(value) for row in placement for value in row):
            raise ValueError("Use a finite placement.")
        rotation = placement.to_3x3()
        axes = Matrix([[round(value) for value in row] for row in rotation])
        if (
            any(axis.length_squared != 1 for axis in axes.col)
            or axes.determinant() != 1
            or any(
                not isclose(actual, exact, rel_tol=0.0, abs_tol=1e-6)
                for actual_row, exact_row in zip(rotation, axes)
                for actual, exact in zip(actual_row, exact_row)
            )
        ):
            raise ValueError("Use a right-angle orientation and unit scale.")
        result = axes.to_4x4()
        result.translation = placement.translation
        return result

    def mesh_issues(mesh_object, *, assembly):
        mesh = mesh_object.data
        issues = []
        if mesh_object.parent is not None:
            issues.append("Remove the mesh's parent before exporting.")
        if assembly:
            try:
                exact_placement(mesh_object)
            except ValueError as error:
                issues.append(str(error))
        elif mesh_object.matrix_world != Matrix.Identity(4):
            issues.append("Apply object transforms and keep the mesh at the world origin.")
        if not mesh.polygons:
            issues.append("Add at least one face to the mesh.")
        if len(mesh.uv_layers) != 1:
            issues.append("Keep exactly one UV map on the mesh and unwrap its faces.")
        materials = [slot.material for slot in mesh_object.material_slots if slot.material]
        if len(materials) > 1:
            issues.append("Assign one opaque material to the whole mesh and remove extra slots.")
        for material in materials:
            if not material.use_backface_culling:
                issues.append(f"Enable Backface Culling on material '{material.name}'.")
            if material.use_nodes and material.node_tree:
                for node in material.node_tree.nodes:
                    if node.type == "BSDF_PRINCIPLED":
                        alpha = node.inputs["Alpha"]
                        if alpha.is_linked or alpha.default_value != 1.0:
                            issues.append(f"Set Alpha to 1 on material '{material.name}'.")
                            break
        if mesh.shape_keys and len(mesh.shape_keys.key_blocks) > 1:
            issues.append("Export a static mesh without shape keys.")
        modifiers = visible_modifiers(mesh_object)
        for modifier in modifiers:
            if modifier.type == "MIRROR":
                continue
            if modifier.type == "ARRAY" and len(modifiers) == 1 and fixed_array(modifier):
                continue
            issues.append(f"Convert a duplicate to Mesh to freeze the '{modifier.name}' modifier.")
        return issues

    def check_selection(context, *, assembly=False):
        selected = sorted(context.selected_objects, key=lambda obj: obj.name)
        if context.mode != "OBJECT" or any(obj.type != "MESH" for obj in selected):
            if assembly:
                return ["Select only meshes in Object Mode."]
            return ["Select exactly one mesh in Object Mode."]
        if not assembly:
            if len(selected) != 1:
                return ["Select exactly one mesh in Object Mode."]
            context.view_layer.update()
            return mesh_issues(selected[0], assembly=False)
        if len(selected) < 2:
            return ["Select at least two meshes in Object Mode."]
        if len({obj.name for obj in selected}) != len(selected):
            return ["Give the selected meshes unique object names."]

        context.view_layer.update()
        issues = []
        material = selected[0].active_material
        uv_names = set()
        for obj in selected:
            issues.extend(f"{obj.name}: {issue}" for issue in mesh_issues(obj, assembly=True))
            if len(obj.material_slots) != 1 or obj.material_slots[0].material != material:
                issues.append(f"{obj.name}: Assign the same single material to every piece.")
            if len(obj.data.uv_layers) == 1:
                uv_names.add(obj.data.uv_layers[0].name)
        if material is None:
            issues.append("Assign one shared opaque material to the assembly.")
        if len(uv_names) > 1:
            issues.append("Give the single UV map the same name on every piece.")
        return issues

    def export_stock(path, *, apply_modifiers=False):
        result = bpy.ops.export_scene.gltf(
            filepath=str(path),
            export_format="GLB",
            use_selection=True,
            use_active_scene=True,
            export_yup=True,
            export_apply=apply_modifiers,
        )
        if result != {"FINISHED"}:
            raise ValueError("Blender's glTF export was cancelled.")

    def export_assembly(context, path):
        selected = sorted(context.selected_objects, key=lambda obj: obj.name)
        material = selected[0].material_slots[0].material
        depsgraph = context.evaluated_depsgraph_get()
        window = context.window
        source_scene, source_view_layer = window.scene, window.view_layer
        temporary_scene = bpy.data.scenes.new("PostRust export")
        meshes = []
        copies = []
        try:
            for obj in selected:
                mesh = bpy.data.meshes.new_from_object(obj.evaluated_get(depsgraph))
                meshes.append(mesh)
                if not mesh.polygons or len(mesh.uv_layers) != 1:
                    raise ValueError(f"{obj.name}: The evaluated mesh needs faces and one UV map.")
                # Resolve object-linked material overrides on the disposable copy.
                mesh.materials.clear()
                mesh.materials.append(material)
                # Snap quarter turns so neighboring parts retain exact shared edges.
                mesh.transform(exact_placement(obj))
                copy = bpy.data.objects.new("PostRust assembly part", mesh)
                copies.append(copy)
                temporary_scene.collection.objects.link(copy)
            window.scene = temporary_scene
            for copy in copies:
                copy.select_set(True)
            context.view_layer.objects.active = copies[0]
            if bpy.ops.object.join() != {"FINISHED"}:
                raise ValueError("Blender could not join the evaluated meshes.")
            export_stock(path)
        finally:
            window.scene = source_scene
            window.view_layer = source_view_layer
            for copy in list(temporary_scene.objects):
                bpy.data.objects.remove(copy, do_unlink=True)
            for mesh in meshes:
                bpy.data.meshes.remove(mesh)
            bpy.data.scenes.remove(temporary_scene)

    class POSTRUST_OT_check_static_mesh(bpy.types.Operator):
        """Check selected Blender source settings before exporting"""

        bl_idname = "export_scene.postrust_check_static_mesh"
        bl_label = "Check for PostRust"
        assembly: bpy.props.BoolProperty(default=False, options={"HIDDEN", "SKIP_SAVE"})

        def invoke(self, context, event):
            self.issues = check_selection(context, assembly=self.assembly)
            return context.window_manager.invoke_props_dialog(self, width=530)

        def draw(self, context):
            if self.issues:
                for issue in self.issues:
                    self.layout.label(text=issue, icon="ERROR")
            else:
                self.layout.label(text="Selection settings are ready for export.", icon="CHECKMARK")

        def execute(self, context):
            issues = check_selection(context, assembly=self.assembly)
            if issues:
                self.report({"WARNING"}, " ".join(issues))
            else:
                self.report({"INFO"}, "Selection settings are ready for export.")
            return {"FINISHED"}

    class POSTRUST_OT_export_static_mesh(bpy.types.Operator, ExportHelper):
        """Export the selected mesh or bake selected parts into one static mesh"""

        bl_idname = "export_scene.postrust_static_mesh"
        bl_label = "Export PostRust GLB"
        filename_ext = ".glb"
        filter_glob: bpy.props.StringProperty(default="*.glb", options={"HIDDEN"})
        assembly: bpy.props.BoolProperty(default=False, options={"HIDDEN", "SKIP_SAVE"})

        def execute(self, context):
            issues = check_selection(context, assembly=self.assembly)
            if issues:
                self.report({"ERROR"}, " ".join(issues))
                return {"CANCELLED"}
            subject = "assembly" if self.assembly else context.selected_objects[0].name
            destination = Path(bpy.path.abspath(self.filepath))
            if destination.suffix.lower() != self.filename_ext:
                self.report({"ERROR"}, "Choose a .glb destination.")
                return {"CANCELLED"}
            try:
                # Stage beside the destination so a failed re-export keeps the last good file.
                with TemporaryDirectory(dir=destination.parent) as directory:
                    stock = Path(directory) / "blender.glb"
                    if self.assembly:
                        export_assembly(context, stock)
                    else:
                        export_stock(
                            stock, apply_modifiers=bool(visible_modifiers(context.selected_objects[0]))
                        )
                    prepared = Path(directory) / "postrust.glb"
                    prepared.write_bytes(read_prepared_mesh(stock, assembly=self.assembly))
                    prepared.replace(destination)
            except (OSError, ValueError, RuntimeError, KeyError, IndexError, TypeError) as error:
                self.report({"ERROR"}, str(error))
                return {"CANCELLED"}
            self.report({"INFO"}, f"Exported {subject} to {destination.name}")
            return {"FINISHED"}

    def export_menu(self, context):
        self.layout.operator(
            POSTRUST_OT_check_static_mesh.bl_idname, text="Check PostRust Assembly"
        ).assembly = True
        self.layout.operator(
            POSTRUST_OT_export_static_mesh.bl_idname, text="PostRust Assembly (.glb)"
        ).assembly = True
        self.layout.operator(POSTRUST_OT_check_static_mesh.bl_idname)
        self.layout.operator(
            POSTRUST_OT_export_static_mesh.bl_idname, text="PostRust Static Mesh (.glb)"
        )

    def register():
        bpy.utils.register_class(POSTRUST_OT_check_static_mesh)
        bpy.utils.register_class(POSTRUST_OT_export_static_mesh)
        bpy.types.TOPBAR_MT_file_export.append(export_menu)

    def unregister():
        bpy.types.TOPBAR_MT_file_export.remove(export_menu)
        bpy.utils.unregister_class(POSTRUST_OT_export_static_mesh)
        bpy.utils.unregister_class(POSTRUST_OT_check_static_mesh)


if __name__ == "__main__":
    main()
