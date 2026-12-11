# PostRust editor layout and visual design plan

Make the current editor easier to read and operate. Start by fixing the overlapping controls at the default size. Then make the interface respond to available space, give the viewport more room, and establish a visual style that works with the embedded bitmap font. Evaluate an original PostRust bitmap face on the same screens after the layout can measure text correctly.

## Current behavior

The Windows walkthrough used `4926b1d7`, tree `eeab46a6922a321aedb47971b689dedc2dc39091`. `cargo build --locked -p engine-slice` and `engine-slice.exe --app new <disposable-project>` exited 0. The project name was **Quarter Turn Lighting and Placement Review in the Workshop**. In the desktop `--app`, open that project, try the outliner and Inspector, maximize and restore, shorten the window by dragging the bottom edge, play and pause, then try to import a missing path containing spaces and non-ASCII characters.

| Screen or condition | What appeared in the Windows editor |
| --- | --- |
| Project, 780 × 460 client | **Inspector** overlaps its undo hint. The empty-state instruction extends off the right edge. The **C** shortcut touches **Close Project**. The long project title and full path ellipsize on separate oversized rows. |
| Maximized on a 2,560 px-wide display | The text and panels expand together. The heading and button collisions grow with them. The top summary consumes much of the usable image while the project title still has its launch-size character limit. |
| Project, about 780 × 317 client | The layout shrinks into a centered strip, even though horizontal space is available. Field labels and shortcut text become difficult to read. The empty Inspector hint escapes its panel. |
| Running and paused play, short window | The **Step One Tick** label runs into **Stop**. The play status displays question marks where separators were intended, and the dense input hint ends before its final instructions. |
| Import, short window | The field help and wrapped native error sit partly over the rendered room. The room competes with the error text. The field displays encoded fragments such as `\u{2013}` for characters in the path. |
| Keyboard and accessibility | Tab produced no visible focus movement in the sampled project view. The Windows accessibility tree contained the system title bar and window controls, with no editor controls exposed in that sample. |

The source supplies reproducible geometry for the first patch. The Inspector allocates a panel at x=560–742, starts the heading at x=572, and starts the undo hint at x=640 on the same baseline. The **Close Project** label extends into the reserved position of **C**. The Step and Stop action boxes share x=410–416 for their full 44-unit height. Buttons paint in order while pointer selection returns the first matching rectangle, so the shared strip can be painted by one action and hit-tested as another. The layout uniformly scales a 780 × 460 canvas, including its text and these intersections. [Editor geometry and painting](../crates/engine-slice/src/app/hub/view.rs)

## Relationship to the development plan

