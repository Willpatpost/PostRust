# E65 — THE PIXEL-IDENTITY RIG DOSSIER (depelim E-6's closing qualification — the owner's mandatory physical gate)

**Status: COMPLETE — the owner signed E65 PIXEL-IDENTITY VERDICT: PASS on
2026-12-18T16:56:43-05:00, and PR #291 merged at `40c77918`.** The original
execution protocol below is preserved as the qualification record. The merge
waited for that signed result; pod-side green alone was never treated as a
substitute.

**Legacy-overlay reconciliation (2026-12-20):** the initially open coverage
item also closed when the focused `legacy_overlay_draws` leg passed on both
physical adapters at main `5a89be96` (`rtx/legacy exit=0` and
`amd/legacy exit=0`). Production text remains on the atlas, and the signed
E65 scope was not expanded. See [RULINGS](RULINGS.md) and
[FUTURE-SCRIPTING-AND-DEPS](FUTURE-SCRIPTING-AND-DEPS.md#the-e-6-completion-record-2026-12-18--the-arc-closed-at-40c77918)
for the completion record.

**Original protocol status:** written at the E6-5 lane head (`ee/depelim-e6`,
base main `f30aeea0` — PR #290's merge, the E6-4 byte-equality qualification).
Every file:line below was verified at `f30aeea0`; the cited files are
byte-unchanged `8f4cb3d9..f30aeea0` (§2.1's delta audit — the line numbers hold
on both trees of the pair). Companion records: `docs/depelim-e6-brief.md` §6
(the brief's gate clause), the E-6 sections of `FUTURE-SCRIPTING-AND-DEPS.md`,
and the DE-4 precedent (`~/.local/state/opencode/wave-e5-evidence/depelim-e5-de4-rig-plan-draft.md`
+ `de4-protocol-addendum.md` — the six owner rulings this protocol carries
forward).

## 0. What this gate proves (and what it does not)

E6-4 proved the emitter's bytes: all 20 emitted `.spv` byte-identical to the
former naga 29.0.4 build-path emissions, pinned in the `PIN_DIGESTS` table of
`crates/engine-renderer/tests/wgslc_spv_oracle.rs` (:436-517 at `f30aeea0`;
the E6-5 retirement moves the table's line numbers, never its values),
witnessed by the permanent oracle (the same file's `main`, exit 1 on any
failure) and re-derived independently by the #290 review. What bytes cannot
prove alone: **"valid SPIR-V" is not "renders identically"** (the E-6 charter's
ruling 6, `docs/depelim-e6-brief.md`:8-10). This gate closes that gap on real
silicon: the owner's rig (RTX 5070 Ti, Windows, the real NVIDIA driver + the
Khronos validation layer) captures rendered frames through the CURRENT
(engine-wgslc-emitted) shaders and through the FORMER naga-emitted bytes, and
the captured texel digests must be EQUAL. Correctness only — §6.

## 1. The capture protocol

### 1.1 The machinery (all in-tree; no rig-side code)

Every capture rides the renderer's public three-call API and one digest
primitive — nothing is added for this gate:

- `Renderer::request_frame_capture()` — `crates/engine-renderer/src/renderer.rs:2059`;
  `Renderer::take_frame_capture()` — `renderer.rs:2074`;
  `Renderer::last_capture_refusal()` — `renderer.rs:2093`. Single-flight,
  typed refusals; the fence-wait take discipline lives in
  `crates/engine-renderer/src/vulkan/capture.rs:518-581`.
- `CapturedFrame` — `crates/engine-renderer/src/vulkan/capture.rs:170-179`: the
  swapchain image's texels EXACTLY as presented (tightly packed rows, TOP row
  first, captured after the render pass and before presentation), with the
  extent + channel order (`CaptureFormat`).
- `FrameCaptureLeg` — `crates/engine-slice/src/corner_demo.rs:1613-1752`: the
  fixed-frame request/publication/digest state machine. `drive_frame`
  (`:1661`) polls the outstanding slot BEFORE requesting the next (the
  handshake order); `finish` (`:1720`) fails the run (non-zero exit) on any
  refused or unfulfilled slot — a missing digest is never a silent skip.
- The digest — `digest_line` (`corner_demo.rs:1760-1767`):
  `engine_core::sha256::digest` (the hand-rolled primitive,
  `crates/engine-core/src/sha256.rs:19`) over the captured bytes exactly as
  returned, printed as `capture digest f<N>: <hex>`; the identity row
  (`frame_line`, `:1771`) prints `capture frame f<N>: <w>x<h> <format> <len>
  bytes`; refusals print `capture refusal f<N>: <reason>` (`:1780`).
- The argv leg — `--capture-frames <n[,n…]>` parses at
  `crates/engine-slice/src/main.rs:1196-1199` through
  `parse_capture_frames` (`corner_demo.rs:1592`; the contract at `:1567`:
  non-empty, strictly ascending), dispatches through `main.rs:2125-2153` into
  `corner_demo::run(…, capture_frames)` (`corner_demo.rs:932,950`), and is
  refused with `--free-look` (the scripted route only — `main.rs:1229-1246`,
  the programmatic twin `corner_demo.rs:961-968`).
- The scripted route: 60 warmup + 601 measured frames + 2 drain submissions
  (`WARMUP` `corner_demo.rs:30`; `route_poses` `:540` — six waypoints at 120
  steps; `lag = FRAMES_IN_FLIGHT` `:1249`; the loop `:1259`). Frames 61, 301
  AND 601 all sit inside the driven window. The route itself fails on
  validation errors (`:1424-1429`) and on incomplete GPU timestamps
  (`:1417-1422`); the exit summary (`:1430-1476`) carries the validation
  counters, the rain/ripple/behavior digests, and the Vulkan allocation
  census line.
- The composed twin: `run_maximal_composition_with_captures`
  (`crates/engine-slice/src/census/composition.rs:372-440`) drives the SAME
  `FrameCaptureLeg` over the maximal census family (E-9's owner-walked flag
  set: populated + behavior + shadows + rain + wet + day-night 20 + post +
  sky); its rig consumer is the ignored battery
  `maximal_composition_capture_publication`
  (`crates/engine-slice/tests/census_composition.rs:71-88`, captures at
  frames 61 and 301 over 60 warmup + 300 measured, asserting
  `validation_errors == 0` in-test).

### 1.2 The rig environment (the DE-4 owner rulings, carried verbatim in force)

- **Same rig, same driver, same session discipline**: one GPU process at a
  time; machine-quiet before and mid-run; both trees built in separate
  directories in the SAME session (DE-4 plan §1).
- **Validation EXPLICITLY ON** every qualification route (ruling 2):
  `--validation on`, never the implicit default.
- **The implicit-layer override** (ruling 5): a process-only
  `VK_IMPLICIT_LAYER_PATH` pointing at a fresh EMPTY directory (kills the
  stale Epic overlay) while the explicit Khronos validation layer stays live;
  nothing installed system-wide; the override + resolved layer list recorded
  in the manifest.
- **Frozen trees** (ruling 6): both trees SHA-pinned; the candidate NEVER
  rebases before the rig evidence lands; no unrelated changes in either tree.
- **No re-run-before-evidence**: a divergent result is recorded as found, never
  re-run away (the DE-4 no-rebefore-evidence rule).

PowerShell setup, run before every leg (both trees):

```powershell
$env:SDL_VIDEODRIVER   = "windows"        # the rig driver lacks VK_EXT_headless_surface (CD-05)
$env:VK_IMPLICIT_LAYER_PATH = "C:\e65-empty-layer-dir"   # create fresh, empty, per session
systeminfo | findstr /B /C:"OS"           # the manifest's OS row
nvidia-smi --query-gpu=name,driver_version --format=csv   # GPU + driver row
rustc --version                           # toolchain row
```

Retain additionally: the renderer's own gpu_name/api report line, the display
+ present mode + resolution, power state and clock at first leg (the CD-05
§8.4 shape). Record `git rev-parse HEAD` + `git status --porcelain` (must be
empty) per tree before ANY leg.

### 1.3 The legs at a glance

| leg | what | command shape | produces |
|---|---|---|---|
| L-A | embedded-bytes preflight | §2.2/§2.3 | the 20 pin digests confirmed on BOTH trees |
| L-B1 | the composed three-frame proof, CLI maximal route | §2.4 | `capture digest f61/f301/f601` rows + exit summary |
| L-B2 | the behavior variant | §2.4 | the above + the behavior stream digest |
| L-B3 | the composed census battery | §2.4 | the in-tree 61,301 capture rows |
| L-C1..C5 | the four ports' visual verification | §3 | green batteries + identical pixel-count rows |
| L-D | the live scene+overlay route | §3.5 | exit 0 + the F-03 overlay line + validation 0/0 |

## 2. The composed three-frame proof (L-A + L-B — the gate's core)

### 2.1 The paired trees and THE PROFILE LAW

- **Reference tree**: `8f4cb3d944a6cd26a7c97f102a08a02003b899e8` —
  `git rev-parse f30aeea0^1`, the immediate pre-#290 main parent
  (the owner's revision (a): still
  naga-emitting, and the closest clean ancestor: no unrelated
  editor-lane changes ride the comparison. The PIN_DIGESTS table was
  CAPTURED at `f16d55d3` — an equally naga-emitting tree with a
  byte-identical shader path (no shader/build.rs/engine-wgslc movement
  between them; #281..#289 touched neither) — so the L-A preflight
  below verifies the equality LIVE on your rig rather than trusting
  this note.)
  #286 merge — the LAST naga-emitting build path: build.rs already parses
  through engine-wgslc's frontend + layout calculator, but **naga 29.0.4
  writes the `.spv`**).
- **Candidate tree**: the E6-5 PR head (SHA recorded in the evidence table at
  dispatch; base main `f30aeea0` = `f30aeea0727d8f01fcc72f8fb1e4ba06dfbb3b1d`;
  never rebased before the evidence lands).
- **The inter-tree delta, audited** (run on the candidate; commands + exit
  statuses retained):
  - `git diff --stat 8f4cb3d9..<candidate> -- crates/engine-renderer/shaders/`
    → **empty** (the WGSL sources are byte-identical; verified for
    `8f4cb3d9..f30aeea0` while writing this dossier).
  - `git diff --stat 8f4cb3d9..<candidate> -- crates/engine-renderer/src/
    crates/engine-slice/src/corner_demo.rs crates/engine-slice/src/census/
    crates/engine-slice/src/main.rs` → **empty at the base pair
    `8f4cb3d9..f30aeea0`; at the E6-5 candidate the delta is FIVE
    FILES — three comment- or `cfg(test)`-confined, two carrying
    #292's disjoint runtime sampler fix** (measured
    `git diff --numstat 8f4cb3d9..<candidate>`:
    `engine-renderer/src/lib.rs` +2/−1 and `src/shadows.rs` +3/−1 —
    comment truths naming the emitter; `src/vulkan.rs` +15/−54 —
    the two orientation/invariance
    witnesses' `naga` re-parse preludes removed inside `#[cfg(test)]`
    mods; and #292's runtime fix — `src/textures.rs` +142/−25 and
    `src/vulkan/ffi/types.rs` +5, the lazy sampler-creation repair +
    its `cfg(test)`-confined usages, PRODUCTION code but zero
    shader-path contact: the emitted `.spv` are a pure function of
    the shader sources and the emitter, both untouched by #292, and
    the E6-5 re-freeze battery re-proved it — the synced head's 20
    build outputs carry the pin digests exactly, the in-tree
    recorded-digest oracle 20/20 failures=0, layout_pins
    byte-identical). Verify it yourself with the same command plus
    `--stat`, and read the hunks: the three E6-5 files' hunks are
    comment lines or sit inside a `mod` gated `#[cfg(test)]`; the
    two #292 files are runtime texture/sampler creation (the
    emissions cannot move through them — L-A re-proves it live
    before any capture runs).
  - **(E9, the owner's extension) THE NEWER RENDERER DELTAS + THE
    DEFAULT ATTACHMENT ROUTE**: main's landings since the last
    freeze (#292's sampler fix; E1's cook experiments + the default
    attachment route; #306/#307's follow-on production work) move
    further render+capture files at the candidate — measured
    `git diff --numstat` vs the reference:
    `src/renderer.rs` +62/−2, `src/scene_description.rs` +274/−0
    (both #306/#307's), `src/lib.rs` +11/−4 (the E6-5 comment truths
    grown by the same landings),
    `src/textures.rs` +156/−25, `src/vulkan/context.rs` +2/−1,
    `src/vulkan/passes/corner.rs` +87/−5,
    `src/vulkan/passes/reflection_draw.rs` +29/−8,
    `src/vulkan/passes/shadow_draw.rs` +28/−8,
    `src/vulkan/passes/skinned_draw.rs` +45/−14, the new
    `src/cook.rs`, `engine-slice/src/corner_demo.rs` +10/−7,
    `engine-slice/src/main.rs` +74/−15 — production renderer code,
    NOT confined to comments/tests. **The disambiguation discipline
    (the owner's ruling)**: the compiler proof (L-A — the embedded
    bytes vs the pin digests) is UNAFFECTED (the shader sources and
    the emitter are untouched; the battery at the synced head
    re-proves 20/20); a capture-leg divergence on the paired trees
    therefore isolates to [a renderer delta (the E1/#292 landings'
    own qualification surface — reviewed per-route by the owner) |
    a protocol defect] — NEVER silently to the emitter, and NEVER a
    pin adjustment. The session runs the SAME capture routes on
    both trees; where the newer renderer surfaces participate (the
    attachment route's draws), the route's result is read with
    this extension in view.
  - The rendered-byte delta is therefore EXACTLY the emitter switch
    (`engine-renderer/build.rs` + `engine-wgslc`'s spv backend) and E6-5's
    naga retirement (dev-deps/lock/test-oracle arms — no embedded byte
    moves). The remaining inter-tree movement is the editor/nav lanes
    (#281..#289: `engine-slice/src/app/*`, one `engine-shell/src/lib.rs`
    mouse-enum re-export) — zero corner-route or renderer contact, disclosed
    here so the pair's discipline is honest (this is NOT DE-4's
    "only-delta-is-the-removal" shape; the render-path isolation above is the
    equivalent guarantee, and it is measured, not asserted).

- **THE PROFILE LAW — the digest legs run the DEBUG profile on BOTH trees.**
  Reason (measured, the #290 review's MEDIUM): cargo's release build-override
  compiles build scripts WITHOUT debug assertions, so the reference tree's
  naga writer drops `WriterFlags::DEBUG` in release and emits NAMELESS
  `.spv` (all 20 digests ≠ the pins there); in DEBUG it emits exactly the
  pinned bytes. The candidate emits the pinned bytes in BOTH profiles. A
  debug/debug pair therefore loads **byte-identical shader modules on both
  trees** — the pixel comparison then isolates the renderer + driver path
  with the shader-byte variable removed entirely. (A release/release pair
  differs only by the non-executable debug-info set — semantically inert,
  already disclosed at E6-4 — and may be run as an optional confirmation;
  it is NOT the gate. Correctness-only: no timing is recorded as a claim.)

### 2.2 The reference side (exact commands)

```powershell
git fetch origin
git worktree add ..\PostRust-e65-reference --detach 8f4cb3d944a6cd26a7c97f102a08a02003b899e8
cd ..\PostRust-e65-reference
git rev-parse HEAD          # MUST read 8f4cb3d944a6cd26a7c97f102a08a02003b899e8
git status --porcelain      # MUST be empty
cargo build -p engine-slice # DEBUG (§2.1); record the exit code
```

**L-A reference — the embedded-bytes proof** (the reference tree predates
`PIN_DIGESTS`, so hash the build outputs directly):

```powershell
Get-ChildItem target\debug\build\engine-renderer-*\out\*.spv |
  ForEach-Object { "{0}  {1}" -f (Get-FileHash -Algorithm SHA256 $_).Hash.ToLower(), $_.Name }
```

Gate: **20 rows, every digest equal to the pin table below** (the table is
`PIN_DIGESTS` in `wgslc_spv_oracle.rs` — :436-517 at `f30aeea0`, reproduced
here because the reference tree does not carry it). NOTE the label sweep:
the table is keyed by the WGSL SOURCE label (`PIN_DIGESTS`'s form), while
the PowerShell output names the `.spv` ARTIFACT — match on the DIGEST;
the names differ by the extension swap (`scene.vert.wgsl` ↔
`scene.vert.spv`; `variants/lit_scene.wgsl` ↔ `lit_scene.spv`). The four
ported shaders' rows cross-check the E6-0 ledger — a POD-SIDE evidence
copy (`wave-e6-evidence/e6-0-head-spv-digests.txt` on the development
pod, not your rig; informational provenance only, the digests above are
the operative table):

```
085f540a39871a0004483e75bc3e5710ae0d2fb0c072c789540b5025dacf0369  scene.vert.wgsl   (E6-0 port)
1711642c397abcf2778eb88366938caf60ca0ab68722f5de501d8b700019823f  scene.frag.wgsl   (E6-0 port)
5cd8db5945fe24d3f6e63f39e716a0f86bfca9a8c5bcccbfc9751fe7e4ca0788  overlay.vert.wgsl (E6-0 port)
d88befbce7b700e001a84942c4f5a46e3f26d162486ff5a1523e60231cb39347  overlay.frag.wgsl (E6-0 port)
f2809b6c10af819edfbc1241f7859558db1628980e4c9fd094a1099f885a54d3  overlay_atlas.wgsl
0b7561977e6316c2b999a32e2db6816853284480ab34f9cec0496bf87e3ad887  particle.wgsl
8a4d23dfb42bb143351569c0cc9e7e3e4edb2f56fe70fa325811028a40330d08  sky.wgsl
24228ea26c785da4ec5feff2562b8eacb6afe2b285902a10fd992dd11ad38a8b  bloom.wgsl
acd0e5df9a7278934fb0b094ee80ff3e413e8d358ff0f3866ac7cf4f832375e5  ground_reflect.wgsl
f239c86e89cf0ebcde2412ea9178294996cca5f65adcddaca2d9e626e0e859f6  variants/lit_scene.wgsl
5687170d1579771cfda79ce89c00e6a601dc5f83dff4f0746f6511d8d29c64aa  variants/instanced_proxy.wgsl
455a9625ef15ceeec02d5cd3ebfa73f8a99ca894b4512f3b7248c77350e097a0  variants/shadow_depth.wgsl
124dc6b765ebbc1edcadbbc945b01ea6570f986bfe5ce82d3b1a634c18492778  variants/lit_scene_shadowed.wgsl
e358c2091316fc5d6dc2c422611811786106b1b178cab74908480e897a194723  variants/post.wgsl
b4cc991cd91d6a66b117ab1638832548846f00ce3486010306f22a11538f2ff0  variants/post_srgb.wgsl
c227b4a9d42d43ca9138938a9568ee4e7f747bbdeeadddf4e148ecd8a75ee10a  variants/instanced_proxy_skinned.wgsl
f22f5910f5c1f63610197c6e345b17c55269e92719fe432af9c08d235a1e2c45  variants/instanced_proxy_skinned_shadowed.wgsl
cac42a80d9ed3f7b7b6d5e2d95b0f150b7eedfe1e193d56f99e9490afde21703  variants/instanced_proxy_shadowed.wgsl
9ccf4af303ed3b6c70bacddf3ff239497df03063223d6979e3b373898ab450e0  variants/shadow_depth_skinned.wgsl
ca98e1bab380f8b0741853398ae3a8a09212de08bb8482641259583f7270d9e6  variants/shadow_depth_instanced.wgsl
```

**L-B reference — the capture legs** (§2.4's commands, run identically here;
retain every `capture digest` row, the exit summaries, and the exit codes).

### 2.3 The candidate side

```powershell
cd <the E6-5 checkout>
git rev-parse HEAD          # the candidate SHA — the dispatch message names
                            # it explicitly; it MUST match, and you record it
                            # in the evidence table (never proceed on a
                            # mismatch)
git status --porcelain      # MUST be empty
cargo build -p engine-slice # DEBUG; record the exit code
```

**L-A candidate** — the oracle carries the contract in-tree:

```powershell
cargo test -p engine-renderer --test wgslc_spv_oracle -- --nocapture
```

Gate: exit 0; `SPV PIN ORACLE SUMMARY: modules=20 failures=0` with a `PIN <label>:` row
for every module (the `[byte-identical to naga + pin]` form at `f30aeea0`;
the E6-5 recorded-digest form keeps the per-module agreement row — the
live-naga arms retire with the dependency, the digest pins stay, per the
`PIN_DIGESTS` doc law in `wgslc_spv_oracle.rs`). Then the SAME `Get-FileHash`
sweep as §2.2 over the candidate's
`target\debug\build\engine-renderer-*\out\*.spv` — the
20 rows must equal the pin table (and equal the reference tree's rows
byte-for-byte). Optionally also in release (the candidate emits the pins in
both profiles — the #290 disclosure).

Machinery preflight, both trees (no device needed, exit 0 each):

```powershell
cargo test -p engine-renderer --test capture_publication_witness
cargo test -p engine-slice --lib capture
```

### 2.4 L-B — the three-frame composed proof (run IDENTICALLY on both trees)

**L-B1 — the maximal corner route with the capture leg** (the DE-4 L-B argv,
validation made explicit per ruling 2):

```powershell
.\target\debug\engine-slice.exe --corner --populated --shadows --sky --post --wet --weather rain --day-night 240 --validation on --capture-frames 61,301,601
```

Produces (all retained verbatim): the banner `capture leg: frames 61, 301,
601 …`; the rows `capture digest f61: <hex>`, `capture digest f301: <hex>`,
`capture digest f601: <hex>` with their `capture frame f<N>: 1280x720 …`
identity rows; the exit summary `60 warmup + 601 route frames + 2 timestamp
drain; validation warnings/errors 0/0`; the rain and ripple digests; `peak
process resident memory …; Vulkan allocations: …`. Exit 0.

**L-B2 — the behavior variant** (ruling 2's behavior-digest half):

```powershell
.\target\debug\engine-slice.exe --corner --populated --behavior --shadows --sky --post --wet --weather rain --day-night 240 --validation on --capture-frames 61,301,601
```

Same gates, plus the `behavior stream: … digest <hex>` exit row.

**L-B3 — the composed census battery** (the in-tree maximal-composition
capture publication — the precedent battery for this proof's composed half):

```powershell
cargo test -p engine-slice --test census_composition -- --ignored --nocapture --test-threads=1
```

Runs `maximal_composition_curves` + `maximal_composition_capture_publication`
(serialized by the battery's SDL lock): green = every listed slot published
(the leg's finish gate), `presented == 362`, `validation_errors == 0`
(asserted in-test at `census_composition.rs:79-87`), and the battery's own
`capture digest f61/f301` rows print for the archive.

**The compare (the gate):** for every capture slot in L-B1, L-B2 and L-B3,
the candidate tree's `capture digest f<N>` hex EQUALS the reference tree's,
and the identity rows show the SAME extent and channel order (same rig, same
session — a format difference between trees is an environment finding,
§4). The rain/ripple/behavior exit digests and the `Vulkan allocations:`
census line equal likewise (exact equality; the two DE-4-exempted
informational fields — `upload_blocking_wait_ns`, peak RSS — are retained
verbatim, never gated, never dropped).

Optional extension (the CD-05 argv matrix, if the owner's time permits — NOT
required): the plain corner and the single-flag routes (`--corner`,
`--corner --shadows`, `--corner --sky`, `--corner --post`) each with
`--validation on --capture-frames 61,301`; same digest-equality gate.

## 3. The ports' visual verification (L-C) — TWO SEPARATE QUALIFICATIONS
(the owner's revision (b); the compiler qualification of §2 is complete
without this section — this section qualifies the PORTS, i.e. the E6-0
WGSL rewrites of the four legacy GLSL shaders)

**The comparison pair for the PORTS is NOT §2's compiler pair.** The
ports compare the PRE-PORT GLSL tree `eda8bb1d` (the last tree whose
scene/overlay pipelines compile the GLSL sources) against the
POST-PORT tree `9df501ac` (#280's merge — the WGSL sources, same
naga on both sides), with equivalent inputs, under §1.2's
environment, serially, DEBUG profile, identically on both trees. The
E6-0 standard was pixel-identical lavapipe renders; **here the
owner's GPU is the arbiter** — each battery must be GREEN on both
trees AND its printed pixel-count rows IDENTICAL across trees — and
EQUAL REGIONAL COUNTS ALONE CANNOT PROVE PIXEL IDENTITY (the owner's
revision (c)): §2.4's exact frame-digest equality is the identity
proof, the batteries' counts are corroboration only. Record and
investigate every discrepancy — NEVER adjust a pin to make one
pass.

**THE EVIDENCE GAP, NAMED (the owner's directive: supply the fixture
or escalate — this is the escalation, on the record)**: the runtime
overlay draws through `overlay_atlas.spv` at BOTH stages (one module,
two entry points — `build.rs`'s atlas comment), and
`render_glyph_atlas` loads the ATLAS pipeline, never the legacy
`overlay.vert/overlay.frag.spv` pair; a workspace grep confirms NO
production consumer of those two modules (their only references are
the `cfg(test)` orientation/invariance witnesses). The legacy overlay
pair's qualification therefore rests on: (i) the byte pins — both
modules byte-identical to naga's emissions (§2's L-A, the compiler
proof, which does NOT depend on a consumer); (ii) the E6-0-era
lavapipe pixel evidence (#280's CI legs); and (iii) THIS NAMED GAP —
no current route draws the legacy overlay pair on a physical GPU.
**The scene pair has full physical coverage** (the scene pipeline
consumes `scene.vert/scene.frag.spv` — `pipelines.rs:1526` — and the
corner/orientation/scene-separation routes draw it). Closing the
overlay gap requires a focused test-only fixture that builds both
legacy pipelines and draws with them — a commission for a future
lane, isolated and identical across the comparison trees; it is NOT
silently assumed away here. **THE EXPLICIT OPEN COVERAGE ITEM (the
owner's eight-item brief): the unused legacy overlay pair is NOT
qualified until that focused physical test exists and passes — it
must NEVER be claimed as passed, and the pair must not be enabled in
production until it is.** The scene pair and the compiler proof stand
on their own either way.

**C1 — render_orientation** (scene.vert/frag through the region + demo-scene
geometry; overlay.vert/frag through the glyph chain — the orientation pixel
checks):

```powershell
cargo test -p engine-slice --test render_orientation -- --ignored --nocapture --test-threads=1
```

The battery's assertions (`tests/render_orientation.rs:180-285`): ground
colors dominate the LOWER frame region; ZERO ground colors in the upper
region; the above-camera marker in the upper region; the cube's TOP surface
face-on from above (winding/culling); **the overlay glyphs land top-left**
(`overlay_region > total/4000`) and **NO glyph pixels below the first lines**
(`lower_green == 0` — no lower-glyph contamination); the capture lifecycle's
single-flight refusals + intact readback; `validation_errors == 0`. Retain
the `[orientation-smoke]`/`[capture-lifecycle]` printed rows.

**C2 — render_glyph_atlas** (overlay.vert/frag + overlay_atlas — the
full-frame RGBA comparison):

```powershell
cargo test -p engine-slice --test render_glyph_atlas -- --ignored --nocapture --test-threads=1
```

Gate: green — the legacy fixture comparison (the pinned coverage hash
`0xcc1edbcb75aa4101` against the GLSL-era capture, ≤2 UNORM steps per
channel) plus the live legacy-vs-atlas A/B (all four channels exact) and the
init-allocation reuse pins (`tests/render_glyph_atlas.rs:47-118`).

**C3 — render_scene_separation** (scene.vert/frag — the plain scene
pipeline's known answers):

```powershell
cargo test -p engine-slice --test render_scene_separation -- --ignored --nocapture --test-threads=1
```

Gate: green — D1 (default + empty region renders EXACTLY the clear color in
every pixel), D2 (zero legacy signatures), D3 (the explicit opt-in renders
the demonstration back), D4 (the replacement lifecycle holds both
directions); retain the `[separation-smoke]` pixel-count rows.

**C4 — render_corner** (the corner table through the textured lit pipeline —
the composed variant family; the strictest corner-pixel oracle):

```powershell
cargo test -p engine-slice --test render_corner -- --ignored --nocapture --test-threads=1
```

Gate: green — `corner_pixels_match_oracle_and_warmed_route_reuses_allocations`
(the pixel oracle over the three materials × light presets, the surface-format
check, the warmed-allocation reuse pins; `tests/render_corner.rs:117`).

**C5 — L-D, the live scene+overlay route** (the `--render` CLI leg — the
plain scene pipeline with the demo scene INCLUDED plus the instrumentation
overlay; `render_demo.rs:270,279`):

```powershell
.\target\debug\engine-slice.exe --render --validation on --frames 600
```

Gate: exit 0 (the route FAILS on any validation error while the layer is
active — `render_demo.rs:804-811`); the F-03 summary line
`overlay geometry: 0 vertices omitted (peak … / capacity …)`; the resolved
`validation: active` report line; `validation err/warn 0/0` in the exit
summary (`render_demo.rs:635-639`).

## 4. The pass/fail criteria (exactly)

| route | must match | failure means |
|---|---|---|
| L-A (both trees) | 20/20 OUT_DIR digests == the pin table; oracle exit 0 | a defect in the E6-5 removal's embedded bytes OR a build/profile error in the protocol — stop; NEVER a pin adjustment |
| L-B1/B2/B3 | every `capture digest f<N>` hex EQUAL across trees; identity rows same extent+format; exit 0 both trees; validation 0/0; rain/ripple/behavior digests + allocation census equal | **a defect in the emitter OR in this dossier's protocol** (never a pin adjustment; never a tolerance) — stop-and-record before merge |
| L-C1..C4 | green on both trees; the printed pixel-count rows IDENTICAL across trees | same class: an emitter defect (a rendering divergence the byte-equality could not see) or a protocol defect (e.g. a rig-format difference surfacing as a battery assertion) — stop-and-record |
| L-C5/L-D | exit 0; overlay line 0 omitted; validation 0/0 | same class |

Rules that hold everywhere: (1) **a digest move is legitimate ONLY from a
measured actual with a rationale on a reviewed lane** (a corpus source change
moves its module's pin) — it is NEVER a way to make a divergence pass (the
`PIN_DIGESTS` doc law, `wgslc_spv_oracle.rs` — :431-435 at `f30aeea0`);
(2) exact equality only — no thresholds, no
weakened assertions, no exclusions beyond DE-4's two informational fields;
(3) a failure on ONE tree only (the other green) is the sharpest emitter
signal — retain BOTH sides' verbatim output; (4) an environment-origin
failure (surface format differing between trees, driver-level layer message)
is recorded as an environment finding and the protocol re-examined — it is
not silently retried away.

## 5. The evidence archive (what returns, where it lands)

The owner returns ONE archive (zip; the `DE4-266-evidence.zip` precedent)
containing:

- **Per leg, both trees**: the verbatim command (copy of the line as run),
  the full stdout/stderr, and the exit status.
- **The digest evidence**: every `capture digest`/`capture frame` row from
  L-B1/B2/B3 (both trees, labeled), the L-A hash sweeps (both trees), the
  rain/ripple/behavior exit digests, the `Vulkan allocations:` lines.
- **The tree proofs**: `git rev-parse HEAD` + `git status --porcelain` (empty)
  per tree; the build exit codes.
- **The environment manifest**: OS, GPU + driver (`nvidia-smi` row), rustc,
  the renderer's gpu_name/api report, display + present mode + resolution,
  power/clock, the `VK_IMPLICIT_LAYER_PATH` override + the resolved layer
  list (§1.2's commands, output retained).
- **The signed-off verdict line**, e.g.:
  `E65 PIXEL-IDENTITY VERDICT: PASS — reference 8f4cb3d9 vs candidate <sha>; L-A..L-D green; all capture digests equal (f61/f301/f601 × B1/B2 + B3's f61/f301); validation 0/0 on every leg; signed off <owner>, <ISO timestamp>.`

It lands in the control-plane evidence directory
`~/.local/state/opencode/wave-e6-evidence/e65-qualification/` (the wave's
evidence set — `e6-0-*` … `e6-4-*` already there), the archive's own SHA-256
recorded in the completion record. The follow-up lane then writes: the E6-5
completion record in `FUTURE-SCRIPTING-AND-DEPS.md` (the DE-4 "final removal
record" shape — status, the legs' outcomes, the archive hash), the
`PROGRAM-REGISTER.md` E-6 row's closure, and the `DECISIONS.md` entry
recording the sign-off. **No merge executes before that verdict line
exists.**

## 5A. THE FREEZE LAW (the owner's revision (d) — once the rig session is SCHEDULED)

1. Settle main (no open PRs touching the engine); sync #291 onto the
   settled head; verify the review verdict (APPROVE/closure), green
   CI, and CLEAN merge state.
2. **FREEZE THE EXACT PAIR**: the reference SHA (§2.1) and the
   candidate SHA (§2.3's recorded head) are then FROZEN through the
   rig session and the merge decision. Record both SHAs in the
   evidence archive BEFORE the first capture command runs.
3. **Either SHA changes → STOP + requalify**: any push to either tree
   after the freeze invalidates the session; the protocol restarts
   from §1 with the new pair. The urgent correctness repairs on
   DISJOINT files are NOT held behind the rig session (the owner's
   ruling) — but any such landing on the candidate tree re-freezes it
   at its new head and the session re-runs §2.3's record step.

## 5B. The Astra host findings (the cross-GPU + validation-layer conditions;
measured at `f30aeea0` on this rig's two GPUs — the owner's own hardware)

The pre-session analysis (the Astra report, `~/.local/state/opencode/
astra-analysis-report.md` §5 — POST-#290 evidence, so a POST-side
corner baseline; the directive's compiler reference REMAINS
`8f4cb3d9`, this section does not change §2's pair) found four
conditions the session MUST carry:

1. **CROSS-GPU PIXEL IDENTITY DOES NOT HOLD** — 29,437/921,600 pixels
   differ at request 301 (88 by >2, max 77 code values) between the
   RTX 5070 Ti and the integrated Radeon at the SAME tree. **The rig
   protocol therefore NEVER adopts cross-device pixel equality as a
   criterion**: the dossier's comparisons are SAME-RIG, PAIRED-TREE
   (§2's reference/candidate on ONE device); any second-device
   baseline is separately reviewed per device (the simulation
   digests ARE cross-GPU identical — behavior 2580761500374851303,
   rain 12064708168540010966, ripple 17398483115975794813 —
   determinism holds; the pixels are the GPU's own rasterization).
2. **The capture path is sound for frame export**: the instrumented
   export (a raw byte write at the existing digest location ONLY)
   reproduced the clean release's three RTX frame digests exactly.
3. **THE VALIDATION-LAYER CONDITION — the session MUST use the
   process-local isolation**: this host's normal-loader validation
   runs EXIT 1 (the Epic Online Services overlay JSON is missing) on
   BOTH GPUs. The documented workaround: an EMPTY
   `VK_IMPLICIT_LAYER_PATH` directory (process-local layer
   isolation) + the explicit Khronos validation layer — yielding 0
   validation errors. Apply it to EVERY capture command in §2.4/§3
   (prefix the environment: an empty implicit-layer dir + the
   Khronos layer path), or repair the host's overlay JSON first —
   and the original failure still matters for distribution
   (record it in the evidence archive either way).
4. **The provenance caveat for the session runner**: verify the
   PRINTED revision line, not just the git SHA — a reused cargo
   target across moved checkouts stamps "unknown" (build.rs embeds
   the manifest dir; a fresh target stamps correctly). Record the
   printed revision for both trees in the evidence archive.

## 5C. The four-SHA manifest (E9; the freeze records the pair it runs)

| Leg | Tree | SHA |
| --- | --- | --- |
| A/B (the compiler pair — reference) | main, naga-emitting, `f30aeea0^1` | `8f4cb3d944a6cd26a7c97f102a08a02003b899e8` |
| A/B (the compiler pair — candidate) | this PR's head at the owner's freeze confirmation | the orchestrator's relay names the exact final SHA |
| C/D (the port pair — pre-port GLSL) | `eda8bb1d` | `eda8bb1d8a20a09feffdaef62ea62b9e20f1a2fa` |
| C/D (the port pair — post-port) | `9df501ac` | `9df501ac106d3174d234c812301b6f5ce1957701` |

The candidate census at the E9 synced head: **4/4/0/12/18** (all
five dep-census scopes green; the register-drift-check green;
the git/GitHub clock at this touch is 2026-12-18).

## 6. Scope note — and the absolute rule

- **Correctness only.** No perf claim rides this gate; timings, if captured
  incidentally, are informational and never gated (the DE-4 law). Perf on the
  owner's rig is a separate, owner-called disposition.
- **Lavapipe is the middle oracle, already green**: CI's offscreen render +
  validation legs ran on the candidate through every E-6 landing (the E6-4
  precedent) — they are the correctness half, NOT this proof. Pod-side green
  alone never substitutes for this session.
- **Not covered here**: beyond-corpus WGSL syntax (the corpus is the
  contract; the compaction-equivalence re-qualification's physical half
  rides this gate, its corpus-growth question is a separate measured lane);
  the editor/nav lanes' behavior; the two #290-tracked witness items (the
  div/rem refusal witness, the compaction-equivalence documentation) — they
  are the E6-5 PR's own batteries, not rig legs.
- **THE ABSOLUTE RULE: the owner's rig sign-off gates the merge.** No bypass,
  no merge on pod-side green alone, no pin adjustment to manufacture a pass.
  A divergent result is stop-and-record — a defect in the emitter or in this
  protocol — and the gate re-runs only after the defect's reviewed fix.
