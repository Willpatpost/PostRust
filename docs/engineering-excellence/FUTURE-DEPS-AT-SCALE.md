# The dependency end-state at scale - the 2026-12-07 rulings

**Status:** owner-ratified 2026-12-07 (the owner's direct rulings, taken after the
foundation-audit landings and two cost investigations - the shader-compiler
replacement pricing and the WASM-interpreter security analysis). Base tree
`d91d06a` (main, PR #200). This doc is the ruling of record for the dependency
end-state. It **amends** [FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md)
(the D-EE-13 ladder) and **reopens DE-6** (the dated 2026-12-07 section in
[../depelim-rulings.md](../depelim-rulings.md); register: the E-6 row in
[../depelim-campaign.md](../depelim-campaign.md)).

**The end state in one sentence:** every crate in the workspace is hand-rolled or
path-internal **except the SDL3 carve** - `sdl3`, `sdl3-sys`, `sdl3-src`, and their
own transitive tree (`bitflags`, `libc`, `windows-link` on Windows targets, the C
build toolchain `cc`/`cmake`/`pkg-config`/`vcpkg`/`find-msvc-tools`), verified at
`d91d06a` by `cargo tree -i` over each survivor.

## 1. The rulings (the owner's, 2026-12-07, correctable by the owner alone)

1. **The scripting stack is hand-rolled.** A house WASM interpreter (a new crate
   under the scripting seam, safe Rust only) delivers "support all major
   languages." `wasmi` is never adopted as a dependency.
2. **`wasmi` is sanctioned as a temporary dev-only differential-fuzzing oracle**
   during the interpreter arc only - committed for reproducibility, **deleted
   before the lane lands**; the lock-census pin move during the arc is this
   ruling's sanctioned exception, restored at deletion (the five tree-shape
   census pins never move: a dev-dependency of the new crate appears in no
   `engine-slice` normal/build graph).
3. **`rhai` is removed from the ladder** (rung 2). The gentle-language rung is a
   deferred product decision whose every form is zero-dep: a house dialect, a
   visual/block language in the editor, or nothing.
4. **The shader compiler is hand-rolled** (DE-6 reopened; the destination is
   full replacement, not the precompiled-blob demotion). **WGSL-only**: the
   arc's first step migrates the four legacy GLSL shaders (the scene/overlay
   pairs) to WGSL; the compiler implements one frontend.
5. **No precompiled-blob interim.** The arc goes straight to the hand-rolled
   compiler at its slot; the interim would be throwaway work against the ruled
   destination.
6. **Sequencing (hard law):** the shader-compiler arc begins only after E-5
   completes and its DE-4 rig gate closes - E-5's verification rides on SPIR-V
   pins staying still; the compiler arc moves every one of them. One writer on
   the pin field. The arc closes with its own owner-rig pixel-identity gate
   (the DE-4 shape).
7. **The interpreter lane runs as a Wave-2 parallel arc** - dispatched once the
   data-safety lanes are in flight; fully disjoint (new crate, no consumer
   coupling; the behavior-seam integration stays the post-alpha scripting
   milestone).
8. **Engagement note (Astra, 2026-12-07):** the external advisory engagement is
   planning/advisory only - decision quality and codebase readiness, no
   development of any sort.

## 2. The end-state ledger (measured at `d91d06a`)

