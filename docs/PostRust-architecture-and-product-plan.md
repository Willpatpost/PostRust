# PostRust • From a playable room to a dependable game engine

**Approved development plan** · 31 December 2026
Planning baseline [MVP f8212515](https://github.com/Willpatpost/PostRust/commit/f8212515c6f76725f80887276d2ff1d59fc354c1) · [main 0c7e6c72](https://github.com/Willpatpost/PostRust/commit/0c7e6c72ac710c649bb766569095e48bc15e4556)

**First product promise**
A creator can build a room with imported art, understand exactly what will collide, play it, save it, recover it after interruption, and send another developer a reproducible record of what happened. A second creator can build a different room using the same tools without editing Rust. The first room tests integration. The second tests whether the design generalizes.

This plan extends the [MVP sequence](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/MVP-PUSHER-INTEGRATION.md) and [editor roadmap](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/EDITOR-ROADMAP.md). The owner authorized M0 and M1 implementation, starting M2 after the M1 implementation pass, and milestone pushes on `mvp/pusher-integration`. See the [live milestone register](engineering-excellence/PROGRAM-REGISTER.md#m2-application-behavior) for the remaining acceptance gates. Format, public API, dependency, performance budget, distribution and merge decisions remain separate. All new tests and exit conditions below are proposed work. No change to the physical or merge holds.

**Reading guide** · [First changes](#first-changes) · [Room correctness](#trust) · [Architecture](#architecture) · [Editor and replay](#authoring) · [Subsystems](#systems) · [Release](#release) · [Engineering gates](#gates)

## 1. Decisions that guide the work

| Question | Recommendation | How to tell if it worked |
|---|---|---|
| Where is the product assembled? | Keep `engine-slice` as the single composition boundary. The hub is the supported desktop surface. CLI and replay use the same project rules. | Every supported launch and shutdown has a documented owner. Product code has no behavioral dependency on demo modules. |
| How should simulation run? | Keep separate movement, campaign, rendering and persistence clocks. Share rules where their semantics match. | The same initial state and consumed tick inputs produce identical authoritative states under different frame schedules. |
| Where does truth live? | The saved revision owns durable data. A working edit overlays it. Play consumes a checked, isolated starting state. Presentation reads results. | Stop discards runtime changes. Saving and reopening unchanged inputs yields the same checked start. A failed edit cannot silently replace the acknowledged state. |
| How should the engine grow? | Extract private code after two real consumers need the same behavior. Require a second authored room before generalizing the first. | A variation changes content and configuration. No fixture-name checks, special object IDs or new game loop. |
| How do we measure progress? | Mark each claim **implemented**, **exercised**, **independently verified**, or **accepted for a named target** and link its evidence. Keep missing and failed rows visible. | A new reviewer can reproduce the exact result or immediately see what is missing. |

### Delivery sequence

| Milestone | Depends on | What the owner can actually try |
|---|---|---|
| M0 • Reproducible baseline | Current heads | Reproduce Pusher, locate evidence, see each outstanding hold. |
| M1 • Trustworthy room | M0 | Inspect identical live and saved starts, recover an interrupted project, inspect physical render comparisons. |
| M2 • Shared application behavior | M1 characterization and affected correctness checks | Start and close the editor and selected demos through common lifecycle code. Play the same project through GUI and headless verification. |
| M3 • Author and diagnose | M1 data safety, M2 application boundaries, applicable format decisions | Author a variant, understand errors, record real inputs and reproduce the first differing tick. |
| M4 • Game systems in projects | M1 renderer closure, M2–M3 contracts | Exercise each additional subsystem in an authored project and through recovery and replay. |
| M5 • Playable game and portable alpha | Required M4 rows | Hand a packaged game and editor to another person, observe a complete session and recover it on the target hardware. |
| M6 • Expansion | Accepted M5 scope and a concrete second use | Extend measured limits in response to real game requirements. |

Schedule each milestone when its prerequisites are met. Keep the existing MVP review diff stable. Record any authorized follow-up base and keep changes independently reviewable. Work that depends only on CPU characterization can be specified while physical evidence is pending. Keep the existing order for renderer corrections and subsystem expansion. A different dispatch order needs the decision recorded in the MVP plan.

## 2. M0 • Establish the baseline

**0.1 Reconcile the two branches.** Resolve both branch tips and trees, list open changes and compare with the current register and owner rulings. Record which test coverage actually survives at the integration base. Recheck after every base change. The mainline #359 status banners and the blanket skinned-Play refusal describe earlier work. MVP permits a specific player rig and direct collider. Keep historical timings tied to the original trees. The existing [hub battery](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/hub/battery.rs#L6479), [asset backup test](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/tests/pp_b1_backup.rs#L3765), terminal timeline and [fixed Pusher replay](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/pusher_replay.rs#L12) are starting assets.

**0.2 Publish a single current status entry.** Use [PROGRAM-REGISTER](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/engineering-excellence/PROGRAM-REGISTER.md) for live rows, DECISIONS for options and tradeoffs, RULINGS for authority, ENGINE-READINESS for supported behavior and limits. Link the README, roadmap and index to that entry. Preserve old finding IDs. Add project, configuration, platform, command, source, evidence location, reviewer and remaining blocker to each row. Check references and flag stale “current” pointers in CI. Extend the existing register drift checker for active claims. Reconcile the Naga comments in CI, core region and save descriptions, shader compiler scope, renderer unsafe exceptions and Marquee status. Flag the outdated baseline in owner-ratified instructions for owner review. Keep the engineering law unchanged.

**0.3 Freeze a representative corpus.** Save a tiny empty scene, a plain box room, the canonical Pusher, a parented variant, static art with and without an explicit collider, a rejected spawn, broken references and a retained-undo asset. Use disposable projects and checked-in fixtures with clear provenance. Pin the existing canonical outputs before refactoring. Include a changed input, changed collider and changed asset as negative controls. A test must fail when its protected behavior is deliberately changed in an isolated test run.

**0.4 Separate approvals.** [Hosted CI for f8212515](https://github.com/Willpatpost/PostRust/actions/runs/53018902185) completed 28/28. Record exact-diff independent review, physical shadow evidence, listening review, sustained hardware qualification, permission for valuable projects and permission to merge separately. Confirm actual required checks from branch settings with appropriate access. The workflow job count alone cannot establish protection.

<a id="trust"></a>

## 3. M1 • Prove the current room can be trusted

### 1A. Characterize the application before moving code

Build a small table-driven differential suite around existing tests. Keep expected results independent, using hand-specified world positions, roles and contacts for tiny rooms alongside baseline bytes. Two callers using the same faulty function can agree.

| Test | Perturbation | Required result |
|---|---|---|
| Checked start | Same explicit crate ID in hub, saved service, CLI route and Pusher verification | Compare the overlapping inputs and outputs. Check selected ID, spawn, world-space proxies, ordered blockers and route where available. CLI default choice and working edits are distinct inputs. |
| Edit isolation | Move a parent without saving, play, stop, save, close and reopen | Preview uses the working transform. Saved tools use the previous revision until save. After save the two agree. No play-only state leaks into the document. |
| Admission | Empty room, blocked spawn, unsupported transform, stale ID, invalid or inherited collider, duplicate direct or inherited skin, failed reimport | Stable refusal with object and remedy. Preserve the document, selection, ID watermark, history and previous valid session as appropriate. Exercise definition changes, sign binding, deletion, undo, redo and recovered history. |
| Tick parity | Frames with zero, one or multiple ticks, look and jump buffered across frames, held keys, changing direction, pause, step, focus loss, horizon | Compare the **consumed** intents and state after each actual tick. Check contact edges, pose bytes, crate state, refusal counts and pending input. Account for outstanding time. Use separate tests for interpolation and presentation. |
| Presentation independence | Audio unavailable, no GPU, alternate frame rate, paused or minimized window | Same authoritative outcome given the same consumed inputs. A sustained push emits one impact, separation and recontact can emit another. No burst of stale input on return. |
| Durability | Kill and restart at selected publication boundaries, contend for the same project | Recover a legal whole revision. Preserve every acknowledged change, reconcile unknown results, reject impossible mixtures and check next ordinary save. |

**Key distinction.** A default-feature CLI run does not pump the GUI. Keep a real hub event sequence, a scripted driver test and a separate process invocation. For trace-disabled preview use a bounded test-only observer or step-wise comparison. Avoid enabling unbounded trace history on the desktop.

### 1B. Persistence and project safety

1. Validate the configured busy timeout before opening or modifying a database. Check conversion to SQLite milliseconds and checked deadline arithmetic on every path, including WAL initialization. Keep valid rounding and zero-timeout behavior. Exercise 0, sub-millisecond values, the largest supported value, one millisecond over and `Duration::MAX` without waiting out huge deadlines. Refuse invalid input through an existing typed error when possible.
2. Add the real deferred-constraint regression with a valid control. Check result, transaction state and rows on reopen. Keep explicit `commit()` and canonical confirmation on all durable paths. Audit every use of `finish` and drop behavior. The compatibility helper can return successful cleanup after a failed commit. Document that distinction, pin its behavior and guard durable callers against relying on it. Record a compatibility decision before changing public semantics.
3. Correct the unknown-error spelling after checking exact diagnostics. Audit the SQLite extension build flag against actual native and SQL entry points. Test the intended disabled surface. Change flags only after proving compatibility on all provider builds. Record ownership, cleanup and thread rules for native handles.
4. Extend the existing asset-inclusive recovery test to the real imported Pusher, collider and an asset reachable only from retained undo. Introduce interruption before/after asset publication, database commit, acknowledgement, backup manifest and restore publication. Exercise busy writer plus cleanup failure, lock release, stale parent, retry and manual recovery. Preserve the primary failure and diagnostic context.
5. Back up the captured revision, verify from the backup alone, remove access to the disposable source, restore to the permitted logical root, and reopen in a fresh process. Compare asset bytes, head, retained history, next edit and replay. Test aliases, native paths, interrupted restore, pre-existing files, missing/corrupt bytes, failed sync and limits. Keep restore and import-as-copy separate. A copy requires an identity and independent-history policy.
6. Exercise retention with growing history and a fixed live set. Check oldest retained undo, unreachable assets, shared references, readers during reclamation, interrupted pruning and memory/disk recovery. Exercise real storage and power-loss protocols separately from process death before claiming their respective guarantees.

**Exit** • No false durable success in a product path. Every uncertain result either reconciles or stays visibly unresolved. Failed operations leave a usable recovery path. A separate review decides when a valuable project is admissible.

### 1C. Close two independent graphics questions

**Pusher depth.** Preserve the fixture, independent CPU raycaster, compared set, coverage and absolute tolerance of **3 × 10⁻⁷**. Collect raw per-texel positions, CPU/GPU depths, differences and worst samples on the exact candidate. Retain color, movement, rest, populated, instanced and validation results separately. Exercise degenerate planes and nonfinite inputs before integer snapping. The reported 2.38 × 10⁻⁷ remains owner-reported until independently verified. Other fixtures with different thresholds cannot clear it.

**MoltenVK visibility.** Recreate the historical flat-versus-culled comparison with identical camera, time, scene, seed, render settings and device. First establish repeatability of each side. Locate the first differing view, pixel and pass. Compare visible object IDs against a conservative reference, transforms, bounds, ordering, draw parameters, color, depth, and synchronization. Extra offscreen draws are expected. Reduce the failure to a small scene, add a regression that fails first, then fix the smallest cause. If unreproduced, retain the unresolved row with environment deltas. Never loosen the comparator to obtain a pass.

**Extension matrix.** Check moving receivers, near-plane and frustum edges, conservative animated bounds, opaque/alpha behavior in color, shadow and HDR, odd extents, resize, acquire/present replacement, and resource retirement. Run the appropriate ignored device tests with recorded process isolation. Distinguish software Vulkan, native hardware and MoltenVK. Suspend performance conclusions about a path that renders the wrong work.


<a id="architecture"></a>

## 4. M2 • Give shared behavior one owner

### Target architecture

```text
Desktop hub                     Project CLI / replay
    | working edits + selection       | saved revision + selection
    +------------------+--------------+
                       v
          engine-slice application composition
            ProjectService + checked scene derivation
                   |                    |
        durable revisions         isolated PlaySession
          engine-persist          engine-core dynamics
                                        |
                          ordered events and readouts
                           /           |            \
                 pose evaluation    shell audio    verification
                        |
                  renderer submission
```

Arrows show flow of data. Crate dependencies stay one-way. Core has no knowledge of projects, rendering, SQLite or SDL. Animation evaluates poses without owning game decisions. Persistence owns storage mechanics. The shell owns platform events, window and audio lifetime. Renderer owns GPU resources, including its current SDL/Vulkan surface interop. `engine-slice` alone chooses how these pieces form an application. Keep this as small private modules, with no new framework, event bus, registry, crate or dependency.

### 2A. Remove product dependence on demos

1. Inventory constructors and policy references for every mode, including examples, headless commands and benchmarks. Record which behavior is shared and which individual tests intentionally construct a lower layer. Name supported product routes explicitly. Start from [player policy](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/player_demo.rs#L67), [hub input](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/hub/run.rs#L553), [preview shadow policy](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/hub/run.rs#L372) and [Pusher pose timing](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/pusher.rs#L212).
2. Move shared movement configuration and 60 Hz cadence behind a private slice module compiled without SDL. Move the shared shell input mapping behind `presentation`. Reuse the current controls module where it fits. Preserve the public demo paths, types and values through existing exports or delegating functions. Keep demo-specific overrides at the caller. Give preview lighting its own named policy or share the identical renderer settings when both consumers need them.
3. Check all other demo imports from product modules, including indirect defaults in replay and street play. Preserve explicit campaign configuration. The 10 Hz default campaign schedule and the 60 Hz movement step are independently clocked. Test that changing one in a fixture leaves the other unchanged.
4. Add a narrow dependency and ownership check alongside existing census tooling. Check the Cargo graph and feature closure, plus direct product imports of demo policy and production construction sites. A source check is a review aid. Verify qualified names, aliases and exceptions in code review. Keep true device tests able to exercise native constructors.

**Exit** • Existing public imports compile unchanged, no demo module sets a product default, CLI diagnostics stay stable, and old saves, replay pins and measured movement outputs match.

### 2B. Consolidate presentation lifetime

- Compare [hub startup](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/hub/run.rs#L315), [render demo](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/render_demo.rs#L253) and [persistence demo](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/persist_demo/presentation.rs#L45). Extract only the shared acquisition, ownership and cleanup into one presentation-only module in `engine-slice`. Start with two callers. Keep real differences explicit in existing shell and renderer configs, including omitted versus included demo content, title, validation, present mode, overlay, capture and evidence timing.
- Use ordinary scoped ownership. Establish shell first, then renderer. Release live scene resources, callbacks and GPU work in the required order before destroying the window. Always attempt project close after a loop error. Preserve the primary error and secondary cleanup context. Exercise shell failure, renderer failure after window creation, unavailable audio, loop failure, failed close, reopen, device loss, focus and resize.
- After each pair passes, migrate the remaining production creation sites in small changes. Keep distinct event loops where the workload differs. Benchmarks must preserve timing boundaries, warmups and work performed. Keep test-only constructor exceptions explicit and reviewable.
- Leave the narrow renderer surface interop in place during this work. A shell-only surface abstraction would affect crate edges, handle lifetimes and SDL ownership. Revisit only with a concrete second backend or proven defect.

**Exit** • One production assembly location for shared resources, no construction through a bypass, no new headless platform dependency, stable workload identity and a clean teardown after partial initialization.

### 2C. One checked start for authored worlds

The [hub](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/hub.rs#L1183) and [saved service](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/service.rs#L1020) already converge on [checked derivation](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/service.rs#L830). Extend that path in place.

1. Keep selection and current-versus-saved transforms explicit at the entry. Resolve stable IDs, parent transforms, direct and inherited references and instance-only collider rules once per relevant object. Preserve refusal order and canonical iteration. Prevent fallback from an invalid selected ID to another object.
2. Factor shared role and transform checks only where preview, Play or queries duplicate the same decision. Give the viewport access to the validated world-space proxies and refusal reason. Keep incomplete scenes editable. A preview of unfinished work must be clearly labeled.
3. Create an isolated runtime only after validating assets, finite coordinates, limits, bounds and spawn clearance. Do not copy the entire document each tick. Keep legacy public derivations compatible and outside new supported product paths. A deprecation or removal is a separate decision.
4. Measure derivation over depth, siblings, shared definitions and repeated asset identities. If repeated ancestor walks dominate, cache validated transforms for that derivation in stable order and compare to the simple path. Do not introduce a global invalidation system on speculation.

**Exit** • The same effective room produces the same proxies, initial state and admissibility in every supported consumer. Unrelated edits cannot silently change the selected actor or alter ordering.

### 2D. Share tick semantics without conflating orchestration

- [PlaySession](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/app/play.rs#L611) already shares player-to-dynamics composition. Pin the exact ordering of movement, dynamic contact, moving-box feedback, pose and impact observation. Extract the smallest remaining common behavior once tests cover both paths. Preserve frame catch-up, pause, step, zero-tick accumulation, exhaustion and scripted continuation.
- [PlayerDriver](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-core/src/player.rs#L1003) accumulates look and jump and consumes edges once. Its callback currently exposes state, world and index. A frame's raw intent is insufficient for recording. First test the difference with a zero-tick input frame followed by a multi-tick frame. For real capture, evaluate an internal facility within the owning crate. If a cross-crate observer is required, record its minimal API, allocation proof and compatibility options for owner review **before** adding it. Never copy the accumulator rules into a recorder.
- Keep [SimDriver](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/sim.rs#L611) responsible for elapsed-time scheduling and [OrchestratedSession](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/crates/engine-slice/src/orchestration.rs#L708) for durable progress. For matching campaign scenarios compare state at equal committed logical ticks with no injected failures. Separately inject stale and uncertain outcomes, retries and reopen. Ensure no unconfirmed outcome becomes authoritative.
- Preserve one-way output. Audio device success, interpolation, graphics quality and upload order cannot feed a gameplay decision. Keep the existing impact counter until richer events have a real consumer.

**Exit** • Differential tests agree on each observable tick and the first difference can be localized. No new hot-path allocation, unbounded history or changed replay fingerprint.

<a id="authoring"></a>

## 5. M3 • Make the editor useful to a second person

### 3A. Turn the room into an understandable workflow

| User problem | Implementation | Acceptance exercise |
|---|---|---|
| Which object will move? | Distinguish selected object, playable actor and movable crate. Show effective geometry, inherited art, assigned proxy and origin. | Pick a parented crate and inspect the world-space collider. Select the wrong object and receive a correction. |
| What has been saved? | Mark pending, persisted, failed and uncertain states. Explain immediately persisted import and collider assignment alongside pending transforms. | Interrupt a save and reopen. The UI describes the recovered revision and never implies an ambiguous save succeeded. |
| Why can't I play? | Surface the existing checked error with the responsible object and a repair action. Allow focus and undo where valid. | Repair a blocked spawn, missing art, unsupported transform and incompatible collider without losing unrelated edits. |
| Can I experiment safely? | Keep pause, step and stop visible. Clarify undo history versus transient redo. Make run-only changes disposable. | Edit, undo, redo, play, pause, step, stop, reopen and compare the resulting document to the expected bytes. |
| Can I operate the editor? | Make essential commands discoverable by keyboard and visible controls. Exercise DPI, narrow windows, focus, file picker cancellation, capture recovery, text input and non-color-only feedback. | Observe a new user creating a room without developer intervention. Record assistance, errors, time, abandoned steps and successful recovery. |

Prefer existing commands and state. First record a baseline walkthrough. Fix the first blocking interaction, rerun with a fresh project and preserve failures. Defer bulk inspector redesign until these tasks expose its actual limits.

### 3B. Convert fixed replay into a useful bug report

**Current contract.** The Pusher report binds scene identity and crate selection to a 150-tick interaction, with 90 forward and 60 idle. Retain that exact v1 verifier, the legacy reference-room routes and the existing terminal tools.

**New capability, subject to format approval.** Begin with saved, supported projects. Bind immutable revision and document digest, all required content identities, selected roles, simulation parameters, initial state, consumed tick inputs and ordered gameplay events. Capture camera actions if they affect authoritative state. Refuse ambiguous dirty input until an explicit working-snapshot policy exists. Distinguish an identity-only report requiring local assets from a redistributable package containing licensed assets.

1. Stream or buffer within measured bounds. Retain the existing 16 MiB report rule where applicable. Establish separate limits for any new payload before allocating. On overflow, identify the incomplete capture and stop recording without changing simulation.
2. Verify against a closed saved revision in a fresh process. Refuse missing, mutated, out-of-order, duplicated or excessive data before running untrusted counts. Verify scene and configuration before comparing tick state. Report the first differing tick, actor, subsystem and expected/actual identity.
3. Compare GUI capture with default and SQLite-only verification across hosts. Perturb one input, asset, role and checkpoint separately. Force failure across a pause and a catch-up burst. Preserve any replay-sensitive floating-point arithmetic and portable math.
4. Add checkpoint seek only once full replay is correct. Verify restore plus suffix against replay from tick zero, including contact latch, animation start, pending inputs and clock debt where relevant. Reuse the read-only terminal timeline. A live scrub UI needs its own approval and cannot mutate the saved project.

**Exit** • A second developer can reproduce a creator's original run from the agreed captured material and identify a deliberately introduced disagreement without access to the original machine.


<a id="systems"></a>

## 6. M4 • Bring each subsystem through the whole product

Use the existing Rust-native behavior path for the first title. Proposed reference interaction **Push the crate onto a marked pad to open a gate**. Add a blocked-route consequence for one NPC. This example is open to owner review. Begin with the supported box and a small deterministic trigger. Use existing scene representations where they express the semantics exactly. If a new persistent field is needed, decide its encoding, migration and rollback before implementing it. Keep playing the original Pusher room after every step.

| Order | Implementation increment | Evidence required for the next step |
|---|---|---|
| 4.1 • Contracts | Inventory stable IDs, role ownership, units, bounds, asset domains, canonical order, lifecycle and retention for each new type. Separate authored defaults, runtime state and persistent progress. | Old fixtures reopen and re-encode identically. New versions have explicit old-reader refusal, upgrade, interrupted upgrade and recovery tests. No silent reinterpretation. |
| 4.2 • Collision and dynamics | Keep translation-only support explicit. Prove player, static proxies, crate and trigger contact. Add a second movable prism only for a real room. Compare a spatial index with the exhaustive solver in stable candidate order. | Boundary contact, high-speed crossing, spawn overlap, tunnel risk, sleep/wake, pushing chains, reset and restart. Either support the motion envelope or reject out-of-range input. Identical contacts and bytes. Grow distant bodies at fixed local work. |
| 4.3 • Assets and animation | Add one transition and one attachment to the current bounded skin path. Exercise authored origin, proxy alignment, clip time, conservative deforming bounds, interrupted reimport, shared assets and missing-content repair. | Pose and submitted palette bytes match across restore, pause and replay. Attached art follows one instance with no duplicate geometry or leaked resources. Retain existing joint/material limits until a second consumer justifies change. |
| 4.4 • Rendering | After the device correctness work, bring one textured alpha material and one dynamic local light with shadow through the project. Test visibility and bounds per pass. Bind any enabled weather/effects to defined time and budgets. | Compare flat and optimized output, CPU references where applicable, moving and stationary receivers, shadow/color coherence, resource use and shutdown. Record pass costs and visual review separately. |
| 4.5 • Input and audio | Add bounded project PCM import, one-shot and loop, gain groups, positional playback, priority and voice stealing. Wire the existing impact and a goal cue. Exercise pause, focus, hot unplug, silent fallback, rebinding, keyboard-only use, controller mapping and accessible alternatives. | Exactly one logical event per transition, identical silent and audible replay state, bounded voices/queues, no callback allocations, counted drops, device recovery and physical listening. Avoid adding a codec dependency. |
| 4.6 • Navigation | Bind one actual actor to GroundRoutes using its true extents. Track the relevant geometry revision, invalidate stale routes and replan at a deterministic step with bounded work. | Close and reopen the gate mid-route, block every route, then clear one. Check unreachable versus invalid, no crossing a blocker, no oscillation, and the same path and decisions after reload. |
| 4.7 • Streaming | Use two to four authored chunks. Stage reads, decode and uploads with budgets. Cancel outdated requests, share references, retire after fences, evict, re-enter and restore. Separate visual arrival from deterministic simulation activation. | Shuffle completion order and inject failures during unload. Hold simulation at a defined boundary if required data is missing. Check stable activation, no stale references, correct returned state, and bounded CPU, staging, GPU and disk peaks including old plus new. |
| 4.8 • Gameplay | Author objective, activate once on the defined contact, open gate, allow success, failure or reset, and expose the result. Order simultaneous interactions by stable IDs. Define whether progress is session-only or explicitly saved. | Test contact on the edge, prolonged contact, rapid re-entry, reload during the interaction, repeat wins, abort and restart. No double reward or event. Stop still restores the edited room. |

**For every row** • Author or configure the feature, inspect it, play it, save and reopen, exercise undo or its explicit boundary, replay, test bad data, measure, document the supported limits. Maintain the small independent fixture for diagnosis alongside the integrated project. Where a capability already exists at the landing base, add only the missing integration or evidence.

<a id="release"></a>

## 7. M5 • Prove it is a game and a usable tool

**Room A — regression fixture.** Preserve the original Pusher script and exact bytes. Run the gate objective in a separate authored variant. Start from the packaged program, choose a project, complete the objective, observe the feedback, reset and replay. Make a player-facing launch path reuse the same checked start and runtime. Keep editing commands out of that mode. Version any new external launch contract explicitly.

**Room B — independent authoring challenge.** A different person changes the art, IDs, parent transforms, layout, goal and blocked route using only supported tools. Require a new solution, a reproducible failure case and successful recovery from an interrupted save. If this needs a custom branch, compiled room ID or new demo loop, record the missing authoring capability and correct it at the shared boundary.

**Release evidence.**

- Build the [portable package](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/engineering-excellence/ALPHA-PORTABLE.md) on the reviewed tree. Verify the sample asset license and paths, loader and runtime dependencies, writable user location, missing dependency diagnostics, first project creation, shutdown, relaunch and clean removal. Preserve existing first-run policy. Keep signing, installers, valuable-project use and distribution on their own decision rows.
- On the 8 GiB M1 Air, confirm actual 2560 × 1600 drawable and presented extent. Record OS, GPU, MoltenVK, driver, power conditions, storage headroom and background work. Select **30 or 60 fps** with the owner before scoring. The corresponding frame intervals are about 33.33 or 16.67 ms. Establish percentile, missed-present, memory, thermal and duration criteria from controlled observations before optimizing. Exercise cold and warm runs, repeated sessions, sustained play and failure recovery. External or upscaled 4K follows native qualification.
- Repeat the supported workflow on clean Windows and Linux targets and the packaged Mac. Include physical pointer and audio, device-loss/recreation scenarios where supported, Windows path behavior, validation diagnostics and actual display scale. Track platform exceptions individually. A release claim names only the passed targets.
- Review a single decision sheet with source, test matrix, independent reproduction, device evidence, creator outcomes, unresolved risks and previous known-good package. Roll back to the last compatible binary only if the project format permits it. Otherwise keep the original copy and recovery reader.

**Release rule** • Any unexplained deterministic divergence, silent data loss, reproducible corruption or unresolved required physical comparison prevents an acceptance claim in its scope. A missing optional capability stays explicitly unsupported. The owner makes the distribution decision.

<a id="gates"></a>

## 8. Engineering controls throughout the campaign

### Protection for all ten priorities

| Priority | Check at review |
|---|---|
| Cleanliness | Format, strict Clippy, remove stale code and comments, keep unrelated formatting out of behavior changes. |
| Modularity | One owner per invariant and writer per file. Check Cargo edges, feature closure and startup sites. Keep the composition policy private to the slice. |
| Scalability | Vary unrelated population, world extent, history and asset count independently with fixed active work. Count candidate visits, bytes read and allocation events. Explain any growth by actual necessary work. |
| Maintainability | Small changes with baseline test, minimal fix, proof and rollback. Update the register and decision trail at handoff. |
| Speed | Compare the unchanged reference and candidate on the same workload, profile and hardware. Record actual work, warmup, median, p99 and outliers. Require equivalent results before comparing costs. |
| Efficiency | Preserve allocator censuses and existing structural allowances. Measure peak and steady CPU, staging, GPU, disk and callback residency. Test repeated open/play/stop/close and cancellation. |
| Documentation | Link every measured claim to command, numeric exit, source tree, raw evidence and scope. Keep failures and superseded results. |
| Lightweight source | Prove a second consumer before extracting shared machinery. Separate large tests by concern. Delete replaced private paths once the comparison holds, retain independent test oracles. |
| Determinism | Check old save bytes, fingerprints, replay reports, ordered events, portable math and identical inputs across hosts. Compare device output using its pre-existing scoped oracle. |
| Dependency discipline | Run the five-scope census. Investigate any change from the measured base, including build and test features. Keep core external-dependency-free. Seek an owner decision before adding any dependency. |

### Workload scorecard

| Workload | Hold fixed | Vary and record |
|---|---|---|
| Edit and reopen | Edited subtree and active assets | Distant objects, parent depth, shared definitions, journal age. Count lookups, bytes, save and reopen latency. |
| Paired Play and NPC | Tick inputs, local contacts and route | Inactive objects and distant cells, then active density separately. Count candidates, steps, path expansions and allocations. |
| Rendering | Camera and visible content | Offscreen population, alpha coverage, palette and shadow changes. Compare submitted work, CPU/GPU pass tails and actual presents. |
| Streaming and recovery | Traversal and committed state | Cancellation points, queue depth and chunk reuse. Count wasted work, outstanding resources and peak plus steady memory. |
| Creator session | Same task list and clean start | Cold/warm launch, input-to-present, imports, repeated play and close. Track errors, manual help and abandoned steps alongside timing. |

Use the established K-slope grids, allocation windows and residency ladders. Compare equivalent workloads including refused, skipped and canceled work. Keep debug correctness runs separate from release measurements. Preserve raw rows and use the existing percentile method. Where no ratified limit exists, present the measured baseline and proposed budget as separate rows for a decision.

### Focused audits and test layout

- **Unsafe boundaries.** For animation and vertex casts record size, alignment, valid bits, initialization, padding and lifetime proofs. For Vulkan trace handle owners, partial construction, fences and teardown. For SQLite cover pointer ownership, statement lifetime, error propagation and thread rules. For SDL cover callback cancellation and late completion. Test failure paths with existing seams and suitable validation tools. Keep allocator instrumentation process-isolated. Add safe alternatives only after byte and cost comparison. No vulnerability is assumed from an unsafe count.
- **Source structure.** Move large private suites into sibling test modules under their original crate and configuration. Preserve public integration boundaries, binary-specific allocators, crash subprocesses, environment isolation, path-sensitive fixtures and ignored device legs. Compare test names, feature availability, counts and skip reasons before and after. Keep mechanical moves separate. Split production files by independent reasons to change, starting with boundaries touched by this work.
- **CI scope.** Mirror the actual [workflow](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/.github/workflows/engine-ci.yml). Check default, SQLite-only, presentation-only and neither feature. Preserve missing-feature refusals. Exercise Linux, Windows and macOS ARM64 for portable contracts. Inspect gaps in Mac feature coverage and Linux-only compiler/interpreter steps. Extend first where a real cross-host risk exists. Keep software GPU checks and physical runs distinct. Pair any count change with the measured test inventory and rationale.

### Reproduction protocol

Follow [MVP resource limits](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/MVP-PUSHER-INTEGRATION.md#resource-limits) first. Use a clean reviewed worktree, disposable projects, dedicated home-volume Cargo target, two jobs, incremental builds disabled and sequential monitored commands. On the pod check the assigned PVC, cgroup and stop limits. Record pre/during/post resources, abort on threshold or missing valid samples and keep the failure. Mac diagnostic stops and binding product budgets are different quantities.

Proposed local command sequence after the runbook has defined `pusher_run`. Execute each as a separately logged command, stopping on failure. Verify the feature flags at the landing base. The affected and full required CI suites remain additional checks.

```bash
set -euo pipefail
git diff --check
pusher_run cargo fmt --all -- --check
pusher_run cargo clippy --locked --workspace --all-targets -- -D warnings
pusher_run bash scripts/dep-census.sh
pusher_run cargo test --locked -p engine-slice --lib
pusher_run cargo test --locked -p engine-slice --features crash-test-seams,test-support --test cli_corpus --test render_shadows
pusher_run cargo test --locked -p engine-slice --no-default-features --features sqlite,crash-test-seams,test-support --test v2w_f4_bound_lifecycle -- --test-threads=2
pusher_run cargo test --locked -p engine-slice --features crash-test-seams,test-support --test pp_b1_backup
pusher_run cargo test --locked -p engine-core -p engine-animation
pusher_run cargo test --locked -p engine-renderer -p engine-wgslc
```

Also run the `engine-persist` writer contention reproduction and the complete `--app pusher-record` / `pusher-verify` comparison in MVP section 9. Use the existing benchmark protocols for measurements. Label monitor overhead where it affects observations. An ignored test is pending until actually executed. Keep stdout, stderr, command exits and coverage alongside the [evidence manifest](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/engineering-excellence/EVIDENCE-RETENTION.md). Have a second reviewer retrieve the package and reproduce the result on the exact patch.

<a id="first-changes"></a>

## 9. First reviewable changes

| Order | Scope and likely files | Required review outcome |
|---|---|---|
| 01 | Status reconciliation and entry-point inventory in the existing register, readiness page, index and roadmap | One current pointer, preserved history, per-mode ownership, explicit open holds. |
| 02 | Tests only in `app/hub/battery.rs`, `app/service/tests.rs`, `app/play.rs` and CLI corpus as needed | Live, saved and scripted behavior characterized with negative controls. Split by file owner. |
| 03 | `engine-persist/src/sqlite.rs`, `sqlite/meta.rs` and compatibility tests | Extreme timeout refuses safely. Failed commit cannot masquerade as product success. Keep spelling and build-flag work separate. |
| 04 | Extend `pp_b1_backup` and bound-lifecycle cases | Authored Pusher and retained art survive interruption, isolated restore and new-process replay. |
| 05 | Existing device harness and first minimized failing renderer case | Preserve raw evidence. Resolve each graphics failure in its own patch and obtain the corresponding independent verdict. |
| 06 | `player_demo.rs`, shared controls, `app/play.rs`, `app/pusher*.rs`, `app/hub/run.rs` | Split neutral movement, shell mapping and preview defaults into separate changes. Prove old exports and outputs. |
| 07 | Presentation assembly in `engine-slice`, hub plus one demo, then remaining callers | Failure-safe scoped ownership and unchanged options. No changes to simulation in these patches. |
| 08 | Checked scene derivation, viewport and service checks | Visible proxies agree with the actual collision world. Preserve refusal behavior and edit isolation. |
| 09 | Tick input characterization and capture decision | Prove exact consumed inputs can be observed without drift. Present any API or wire trade before implementation. |
| 10 | Editor feedback, cross-process capture and independent creator walkthrough | First reproducible authored bug report. Use observed blockers to order the next improvements. |

Use a dedicated worktree per authorized lane and one writer per file. Coordinate ownership of the CI workflow and count updates. Recheck origin/main and follow the live integration protocol before each landing. Revalidate the final folded tree. Keep PR #363 and any subsequent changes separately reviewable.

Each row can contain several small commits. If a characterization exposes a defect, preserve the failing case and land a focused fix before moving the affected code. Revert a failed structural change independently. Do not repair a mismatch by changing a golden or widening a tolerance.

### Decisions to bring to the owner

- **Before changing external contracts** — choose whether to retain the existing replay scope or add a versioned capture with explicit bounds. Record alternatives if a public observer, schema migration, copy identity policy or breaking behavior is required.
- **Before optimizing** — choose a target cadence and approve measured memory, frame-time, thermal and storage limits on the named hardware. Preserve current correctness tolerances.
- **Before expanding the sample** — approve the proposed gate objective or substitute a real first-game interaction with the same authoring and testing requirements.
- **Before distribution** — decide which machines and project classes are supported. Keep physical acceptance, merge, valuable-data use and public distribution separate.

## 10. M6 • Grow only where the next game needs it

After alpha, use the next authored game to choose among multi-body dynamics and continuous collision, richer animation and materials, navigation and streaming scale, advanced lighting, scripting and new export targets. For the existing WASM interpreter, start with a bounded deterministic command interface, instruction and memory budgets, reproducible traps, save/replay of script state and comparison against the Rust behavior. Keep time, filesystem, device and network access out of authoritative scripts. Follow the existing post-alpha host ruling.

Vehicles, joints, arbitrary meshes, crowds, open worlds, browser deployment, networking, ray tracing and a general-purpose plugin API each need a concrete workload, failure model, budget and owner scope. They are separate product choices. The engine can be ready for a stated game while explicitly refusing workloads it has yet to prove.

### Review crosswalk and source identity

F-01 and F-09 → 1B. F-02 → 1A and 2A–2D. F-03 and F-08 → engineering audits. F-04 and F-05 → M0 and reproduction protocol. F-06 and F-10 → M0, 1C and M5. F-07 → M3–M6.

Planning identities from `git rev-parse HEAD 'HEAD^{tree}'` in each worktree, exit 0. Paths above resolve at the MVP snapshot unless otherwise labeled.

| Worktree | Commit | Tree |
|---|---|---|
| main | `0c7e6c72ac710c649bb766569095e48bc15e4556` | `3f6eca58553ce08f0dcc525ecb95a1d8c948b797` |
| mvp/pusher-integration | `f8212515c6f76725f80887276d2ff1d59fc354c1` | `43f89745cf726b8b050656543c82a39e4cc584fd` |

Read [AGENTS](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/AGENTS.md), the [engineering index](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/engineering-excellence/README.md), [DECISIONS](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/engineering-excellence/DECISIONS.md) and [RULINGS](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/engineering-excellence/RULINGS.md) at the actual starting head. The earlier [development plan](https://github.com/Willpatpost/PostRust/blob/f8212515c6f76725f80887276d2ff1d59fc354c1/docs/engineering-excellence/DEVELOPMENT-PLAN.md) contains historical implementation details. Check newer landings before reopening any item.
