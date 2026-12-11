# Editor visual verification

Use a disposable project with the supplied loading ramp or the [quarter-turn stairs walkthrough](BLENDER-AUTHORING-WALKTHROUGH.md). Keep a second project for comparisons between distinct mesh files. Run `cargo run --locked -p engine-slice -- --app` from the checkout. Record the commit and tree, OS, display scale, client size, asset identity, inputs, and actual result for each capture. Repeat with mouse and keyboard at launch size, in a shortened window, and maximized.

## Desktop checklist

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

## Windows results

The walkthrough used the original and shortened quarter turns on Windows at 100% scaling. Client sizes were 780 × 460 at launch, about 780 × 317 when shortened, and about 1920 × 1009 maximized. The maximized and invalid-file screenshots came from integrated UI tree `acc9f06c20cb2ed27ea489b07d9f362c8a9e63e0`. The compact screenshot below includes the subsequent Outliner text centering fix.

![Compact project view with the Outliner above the Inspector and Y rotation set to 0.3](authoring/transform-compact.jpg)

At compact size the three selectors, X/Y/Z fields, and undo hint were visible together. The Size X draft survived maximization with focus and caret intact. The edited stair reopened with mesh identity `531edf5ff7ff81fa` after the source GLB was moved. Turn Y = 0.3 and Size X = 1.25 reopened with it. The schema step stores rotation and scale values durably. Viewport and play composition still apply translation alone at this step. [Transform schema PR #242](https://github.com/Willpatpost/PostRust/pull/242)

A missing path with spaces and a non-ASCII filename kept its editable value and error after native picker cancellation. The bitmap face shows the non-ASCII scalar by its escape spelling. At compact size **P** paused Play, clicking **Step Tick** advanced tick 794 to 795, and **Stop** returned to the same project. The journal recovers translation moves after restart. Rotation and scale persist, but edits to those fields have no undo step. See [the journal battery](../crates/engine-slice/src/app/journal.rs) and [verification](engineering-excellence/DECISION-TEN-PRIORITIES.md). The later Windows DPI pass appears below. Live Linux and macOS checks are pending.

## Automated evidence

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

## Loading platform and Windows DPI

The editor uses SDL's content scale for its layout and keeps drawable density in the point-to-pixel conversion. The compact layout fits an available window before increasing control sizes. Button labels can use intermediate whole-pixel glyph sizes, and the project heading reserves space for all 16 mesh identity digits. Canceling a native picker puts the caret back in the path field and retains its value and any earlier refusal.

The Windows test used the [loading platform](../examples/blender-loading-platform/) on a 1920 × 1080 display. The viewport showed mesh identity `d096cb2b4711728a` after reopening with the source file moved aside. Windows Settings was restored to 100%.

| Scale | Observed result |
| --- | --- |
| 100% | Imported the platform and checked the desktop view again after restoring the original display setting. |
| 125% | Reopened with the visible Recent Projects row, selected the compact Outliner row and Inspector Y field, and typed 0.125. Maximizing preserved the draft and caret. |
| 150% | Opened Import using the scaled button. A missing path with spaces and a non-ASCII character kept its error and path after canceling the mouse-opened picker. Backspace edited the path without another click. |
| 175% | Selected the compact Outliner and Turn controls, then checked the full identity and Inspector in the maximized view. In Play, right-click paused at tick 313, Step Tick advanced to 314, and Stop returned to the same project. |
| 200% | The layout battery covers this scale at the 1920 × 1008 test extent. Both attached displays offered presets up to 175%, so native 200% remains open. |

![The loading platform at the 175% Windows preset with its full mesh identity and all three Inspector groups visible](authoring/platform-dpi-175.jpg)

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