Own the presentation of existing hub, project, import, and play workflows in `crates/engine-slice/src/app`. Start with fixtures and geometry in a private `hub/view/layout.rs`, then put shared text measurement in `hub/view/text.rs` when it has more than one use in the view. Confirm the current writer for `hub/view.rs` before landing the first paint changes, and for `hub/run.rs` before changing pointer routing. Build against a current `origin/main` and review what each concurrent lane owns before a merge. The public register lists the continuation of Wave 1a transform and Inspector work and the C4 glTF split. [Program register](engineering-excellence/PROGRAM-REGISTER.md#live-lanes)

At this base, the open pod PR was the E-5 Vulkan upload migration. The native picker and Wave 2c import and ordered-input fixes were already merged. Preserve their behavior and use the current `Action` and view-state contract as the interface between the lanes. Published branches and PRs establish visible ownership. Check with the pod for unpublished work before claiming a shared file. [Vulkan PR #237](https://github.com/Willpatpost/PostRust/pull/237) · [Picker PR #236](https://github.com/Willpatpost/PostRust/pull/236) · [Input and import PR #218](https://github.com/Willpatpost/PostRust/pull/218)

The development plan already owns command palette, theme preferences, docking, camera controls, the general UI toolkit, and the decision on a full font system. This work gives those milestones measured editor geometry and a visual vocabulary. Renderer and atlas integration follow their owners' handoff, including the E-5 device gate and E-6 shader and pin ownership. [Development plan, product expansion](engineering-excellence/DEVELOPMENT-PLAN.md#8-product-expansion)

## Proposed look and behavior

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

Start with an 8-unit spacing rhythm, a graphite panel, a pale text color, and a distinct field inset. Candidate colors are canvas `#12161D`, panel `#1B212A`, text `#E8EDF2`, muted text `#AEBBC9`, focus `#74E5CE`, and error `#FFB5A8`. Treat these as display-referred sRGB colors under the existing overlay contract. Check actual composited colors against bright and dark rooms. Use internal acceptance targets of 4.5:1 for ordinary text and 3:1 for essential focus outlines against their adjacent surface. Use shape and a visible label as well as color to convey state. [Color and sampling decision](engineering-excellence/DECISION-G5-color-and-sampling.md)

## Implementation sequence

### 1. Fix the collisions on today's canvas

1. Add a small CPU fixture for the current editor screens. Represent each interactive box and text reservation in menu coordinates. Start with `Inspector` plus undo status, its empty instruction, `Close Project` plus shortcut, and Step plus Stop. Assert against their parent bounds and independently specified rectangles. Retain at least one literal coordinate test at the known bad Step/Stop boundary.
2. Give the button painter a label slot and a right-aligned shortcut slot separated by a measured gap. Choose concise labels before applying ellipsis. Keep the existing keyboard bindings. Space Step and Stop so a click on either visible button resolves to exactly its own action. Put Inspector heading and status on separate rows and measure the empty prompt against its inner width.
3. Pull import help and errors into reserved form rows. Give the error a readable summary and room for a wrapped detail. Preserve the entered path and focus when a file is refused. Show the same native error information through the details treatment.
4. Land the regression tests and the small fixes together. Compare fresh captures at launch, compact, and maximized sizes. Confirm that the project, play, import, and native picker actions still route through the existing tables. Use the established atlas and coordinate transform for this patch.

### 2. Use one measurement path for text

1. Add a private editor text helper for width, line height, fitting, wrapping, and caret placement. The current atlas advances 9 units per glyph and 10 per line at scale 1. A run of `n` nonempty cell positions spans at most `8 + 9 × (n - 1)` units of glyph quads. Advance, quad bounds, and visible ink are distinct. Pick the right measure for each text role and use the same placement when emitting quads. [Glyph measurement and draw path](../crates/engine-renderer/src/glyph_atlas.rs#L142)
2. Fit names and status within their boxes. Put the project name first. For paths, preserve the final folder or filename and show enough of the root to orient the user. Project a native path into display tokens and truncate at token boundaries. Preserve the full path and exact edit data. Treat Windows device prefixes as display details and include UNC and long-path fixtures before abbreviating them.
3. Follow the caret through horizontally clipped paths and numeric drafts. Map raw offsets to display token spans so an escaped scalar remains whole and the caret stays on screen. Give fixed labels simple supported punctuation through this helper, including Play status, where the current middle dot falls back to a question mark.
4. Treat a graphic as bounded only when the actual generated quads fit. Prefer fitting at the source. For any local glyph clipping, adjust the corresponding UV as well as the quad. Test long paths, multiline errors, control characters, blank text, and a long numeric draft. Preserve clipboard, path opening, and operation semantics.

### 3. Reflow the editor using the space it already has

1. Build a private layout snapshot from the current screen, available logical extent, drawable extent, and measured roles. Return rectangles for toolbars, panels, fields, the visible scene interaction area, and modal chrome. Derive each breakpoint from the minimum space the controls need. Start testing wide layouts around 960 logical px, launch size at 780 × 460, and compact layouts around 560 × 320. Adjust those thresholds from measurements.
2. Wide mode can show the two panels beside a generous scene. At launch size, a compact toolbar and one side panel can give the scene more room. At short or narrow extents, let the viewport, Outliner, and Inspector switch through labeled controls or a stacked sheet. Keep essential actions reachable with readable text. Hub forms can use a centered content column with a maximum width rather than continue scaling up.
3. Use the same snapshot for paint, hover, focus rings, and hit testing. An empty Inspector is a passive panel with no active transform fields. A hidden panel has no hit regions. Modal buttons and fields take precedence while the modal is active. The world still renders through the current renderer and projection during this phase. A change to the actual render region and camera rays is a separate viewport handoff.
4. Confirm the snapshot handoff with the input owner. Today the capture-owner probe runs with pre-poll geometry and replay can see post-poll geometry. Establish a consistent geometry and screen for each event across resize and screen changes. Use the existing input ordering semantics and preserve world-owned drag release over a panel, focus loss cancellation, minimized or zero extent behavior, and native dialog cancellation. Verify equivalent gestures in one poll and split polls. [Editor input loop](../crates/engine-slice/src/app/hub/run.rs)
5. Keep viewport and camera motion independent of drawer visibility. Change selection and dirty state only through existing authoring actions. Any changed pointer policy for decorative chrome requires a named test that demonstrates the intended result.

### 4. Apply visual roles and improve keyboard operation

1. Apply the agreed type, spacing, and surface roles to the hub, New and Open, Recent Projects, Settings, Guides, edit, import, and play. Start with three text roles for title, label or body, and supporting detail. Use the actual font metrics in each role. Snap bitmap origins to whole drawable pixels and compare integer glyph scales. If a size makes the bitmap cramped, reflow the surface before reducing readable labels.
2. Give hover, keyboard focus, pressed, selection, and errors distinct treatments. Keep one visible focus target per mode. Define Tab and Shift+Tab traversal for editor chrome and fields, Enter or Space activation where appropriate, and Escape cancel or return for the current form. Retain documented letter shortcuts and restore focus after Browse. Verify that text input, Inspector editing, and Play keep their existing key ownership.
3. Validate first-run navigation with a mouse-only walkthrough and a keyboard-only walkthrough. A user should be able to open a project, find the selected object, adjust a value, save, import, play, pause, step, stop, and close. At narrow sizes check focus after resizing while an input field is active. Record platform accessibility exposure separately from visible focus behavior.

### 5. Evaluate an original PostRust bitmap face

The current 128 × 64 R8 atlas uses the embedded public-domain `font8x8` 0.3.1 Basic Legacy glyphs. The project owns the atlas code and can design its own glyphs while retaining that tested legacy face for existing diagnostic routes. The font and bounds repairs above can ship with the current glyphs. [Font provenance](../crates/engine-renderer/src/font_basic_legacy.rs) · [Atlas](../crates/engine-renderer/src/glyph_atlas.rs)

1. Make a small offline glyph sheet and render representative project names, button labels, numeric fields, paths, and errors at 1×, 2×, and 3× on the proposed surfaces. Prioritize distinguishing `O/0`, `I/l/1`, `5/S`, `8/B`, punctuation, signs, decimals, and slashes. Adjust lowercase x-height, side bearings, and open counters within the 8 × 8 cells. Evaluate at actual size as well as enlarged.
2. Compare the current face with one original 8 × 8 candidate using the same layouts. Keep the first candidate's fixed advance where readability allows it. Measure any proposed per-glyph spacing in both the draw and fit paths. Give Latin diacritics or additional glyphs an explicit coverage decision backed by real project and path examples.
3. Choose a face based on the side-by-side review. Scope any runtime change to an editor face or preset through the existing nearest-sampled atlas path. Coordinate texture, descriptor, shader, or atlas changes with the renderer owner. Preserve the legacy bitmap and RGBA oracle. Record intentional editor visual changes in separate baselines. A general font runtime or dependency goes through the existing owner decision. [Legacy GPU oracle](../crates/engine-slice/tests/render_glyph_atlas.rs) · [Font-system roadmap](engineering-excellence/DEVELOPMENT-PLAN.md#8-product-expansion)

## Verification and handoff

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

## Implementation and verification record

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

The [visual verification checklist](EDITOR-VISUAL-REVIEW.md) records the transform integration and the later Windows DPI pass.
