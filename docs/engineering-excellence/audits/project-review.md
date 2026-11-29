# Engine audit before asset production

Reviewed branch `refactor/engineering-excellence` at `a21f6259fdad2ec51ec72e4023c818c0f99eaba1`, November 28, 2026. This report records 38 findings across the project. Source line references use this commit. Historical measurements belong to the commits and workloads on which they were taken.

## Findings by subsystem

The review follows the runnable application into the platform shell, simulation, save providers and Vulkan backend. The inventory at this commit contains six workspace crates, 296 tracked Rust files under those crates (including build scripts and tests), 40 renderer shader files, two workflow files and five historical Python experiment harnesses. Findings below come from specific execution paths and targeted tests. This is a project-level review with selective line tracing.

- [Persistence and recovery](project-review-persistence.md) covers journal authority, backup portability, publication cost and migration identity.
- [Rendering and animation](project-review-rendering.md) covers Vulkan submission, capture, materials, scene lifetime, asset admission and animation.
- [Simulation and gameplay](project-review-simulation.md) covers elapsed-time accounting, NPC restoration, history retention, scheduler integration and deterministic state.

**First implementation work.** Restore journal authority and migration identity invariants before building on save/restore. Fix the frame submission and capture state transitions before using pixel comparisons to approve new visuals. The color pipeline, material bindings and animation input contract should be settled with one representative authored scene before producing an asset library.

## Implementation order

| Order | Work and dependency | Evidence to close the work |
|---|---|---|
| 1. Protect saved campaigns | Fix post-flip journal authority (PERSIST-01), archived migration identity (04), atomic seal publication (07), and the bound backup/restore path (02). These operations can return success or leave a session writable with the wrong evidence. | After interruption at every transition, verify exactly one writer, recovery from the promoted generation, rejection of an unrelated target, and successful restore of an independently located backup on supported providers. |
| 2. Make frame grouping and retries invisible to gameplay and resources | Fix per-tick contact, dormant displacement, time debt and region config admission (SIM-07/02/01/06). Publish GPU capture and instance/pose changes transactionally (R1/R6). Correct persistent minimization state (E2). | Repeat identical input under different frame groupings. Compare success, injected failure and retry against a clean twin. Check simulation state, goal tick, actual slot contents and capture bytes. |
| 3. Prove the first asset can travel through the entire engine | Land material/color and sampling semantics, admitted primitives, optional render roles, scene replacement, rig/clip admission, and the shadow bounds fixes (R2/R4/R5/R8/R9). Start with a small authored dry scene, a textured wet scene and a non-fixture rig. Reuse resident geometry for architecture (E8). | Exercise import/admission, change of scene with a failed replacement, daylight and shadowed captures, texture minification in motion, and CPU/GPU agreement for skinning. Check resource retirement over repeated unloads. |
| 4. Bound cost over a long session | Use explicit history policies in live simulation (SIM-03, E7). Share autosave frontiers, bound completed evidence and stage migration copies (PERSIST-03/05/06). Measure locality in the durable crossing (SIM-04). Restore death/retry convergence before reintroducing the reverted historical eviction. | With fixed live work, increase campaign age and save frequency independently. Track peak retained bytes, capture p95, cold-lookup I/O and worst maintenance tick. Compare canonical state and confirmations on both providers. |
| 5. Choose scaling work from the first representative content | Instrument the actual frame route (E3/E12). Compare sparse population updates, upload retirement, indexed geometry, frustum culling and oversized collision objects (R7/R10/R11, SIM-08). Evaluate inter-tick motion and capture portability (E9, R3). | Record static, 1%-changed and fully moving workloads. Measure normal and p99 frame cost, bytes hashed/uploaded, working-set size, visible fraction and visual quality. Keep the existing small-scene path as the baseline. |
| In parallel | Fix build evidence, CI target coverage, documentation and CLI ambiguity (E1/E4/E5/E11). Protect ambience under pressure (E6), version behavioral fingerprints (SIM-05), and evaluate a graphics-free application build (E10). | Follow the individual regression checks below. Require unchanged canonical save bytes and existing deterministic outputs wherever the contract is preserved. |

