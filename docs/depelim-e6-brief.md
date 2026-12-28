# depelim E-6 — the implementation brief (the hand-rolled WGSL shader compiler)

**Charter:** FUTURE-SCRIPTING-AND-DEPS.md §4 (the E-6 charter, DE-6 reopened)
+ DEVELOPMENT-PLAN.md §5 E-6. **Written at dispatch against the shader
inventory at main `f27d15e8`** (this document; the lead's survey is the
corpus map below). **NO NEW DEPENDENCIES** (the charter's law — naga leaves
by being replaced, not by adopting a successor). The closing
**physical pixel-identity gate is MANDATORY** (ruling 6: "Valid SPIR-V" is
not "renders identically" — the owner's rig session across the corner routes
on the physical GPU precedes the final merge).

> **Completion pointer (2026-12-28):** this is the dispatch brief, not the final status. E-6 completed at #291/`40c77918` with the owner-signed E65 PASS and naga removed. See [FUTURE-SCRIPTING-AND-DEPS](engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md#the-e-6-completion-record-2026-12-18--the-arc-closed-at-40c77918) and [DECISIONS](engineering-excellence/DECISIONS.md#e-6-completion--the-hand-rolled-wgsl-shader-compiler-naga-deleted-2026-12-18-the-arc-e60e65-merged-40c77918-the-98th-landing). Current census: **4/4/0/12/18**, re-measured at main `5e58d811`.

## 0. The corpus map (measured at f27d15e8)

- **43 authored shader files, 1,675 lines**: 39 WGSL — the five root shaders
  (bloom, ground_reflect, overlay_atlas, particle, sky) + `core/` (23
  fragment fragments — the `// @core:<name>` composition anchors) +
  `variants/` (11 composed variant files: lit_scene[+shadowed],
  instanced_proxy[+skinned[+shadowed]], shadow_depth[+instanced/+skinned],
  post, post_srgb) — plus **4 GLSL** (scene.vert/scene.frag,
  overlay.vert/overlay.frag — the legacy pairs).
- **20 emitted `.spv` modules + ONE generated layout file** through
  `engine-renderer/build.rs` (measured at `12335999`, the owner-corrected
  count — Codex's independent DE-4-qualification verification; the original
  brief's "~26" was a grep artifact counting the compile-fn definitions with
  the calls): `compile_shader` ×4 (the GLSL pairs), `compile_wgsl` ×5,
  `compile_wgsl_composed` ×11 — and `OUT_DIR/layout_pins.rs` (build.rs:522,
  the cross-variant-agreement pins the renderer includes). The composition
  is the build-time byte-level splice at the `// @core:<name>` anchors —
  preserved as-is, ruling 4's composition order).
