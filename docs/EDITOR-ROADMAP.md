# Desktop editor development roadmap

Proposed on 2026-11-29 from the merged engine at `d2e8fdc`. The owner-ratified product is a desktop game editor. The sequence below turns the existing product direction and the post-merge review (2026-11-29; removed at the 2026-12-07 consolidation, readable at `a4ed3fb`) into deliverables. Milestones and acceptance tests are proposals. [Product plan](engineering-excellence/FUTURE-APP.md) · [Decision D-EE-13](engineering-excellence/DECISIONS.md)

**First internal release target.** Launch PostRust, create a project, select and move an object, save, quit the process, and reopen the project. The object has the same identity and transform. An interruption during a later save leaves the last acknowledged edit recoverable.

## First work and dependencies

| Workstream | First deliverable | What it enables |
|---|---|---|
| Project safety | Fix restore destination ownership and backup source validation. Cover current-directory restores and Unix publication durability in the same workstream. | Use backup and restore on valuable projects once the relevant fixes pass. |
| Editor and project model | Add an app entry point in engine-slice, a minimal hub, and one versioned project with an editable object. Assign one contributor ownership of the authored project contract. | Build the first authoring session with disposable projects immediately. |
| Presentation and content | Prepare a small reference room. Fix resize recovery, then player presentation. Schedule the device checks against the actual editor build. | Exercise selection, play mode, import, and packaging against the same scene. |

**First three proposed PRs**

1. **Exclusive restore destinations.** Add the case-insensitive alias regression, preserve both payloads on a valid restore, and test failure to claim the second file.
2. **Read-only backup source validation.** Exercise an unrelated database and a missing source alongside the existing valid backup fixture.
3. **Hub with New and Open.** Build a disposable project, exit the app, and recover it on the next launch. This can develop alongside the first two PRs.

**Coverage at `79ffeb1`.** PR #75 landed exclusive restore claims, read-only backup
source validation, bare-name recovery, and Unix parent-directory sync. The terminal
scaffold exercises a durable project round trip. PR #82 added direct restore payload
and alias refusal evidence. PR 3 adds the desktop New/Open path for disposable projects.
See the acceptance checklist and work plan (WORKLOG-SOL, removed at the 2026-12-07 consolidation — readable at `a4ed3fb`)
for the remaining safety witnesses and M1 work.

A solo developer can land the first two fixes, then alternate editor features with the fixes needed at each milestone. Multiple contributors can work the three streams concurrently. Integrate around demonstrations on one revision. Measure any test-count changes before updating the existing CI pins.

## M1 — Project hub and project contract

Run `cargo run -p engine-slice -- --app` to launch the desktop hub. Choose New with
a folder that does not yet exist, or Open with an existing project folder. Close
Project returns to the hub. Quit closes the active project and exits. Test with
disposable projects while the valuable-data release gate remains open.

The terminal scaffold creates a bound SQLite campaign with a starter crate.
Each move saves a versioned authored scene revision. Reopen the project in a
separate process to recover the crate's ID and translation. Run from the
workspace root.

```sh
cargo run -p engine-slice -- --app new "./Test Project"
cargo run -p engine-slice -- --app move "./Test Project" 1 3.5 0 -2
cargo run -p engine-slice -- --app open "./Test Project"
```

Grow an app module and an `--app` entry point inside engine-slice. Provide New, Open, Recent Projects, Settings, Guides, and Quit. Store preferences separately from project data. Use a campaign root for project identity and locking. Support one project per editor instance.