The most useful existing infrastructure is the deterministic simulation oracle, byte-level save tests, process-death recovery tests, CPU reference render paths and allocation counters. Extend those at the transitions above. Prior work already landed the animation crate, keyed scheduler transitions, bounded chain walker and renderer lifecycle improvements. The new findings identify consumers that still bypass those improvements, or combinations their tests do not exercise. The branch records the T13/T14 eviction revert at `74328f0`. Its earlier memory measurements describe a reverted implementation. [Prior program and revert record](../OVERNIGHT-LOG.md)

## Verification and limits

| Evidence | Result on this checkout |
|---|---|
| Windows x64 debug build, Rust 1.99.1, locked dependencies | The default `engine-slice` library and executable built offline, including SDL, shader compilation and SQLite. |
| Core and animation library suites | `cargo test --locked --offline -p engine-animation -p engine-core --lib` passed 21 animation and 447 core tests, with one core test ignored. |
| Renderer and shell | `cargo test --locked --offline -p engine-shell -p engine-renderer --lib --tests` passed 236 renderer and 46 shell tests. One 60-second shell soak was ignored by default. A separate shell-only invocation failed while CMake built the vendored SDL configuration. The exact cause of that isolated build failure remains unverified. |
| Slice integration | Seven selected targets passed 65 top-level tests in total: `combat_world`, `frame_timing`, `pp_b1_backup`, `pp_b1_migration`, `pp_b3_rotation`, `pp_b4_pending` and `world_config_boundary`. Child-process reruns inside the rotation tests are counted once. The bound-backup and missing-source migration probes exercise combinations outside those passing suites. |
| Normal headless entry points | Fingerprint self-test produced `6504123a47cab66f / 937bd3b6f56f07e0`. Save self-test produced 1,209 bytes and `c6c1b46c7d21843b`. The 300-tick NPC run produced `5591d3eb05643e78 / 9d90cb3bbd45b032`. All three matched the corresponding checked-in CI expectations. Player headless completed 240 of 240 due ticks with zero refused. |
| Focused runtime probes | Reproduced wrong writer authority, backup rejection and wrong migration identity; tick-width and dormancy failures; frame-dependent goal completion; rejected population update skipping a CPU repack; nonfinite animation and shadow outputs; minimize-edge loss and post-reset trace growth. The subsystem reports identify the exact input and distinguish downstream consequences from observed failures. |
| Cost evidence | The oversized-collider timings use an isolated optimized CPU workload. Autosave membership, immutable-population hashing and rolling-window copy sizes are derived from the implemented operations. Retained NPC records were counted in a running driver. These figures address different costs. |
| Remaining evidence | Real-device capture/retry, cross-driver color and image quality, streaming p99, input-to-photon latency and multi-platform clean-build deltas require dedicated runs. Cross-provider power-loss behavior needs the proposed fault tests. Historical Python experiments are research context. The current Rust executable supplies the runtime evidence in this report. |

## Verified findings

### E1. Repair the contributor's first route into the engine

**Locations.** `README.md:31–59,71`, `docs/README.md:3–7`, `Cargo.toml:3–10`, `docs/engineering-excellence/README.md:5–23`.

The root README directs contributors to four deleted architecture and status documents, links to a removed controls guide and lists five crates. The workspace contains six, including the independently consumable animation crate. The docs index explains that the old documents were deliberately removed. Even following the maintained program index leads to status and protocol references that were swept (`docs/engineering-excellence/README.md:27–30`). The workflow still watches the removed status file and omits its own count-gate script from the PR path filter (`.github/workflows/engine-ci.yml:9–35,78–80`). A script-only change can therefore miss the workflow intended to check it.

**Change.** Give the root README a current crate/dependency map, runnable entry commands and links to the living controls and architecture contracts. Put concise controls information at a maintained destination, drawn from the actual bindings and CLI. Use commit permalinks for deliberately archived decisions. Update the workflow path filters to include the gate script and living status index. Check local Markdown links in active entry documents in CI and cover the crate list against Cargo metadata. Limit that gate to maintained documents so historical evidence retains its meaning.

