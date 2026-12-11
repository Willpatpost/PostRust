# Modular stair landing

The 1.5 m square landing joins the [three- and five-step flights](../blender-modular-stairs/README.md)
in a 90° turn. Edit the assembly in [stair-landings.blend](stair-landings.blend)
or import the [complete turn](stairs-quarter-turn.glb) or
[standalone landing](stair-landing.glb) as a static mesh.

![Two teal stair flights changing direction at a square landing](preview.png)

## Place the pieces in Blender

The **Quarter turn** scene contains three separate objects. The **Landing**
scene shares the platform mesh and places its origin at the center of the
entrance edge on the top surface. The platform is 0.125 m thick.

| Object | Blender location (m) | Rotation about Blender Z |
| --- | --- | ---: |
| Lower flight | `(0, 0, 0)` | 0° |
| Corner landing | `(0, 0.9375, 0.5625)` | 0° |
| Upper flight | `(0.75, 1.6875, 0.5625)` | −90° |

The lower flight climbs along +Y and meets the platform flush. The upper
flight climbs along +X, starting with a rise of 0.1875 m above the platform.
The final tread is 1.5 m high. The two flights keep their editable Array
modifiers. If you change the lower flight's count, move the landing and
upper flight to match its new exit height and position.

## Try the assets in PostRust

The [visual walkthrough](../../docs/BLENDER-AUTHORING-WALKTHROUGH.md) follows the reference turn through an upper-flight edit, export and reopen.

1. From the repository root, run `cargo run --locked -p engine-slice -- --app`.
2. Press **N**, enter a new project folder within an existing parent folder,
   and press **Enter**. Press **I**, enter the full GLB path, and press
   **Enter** to load the mesh.
3. Press **S** to save and **C** to close. Press **R** and select the project
   to reopen it. To check persistence, import a disposable copy and move that
   copy aside after closing.

The standalone landing's top sits at floor level on import. To display it
at the same height as in the assembly, close its project and set the
reference object's Y translation to 0.5625 m. Then reopen it in the editor.

```powershell
cargo run --locked -p engine-slice -- --app move "<project-folder>" 1 0 0.5625 0
```

## Reproduce the exports

From this example folder, use Blender 4.5.9 LTS and pass a new output
directory. The script evaluates the arrays, bakes right-angle placements
into mesh coordinates, and prepares each GLB with the loading ramp's
[static mesh converter](../blender-loading-ramp/prepare_mesh.py).

```powershell
blender --background stair-landings.blend --python-exit-code 1 --python export_landing.py -- reproduced
fc.exe /b stair-landing.glb reproduced/stair-landing.glb
fc.exe /b stairs-quarter-turn.glb reproduced/stairs-quarter-turn.glb
Get-FileHash reproduced/*.glb
```

On Windows, both exports matched the supplied files in two fresh Blender
processes. The export and `fc.exe /b` commands exited 0 on source tree
`9129271c8fea4693342261a5bd69460005c1c357` before this README.

| GLB | Size | SHA-256 |
| --- | ---: | --- |
| Landing | 1,796 bytes | `d89bd5700460111512663e6df7bd4bf86114b3409ab168843d9afbaf0ad78e66` |
| Quarter turn | 8,532 bytes | `6044a7913b6e82aa06ced69e121f65591cacb8bcd01a360f534f971235c37222` |

`cargo build --locked -p engine-slice` exited 0 on tree
`d8f1400af46e648df6688883686cb95531bf29ac`. The Windows editor imported,
saved, and reopened both assets with their source GLBs moved aside.
The landing retained mesh identity prefix `edb872d4f2773892` and the turn
retained `0709151ad4a13a17`. The standalone landing's `--app move` and a
fresh `engine-slice.exe --app open <project-folder>` for each project
also exited 0.
