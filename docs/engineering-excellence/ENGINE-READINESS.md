# Engine readiness across the workspace

PR #357 merged at `d586dc7c4b542cb24aa002d30074633c5217de64` on 2026-12-24T05:47:41Z; this record describes candidate tree `12901ba2f2decc6875d8bee124080971d11d0f0a`, which the merge preserved, and the continuing Foundations baseline. This is a source and test audit of the eight workspace
crates, plus focused runs below. A subsystem can have good unit coverage
and still be missing from an authored game. No claim of release readiness,
open-world scale, frame rate on a hardware tier, or complete human QA.

## Checked Play and routing

[PR #358](https://github.com/Willpatpost/PostRust/pull/358) continues the
baseline below. In `--app route`, the first saved object is the moving
box. The editor uses the selected box and current edits. Both validate
translation-only transforms, object roles, room bounds and spawn clearance.
A non-selected static mesh is visual only. A held mesh or a skinned mesh
refuses Play. Moving the starter crate to X = 8 reproduces the room-bound
refusal. Move it back into the room to resume route queries. Invalid scenes
exit 1 with an error on stderr. Valid but unreachable goals return JSON.

In the desktop hub, pause, focus loss, minimize and a file picker release
relative mouse capture. Running Play can reacquire it once the window is
focused and restored. The automated cases exercise event ordering and
state transitions. Physical pointer and GPU checks remain open.

### Local verification

macOS ARM64, Rust 1.99.1, revision `22bcfedc8b434c49c64d531b368f2268ed58d44e`,
tree `abef23d2767d14fe034b0e0eb6bc09244b2fc644`. Each command exited 0.
The release runs used four build jobs with incremental compilation disabled.
Other tests ran concurrently on this host. The times describe these runs
only. Each CPU row uses 101 samples, the median and nearest-rank p99.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
bash scripts/ci-count-gate-selftest.sh
bash scripts/ci-docs-gate.sh
bash scripts/dep-census.sh
cargo test --locked --release -p engine-slice --lib app::hub:: -- --nocapture --test-threads=1
cargo test --locked --release -p engine-slice --test play_performance -- --nocapture --test-threads=1
```

| Workload | Scope | Median (ns) | p99 (ns) | Allocation calls across 101 samples |
| --- | --- | ---: | ---: | ---: |
| checked-wide-128 | Saved Play startup, 128 objects | 33,917 | 44,583 | 23,634 |
| checked-deep-032 | Saved Play startup, 32 nested objects | 17,041 | 17,917 | 1,313 |
| pushed-body | Warm live box emission, 36 vertices | 84 | 125 | 0 |
| pending-hierarchy | Warm live box emission, 108 vertices | 375 | 458 | 0 |

Checked session observations include collision geometry, dynamics, player
state and traces. The test compares bytes with the legacy session on the
same valid layout. The hub compares every vertex byte with rebuilt boxes.
The latter timing excludes simulation, HUD, GPU submission and presentation.

## Where things work at the PR #357 baseline

| Area | Working surface and evidence to inspect | Production gap or next acceptance |
| --- | --- | --- |
| Simulation and time | engine-core clock, spine, event, fingerprint, wire and portable trig. Tour, fixed-step movement and save checks below. | Exercise long interactive projects under pauses, device loss and overload. Keep debt visible. |
| Regions and residency | cell_grid, lod, world_config, history_retention and district culling. Cold row windows exercise bounded working sets. | Prove seamless traversal, cancellation, eviction and re-entry with the same saved world. Measure CPU, staging, GPU and disk separately. |
| Player physics | PlayerDriver, collision and dynamics. Axis sweeps, ground, yawed static boxes, movement, impulses and friction. Frozen scene boxes now affect the solver and player. | Play has one moving prism. Test fast dynamic crossings and spawn overlaps. No general angular dynamics, joints, vehicles or arbitrary mesh shape pipeline certified. |
| Navigation and AI | GroundRoutes with real player extents, npc_perception, memory, schedule, execution, locomotion and world saves. | A path is a snapshot. Bind route following to actual actors and invalidate on changed geometry. No navmesh, stairs, crowds or traffic sign-off. |
| Gameplay | interaction, combat, weapons, adversary and scripted goal and encounter commands. | Bring authored actors, goals, events and outcomes through project reload and replay. A scripted win covers one scenario. |
| Rendering and lighting | engine-renderer Vulkan, lit meshes, texture sampling, shadow maps, PCF, post processing, wet surfaces and sky. engine-wgslc compiles the supported shader subset. | Validate moving receivers, scene bounds, alpha and skinned cases per pass. Region batches do not automatically draw in the HDR path. No universal material or GPU qualification. |
| Animation and assets | engine-animation pose and skin evaluation, GLB import, project assets, cook readers, material binding and preview. | Validate deforming instances in Play, bounds, attachment lifetime, animation transitions and missing content. A placed mesh can remain at its authored pose while its proxy moves. |
| Weather and effects | engine-core weather, particle and ripple, renderer effects. | Test shared simulation time, pause, restore, quality limits and offscreen budgets in projects. |
| Input and sound | engine-shell SDL window, keyboard, mouse and audio device paths. Core triggers, mix and synth exist. | Demo audio coverage does not certify project playback, device changes, controller mapping, rebinding or accessibility. Check these explicitly. |
| Persistence | engine-persist journal, checkpoint, SQLite and local storage, cold recovery and settlement. | Retention frontiers, power loss and long-lived project recovery need independent budgets and fault tests. |
| Replay and tooling | engine-slice CLI capture, verification, seeking, batches and diagnostics. Desktop preview drops unused trace history. | Canonical replay does not capture arbitrary edited collision scenes. Bind real projects to immutable inputs before promising timeline scrubbing. |
| Editor | Hub, document hierarchy, selection, gizmos, undo and redo, import, preview and Play. F8 toggles session shadows. | Check usability manually. Align scene transforms and explicit shapes with visible objects. The Play box path uses composed translations. |
| Scripting and deployment | engine-wasm interpreter and headless composition exist. | No general project script host, browser deployment, network replication or platform release certification established here. Defer new platform scope. |

## Try it

Build using `cargo build --locked -p engine-slice`. Run from the repository
root with a fresh directory name. On Windows the executable has an .exe suffix.

```sh
target/debug/engine-slice --app new Room
target/debug/engine-slice --app route Room 0 -2.5
target/debug/engine-slice --app route Room 0 0
target/debug/engine-slice --app move Room 1 2 0 0
target/debug/engine-slice --app route Room 0 -2.5
python3 -X utf8 scripts/verify-foundations.py target/debug/engine-slice
```

The route starts at (0, 2.5). Give X and Z on the quarter-metre lattice
from -4 through 4. The born crate forces a detour with 29 points including
endpoints. Its centre returns a JSON goal_blocked result. Moving the crate
two metres right leaves a straight path with 21 points. The probe uses
its own temporary directory. Unreachable is a valid query result.

In an open project press F8 in Edit or Play. The preview starts off and
resets on reopen. It uses a single directional map. Dynamic opaque world
geometry casts onto lit surfaces. Its own colour is still unlit. Foreground
geometry and HUD are excluded. This changes no authored setting.

## Verification record

Windows desktop. Each code revision below identifies the resulting source
tree, including work tested just before committing. Commands exited 0
except the deliberate refusals inside the probe. Logs named by the handoff
also record the checkout parent when a test ran before commit.

### Play and physics

`00d4465f` tree `c50bd91cf92058e2c0b443713dff25ace2f4a63b`.

* `cargo test --locked --release -p engine-slice --lib app::play:: -- --nocapture`
  passed 24. At 101 warmed batches of 128 paired ticks the median and p99
  batch times were 6,400 and 13,000 ns scripted, 7,100 and 14,000 ns live.
  The warmed trace-off census recorded zero allocation events in both
  paths. The earlier scripted failure recorded 512 events and 49,152 bytes
  in 512 ticks. This excludes trace storage, scene construction and rendering.
* `cargo test --locked -p engine-slice --lib app::` passed 505 with 3
  ignored. `cargo test --locked -p engine-slice --lib replay` passed 70.
  Compare contacts and fingerprints over 90 ticks with 126, 127 and 4,096
  additional statics in the core dynamics battery. The room exercises
  pushes, stops and mid-contact dynamics restoration.

### Shadows

`31390fb5` tree `f41f6cbcb5b2a869e8b835c2fa075b175c73bed8`.
Each command ran separately on integrated Radeon and GeForce RTX 5070 Ti
via process-local VK_DRIVER_FILES. An empty process-local implicit layer
directory excluded a stale third-party overlay. No driver settings changed.

```sh
cargo test --locked -p engine-renderer --test geometry_recorder -- --ignored --nocapture --test-threads=1
cargo test --locked -p engine-slice --test render_shadows -- --ignored --nocapture --test-threads=1
```

Five recorder cases and four map cases passed on each device. Moving
the caster from x=-3 to x=3 covered 163 and 164 known top-face texels.
The probe also checks restored depth and foreground isolation. This is
readback evidence. The desktop hotkey was tested through the event router,
without a human walkthrough.

### Navigation

`c55355b3` tree `fe457846895f6b3b4542d7a5fdc666bf9a3f1c30`.
`cargo test --locked -p engine-core --lib broad_phase_equivalence_battery`
and `cargo test --locked -p engine-slice --test cli_corpus` passed (1 and 30).
The reusable grid caps at 65,535 cells. Tie order is north, west, east,
south. Check the full footprint and height and sweep each step, including
thin rotated blockers. The CLI uses 33 by 33 cells.

### Persistence

`83ad782f` tree `33215465e3fa30074b01bf30aabdf4a72b8da60d`.
The same instrumented materializing baseline at `c55355b3` plus the
handoff baseline.patch produced tree `02773a1132bd8a825da0e6b0b4e2c075eb9e2619`.

```sh
POSTRUST_LEDGER_MEASURE=1 cargo test --release --locked -p engine-persist --lib cold_probe_over_partial_settlement -- --nocapture --test-threads=1
cargo test --locked -p engine-persist --lib residency
cargo test --locked -p engine-persist --lib --no-default-features residency
```

The last two runs passed 31 and 26 respectively. The first command
measures constructing confirmation segments from an existing ordered map,
excluding the input map and preallocated bloom. It measures live allocated
bytes inside the scope, not RSS, full save latency or total journal memory.

| 100,000 rows, 101 samples | Segments | Encoded bytes | Peak live bytes | Median ms | p99 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Materialized | 184 | 14,409,200 | 37,968,327 | 68.6836 | 81.1898 |
| Direct | 184 | 14,409,200 | 14,437,352 | 63.9933 | 75.5919 |

Cross-implementation byte, digest, bloom and decode checks cover 0, 1,
545, 546, 547, 1,092 and 1,093 rows. The 100k timing checks repeatability
within each implementation. The historical split is 546 rows by payload.
Actual wire width is 144 bytes per row plus 50 bytes per segment.

### Cross-build verification

`eda6ce8d` tree `a16112a7ac8cce1585d278fc09b0161db4a5fce9`.
Build first with `cargo build --locked -p engine-slice --no-default-features --features sqlite`,
then separately with `cargo build --locked -p engine-slice`. Run the Python
probe above after each build. The two outputs matched, including the
360-tick tour, state `937bd3b6f56f07e0`, save `c6c1b46c7d21843b`, player,
playable, combat and encounter traces, both routes and seek batches.
An invalid target yielded exit 3 without losing later results. A changed
layout byte yielded exit 5 at tick zero. Restoring the file restored a match.

### Workspace and feature matrix

On the persistence tree above, `cargo test --workspace --locked --no-fail-fast`
exited 0 with 3,867 passed, 0 failed and 118 ignored across 168 result lines.
The GPU runs above are separate from that count. During the long in-process
history_retention battery the debug executable was rebuilt for the parity
check and then restored. That battery does not launch the CLI.

A presentation-only build exposed an unused helper on the cross-build
tree. At `9affde1d` tree `21fba793e0a02348a9b81a8b20905335786d1866`
the helper requires both presentation and SQLite, like its caller. The
following commands exited 0. No count pin or warning policy changed.

```sh
cargo clippy -p engine-slice --no-default-features --features presentation --lib --bins -- -D warnings
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p engine-slice --lib the_authoring_state_survives_play
cargo test --locked -p engine-slice --lib app::play::
```
