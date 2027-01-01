# Desktop editor development roadmap

> [Current product status](engineering-excellence/PROGRAM-REGISTER.md#product-status) · [Approved development plan](PostRust-architecture-and-product-plan.md)

[Engine readiness](engineering-excellence/ENGINE-READINESS.md) tracks what reaches Edit and Play. Next, align mesh placement, collision authoring, movement and replay before expanding the showcase.

PostRust opens to a desktop project hub. The reference workflow is implemented through importing a static mesh, editing its translation, playing the room, saving, and reopening the project. The first distribution decision still depends on a clean Windows walkthrough and physical GPU recovery evidence. Using the editor for valuable projects has a separate data-safety gate. This assessment covers commit `2732a70`, source tree `cff7385`, on 2026-12-07. [Release checklist](engineering-excellence/ALPHA-PORTABLE.md#windows-and-gpu-checklist) · [Remaining audit items](engineering-excellence/PROGRAM-REGISTER.md#audit-inventory)

Use the [development plan](engineering-excellence/DEVELOPMENT-PLAN.md) for implementation order, tests and handoffs. The [program register](engineering-excellence/PROGRAM-REGISTER.md) owns assignments and the [rulings log](engineering-excellence/RULINGS.md) owns decisions. The original November 29 proposal is preserved at [the preceding revision](https://github.com/Willpatpost/PostRust/blob/2732a70/docs/EDITOR-ROADMAP.md).

The first five milestones describe the December 7 baseline. For later work,
see [layout and keyboard operation](#layout-and-keyboard-operation),
[desktop verification](#desktop-verification) and the
[preview budget](engineering-excellence/DECISIONS.md#editor-preview-budget).

## M1 — Project hub and project contract

The desktop hub offers New, Open, Recent Projects, Settings, Guides and Quit. Close Project returns to the hub. Preferences live outside the campaign. A project binds to its location and allows one active writer. The service reads the versioned authored scene separately from runtime state. The v2 document orders objects by stable ID and stores the next ID and asset references. The reference editor still presents the starter crate. Structural editing of multiple objects is the next document milestone. [Hub](../crates/engine-slice/src/app/hub.rs) · [Project service](../crates/engine-slice/src/app/service.rs) · [Document contract](engineering-excellence/DECISIONS.md#r2-scene-document)

**Current status (2026-12-23; the explicit 2026-12-07 baseline above is unchanged):** shared definitions/instances landed in #221 at `b2bbca8000bb47117e51820dbbef200e57f7d38e`, parent/hierarchy in #248 at `9a2e820d3180a5f4d105e9a6efffe23ade006867`, and create/duplicate/delete in #283 at `c72b1fd18d8ee5a9de8c4687da85eaea70c2e267`. The general shared-art inspector and simultaneous multi-selection remain **absent**; sequential draft stashing is not multi-selection. Source base/head `5b3bdc9891aca0fc48b9470e9934944bce99ed73`, tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`; evidence `/home/coder/orchestration/campaign/evidence/docs-truth/CLAIMS.md` and `editor-source-initial.log` (exit 0).

Run `cargo run -p engine-slice -- --app` for the graphical hub. For a disposable project, these separate processes exercise the same project boundary.

```sh
cargo run -p engine-slice -- --app new "./Test Project"
cargo run -p engine-slice -- --app move "./Test Project" 1 3.5 0 -2
cargo run -p engine-slice -- --app open "./Test Project"
```

The CLI regression also covers independent projects, refusal of a competing writer, and restoration of the authored translation. The hub battery covers reopening a recent project and removing a missing entry. [CLI lifecycle test](../crates/engine-slice/tests/cli_corpus.rs#L565) · [Recent-project test](../crates/engine-slice/src/app/hub/battery.rs#L119)

## M2 — Viewport and durable translation

The reference room uses the renderer's lit scene path. Selection, ground-plane drag, cancellation, focus ownership, a dirty indicator and explicit Save are implemented. The editor battery compares reopened scene bytes with the CLI path. The physical walkthrough still needs focus loss during drag, motion beyond the viewport, resize, minimize, restore, and continued editing. FA-18 also records an input-order bug when a press and release arrive in one poll. Check it before widening viewport editing. [Edit state machine](../crates/engine-slice/src/app/edit.rs) · [Save/reopen test](../crates/engine-slice/src/app/hub/battery.rs#L315) · [Input grouping evidence](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md)

## M3 — Inspector, outliner and undo

The outliner selects the reference object. Numeric translation and a completed gizmo drag feed reversible edits. Cancellation discards a draft, invalid text stays editable, and a fresh edit clears redo. The hub battery exercises drag, numeric edit, two undos, two redos, save and reopen. Player configuration validation already refuses a vertical or greater pitch limit. Generalized transforms landed at §8 Phase 2 (the GIZMO-2 gizmos: the working-triple machine, the W/E/R forms with axis/plane/ring/scale constraints, the snapping battery, and the world/local frames with the fail-closed ancestor boundary — DECISIONS `#gizmo2-phase-2`); multi-selection remains future work, and the TRS composition through rotated/scaled ancestors is escalated. [Inspector](../crates/engine-slice/src/app/inspector.rs) · [M3 acceptance test](../crates/engine-slice/src/app/hub/battery.rs#L460) · [Pitch validation](../crates/engine-core/src/player.rs#L396)

M4 extended undo across restart by recovering bounded history from committed scene transitions. An inverse edit can become another durable revision. The in-session redo cursor is transient. Repeated unchanged document saves can exhaust the bounded history walk (FA-24). [Undo decision](engineering-excellence/DECISIONS.md#m4-journal-undo) · [Restart test](../crates/engine-slice/src/app/hub/battery.rs#L1499)

## M4 — Play, pause, step and stop

Play derives a player instance from the authored reference room. The editor can pause, advance one fixed tick, display tick and player state, and stop with the authored room intact. Presentation interpolates the camera and body independently of authoritative stepping. The replay fixture checks identical supported inputs through restart and detects changed inputs or state. Capturing an arbitrary user's project revision and inputs for another developer, timeline scrubbing, and the turned-movement portability work remain open. [Play session](../crates/engine-slice/src/app/play.rs) · [Hub acceptance test](../crates/engine-slice/src/app/hub/battery.rs#L941) · [Replay fixture](../crates/engine-slice/tests/replay_fixture.rs)

**Current status (2026-12-23; the explicit 2026-12-07 baseline above is unchanged):** the canonical replay-record/verify CLI landed in #274 at `dbcca4dec1b9c6dc313685d97a1e703c52662a2e`; the terminal timeline/workflow strip landed in #330 at `46aa22e7e56f9ff56bbc773882c113ce3192e470` and #341 at `9a36ce5c22b8cabf7fd8300de197a7e33a2e19dd`. Arbitrary-user-project capture remains a distinct open gap; live editor-hub scrub UI remains absent and owner-gated. Do not rebuild the terminal strip or mark the whole deterministic-debugging concern complete. Source base/head `5b3bdc9891aca0fc48b9470e9934944bce99ed73`, tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`; evidence `/home/coder/orchestration/campaign/evidence/docs-truth/CLAIMS.md`, `replay-source-initial.log` (exit 0), and `app-live-replay-search-initial.log` (expected no-match exit 1).

## M5 — Static mesh import and portable alpha

The importer accepts a bounded static glTF subset. The sample GLB, content-addressed asset files, reference placement, missing-asset fallback and failed-reimport path exist. The hub tests repeat the editing session against the imported mesh. Linux and macOS have portable assembly instructions, including a bundled Vulkan stack on macOS. The Windows candidate is a portable directory containing the editor, guide, sample mesh and runtime DLL. First-run creation of a bound sample project at the installed location is queued after alpha. [Import battery](../crates/engine-slice/src/app/hub/battery.rs#L2023) · [Sample](../sample/FIRST-RUN.txt) · [Platform recipes](engineering-excellence/ALPHA-PORTABLE.md)

**Release decision.** On the exact candidate, run the headless replay and sample checks, author on a clean Windows machine, save and reopen the imported mesh, exercise missing and failed reimport, and observe both acquire- and present-semaphore replacement on the physical GPU. Supply per-branch observations, retry and teardown results, and validation counts. The owner decides distribution from that evidence. Installer tooling and first-run bootstrap follow their recorded gates. [Device protocol](engineering-excellence/ALPHA-PORTABLE.md#windows-and-gpu-checklist)

## Other release decisions

| Decision | Evidence required |
|---|---|
| Trust valuable projects | PRs #75 and #82 established exclusive restore claims, read-only backup-source validation and tests for aliases/payloads. Complete the current admission, interrupted asset publication, asset-inclusive backup, native path binding and manifest-limit work. Restore after removing access to the original and reopen the last acknowledged edit. The owner makes the valuable-data decision. |
| Expose restore through the editor | Exercise bare filenames, path aliases, pre-existing destinations, second-claim failure and real Windows public APIs. Verify resulting files and the next ordinary open. For Unix power-loss claims, cover the new backup directory's parent and failure of the final directory sync. |
| Exchange projects or import as copy | Bound restore targets the original logical root. A separate copy operation needs an identity policy, independent write histories and evidence that failure preserves the source. |
| Hand viewport builds to testers | Exercise out-of-date presentation in existing demo callers and the editor, including the M2 physical interaction sequence. Record observed continuation on the target driver. |
| Establish editor performance budgets | Measure cold launch to usable hub, open, save, input to present, CPU/GPU frame percentiles, peak and steady residency over repeated open/play/stop/close. Record scene, hardware, build, revision, and cold/warm conditions. Use the W11 and CD-18 protocols. |

[Backup implementation](../crates/engine-slice/src/backup.rs) · [Backup tests](../crates/engine-slice/tests/pp_b1_backup.rs) · [Workload portfolio](engineering-excellence/PROGRAM-REGISTER.md#december-campaign-and-workloads)

## Evidence and next checkpoint

At source tree `cff7385`, `cargo test --locked -p engine-slice --no-default-features --features sqlite --test cli_corpus app_creates_and_reopens_a_project_in_separate_processes -- --exact` passed (1 test, exit 0). The same configuration with `--test replay_fixture` passed (4 tests, exit 0). Source witnesses above can be located with `rg -n 'fn (the_m[234]|the_import_action|a_failed_reimport|a_missing_asset|hub_reopens_recents)' crates/engine-slice/src/app/hub/battery.rs` (exit 0). These tests establish the corresponding CPU and process behavior. Physical qualification has its own checklist.

The next product checkpoint is the integrated data-safety demonstration on a project with imported art. The gameplay fixture is **push the crate**. Its Rust-native behavior drives skinning and owned physics. The house WASM interpreter has its own development lane and joins the behavior seam after alpha. The shader compiler follows ash removal and the DE-4 device gate. The development plan also covers deterministic debugging, broader editor tools, project exchange, and platform distribution. [Program register](engineering-excellence/PROGRAM-REGISTER.md) · [Dependency end-state ruling](engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings)

## Layout and keyboard operation

The design targets below precede the [implementation results](#implementation-and-verification-record).
Use the [Windows DPI review](#loading-platform-and-windows-dpi) for the display scales tested on hardware.

### Proposed look and behavior

Give the editor a quiet dark frame with a clear project name, a compact action bar, and a viewport with room to work. Use mint to show keyboard focus, selection, and a primary action. Use a text label alongside color for unsaved changes, paused play, and errors. Give fields and interactive sheets stable backgrounds. Let world lighting and materials show through the viewport.

| Element | Proposed treatment |
| --- | --- |
| Project header | Lead with the project name as the title. Put save state beside it. Show the path and imported mesh identity as details with their own measured space. |
| Actions | Give Save, Import, and Play consistent positions and sizes. Reserve space for keyboard hints within each button. On compact widths, give secondary actions a second row or an explicit menu with visible labels. |
| Outliner | Use one selected-row marker and keep names and stable IDs in their own columns. Plan the container so the Wave 1a owner can supply more rows without changing the geometry contract. |
| Inspector | Give the heading its own row. Use labeled X, Y, and Z fields, a distinct editing outline, and a concise empty state. Put undo information in a separate slot or the shared status area. |
| Import and project forms | Use an opaque surface with a clear title, a dedicated path field, adjacent Browse action, and a predictable confirmation row. Keep error feedback beside the field and inside the form. |
| Play HUD | Keep the current phase, tick, and essential controls together. Align player values in a second region. Give long control hints their own rows and keep Stop stable across Running and Paused. |

One wide layout to prototype with the current atlas:

```text
┌─────────────────────────────────────────────────────────────┐
│ Projects   Workshop   Unsaved          Import   Save   Play │
├────────────┬───────────────────────────────┬────────────────┤
│ Outliner   │                               │ Inspector      │
│ 1  Crate   │          Scene viewport       │ Position       │
│            │                               │ X   0          │
│            │                               │ Y   0          │
│            │                               │ Z   0          │
├────────────┴───────────────────────────────┴────────────────┤
│ Status and contextual feedback                              │
└─────────────────────────────────────────────────────────────┘
```

Start with an 8-unit spacing rhythm, a graphite panel, a pale text color, and a distinct field inset. Candidate colors are canvas `#12161D`, panel `#1B212A`, text `#E8EDF2`, muted text `#AEBBC9`, focus `#74E5CE`, and error `#FFB5A8`. Treat these as display-referred sRGB colors under the existing overlay contract. Check actual composited colors against bright and dark rooms. Use internal acceptance targets of 4.5:1 for ordinary text and 3:1 for essential focus outlines against their adjacent surface. Use shape and a visible label as well as color to convey state. [Color and sampling decision](engineering-excellence/DECISIONS.md#g5-color-and-sampling)

### Verification and handoff

| Evidence | Acceptance |
| --- | --- |
| CPU geometry and text | No unexpected intersections between active controls or between labels and shortcuts. Text, caret, and focus geometry stay inside their parent regions. Include launch, wide, narrow, short, zero-size, and asymmetric logical-to-drawable fixtures. Keep independent coordinate witnesses alongside generic bounds checks. |
| Pointer and key behavior | Visible action centers resolve to the expected action. Common edges belong to one action at most. Overlays and modals suppress underlying targets. Resize while editing, focus loss during drag, release over chrome, ordered focus and click, native Browse and Cancel, and paused single-step all preserve their contracts. |
| Human walkthrough | Compare before and after at the same extent with the reference crate and an imported ramp or stair mesh. Capture selected and empty Inspector, long and non-ASCII paths, failed import, unsaved state, and running and paused HUD. Test Windows at 100%, 125%, 150%, and 200% where available. Repeat compact and standard views on Linux and macOS before making cross-platform layout claims. |
| Project and replay | Equivalent authoring actions produce the same saved state and replay fingerprints. A layout-only interaction leaves project data unchanged. Include open, edit, undo, redo, save, close, and reopen. |
| Rendering and cost | Keep the existing glyph-atlas resource, reuse, and RGBA oracle. Measure layout time, emitted vertices, and warmed allocation behavior on the same representative screens if the rendering or layout cost changes. Bound work by visible UI and displayed text. Record developer-host and device evidence with their actual configurations. |

The Windows starting tree above passed these tests. Each command exited 0. The app library run passed 233 tests with 3 ignored, the replay and sample test binaries passed 4 and 6 tests respectively, and input dispatch passed 18.

```text
cargo test --locked -p engine-slice --lib app::
cargo test --locked -p engine-slice --test sample_alpha --test replay_fixture
cargo test --locked -p engine-shell --test input_dispatch
```

For each implementation landing, also run formatting and workspace Clippy as separate commands. Retain existing test invariants. When an intentional editor change moves a draw-count pin, record the measured count and why it moved. If the atlas path changes, run the existing Linux offscreen atlas check with the renderer owner's environment, then capture the editor-specific comparison separately. Carry the exact command, exit status, tree SHA, window size, and display scale with the evidence. [CI atlas check](../.github/workflows/engine-ci.yml)

Start with a single small patch that proves and repairs the default-size Inspector, Close Project, and Step/Stop collisions. That gives the responsive redesign a regression fence and delivers a visible improvement before the typography review.

### Implementation and verification record

The editor uses a compact top action bar and separate status, Outliner, and Inspector regions. On short or narrow windows, the two panels stack on the right. Drawing and pointer targeting use the same logical and drawable geometry. Input and world edits route in SDL event order, so a resize or modal transition affects the following event, and a world drag can release over chrome. Tab and Shift+Tab move a visible focus target. Enter activates it, and a paused Play session releases the mouse. Right-click pauses during mouse-look.

The Windows walkthrough covered launch size, a shortened client of about 780 × 317, and maximized on a 2,560 px-wide display. Keyboard focus opened the project form. Editing X to 0.75 showed the unsaved state and saving cleared it. A refused non-ASCII import stayed editable after native picker cancellation. The loading ramp reopened with X=0.75 and mesh identity prefix `b0ed22b7beb0095f`. In the mouse-only Play walkthrough, right-click paused, Step advanced from tick 326 to 327, and Stop returned to the same editor project. The resize-plus-click and release-over-chrome tests also exercise the event-order contract.

The editor retains Basic Legacy at runtime after reviewing the original 95-glyph candidate at 1×, 2×, and 3×. Its heavier 1× strokes held up better in dense fields and status text. The candidate's larger sizes showed clearer counters. The specimen regenerated byte-for-byte and gives the renderer and typography owners a concrete comparison for a later face decision. [Bitmap type study](../examples/editor-bitmap-type/README.md)

On Windows, these commands exited 0 on the pre-record working tree `d5111520178dd4039c3ec86b8345d95bff2dc3e3` — a scratch tree not resolvable in this repository's history, so that run is not head-verifiable. The head-verifiable reproduction is the in-tree battery below, re-run on branch head `89bcde5` (composed with the schema ladder's step 2, PR #242): the editor library passes 264 tests with 3 ignored, the sample, replay, and CLI suites pass 6, 4, and 29 tests, shell input passes 18 tests, and the CPU atlas suite passes 3 tests.

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p engine-slice --lib app:: -- --nocapture
cargo test --locked -p engine-slice --test sample_alpha --test replay_fixture --test cli_corpus
cargo test --locked -p engine-shell --test input_dispatch
cargo test --locked -p engine-renderer --lib glyph_atlas
cargo build --locked -p engine-slice
```

The editor library run measured 256 warm CPU overlay builds per row in the Windows debug build. Every row retained its vertex capacity. The allocations column counts host allocations per build. Times cover CPU view construction, with the test harness and allocator counter active.

The in-tree battery `editor_layout_reuses_the_warmed_overlay_buffer` reproduces the deterministic columns on the delivered head (`cargo test --locked -p engine-slice --lib editor_layout_reuses_the_warmed_overlay_buffer -- --nocapture`, exit 0 at `89bcde5` on Linux): the Home, Editor, Editor 560 × 320, and Paused vertex counts are byte-equal to the table, and the allocation totals divide by the 256 samples to the per-build column (1,280/256 = 5, 1,792/256 = 7, 512/256 = 2). The Import-error row is the exception: its vertex count rides the wrapped native error text, which the OS supplies — the Windows walkthrough row (1,596) reflects the Windows message, while the battery's plain missing-path fixture measures 1,494 on Linux. Timing columns stay the Windows walkthrough's; medians and p99 are host- and build-dependent.

| View and client size | Vertices | Median µs | P99 µs | Allocations |
| --- | ---: | ---: | ---: | ---: |
| Home, 780 × 460 | 726 | 26.0 | 71.2 | 0 |
| Editor, 780 × 460 | 1,518 | 69.2 | 160.2 | 5 |
| Editor, 560 × 320 | 1,188 | 58.4 | 82.8 | 7 |
| Import error, 780 × 460 | 1,596 | 63.6 | 160.3 | 2 |
| Paused play, 780 × 460 | 1,128 | 47.2 | 62.2 | 0 |

The live review covers Windows. Logical-to-drawable scaling also has synthetic tests. Native DPI and typography comparisons on Linux and macOS belong to the cross-platform verification matrix above.

The [visual verification checklist](#desktop-verification) records the transform integration and the later Windows DPI pass.

## Desktop verification

Use a disposable project with the supplied loading ramp or the [quarter-turn stairs walkthrough](BLENDER-AUTHORING-WALKTHROUGH.md). Keep a second project for comparisons between distinct mesh files. Run `cargo run --locked -p engine-slice -- --app` from the checkout. Record the commit and tree, OS, display scale, client size, asset identity, inputs, and actual result for each capture. Repeat with mouse and keyboard at launch size, in a shortened window, and maximized.

### Desktop checklist

| Surface | Check |
| --- | --- |
| Projects, New and Open | Start with Tab and Shift+Tab. Follow the visible focus ring, activate a form with Enter, browse for its folder, and cancel once. Confirm that the filename or project-name field keeps focus. |
| Recent, Settings, Guides | Check long project paths and each action's shortcut. Go back to Projects using the keyboard and mouse. |
| Project chrome | Compare an empty selection and a selected object. Verify the title, path, mesh identity, and unsaved indicator have their own space. Check the Close Project label and shortcut. |
| Compact panels | Shorten the client to about 780 × 317. Confirm the Outliner, Inspector, toolbar, and status each remain visible. Select the object from the Outliner and check that the row's ID and name fit inside the row. |
| Transform Inspector | Select Move, Turn, and Size using mouse and keyboard. Start a draft, resize while editing, and verify the text and caret follow the field. Switch groups during another draft and confirm the draft cancels. Commit Move X = 0.25, Turn Y = 0.3, and Size X = 1.25. Verify undo and redo, then save, close, and reopen. |
| Import | Try a missing path with spaces and a non-ASCII character. Check that the error stays in the form and the path is editable. Open the native picker and cancel it. Correct the path or choose a valid GLB. Check the asset identity after reopening with the original GLB moved aside. |
| Play | Confirm the Running and Paused HUDs fit. Pause using **P** and again using right-click during mouse-look. Click Step Tick once and compare the tick counter. Click Stop and verify the editor returns to the same project. |

For cross-platform review, repeat at 100%, 125%, 150%, and 200% where supported. Include a narrow window and an actual mixed-DPI display transition where available. Check native picker and accessibility exposure on each platform. The layout battery's synthetic asymmetric logical-to-drawable scale covers coordinate routing.

### Windows results

The walkthrough used the original and shortened quarter turns on Windows at 100% scaling. Client sizes were 780 × 460 at launch, about 780 × 317 when shortened, and about 1920 × 1009 maximized.

At compact size the three selectors, X/Y/Z fields, and undo hint were visible together. The Size X draft survived maximization with focus and caret intact. The edited stair reopened with mesh identity `531edf5ff7ff81fa` after the source GLB was moved. Turn Y = 0.3 and Size X = 1.25 reopened with it. The schema step stores rotation and scale values durably. Viewport and play composition still apply translation alone at this step. [Transform schema PR #242](https://github.com/Willpatpost/PostRust/pull/242)

A missing path with spaces and a non-ASCII filename kept its editable value and error after native picker cancellation. The bitmap face shows the non-ASCII scalar by its escape spelling. At compact size **P** paused Play, clicking **Step Tick** advanced tick 794 to 795, and **Stop** returned to the same project. The journal recovers translation moves after restart. Rotation and scale persist; the earlier Windows result at this step had no undo step for those fields, but GIZMO2-PHASE-2 later added recoverable `SceneOp::Rotate`/`SceneOp::Scale` records and per-field undo ordering. See [the journal battery](../crates/engine-slice/src/app/journal.rs), [GIZMO2-PHASE-2](engineering-excellence/DECISIONS.md#gizmo2-phase-2--the-8-transform-tooling-rulings-lane-recorded-2026-12-17-at-the-gizmo-2-lane-head-the-trs-escalation-item-4-presented-for-the-owners-ruling), and [verification](engineering-excellence/DECISIONS.md#ten-priorities). The later Windows DPI pass appears below. Live Linux and macOS checks are pending.

### Automated evidence

Windows formatting, Clippy, the editor battery (260 passed, 3 ignored), the sample, replay and CLI suites (6, 4 and 29 passed), shell input (18 passed) and the desktop build exited 0 on code tree `22e15b0cbc764b6cba44a6e6d56cb2b560733dad`, before the completion-workflow merge and the additional selected-Inspector measurement.

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p engine-slice --lib app:: -- --nocapture
cargo test --locked -p engine-slice --test sample_alpha --test replay_fixture --test cli_corpus
cargo test --locked -p engine-shell --test input_dispatch
cargo build --locked -p engine-slice
blender --background --factory-startup examples/blender-loading-ramp/loading-ramp.blend --python-exit-code 1 --python examples/blender-loading-ramp/check_blender_export.py
```

The Blender battery exited 0 with Blender 4.5.9 against the same exporter source. The prepared reference ramp matched the committed file. A kept Mirror and both stair Arrays matched explicitly applied modifiers byte-for-byte. A refused re-export preserved the previous GLB. Running the assembly export command in the walkthrough in fresh Blender processes exited 0. On Windows, `fc.exe /b` exited 0 for the unedited export against the shipped turn and for two independent Count-4 exports. The edited GLB measured 7,692 bytes with SHA-256 `aceed8158e3c62b6065ca905b744f86720144949487891e940569afe5f752933`.

On tree `b8d37056ee0dabc081740cfd1739b623f0f9c999`, `cargo test --locked -p engine-slice --lib editor_layout_reuses_the_warmed_overlay_buffer -- --nocapture` exited 0. Each Windows debug-build measurement used 256 warmed CPU builds and retained the vertex buffer's capacity. Allocations are per overlay build.

| View and client size | Vertices | Median µs | P99 µs | Allocations |
| --- | ---: | ---: | ---: | ---: |
| Editor, 780 × 460 | 1,524 | 68.6 | 74.5 | 5 |
| Editor, 560 × 320 | 1,188 | 58.0 | 61.6 | 7 |
| Editor with selected object, 560 × 320 | 1,236 | 64.2 | 67.6 | 8 |

The Windows G1 workflow command pair, including its doc-test leg, exited 0 on `663bbb6df6ad504ad4d57197552ed4ac40ca718f` with 862 passed, 53 ignored, and 61 result lines. The responsive editor adds 16 unconditional library tests. The Linux pin carries the same increase over the transform branch's measured Linux baseline. [G1 workflow and count rules](../.github/workflows/engine-ci.yml)

### Loading platform and Windows DPI

The editor uses SDL's content scale for its layout and keeps drawable density in the point-to-pixel conversion. The compact layout fits an available window before increasing control sizes. Button labels can use intermediate whole-pixel glyph sizes, and the project heading reserves space for all 16 mesh identity digits. Canceling a native picker puts the caret back in the path field and retains its value and any earlier refusal.

The Windows test used the [loading platform](../examples/blender-loading-platform) on a 1920 × 1080 display. The viewport showed mesh identity `d096cb2b4711728a` after reopening with the source file moved aside. Windows Settings was restored to 100%.

| Scale | Observed result |
| --- | --- |
| 100% | Imported the platform and checked the desktop view again after restoring the original display setting. |
| 125% | Reopened with the visible Recent Projects row, selected the compact Outliner row and Inspector Y field, and typed 0.125. Maximizing preserved the draft and caret. |
| 150% | Opened Import using the scaled button. A missing path with spaces and a non-ASCII character kept its error and path after canceling the mouse-opened picker. Backspace edited the path without another click. |
| 175% | Selected the compact Outliner and Turn controls, then checked the full identity and Inspector in the maximized view. In Play, right-click paused at tick 313, Step Tick advanced to 314, and Stop returned to the same project. |
| 200% | The layout battery covers this scale at the 1920 × 1008 test extent. Both attached displays offered presets up to 175%, so native 200% remains open. |

On the code and asset tree `2c4f14ec5fde42ad6fe4766b139ad2cacb7669af`, before the branch incorporated the latest UI review, these commands exited 0 on Windows. The app library passed 260 tests with 3 ignored.

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p engine-slice --lib app:: --quiet
cargo build --locked -p engine-slice
blender --background --factory-startup --python-exit-code 1 --python examples/blender-loading-ramp/check_assembly_export.py
blender --background --factory-startup examples/blender-loading-ramp/loading-ramp.blend --python-exit-code 1 --python examples/blender-loading-ramp/check_blender_export.py
blender --background --factory-startup --python-exit-code 1 --python examples/blender-loading-platform/build_platform.py -- "<scratch>/platform"
```

The assembly check compared the stairs' triangle positions with the shipped turn, exercised the changed upper flight, and checked the platform's exact bounds and triangle count. Reversing selection order and changing the active piece kept each export byte-identical. A refusal before or after temporary scene creation preserved the existing GLB and the source scene state. On Blender 4.5.9 LTS, the **File → Export** menu's preflight passed and its GLB matched both the background rebuild and the committed platform. The Windows `fc.exe /b` comparisons of these GLBs and of the reproduced historical stair GLBs exited 0.

On the reconciled code tree `4e912cc0e95e48efe45f22928aceac3538dc96b5` with the [latest UI review changes](https://github.com/Willpatpost/PostRust/pull/246), formatting, Clippy, the Blender assembly check, and the desktop build exited 0. The app library command above passed 264 tests with 3 ignored, including the review's new native picker and ordered-routing assertions. The live 100% retest reopened the same platform and returned the caret to the Import field after canceling Browse.

The Windows G1 workflow command pair, including doc-tests, exited 0 on that reconciled tree with 866 passed, 53 ignored, and 61 result lines. Its four additional tests come from the UI review and apply on each platform. [G1 workflow and count rules](../.github/workflows/engine-ci.yml)