Define what is authored, what belongs to a running simulation, and what is a local preference. The existing recovery API returns a `Spine<NpcWorld>`, a `RegionDirector`, and a session crossing. The editor also needs stable object IDs, transforms, asset references, and a versioned representation of edits. Work out how one authored object saves and recovers before committing several UI panels to that format. [Session recovery — `recover_at`](../crates/engine-slice/src/crossing/session/recovery.rs#L32)

**Exit demonstration.** Create two projects, close and reopen each, and open them in separate processes. A second writer to one project receives a useful refusal. A missing recent project leaves the hub usable. Headless simulation still builds and runs.

## M2 — Viewport and first durable scene edit

> **Status (2026-11-30 overnight):** the CPU half is LANDED — stage A the editor-room
> viewport (PR #89), stage B the shell input extensions (PR #91), stage C the
> interactive durable edit (selection, ground-plane gizmo drag with cancellation,
> dirty indicator, hub save through `Project::move_object`; this PR). The exit
> demonstration's restart leg passes headlessly and through the real CLI; the
> save-interruption leg is the existing persist recovery batteries' own ground. The
> remaining legs are the owner's rig session: the physical focus-loss/beyond-viewport
> demonstrations and the resize/minimize/restore Windows GPU walkthrough.

Use a built-in mesh in a small room. Add selection, a translation gizmo, drag cancellation, and a dirty indicator. Translate the authored scene into the renderer’s existing scene submission model. Extend shell input where the hub and gizmo need absolute pointer position, text entry, focus ownership, and cancellation. Exercise focus loss and dragging beyond the viewport. [Shell input](../crates/engine-shell/src/input.rs#L37) · [Renderer scene model](../crates/engine-renderer/src/scene_description.rs#L544)

**Exit demonstration.** Move the crate, save, exit the process, and verify the ID and transform after reopen. Interrupt a later save at a known persistence boundary and recover the last acknowledged state. Resize, minimize, and restore on the Windows GPU, then continue editing. This is the first internal distribution candidate.

## M3 — Inspector, outliner, and undo

Add an outliner and numeric transform fields. Route numeric edits and gizmo drags through the same operation. A completed drag creates one undo entry. A cancelled drag creates none. Define when a new edit clears redo history and decide whether undo history survives restart before advertising project-level undo.

**Exit demonstration.** Drag the crate, change its transform numerically, undo twice, redo twice, save, and reopen. Invalid numeric input gives the author a correction path and leaves the viewport usable. Land the pitch-limit fix before exposing player configuration in the inspector.

## M4 — Play, pause, step, and stop

Start a runtime instance from the authored scene, using the existing player or encounter scenario. Keep runtime changes isolated from authored data. Add pause, single-tick step, stop, and a readout of tick and player state. Fix translation interpolation before assessing movement feel. Test monotonic presentation across exact and fractional boundaries while preserving authoritative traces.

**Exit demonstration.** Edit the room, play, pause, advance exactly one tick, and stop. The authored room returns with its original state. Replay the same supported scripted input twice and compare fingerprints. Use that fixture for the first shareable deterministic bug report.

## M5 — First imported asset and installable alpha

Document a small glTF subset, beginning with a static mesh and material. Give assets stable project references. Report unsupported input and missing assets clearly. A failed reimport preserves the last working asset. Package the editor with the assets its sample project requires.

**Exit demonstration.** On a clean Windows machine, install, create a project, import a mesh, place it, play, save, restart, and reopen. Repeat with a missing asset and a failed reimport. Validate both Vulkan semaphore replacement failure branches before distributing the alpha. Use the sample project as the first-run guide.

## Release decisions

| Decision point | Evidence needed |
|---|---|
| Use backup or restore on valuable data | Aliased paths refuse safely, rejected backups preserve the source, and ordinary recovery opens a restored pair. The reproduced backup source-path alias (WORKLOG-SOL's PR-2 stop-and-record, removed at the 2026-12-07 consolidation — readable at `a4ed3fb`) is **source/test-closed**: the read-only source/chain validation runs before the journal lock (`backup.rs:857-874`) and `pp_b1_backup.rs:423-480` carries the regression (C0 baseline executed it in `pp_b1_backup` at 17/0/1). Exact-HEAD execution and the owner's valuable-data decision are still required; power-loss durability remains a separate evidence class. |
| Expose restore in the product | Bare filenames, existing destinations, and a second-destination failure all produce the expected filesystem state. |
| Claim Unix power-loss durability | The publication protocol covers the new backup directory’s parent, including failure at the final sync. |
| Offer project exchange or “import as copy” | Specify how the imported project gets its identity and prove the original and copy can evolve independently. The current bound restore accepts only the original logical root. [Restore contract — `restore_backup`](../crates/engine-slice/src/backup.rs#L1407) (bound-root authorization at [`#L1420-L1434`](../crates/engine-slice/src/backup.rs#L1420-L1434)) |
| Hand viewport builds to testers | Both existing interactive demo callers survive an out-of-date present. The editor continues after resize, minimize, and restore on the physical GPU. |
| Distribute the alpha | The clean-machine authoring walkthrough passes, headless deterministic checks pass, and renderer teardown handles failed replacement cleanly. |

## Reference content, measurements, and later work

Use one room, one movable crate, a player spawn, and one interaction. Procedural geometry is sufficient for M2. At M5, replace the crate mesh with an imported asset and repeat the same authoring session. Content production can proceed alongside editor implementation.

For each milestone, keep a short user walkthrough, an automated regression at the changed boundary, and a repeatable measurement on the reference project. Track launch-to-hub time, project-open time, save latency, viewport frame-time percentiles, and memory across repeated open/play/stop/close cycles. Record revision, build mode, hardware, and scene size. Set budgets from the first repeatable baseline. Use the existing hardware inventory to group relevant checks into one rig session. [Device test inventory](engineering-excellence/IDEA-BOARD.md)

| Later investment | Start condition |
|---|---|
| Deterministic debugging | After M4, capture a project revision, inputs, and tick fingerprints that let a second developer reproduce a reported result. Add timeline scrubbing after that handoff works. |
| Scripting | Express the reference interaction in Rust. Derive the behavior contract from it, then add the planned Rhai and WASM hosts as author needs and replay coverage justify them. |
| Owned physics | Use the existing collision and character controller in the first project. Start rigid-body dynamics with a concrete scene requirement and cross-platform deterministic fixture. |
| Crate extraction and dependency reduction | Extract engine-app when product and workbench builds show measurable friction. Schedule dependency replacements as isolated changes with their own measurements. |
| Platform distribution | Validate the internal Windows package and clean-machine installer first. Follow the recorded Linux AppImage and macOS graphics investigation with platform-specific evidence. |
| First-run sample-project bootstrap | The owner's 2026-12-02 location-binding ruling (OWNER-RATIFIED, queued post-alpha): the editor authors the sample project at the installed path on first run, replacing the assemble-at-assembly recipe. Start when the alpha's distribute gate is behind us. [The ruling record](engineering-excellence/ALPHA-PORTABLE.md) |

The [scripting, dependency, and physics plan](engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md) records the longer-term direction. The next planning checkpoint is the M2 restart demonstration, when the team can estimate later work from a real editing session.