- **The binding surface** (measured): `@group(0)` only, bindings 0–5 (six
  slots); `var<uniform>` blocks (FrameParams, SkyParams, LightMatrix,
  MaterialParams, the post/prelude params); **ONE storage buffer**
  (`var<storage, read> poses: array<mat4x4<f32>>` — the skinning palette);
  texture_2d<f32> + texture_depth_2d + sampler/sampler_comparison classes
  (27 sampler mentions; the texture+sampler descriptor ALIASING the
  renderer's combined-image-sampler bindings ride).
- **The coordinate adjustments** (the epilogue's spec): `vulkan.rs:1545-1740`
  documents naga's coordinate-space handling — the spv-in
  `adjust_coordinate_space` default + the compiler-generated Y-coordinate
  adjustment the GLSL-era shaders carry; `shadows.rs`'s behavior rides it.
  The replacement must reproduce the OBSERVED behavior exactly (the rig
  gate's oracle), with the epilogue's rules written down in the emitter.
- **The layout pins**: `build.rs` derives the member offsets/sizes from
  naga's parsed IR (the `Offset`/`ArrayStride` decorations); the consumers
  (`layout_pins.rs`-fed: shadow_draw/post_draw/corner/skinned_draw) pin the
  renderer's descriptor layouts to them.
- **The witnesses to replace**: the spv-in round-trip assertions (3 in the
  test set) + every SPIR-V digest pin (they all move, with measured
  rationale — the program's second deliberate determinism-pin move).

## 1. Phase E6-0 — the four GLSL ports (the surface-completion step)

Port scene.vert/scene.frag/overlay.vert/overlay.frag to WGSL:
- **Preserving authored inputs and expected images** (the rig gate compares
  pixels, not bytes, for these — the ports' images must match the GLSL-era
  renders).
- **The `@core` composition order preserved** (the ported shaders join the
  composed families where the build.rs splice expects).
- The port defines the COMPLETE used-WGSL surface the frontend must cover
  (the existing 39 WGSL files + the four ports = the frontend's acceptance
  corpus).
- Landing form: one PR, the four .wgsl files + build.rs's compile calls
  switched + the digest pins' first move (GLSL→WGSL through naga changes the
  bytes — recorded with rationale).

## 2. Phase E6-1 — the WGSL frontend (the used-syntax rules)

Lexer, parser, type checker for the corpus's ACTUAL syntax (measured, not
aspirational — the corpus is the spec): structs, uniform/storage blocks,
matrices/vectors/arrays, swizzles, calls, loops/branching (the PCF shadow
filtering is a loop nest), texture ops (sample/sampleLevel/sampleCompare/
the depth classes), the skinning storage buffer's read-only access. **The
build-time composition stays byte-level** (the `// @core:<name>` splice —
preserved as-is). **Refused programs report the source location + the
rule** (fail-closed, typed — the house form).

## 3. Phase E6-2 — the memory-layout calculator

The WGSL alignment/size rules for vec/mat/array/struct — the replacement
for naga's IR-derived offsets. **`layout_pins.rs` re-derives from OUR
calculator** (the pins' values must match the observed layouts — the
reflection comparison vs the existing pins is the qualification).

## 4. Phase E6-3 — the deterministic SPIR-V emitter

**Byte-identity by construction** (the house law on the emitter): fixed ID
allocation, fixed instruction order, no hash-map iteration, no
platform-dependent formatting. The binding map where **texture+sampler
alias one descriptor** (the renderer's combined-image-sampler contract);
Block/Offset/ArrayStride decorations; capabilities; multi-entry-point
modules; entry points; **the coordinate-space epilogue** (the rules written
down, reproducing the observed naga behavior exactly — the rig gate's
oracle).

## 5. Phase E6-4 — the qualification (before any removal)

- **Compile the corpus twice + compare bytes by module** (the determinism
  proof — every module, every time).
- **The reflection/layout comparison** vs the existing binding and layout
  pins (the emitter's decorations vs the renderer's expectations).
- **Each spv-in round-trip assertion replaced by a witness of equivalent
  strength** (3 named — the byte-compare + the reflection comparison are
  the replacements' spine).
- **Every changed shader digest recorded with the reason** (the digest-pin
  moves' ledger).
- The full existing gate battery (the renderer suite, fmt/clippy/count/
  docs, the CI legs — lavapipe's validation IS a real-device SPIR-V
  consumer, a strong middle oracle before the rig).

## 6. Phase E6-5 — the removal + the gate

- **naga out of build, dev, and lock graphs** (the same-commit census rerun
  — the dep-census pins move from measured actuals, the duplicate-family
  review per the E-4 law).
- **The physical pixel-identity session** (MANDATORY, ruling 6): the same
  corner routes and settings as the reference, on the owner's rig, compared
  pixel-for-pixel — the E-6 DE-4-class gate. **No final merge before the
  rig session's sign-off.**

## 7. The lane structure (the lead's proposal)

- **Worktree**: `PostRust-wave-e6` @ `ee/depelim-e6` (standing up at this
  brief's delivery; base f27d15e8).
- **E6-0 (the ports)**: one child lane (qwen-viable — well-specified
  mechanical porting against the composition anchors; Ergo if the ports
  surface subtleties). Review: the standing Ergo first review + the
  confirmation.
- **E6-1/E6-2/E6-3 (the compiler core)**: **Ergo#high children per phase**
  (Class B work — the patient-care profile; the qwen degradation precedent
  rules qwen out for the front-loaded careful core). Each phase lands as
  its own PR with its own census-driven test battery (the corpus's syntax
  surface as the frontend's spec tests; the emitter's byte-identity as the
  per-module compile-twice checks). The phases SEQUENCE (frontend →
  calculator → emitter) with the calculator/emitter overlap allowed only
  where the emitter's encoding tests don't depend on the frontend.
- **E6-4 (the qualification)**: lead-executed (the verification pass is the
  lead's own battery + the child gates).
- **E6-5 (the removal)**: one landing, the DE-4-class protocol (the paired
  trees, the dossier form, the owner's rig session).
- **Review cadence**: the standing law (Ergo first reviews, the GLM/Ergo
  confirmations, the orchestrator merges); the digest-pin moves each get
  their measured-rationale record in the PR bodies.
- **Future-law carry-forward**: new WGSL syntax in future renderer features
  needs compiler tests first (the plan's closing clause — the corpus is the
  living spec).

## 8. What this brief is not

No implementation, no branch beyond the lane's standing-up, no schedule.
The dispatch plan: E6-0 on the orchestrator's go (the ports PR), then the
compiler-core phases in sequence. The owner's pixel-identity gate closes
the arc.