**Acceptance.** A fresh checkout can follow each active link, find the six crates and run the documented entry commands. Verify command output and file existence on the same revision.

### E2. Carry persistent window state across event polls

**Locations.** `crates/engine-shell/src/input.rs:186–206,228–256`, `crates/engine-slice/src/frame_timing.rs:59–69`, `render_demo.rs:374–388`, `player_demo.rs:374–399`, `encounter_demo.rs:2306–2317,2345–2358` and `corner_demo.rs:1397–1417` in the slice source directory.

**High for interactive correctness.** SDL sends minimize and restore as transitions. The shell records each as a per-poll flag and clears both after polling. Multiple loops use the minimize edge as if it described the current window. One minimize followed by two empty polls makes those loops request rendering and camera time again on the first empty poll. Encounter can also offer cues and prepare geometry while still minimized. A later zero-extent check can defer a Vulkan draw on some systems, after the application has already selected the wrong path. A minimize and restore in one poll also loses their ordering for these decisions.

**Change.** Preserve the existing edges for callers that need notification. Track the final minimized state in event order in the shell, expose it in each snapshot and use it in the common presentation decision. Continue each mode's existing logical-time policy while suspended. Verify minimize → empty polls → restore, both orders of opposite events in one batch, no scene preparation/audio dispatch where suppressed, and exact elapsed simulation time across the interval.

**Observed here.** Against the compiled shell, one `WindowEvent::Minimized` followed by three polls returned `[true, false, false]` with no restore event.

### E3. Make the frame-budget benchmark measure the active render path

**Locations.** `crates/engine-slice/src/render_benchmark.rs:130–171,195–207,283–306`, `render_demo.rs:341–342,426–431,451–478`, `corner_demo.rs:1182–1220`. CI prints the benchmark at `.github/workflows/engine-ci.yml:2456–2460`.

The benchmark measures both region builders, then uses the allocating **baseline** distribution for its advertised frame-budget share. It includes two clone-and-sort percentile calls where the live renderer uses bounded histograms. In the separate scripted Corner benchmark the CPU interval ends at present, before the crowd's simulation, instance repack and pose evaluation. Present-to-present intervals do include the previous frame's post-present work and pacing. These are distinct quantities. A change can make a populated route more expensive while leaving its reported poll-to-present CPU series insensitive to the added work.

**Change.** Compute the current budget row from the adopted builder and active timing/overlay path. Keep the legacy microbenchmarks for comparisons. In the populated route, report post-present crowd work and whole-iteration processing separately from poll-to-present and paced interval. Preserve GPU timestamp attribution to its submission slot. Use one recorded workload with disabled/enabled population, record exact sample counts, and inject a controlled delay into crowd update in a test harness to verify which series move. The size of any bias remains unmeasured.

### E4. Cover the shell and audio library on macOS CI

**Locations.** `.github/workflows/engine-ci.yml:1495–1531`, `crates/engine-shell/tests/audio.rs:19–25`, `crates/engine-shell/src/audio.rs:1521–1549` and `app.rs:543–552`.

The macOS workspace command excludes the entire shell crate. The replacement loop enumerates three named integration binaries. It omits the fourth binary, `audio`, and the shell's unit tests, including the callback mixer and frame-statistics tests. Linux and Windows exercise these targets. The Apple job's claim that every test runs is stronger than its commands.

**Change.** Run shell library tests on ARM64, include the dummy-device audio integration and discover shell integration targets from Cargo metadata. Preserve per-test process isolation for suites that reinitialize SDL. Check discovered targets against executed targets and fail on an unexpected empty suite. Separately classify rig-only tests and software-Vulkan correctness tests so a count of ignored tests cannot be mistaken for their execution.

### E5. Give measurement artifacts reliable build provenance

**Locations.** `crates/engine-slice/build.rs:13–35`, `crates/engine-slice/src/persist_demo.rs:2662–2663,3701–3702,3805–3806`.

