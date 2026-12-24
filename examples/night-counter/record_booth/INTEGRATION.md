# ORBIT Records

Run from the repository root. The stock example uses the desktop Vulkan
driver and a 1280 × 720 drawable. The camera controls are in the
[Night Market walkthrough](../../../README.md#night-market).

```sh
cargo build --release --locked -p engine-slice --example night_market
market=target/release/examples/night_market
"$market" --orbit-booth full --smooth --compact-road --cull --rain
"$market" --new-orbit-booth full records
"$market" --orbit-booth full --smooth --compact-road --cull --rain records
```

On Windows the executable is `target/release/examples/night_market.exe`.
The two capture commands below require working validation layers.
Use new output paths. If validation reports a missing third-party overlay
manifest, use a process-local empty `VK_IMPLICIT_LAYER_PATH` for the
isolated rig and retain the original failure. Keep the explicit Khronos
layer enabled. Never adjust the machine's driver registration for this test.

```sh
"$market" --orbit-booth full --smooth --compact-road --check-rain embedded
"$market" --orbit-booth full --smooth --compact-road --cull --capture-rain records stored
diff -qr embedded stored
```

## Project and editing

Creation includes Marquee, both meshes, both print definitions, and three
booth/display pairs. The option selects the active mesh for all three.
Use `mid` in all four commands for the other quality. A missing asset,
damaged mesh, unsupported print or mismatched definition fails the load.
Plain `--rain` and `--marquee` retain their earlier scopes.

Creation prints one JSON object. The `booths` and `displays` arrays pair by
position. `full` and `mid` are shared definition IDs. Use the emitted display
ID and the hash in `print_a` or `print_b` with the existing editor command.

```sh
cargo run --locked -p engine-slice --bin engine-slice -- --app bind-sign records "$display_id" "$print_hash"
```

Close the project between processes. Reopen with the same mesh choice.
The finished example reads each active sheet once per load. Binding all
displays to one print leaves one live sheet while both retained choices
remain editable. A booth and its display must move together. Keep them
upright, unparented, unit scale, at Y = 0, within 3 cm of their original
X and Z in [0, 0.20] m. The ground shade follows these placements.

Creation is a sequence of writes to a new directory. A failed attempt can
leave a partial project. Preserve it. The journal binds to its original
absolute root. Moving a staged directory after creation would break that
binding. The example refuses to overwrite or silently repair an existing
project.

## District comparison

These are separate disposable projects with the baseline shop geometry,
independent of the listening booths. All three modes create real cooked
signs. The two full modes also exercise an edit, cold reopen, restoration
and neighbour isolation. The window mode opens one document and loads a
subset of the art for each of five forward-facing stops.

```sh
for mode in district district-culled district-window; do
  DISTRICT_EVIDENCE_DIR="$mode" "$market" "--$mode" 16
done
for step in 0 1 2 3 4; do
  for mode in district-culled district-window; do
    cmp "district/stop-$step.ppm" "$mode/stop-$step.ppm"
  done
done
```

The window includes the current row and at most seven predecessors.
It depends on this route, spacing, shop bounds, and the camera and mirror
having the same depth direction. The pavement spans the full scene.
The renderer is recreated before each capture. Do not use that approach
inside a real-time walking loop. [Measurements and limits](../../../docs/engineering-excellence/DECISIONS.md#orbit-and-districts)
separate art residency from the document, history and device overhead.