| Crate(s) | Graph | Disposition |
|---|---|---|
| `font8x8`; bytemuck tree (6); sha2 tree (9) | normal | **ELIMINATED** (E-1/E-2/E-3, landed; the local-only product shape has been ZERO since E-3, census-pinned) |
| rusqlite tree (8: `rusqlite libsqlite3-sys hashlink hashbrown foldhash smallvec fallible-iterator fallible-streaming-iterator`) | normal (persist, optional `sqlite`) | **E-4 in flight**: vendored amalgamation + hand-rolled FFI (ruling DE-2) |
| `ash` + `libloading` | normal (renderer) | **E-5 in flight** (L1 landed PR #199; the DE-4 owner-rig gate at the end) |
| naga tree (~15 build-graph crates + 2 gated lock resolutions) | build + dev only (renderer; never ships) | **ELIMINATED by the hand-rolled shader compiler** (section 4; after E-5 + DE-4) |
| `rhai`, `wasmi` | in no graph (future ladder rungs) | **NEVER ENTER** (rulings 1-3); `wasmi` appears only as the arc's temporary dev-only fuzz oracle |
| `sdl3`, `sdl3-sys`, `sdl3-src`, `bitflags`, `libc`, `windows-link`, C toolchain (`cc cmake pkg-config vcpkg find-msvc-tools`) | normal + build (shell/renderer) | **THE CARVE** - the sole remaining registry surface |

Edge verification at `d91d06a` (`cargo tree -p engine-slice -e normal -i`):
`bitflags` is pulled by rusqlite AND sdl3 (survives E-4 via the carve); `libc`
by sdl3 (the carve); `libloading` by ash alone (leaves with E-5). The census
decompositions in [depelim-baseline.md](../depelim-baseline.md) account for
every external crate - no stragglers exist.

## 3. Why hand-roll the interpreter - the evidence

The advisory record of the mature implementations (retrieved 2026-12-06/07 from
the GHSA/RUSTSEC/NVD databases):

| Implementation | Class | The record |
|---|---|---|
| wasmtime | JIT (Cranelift) | two 9.9-severity sandbox escapes, 2026-10 (CVE-2026-115889 value-numbering field overflow; CVE-2026-115893 ARM64 `br_table` branch reach), plus CVE-2021-32629 (sign/zero-extend miscompile) |
| wasmi | interpreter, Rust | GHSA-75jp-vq8x-h4cq **Critical** OOB write (2024-03; host-to-guest calls >128 params; `unsafe` stack-slot arithmetic) - CVE-2024-28123; CVE-2025-66627 / GHSA-g4v2-cjqp-rfmq **High** use-after-free in linear memory (2025-12; guest-triggered memory growth; `unsafe` custom memory) - patched after an 8-week professional audit (Runtime Verification, 2024) that concluded the codebase was in excellent shape; GHSA-qrr7-2g7f-r9rg **High** decode bug (2026-11) |
| wasm3 | interpreter, C | a years-long CVE tail of memory corruption; unmaintained |
| wasm2c | C translation | CVE-2026-90648 full sandbox escape (the "table flip", 2026-09) |

The reading: **interpreter severity is determined by implementation strategy,
not by maturity.** The catastrophic escapes live in JIT code generation (a class
a simple interpreter does not have); wasmi's own memory-safety failures live in
`unsafe` optimization code (the custom linear memory, raw instruction-pointer
arithmetic); the long tails are C. A house interpreter written in pure safe Rust
- `unsafe_code = "deny"` is workspace law outside engine-renderer - **cannot
have the use-after-free or the out-of-bounds write by construction**. The worst
remaining outcomes are logic bugs (wrong semantics, denial-of-service), not
sandbox escapes.

The verification story (why this is the best-testable hand-roll on the board):

- **The official WASM spec test suite** - deterministic, CI-runnable, adversarial
  validation cases included. No GPU, no rig, no judgment calls for the core arc.
  Vendored as committed test data (the SDL3/SQLite vendored-snapshot precedent:
  committed data is not a registry dependency).
- **Differential fuzzing against `wasmi`** (ruling 2): random modules through
  both engines, every result and trap compared - the same weapon that found
  wasmi's own use-after-free, aimed at the house interpreter before any guest
  exists.
- **The dialect is house-chosen**: WASM MVP subset only (no threads, no GC, no
  SIMD, no exceptions at first); the validator refuses everything outside it.
  Smaller spec surface, smaller attack surface.

Residual risks accepted with this ruling, on the record: no free third-party
adversarial testing (the house sustains its own fuzzing - a permanent lane-side
obligation); logic bugs remain possible (spec suite + differential fuzz shrink,
never zero them); the host-API bridge - the real attack surface once external
guests exist - is engine-owned in every world and must be designed
capability-minimal (no filesystem, no network; only the seam's operations);
**process isolation for guest execution** is the deployment mitigation when
external game distribution begins (an escape then lands in a locked child
process, not the player's desktop).

## 4. Why hand-roll the shader compiler (the E-6 charter)

The surface, measured at `d91d06a`: 43 authored shader files, 1,604 lines (39
WGSL incl. the nine composed variant families, 4 GLSL - the scene/overlay
pairs); ~21 emitted `.spv` modules through `build.rs`. What the replacement
must be:

- **A WGSL frontend** (ruling 4 - one language): lexer, parser, type checker for
  structs, uniform blocks, matrices, arrays, swizzles, calls, loops/branching
  (the PCF shadow filtering is a loop nest), texture ops, the skinning storage
  buffer; plus the build-time text composition at the `// @core:<name>` anchors
  (byte-level splice, preserved as-is).
- **A SPIR-V backend**: the binding map where texture+sampler alias one
  descriptor, Block/Offset/ArrayStride decorations, capabilities,
  multi-entry-point modules, fixed ID allocation and fixed instruction order
  (byte-identity by construction - house law on the emitter).
- **The WGSL memory-layouter**: alignment/size rules for vec/mat/array/struct -
  `layout_pins.rs` derives from it.
- **The coordinate-convention epilogue**: `shadows.rs`/`vulkan.rs` document
  behavior riding naga's coordinate-space adjustment; the replacement must
  reproduce it exactly - the rig gate's oracle.

Sizing: 4-8k lines of careful Rust (the Godot precedent: one compiler serves a
whole engine; cost scales with language ambition, not engine size).

**Byte-identity vs naga is impossible** - every `.spv`, every SPIR-V digest pin,
every spv-in round-trip test moves, with measured rationale (the emitter is
house-owned; this is the program's second deliberate determinism-pin move, the
F04 trig arc being the first). "Valid SPIR-V" is not "renders identically": the
closing owner-rig pixel-identity session across the corner routes on the
physical GPU is mandatory (ruling 6). No precompiled-blob interim (ruling 5);
the blob mechanism stays recorded in the DE-6 seed row as feasible-but-not-taken.

The full lane brief is written at dispatch time (the lightweight-source law);
this section is the charter.

## 5. The difficulty taxonomy (the calibration for every future dependency call)

- **Class A - transcription / spec-following** (Vulkan FFI, SQLite FFI, SHA-256,
  layout tables): bounded, pin-verifiable, lane-friendly. Scales with surface,
  not difficulty.
- **Class B - language tools** (the shader compiler, the WASM interpreter, text
  shaping if ever needed): front-loaded, bounded by language ambition rather
  than engine size; oracle quality decides cost (a spec suite is cheap, a GPU is
  expensive).
- **Class C - the platform matrix** (SDL3's class): grows without bound with
  platform count, and returns at console/mobile scale regardless of any
  decision. The carve.

Calibration: Unreal, Unity, Godot, and Creation all hold zero-runtime-dependency
cores at full engine scale by permanently internalizing ecosystem work (Epic
staffs its shader compiler; Godot - the closest calibration point, a mid-sized
team - owns both its Vulkan layer and its shading-language compiler). The
posture scales; the bill scales with it. For this house the posture is MORE
valuable at scale, not less: the determinism pillar (cross-platform
byte-identity) is only cheap when every line of arithmetic is owned - the F04
trig lane is the current small example (host libm is the enemy).

## 6. The ownership bill (what the house accepts, permanently)

Two language implementations owned forever, each with a standing obligation:
the interpreter's self-sustained fuzzing, and the shader compiler's
GPU-verified recurrence (every renderer feature needing a new shader construct
becomes compiler work first). The security-sensitive-execution caveat of the
global standards (prefer mature audited implementations) is consciously
accepted for the interpreter on the evidence of section 3: the spec test
suite, pure safe Rust under `unsafe_code = "deny"`, and deployment-time process
isolation substitute for third-party audit - and the mature option's own
advisory record shows it is differently risky, not categorically safer.

## 7. Sequencing snapshot (2026-12-07)

- **In flight:** E-4 (rusqlite to the vendored amalgamation + hand-rolled FFI),
  E-5 (the ash arc; L1 landed PR #199; DE-4 owner-rig gate at its end).
- **Wave-1, dispatch-ready:** hygiene; scene-boundary (F05/F06/F24/F13 + the D3
  fold); backup-binding (F11/F20/F22/F21/F15/F25).
- **Wave-2:** the interpreter arc (ruling 7); import/M5-prep (F14/F23/F16); the
  F04 trig arc; measurement-credibility (F02/F03/F09/F12); R4-1b/1c
  (push-the-crate).
- **The shader-compiler arc (E-6):** strictly after E-5 + DE-4 (ruling 6).
- **Never:** rhai; wasmi beyond the arc; any new registry dependency (an owner
  decision alone - the standing law).

## 8. Determinism alignment

WASM float semantics are specified by the standard - guests replay
bit-identically inside the deterministic spine, and a house interpreter puts
that guarantee under house arithmetic (the NaN edge is avoided by the standing
finite-validation admission rules, per the ladder's original argument, now
under house code rather than a registry version). The shader compiler emits
byte-identical SPIR-V by construction (fixed ID allocation, fixed instruction
order). Both hand-rolls also remove registry-version drift as a nondeterminism
source - the pinned-compiler pin ("naga unchanged") becomes unnecessary because
there is no compiler to pin.