From the crate root the script's `../../../.git/HEAD` resolves **above** this repository. Even correcting the directory would watch the symbolic HEAD file alone, which typically stays byte-identical when the checked-out branch advances. A cached build can therefore publish an older commit as the binary's built-from commit. A failed `git status` is also recorded as clean because an unavailable result and empty output follow the same path.

**Change.** For archival runs stamp explicit revision and tree status supplied by the build job with Cargo environment change tracking. For local work use Git-resolved HEAD and ref paths (including linked worktrees), and distinguish clean, dirty and unknown. Keep runtime checkout metadata separate from binary provenance. Exercise an unchanged crate across a branch-tip advance, linked worktree and Git-free source export. The evidence manifest should either identify the built revision or explicitly disclose unavailable provenance.

### E6. Preserve looping ambience during voice pressure

**Locations.** `crates/engine-shell/src/audio.rs:1192–1206,1227–1250,1689–1759`.

The mixer promises a bed will loop until the device drops. The same pool accepts the bed and one-shots. Start a bed in an empty pool, then enqueue one pool's worth of one-shots before any retire. Round-robin selection wraps to the bed and overwrites it. The existing tests separately verify bed looping and one-shot stealing. This affects callers that combine both through the public audio device.

**Change.** When the pool is full, select a stealable one-shot, protecting an active bed. Preserve full one-shot capacity when there is no bed. Pin the total active bound, victim order and steal counter, and verify that the bed is still audible after the last transient finishes. This is a bounded local change with no new sound engine or callback allocations.

### E7. Keep trace retention a session policy across a gameplay reset

**Locations.** `crates/engine-core/src/player.rs:1703–1709,1794,1815–1820,1914–1922`, `crates/engine-slice/src/combat_demo.rs:1102–1115,1710,1780–1784`. Compare `encounter_demo.rs:2322–2328`.

Interactive combat disables per-tick trace recording at startup. Pressing reset constructs a fresh driver with full recording enabled. A native public-API probe reproduced zero retained entries after 100 ms before reset and six after the same interval following reset. Each entry occupied 28 bytes on this target. At 60 executed ticks/s that is 6,048,000 bytes of entries per hour of recording, before spare vector capacity.

**Change.** Pass the trace policy into construction or retain it over a driver reset. Keep full traces for the scripted replay path. The neighboring encounter demo currently reapplies the setting manually. Test reset in both modes and verify that interactive retention stays flat across repeated rounds while the headless fingerprint remains stable.

### E8. Stop rebuilding static encounter geometry on every presented frame

**Locations.** `crates/engine-slice/src/encounter_frame.rs:176–232,244–246`, `encounter_demo.rs:2082–2095,2110–2134,2159–2169`. The encounter clears its world vertex list, expands every static courtyard box and rotated cover piece into triangles, then copies cached floor markings into that list and submits the whole thing as a dynamic layer. Retaining vector capacity saves allocation, but leaves the vertex generation and transfer proportional to static scene size on every frame.

**Change.** Reuse the resident static-mesh route for architecture, keeping actor/effect/foreground streams dynamic. Support the encounter's unlit material and depth ordering during the scene-contract work in R4. A low-risk first comparison is to cache the static CPU range, measure the remaining bytes transferred, then compare resident upload-once against it. Preserve the collision-derived transforms and test overlays, foreground occlusion, and a fixed camera capture. Record bytes submitted, CPU preparation p95 and draw calls with independently scaled static and dynamic geometry. The current cost in milliseconds is unmeasured.

### E9. Render motion smoothly between authoritative ticks

**Locations.** `crates/engine-core/src/player.rs:1733–1751,1799–1805,1869–1919`, `crates/engine-slice/src/player_demo.rs:59,388–405`, `encounter_frame.rs:97–113`. The interactive player moves at 60 fixed ticks/s. The camera reads the last completed state directly. On a 240 Hz display several consecutive frames therefore reuse the same moving camera position, and mouse look waits for a simulation tick. In a native probe of the shared player driver, 24 evenly spaced 240 Hz advances during forward movement produced seven consecutive distinct positions, including the initial one. This demonstrates sample repetition. Perceptual quality and end-to-end latency need a display run.

