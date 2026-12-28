# From Blender to the PostRust editor

Import [loading-ramp.glb](loading-ramp.glb) to try the finished prop, or open [loading-ramp.blend](loading-ramp.blend) to edit it. The orange ramp is 1.5 m wide and 3 m long. Its low lip is 0.125 m high and its high edge is 0.875 m. The origin sits at floor level, halfway along the ramp. The high edge points along Blender +Y, which becomes −Z in PostRust.

![Blender preview of the loading ramp, with the low lip at the front left and high edge at the rear right](preview.png)

## Try the finished ramp

1. Launch the desktop editor. From a source checkout, run `cargo run --locked -p engine-slice -- --app` at the repository root.
2. Choose **New Project**, use **Browse (F3)** to select a parent folder, type a new project name, and press **Enter**.
3. Press **I**, choose **Browse (F3)**, select `loading-ramp.glb`, and press **Enter**. The orange wedge appears in the crate's place. The outliner still calls the object **Crate**. The **Imported mesh** readout shows the asset identity.
4. Press **S** to save, then **C** to close. Open the project from **Recent Projects**. Look for the same slope, orange material, and mesh identity. You can import from a disposable copy and move that copy aside while the project is closed to verify the editor uses its stored asset.

## Edit and export your own version

1. Open the blend file in **Blender 4.5.9 LTS**. Select **Loading ramp** and enter **Edit Mode**. To make the change easy to spot, raise the two top vertices at the high edge. Return to **Object Mode**. Keeping edits in mesh space leaves the object at the origin with identity rotation and scale.
2. Keep one mesh, one UV map, and one opaque material. The supplied material uses a base color, metallic and roughness, with backface culling enabled. Keep normals and UVs in the export. Leave tangents, vertex colors, compression and textures off.
3. In **Edit → Preferences → Add-ons**, use **Install from Disk** to install [`prepare_mesh.py`](prepare_mesh.py). Enable **PostRust Static Mesh**. Select only the ramp in Object Mode and choose **File → Export → Check for PostRust**. Fix any issues listed in the dialog.
4. Choose **File → Export → PostRust Static Mesh (.glb)**. Select a destination in your scratch folder and import the resulting GLB in PostRust. A failed re-export preserves the previous GLB at that destination.

The add-on evaluates visible Mirror modifiers and the single fixed-count, constant-offset Array used by the stair flights. For another modifier configuration, keep the source object and convert a duplicate using **Object → Convert → Mesh**. Select only the baked copy, run the check again, and export it.

### Export an assembly

Select two or more unparented mesh objects in Object Mode and use **File → Export → Check PostRust Assembly**. Each piece needs one UV map with the same name, the same opaque material in its only material slot, and a unique object name. Positions may differ. Orientations are limited to quarter turns about the principal axes with unit scale.

Use **File → Export → PostRust Assembly (.glb)**. The exporter evaluates visible supported modifiers and joins transformed copies in object-name order in a temporary scene. The editable pieces, original scene, and selection remain available on return. A refused export preserves the last good GLB. Try the [quarter-turn stairs](../../docs/BLENDER-AUTHORING-WALKTHROUGH.md) and [raised loading platform](../blender-loading-platform/README.md).

### Prepare a stock GLB from the command line

Choose **File → Export → glTF 2.0**. Use **glTF Binary (.glb)**, enable **Selected Objects**, and keep **+Y Up** enabled. Export as `ramp-stock.glb`. Run the same file with Python 3.8 or later and a new output path, then import the prepared file through the editor's **I** action.

```powershell
python prepare_mesh.py ramp-stock.glb ramp-for-editor.glb
```

Blender writes a scene, a mesh node and an exporter label even for this one object. The current PostRust importer refuses those fields. The script removes the scene wrapper only when it contains exactly one untransformed mesh node. It removes the generator label and copies the complete binary chunk unchanged. A transform or parent on the exported node produces a refusal. Other material and geometry limits are enforced by the editor. [Static importer contract](../../crates/engine-slice/src/app/gltf.rs)

## Reproduce the supplied export

With Blender on your PATH, run these commands from a scratch copy of this example directory. The background command opens the saved blend file and uses the same selected-object export. The two hashes should match for the unedited source with Blender 4.5.9.

```powershell
blender --background loading-ramp.blend --python-exit-code 1 --python-expr "import bpy; bpy.ops.export_scene.gltf(filepath=bpy.path.abspath('//ramp-stock.glb'), export_format='GLB', use_selection=True)"
python prepare_mesh.py ramp-stock.glb ramp-for-editor.glb
Get-FileHash loading-ramp.glb, ramp-for-editor.glb
```

On Windows, the Blender export and preparation commands both exited 0. The prepared file was 1,824 bytes, with SHA-256 `828aeab62f84569b5d214904bbee8b5d586613ef79c1520a736e9fb5753eeda5`. Its 840-byte binary payload matched the stock export, including all 24 vertices and 36 indices. The vertices at Z = −1.5 reach Y = 0.875 and those at Z = +1.5 reach Y = 0.125.

The Windows desktop build from `29bf37d1` (source tree `ff7fd8f3ceaa51c2ca6e9194fa285ed35f25b81f`) passed the import, save, close and reopen steps above with the input file moved aside. The editor showed mesh identity prefix `b0ed22b7beb0095f` both times. Importing the stock export surfaced the unsupported `generator` field and left the placed ramp intact. The editor exited 0. **Qualification (F3, review 2026-12-10):** that build predates the native Browse (F3) picker — its evidence covers the import/save/reopen flow through the pre-picker file-entry path, not the Browse steps now written above. The current in-tree battery includes native-picker and ordered-routing assertions; any physical Browse walkthrough cited as qualification must name its exact revision and run rather than an unversioned “current head”.
