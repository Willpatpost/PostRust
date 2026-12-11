# Modular stairs

Open [stairs.blend](stairs.blend) to edit the kit, or import one of the prepared
GLBs into PostRust. The kit supplies open-riser treads for visual placement.

![Three teal steps joined to five more with uniform spacing](preview.png)

| Flight | Width | Total rise | Total run |
| --- | ---: | ---: | ---: |
| [Three steps](stairs-three.glb) | 1.5 m | 0.5625 m | 0.9375 m |
| [Five steps](stairs-five.glb) | 1.5 m | 0.9375 m | 1.5625 m |

Each tread is 0.125 m thick, with 0.1875 m of rise and 0.3125 m of run per
step. The origin is at floor level on the centerline of the first tread's
front edge. Uphill is Blender +Y and PostRust −Z.

## Try a flight in PostRust

1. From the repository root, run `cargo run --locked -p engine-slice -- --app`.
2. Press **N**, use **Browse (F3)** to select a parent folder, type a new
   project name, and press **Enter**. (Typed paths also work.)
3. Press **I**, use **Browse (F3)** to select either GLB, and press **Enter**.
   The stairs appear in place of the crate. The project header shows the
   imported mesh identity. (Typed paths also work.)
4. Press **S** to save and **C** to close. Press **R** and select the project
   to reopen it. For a persistence check, import from a disposable copy and
   move that copy aside before reopening.

Use a separate project to try the other variant. The **Assembly** scene in
Blender shows both pieces placed together.

## Edit and combine flights in Blender

Use the scene picker to open **Three steps** or **Five steps**. Each flight
has its own **Tread array** modifier. Change **Count** to adjust the number
of steps. The two flight objects share one tread mesh, so an Edit Mode
change to the tread affects both flights.

The **Assembly** scene instances those two collections. To put a flight
after another, place its origin one full run forward and one full rise up
from the preceding flight's origin. For the three-step piece, that means
offsetting the next flight by `(0, 0.9375, 0.5625)` in Blender or
`(0, 0.5625, -0.9375)` in PostRust's axis order. If you change **Count** on
the first flight, update the second instance's position in **Assembly**.

## Reproduce the GLBs

From this example directory with Blender 4.5.9 LTS on your PATH, pass a new
output directory to the export script. It applies each Array in the background
session, exports one mesh per flight, and uses the loading ramp's GLB
preparation code. The script leaves the saved Blender source editable. The
output filenames identify the source scenes even when you change **Count**.
[Loading ramp export contract](../blender-loading-ramp/README.md)

```powershell
blender --background stairs.blend --python-exit-code 1 --python export_stairs.py -- reproduced
fc.exe /b stairs-three.glb reproduced/stairs-three.glb
fc.exe /b stairs-five.glb reproduced/stairs-five.glb
Get-FileHash reproduced/*.glb
```

On Windows, two fresh Blender processes ran the export with exit status 0.
Each `fc.exe /b` comparison against the supplied files exited 0. The tested
source tree before this README was `799fb5645edc918eabab860bb2f2707aa52d6d18`.

| Export | Size | SHA-256 |
| --- | ---: | --- |
| Three steps | 3,488 bytes | `6130f4d56a422d811680838c44bf3bedbd81873c0f682fc0955d135c29e51f12` |
| Five steps | 5,172 bytes | `625d85ef385a56c884c1bdf024d6111b25b242853d63ab36eb9251a9f04e5aba` |

The Windows editor built with `cargo build --locked -p engine-slice` (exit
0) from engine tree `e15174ae7e49cfc6bf6d650dc10bf5ce5353a157`. Both projects
completed the desktop import, save, close, and reopen sequence above after
the source GLBs were moved aside. The imported mesh identity prefixes held
at `b4944a63b20bd23f` and `7f13a39267f87fab`, respectively. A fresh
`engine-slice.exe --app open <project-folder>` process also exited 0 for
each project.