**Change.** Keep previous and current render transforms and expose the fractional remainder of the fixed-step accumulator. Interpolate translation and shortest-arc rotation for remote actors and camera follow. Local first-person look needs its own latency choice because ordinary interpolation adds up to a tick of presentation delay. Compare applying pending look to the presentation camera against interpolation alone. Keep authoritative interaction rays and replay input tied to ticks and define reticle behavior explicitly. Snap both poses on teleports, reset, camera-mode changes and restore. Validate equal final simulation hashes under 60/144/240 Hz rendering, continuous screen-space movement, and input-to-photon latency on the target display.

### E10. Make headless application consumers able to omit the graphics toolchain

**Locations.** `crates/engine-slice/Cargo.toml:9–22,40–53`, `src/lib.rs:12–60` in that crate, `crates/engine-renderer/Cargo.toml:14–16,40`, `crates/engine-slice/src/main.rs:313–319`. Cargo metadata confirms unconditional renderer and shell dependencies for the integration crate. Even a consumer that only runs the NPC driver or a save migration pulls in the SDL native build and the renderer shader build. The SQLite feature already allows the store provider to be selected independently.

**Change.** Identify the smallest runnable headless composition (simulation, persistence, replay) and put the window/renderer routes behind a default-on presentation feature in the existing crate. Start at module imports and CLI dispatch. Where a demo mixes simulation and drawing, move only the presentation adapter; preserve the shared gameplay transition for interactive and headless callers. Consider a separate library only if a second real consumer makes the feature boundary more complex. A lean build lowers tooling and CI costs for people working solely on simulation. Its runtime effect is unmeasured.

**Acceptance.** A fresh headless build can run the normal simulation and persistence self-tests on a machine without SDL/CMake/Vulkan tooling. Inspect its Cargo graph, compare cold build time and artifact size, and check fingerprints against the default build. Keep current interactive commands working in the default configuration.

### E11. Parse each command once and make the selected workload observable

**Locations.** `crates/engine-slice/src/main.rs:151–200,313–410,802–831,910–975,1312–1346,1497–1503`. The help, mode precedence and option handling are maintained separately. A native run of `--sim --ticks invalid` exited successfully after **600** ticks. Combining `--fingerprint-selftest --sim --ticks 1` also succeeded, printing only the fingerprint self-test. Corner already rejects malformed values, while several other modes retain their defaults. A typo can silently benchmark a different workload.

**Change.** Parse one command enum with typed per-mode options. Share FPS, validation, present-mode and finite-duration parsers. For automation and benchmarks, reject ambiguous modes and bad values before initializing a store or window and print the resolved settings in the output. The old FPS parser explicitly tests lenient text handling, so introduce strictness with a documented compatibility decision for interactive callers. A small parser over the existing argument iterator is sufficient. Check valid historical invocations, missing values, incompatible flags, help coverage and nonzero exit on malformed measurement commands.

### E12. Preserve exact rolling percentiles without shifting and sorting the same history repeatedly

**Locations.** `crates/engine-slice/src/sim.rs:363–377,387–419`, `region.rs:862–889,1077–1082,1236–1241`, `math.rs:130–141` and `render_demo.rs:499–520`. Once full, each tick pushes into two 600-sample vectors and removes the oldest element at the front. At steady state this shifts 1,200 `f64` samples, about 9,600 bytes per tick. The regions overlay also clones and sorts an unchanged 128-entry activation window separately for p50 and p95 on every displayed frame with the overlay enabled. These operations implement exact recent-window statistics, distinct from the existing whole-run histogram.

**Change.** Write samples into fixed-capacity rings. Compute all requested ranks from one sorted scratch copy on observation, and cache the result until another sample arrives. Share the small exact-window helper across equivalent statistics while allowing their capacities to differ. Compare against the existing nearest-rank definition on empty, partial and wrapped windows including ties. Count steady-state allocations, sorts per activation and bytes moved. The byte count is derived from the source and does not establish a frame-rate gain.
