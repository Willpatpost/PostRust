# Desktop editor development roadmap

PostRust opens to a desktop project hub. The reference workflow is implemented through importing a static mesh, editing its translation, playing the room, saving, and reopening the project. The first distribution decision still depends on a clean Windows walkthrough and physical GPU recovery evidence. Using the editor for valuable projects has a separate data-safety gate. This assessment covers commit `2732a70`, source tree `cff7385`, on 2026-12-07. [Release checklist](engineering-excellence/R3-RIG-LEG-PREP.md) · [Remaining audit items](engineering-excellence/REMAINING-AUDIT-ITEMS-2026-12-07.md)

Use the [development plan](engineering-excellence/DEVELOPMENT-PLAN.md) for implementation order, tests and handoffs. The [program register](engineering-excellence/PROGRAM-REGISTER.md) owns assignments and the [rulings log](engineering-excellence/RULINGS.md) owns decisions. The original November 29 proposal is preserved at [the preceding revision](https://github.com/Willpatpost/PostRust/blob/2732a70/docs/EDITOR-ROADMAP.md).

## M1 — Project hub and project contract

The desktop hub offers New, Open, Recent Projects, Settings, Guides and Quit. Close Project returns to the hub. Preferences live outside the campaign. A project binds to its location and allows one active writer. The service reads the versioned authored scene separately from runtime state. The v2 document orders objects by stable ID and stores the next ID and asset references. The reference editor still presents the starter crate. Structural editing of multiple objects is the next document milestone. [Hub](../crates/engine-slice/src/app/hub.rs) · [Project service](../crates/engine-slice/src/app/service.rs) · [Document contract](engineering-excellence/designs/R2-D0-scene-document-contract.md)

Run `cargo run -p engine-slice -- --app` for the graphical hub. For a disposable project, these separate processes exercise the same project boundary.

```sh
cargo run -p engine-slice -- --app new "./Test Project"
cargo run -p engine-slice -- --app move "./Test Project" 1 3.5 0 -2
cargo run -p engine-slice -- --app open "./Test Project"
```

The CLI regression also covers independent projects, refusal of a competing writer, and restoration of the authored translation. The hub battery covers reopening a recent project and removing a missing entry. [CLI lifecycle test](../crates/engine-slice/tests/cli_corpus.rs#L565) · [Recent-project test](../crates/engine-slice/src/app/hub/battery.rs#L119)

## M2 — Viewport and durable translation

The reference room uses the renderer's lit scene path. Selection, ground-plane drag, cancellation, focus ownership, a dirty indicator and explicit Save are implemented. The editor battery compares reopened scene bytes with the CLI path. The physical walkthrough still needs focus loss during drag, motion beyond the viewport, resize, minimize, restore, and continued editing. FA-18 also records an input-order bug when a press and release arrive in one poll. Check it before widening viewport editing. [Edit state machine](../crates/engine-slice/src/app/edit.rs) · [Save/reopen test](../crates/engine-slice/src/app/hub/battery.rs#L315) · [Input grouping evidence](engineering-excellence/FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md)

## M3 — Inspector, outliner and undo

The outliner selects the reference object. Numeric translation and a completed gizmo drag feed reversible edits. Cancellation discards a draft, invalid text stays editable, and a fresh edit clears redo. The hub battery exercises drag, numeric edit, two undos, two redos, save and reopen. Player configuration validation already refuses a vertical or greater pitch limit. Generalized transforms, multi-selection and hierarchy authoring remain future work. [Inspector](../crates/engine-slice/src/app/inspector.rs) · [M3 acceptance test](../crates/engine-slice/src/app/hub/battery.rs#L460) · [Pitch validation](../crates/engine-core/src/player.rs#L3603)

M4 extended undo across restart by recovering bounded history from committed scene transitions. An inverse edit can become another durable revision. The in-session redo cursor is transient. Repeated unchanged document saves can exhaust the bounded history walk (FA-24). [Undo decision](engineering-excellence/DECISION-M4-journal-as-undo.md) · [Restart test](../crates/engine-slice/src/app/hub/battery.rs#L1499)

## M4 — Play, pause, step and stop

Play derives a player instance from the authored reference room. The editor can pause, advance one fixed tick, display tick and player state, and stop with the authored room intact. Presentation interpolates the camera and body independently of authoritative stepping. The replay fixture checks identical supported inputs through restart and detects changed inputs or state. Capturing an arbitrary user's project revision and inputs for another developer, timeline scrubbing, and the turned-movement portability work remain open. [Play session](../crates/engine-slice/src/app/play.rs) · [Hub acceptance test](../crates/engine-slice/src/app/hub/battery.rs#L941) · [Replay fixture](../crates/engine-slice/tests/replay_fixture.rs)

## M5 — Static mesh import and portable alpha

The importer accepts a bounded static glTF subset. The sample GLB, content-addressed asset files, reference placement, missing-asset fallback and failed-reimport path exist. The hub tests repeat the editing session against the imported mesh. Linux and macOS have portable assembly instructions, including a bundled Vulkan stack on macOS. The Windows candidate is a portable directory containing the editor, guide, sample mesh and runtime DLL. First-run creation of a bound sample project at the installed location is queued after alpha. [Import battery](../crates/engine-slice/src/app/hub/battery.rs#L2023) · [Sample](../sample/FIRST-RUN.txt) · [Platform recipes](engineering-excellence/ALPHA-PORTABLE.md)

**Release decision.** On the exact candidate, run the headless replay and sample checks, author on a clean Windows machine, save and reopen the imported mesh, exercise missing and failed reimport, and observe both acquire- and present-semaphore replacement on the physical GPU. Supply per-branch observations, retry and teardown results, and validation counts. The owner decides distribution from that evidence. Installer tooling and first-run bootstrap follow their recorded gates. [Device protocol](engineering-excellence/R3-RIG-LEG-PREP.md)

## Other release decisions

| Decision | Evidence required |
|---|---|
| Trust valuable projects | PRs #75 and #82 established exclusive restore claims, read-only backup-source validation and tests for aliases/payloads. Complete the current admission, interrupted asset publication, asset-inclusive backup, native path binding and manifest-limit work. Restore after removing access to the original and reopen the last acknowledged edit. The owner makes the valuable-data decision. |
| Expose restore through the editor | Exercise bare filenames, path aliases, pre-existing destinations, second-claim failure and real Windows public APIs. Verify resulting files and the next ordinary open. For Unix power-loss claims, cover the new backup directory's parent and failure of the final directory sync. |
| Exchange projects or import as copy | Bound restore targets the original logical root. A separate copy operation needs an identity policy, independent write histories and evidence that failure preserves the source. |
| Hand viewport builds to testers | Exercise out-of-date presentation in existing demo callers and the editor, including the M2 physical interaction sequence. Record observed continuation on the target driver. |
| Establish editor performance budgets | Measure cold launch to usable hub, open, save, input to present, CPU/GPU frame percentiles, peak and steady residency over repeated open/play/stop/close. Record scene, hardware, build, revision, and cold/warm conditions. Use the W11 and CD-18 protocols. |

[Backup implementation](../crates/engine-slice/src/backup.rs) · [Backup tests](../crates/engine-slice/tests/pp_b1_backup.rs) · [Workload portfolio](dec2consolidated.md)

## Evidence and next checkpoint

At source tree `cff7385`, `cargo test --locked -p engine-slice --no-default-features --features sqlite --test cli_corpus app_creates_and_reopens_a_project_in_separate_processes -- --exact` passed (1 test, exit 0). The same configuration with `--test replay_fixture` passed (4 tests, exit 0). Source witnesses above can be located with `rg -n 'fn (the_m[234]|the_import_action|a_failed_reimport|a_missing_asset|hub_reopens_recents)' crates/engine-slice/src/app/hub/battery.rs` (exit 0). These tests establish the corresponding CPU and process behavior. Physical qualification has its own checklist.

The next product checkpoint is the integrated data-safety demonstration on a project with imported art. The gameplay fixture is **push the crate**. Its Rust-native behavior drives skinning and owned physics. The house WASM interpreter has its own development lane and joins the behavior seam after alpha. The shader compiler follows ash removal and the DE-4 device gate. The development plan also covers deterministic debugging, broader editor tools, project exchange, and platform distribution. [Program register](engineering-excellence/PROGRAM-REGISTER.md) · [Dependency end-state ruling](engineering-excellence/FUTURE-DEPS-AT-SCALE.md)
