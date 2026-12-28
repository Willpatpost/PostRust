# Scripting, physics and dependencies

Start with [the owner rulings](#dependency-rulings). The original D-EE-13
ladder below records the design intent. The December 7 amendments govern
where plans changed. The Rust behavior seam and the `engine-wasm`
interpreter have landed. See the [dialect](../../crates/engine-wasm/DIALECT.md)
and [program register](PROGRAM-REGISTER.md#live-lanes) for implementation
status and the E-5 / DE-4 / E-6 order.

> **Current status — 2026-12-28 (main `5e58d811`, PR #359).** E-5 completed at #266/`57fc375`; E-6 completed at #291/`40c77918` with the owner-signed pixel-identity verdict and naga removed from build, dev, and lock graphs. `bash scripts/dep-census.sh` re-measured **4/4/0/12/18** at current main on 2026-12-28. The original ladder, census snapshots, and migration narratives below are dated history unless a later completion record explicitly updates them. The E-6 completion record is at [the end of this document](#the-e-6-completion-record-2026-12-18--the-arc-closed-at-40c77918) and in [DECISIONS](DECISIONS.md#e-6-completion--the-hand-rolled-wgsl-shader-compiler-naga-deleted-2026-12-18-the-arc-e60e65-merged-40c77918-the-98th-landing).

- [Dependency rulings](#dependency-rulings)
- [Census baseline](#census-baseline)
- [Vulkan migration](#vulkan-migration)
- [Vulkan inventory](#vulkan-inventory)
- [Vulkan ownership and seams](#vulkan-ownership-and-seams)

## Scripting: support all major languages — via ONE seam, MANY hosts

The architecture answer: define **one contract** — the behavior boundary in the spine
(a trait scripted gameplay implements) — and let any number of hosts sit behind it.
Hosts are incremental and non-exclusive; nothing about adding one forbids another.

The ladder (owner-ratified: support all major languages):

1. **Rust-native, day 1** — gameplay code is Rust (the worlds already are); the editor
   and extension API are Rust. The Bevy-model audience. No language boundary, no GC,
   the whole codebase is the API. Iteration via watch-rebuild, not true hot reload.
2. **REMOVED 2026-12-07 (the owner's ruling - `rhai` is not adopted).** The
   gentle-language rung is a deferred product decision whose every form is
   zero-dep: a house dialect (GDScript-class, own spec - easier than
   implementing another's), a visual/block language in the editor, or nothing.
   No registry dependency in any world. Ruling of record:
   [Dependency rulings](#dependency-rulings) (rulings 1-3).
3. **WASM as the universal adapter** - every serious AOT language compiles to it;
   guest code is sandboxed and hot-swappable. **Mechanism (ruled 2026-12-07): a
   hand-rolled house interpreter** - pure safe Rust under the workspace
   `unsafe_code = "deny"` law, WASM MVP dialect (the validator refuses everything
   outside it), verified by the official spec test suite in CI plus differential
   fuzzing against `wasmi` as a **temporary dev-only oracle** (sanctioned for the
   arc, deleted before landing; `wasmi` is never a permanent dependency).
   `wasmtime` (the JIT) was ruled out at ratification - the advisory record's
   catastrophic escapes are JIT-class. Determinism argument unchanged: WASM float
   semantics are specified by the standard (unlike native), and the one edge -
   NaN payload propagation - is avoided by the engine's own standing
   finite-validation rules at every admission boundary - now under house
   arithmetic rather than a registry version. Honest asterisks: Rust/C/C++/Zig/
   TinyGo compile cleanly; C#/JS need the GC extensions or runtime-in-WASM
   (heavier); Python means an interpreter inside WASM (very heavy).
4. **FOLDED INTO RUNG 3 (2026-12-07)** - the hand-built deterministic scripting
   VM is no longer a long-game option; it is rung 3's chosen mechanism, sequenced
   as a Wave-2 arc (the behavior-seam integration remains the post-alpha
   scripting milestone).

The invariant across all rungs: **scripted gameplay replays bit-identically inside the
deterministic spine**, so time-travel debugging and rollback can cover user scripts.
This is a differentiating engineering goal, not a verified claim that no other engine
offers it.

## Dependencies: eliminate ALL barring SDL3 (owner-ratified)

Original D-EE-13 direct external dependencies (six at that baseline; all except the SDL3 carve have since been eliminated):

| Crate | Where | Why | Elimination |
|---|---|---|---|
| `ash` | renderer | Vulkan FFI | **Hand-roll the loader for the used subset** — function pointers via `vkGetInstanceProcAddr`, only the touched structs/entry points. The G8 work already writes raw unsafe Vulkan with SAFETY comments; ash is a typed shell over exactly that. Weeks–months. |
| `sdl3` | shell, renderer | window/input/audio (vendored static C, exact-pinned 3.4.18) | **DEFERRED (the one owner-carved exception)** — see below |
| `rusqlite` | persist | optional SQLite provider | **Already config-level**: the local provider is pure Rust; local-only product builds carry zero of it today (D-EE-10 §4 keeps it default-on as an owner choice) |
| `sha2` | persist | journal chain hashing | **Hand-roll SHA-256** pinned by test vectors — the F-08 hand-rolled-sha256 precedent already exists in this codebase. Days. |
| `bytemuck` | renderer, animation | safe zero-copy GPU layouts | **Hand-rolled Pod-style cast traits** with SAFETY comments — the A06 decision already identified bytemuck as THE dep that breaks core's zero-dep anchor. Days. |
| `font8x8` | renderer | procedural bitmap font | **Embed the public-domain data directly.** Trivial. |

**SDL3 (the honest record):** eliminating it means hand-writing the platform layer —
Win32 (message pump, raw input, WASAPI), X11 AND Wayland, Cocoa/CoreAudio
(Objective-C), plus the forever-treadmill (monitor enum, DPI, IME, gamepad hotplug,
controller firmware quirks). Largest commitment on the roadmap, beyond the physics
engine. The staged path when it is taken: **hand-roll Win32 first** (single-platform
first ship is a serious-engine precedent), keep vendored SDL for Linux/macOS until
each earns its own backend, retire SDL one platform at a time. Until then the vendored
static pin is not a registry dependency at runtime (pinned C snapshot, reviewed once).

**End state:** engine-core, engine-persist, engine-animation, engine-renderer,
engine-slice are intended to be free of registry dependencies except for the
explicit platform-layer carve. Any front-page dependency claim must retain the
SDL3 and C-build-toolchain exceptions rather than say unqualified "no dependencies."
**Extended 2026-12-07:** the build/dev graph joins the
end state - `naga` eliminated by the hand-rolled WGSL shader compiler (DE-6
reopened; strictly after E-5 + the DE-4 rig gate; WGSL-only with the four legacy
GLSL shaders migrated first), `rhai` and `wasmi` never enter. The SDL3 carve is
the sole remaining registry surface. Ruling of record:
[Dependency rulings](#dependency-rulings).

## Physics: BUILD OUR OWN (owner-ratified) — deterministic by construction

Ruling: no physics dependency. The strategic reason beyond culture: **cross-platform
bit-identical physics** (fixed-order arithmetic discipline; the fixed-point option
fits the house "libm-free fixed-order" standing rule). Determinism must be proven for
the exact physics implementation and workload; middleware choices require evidence
rather than generalized claims about PhysX or all rollback-multiplayer games. Own
physics = wedge #4: replay-verified physics and rollback multiplayer out of the box.

**Already in engine-core (the collision layer, zero deps):** two-level broad-phase
grids (SIM-08: flat-in-K, occupied-only, fail-closed), narrow-phase
sweeps/segments/overlap, depenetration, the combat raycast index, the fixed-step
character controller.

**What remains (the dynamics layer — the largest single engineering commitment after
the editor):** rigid-body integration; a contact + joint constraint solver; island
sleeping; CCD; eventually ragdolls. Sequence: character controller (exists) →
rigid-body core → joints → CCD. The editor ships before full dynamics. Everything
hand-rolled under engine-core's zero-dep rule — the work this codebase's audit culture
is unusually good at surviving.

## Dependency rulings

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FUTURE-DEPS-AT-SCALE.md)

**Status:** owner-ratified 2026-12-07 (the owner's direct rulings, taken after the
foundation-audit landings and two cost investigations - the shader-compiler
replacement pricing and the WASM-interpreter security analysis). Base tree
`d91d06a` (main, PR #200). This doc is the ruling of record for the dependency
end-state. It **amends** [FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md)
(the D-EE-13 ladder) and **reopens DE-6** (the dated 2026-12-07 section in
[RULINGS.md](RULINGS.md); register: the E-6 row in
[PROGRAM-REGISTER.md](PROGRAM-REGISTER.md)).

**The end state in one sentence:** every crate in the workspace is hand-rolled or
path-internal **except the SDL3 carve** - `sdl3`, `sdl3-sys`, `sdl3-src`, and their
own transitive tree (`bitflags`, `libc`, `windows-link` on Windows targets, the C
build toolchain `cc`/`cmake`/`pkg-config`/`vcpkg`/`find-msvc-tools`), verified at
`d91d06a` by `cargo tree -i` over each survivor.

### 1. The rulings (the owner's, 2026-12-07, correctable by the owner alone)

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

### 2. The end-state ledger (measured at `d91d06a`)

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
decompositions in [Census baseline](#census-baseline) account for
every external crate - no stragglers exist.

### 3. Why hand-roll the interpreter - the evidence

The advisory record of the mature implementations (retrieved 2026-12-06/07 from
the GHSA/RUSTSEC/NVD databases):

| Implementation | Class | The record |
|---|---|---|
| wasmtime | JIT (Cranelift) | two 9.9-severity sandbox escapes, 2026-10 (CVE-2026-115889 value-numbering field overflow; CVE-2026-115893 ARM64 `br_table` branch reach), plus CVE-2021-32629 (sign/zero-extend miscompile) |
| wasmi | interpreter, Rust | GHSA-75jp-vq8x-h4cq **Critical** OOB write (2024-03; host-to-guest calls >128 params; `unsafe` stack-slot arithmetic) - CVE-2024-28123; CVE-2025-66627 / GHSA-g4v2-cjqp-rfmq **High** use-after-free in linear memory (2025-12; guest-triggered memory growth; `unsafe` custom memory) - patched after an 8-week professional audit (Runtime Verification, 2024) that concluded the codebase was in excellent shape; GHSA-qrr7-2g7f-r9rg **High** decode bug (2026-11) |
| wasm3 | interpreter, C | a years-long CVE tail of memory corruption; unmaintained |
| wasm2c | C translation | CVE-2026-90648 full sandbox escape (the "table flip", 2026-09) |

The reading: **implementation strategy and audit history both affect risk.**
JIT code generation and `unsafe` optimization code deserve particular scrutiny;
wasmi's own memory-safety failures live in custom linear memory and raw
instruction-pointer arithmetic, while C implementations carry a different
memory-safety burden. A house interpreter written in pure safe Rust under
`unsafe_code = "deny"` removes important memory-error classes in its safe code,
but does not prove the absence of logic bugs, host-boundary flaws, denial of
service, or every sandbox-escape class.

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

### 4. Why hand-roll the shader compiler (the E-6 charter)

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

**Original charter expectation (superseded by E6-4):** the arc initially expected
every `.spv` and SPIR-V digest pin to move with measured rationale. E6-4 later
proved the house emitter byte-identical to pinned naga 29.0.4 for the measured
corpus, so the current contract is the recorded-digest oracle rather than the
claim that byte identity is impossible. "Valid SPIR-V" is still not "renders
identically": the
closing owner-rig pixel-identity session across the corner routes on the
physical GPU is mandatory (ruling 6). No precompiled-blob interim (ruling 5);
the blob mechanism stays recorded in the DE-6 seed row as feasible-but-not-taken.

The full lane brief is written at dispatch time (the lightweight-source law);
this section is the charter.

### 5. The difficulty taxonomy (the calibration for every future dependency call)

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

Calibration: Unreal, Unity, Godot, and Creation illustrate different amounts of
engine-owned technology; they are calibration examples, not proof of
zero-runtime-dependency cores. Epic staffs its shader compiler, and Godot owns
both its Vulkan layer and shading-language compiler. The ownership bill scales
with ambition. For this house, deterministic arithmetic is most valuable when
every line is owned and measured - the F04 trig lane is the current small
example (host libm variance is the hazard, not a universal law about other
engines).

### 6. The ownership bill (what the house accepts, permanently)

Two language implementations owned forever, each with a standing obligation:
the interpreter's self-sustained fuzzing, and the shader compiler's
GPU-verified recurrence (every renderer feature needing a new shader construct
becomes compiler work first). The security-sensitive-execution caveat of the
global standards (prefer mature audited implementations) is consciously
accepted for the interpreter on the evidence of section 3: the spec test
suite, pure safe Rust under `unsafe_code = "deny"`, and deployment-time process
isolation substitute for third-party audit - and the mature option's own
advisory record shows it is differently risky, not categorically safer.

### 7. Sequencing snapshot (2026-12-07)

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

### 8. Determinism alignment

WASM float semantics are specified by the standard - guests replay
bit-identically inside the deterministic spine, and a house interpreter puts
that guarantee under house arithmetic (the NaN edge is avoided by the standing
finite-validation admission rules, per the ladder's original argument, now
under house code rather than a registry version). The shader compiler emits
byte-identical SPIR-V by construction (fixed ID allocation, fixed instruction
order). Both hand-rolls also remove registry-version drift as a nondeterminism
source - the pinned-compiler pin ("naga unchanged") becomes unnecessary because
there is no compiler to pin.

## Census baseline

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-baseline.md)

### December 8 measurement

The [E-0 snapshot](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-baseline.md) records the original counts
at `bb80fe0`. The December 8 measurement follows E-1 through E-4.
**E-5 (the ash elimination) is in flight and `ash` remains
declared until it closes; E-6 (the hand-rolled WGSL shader compiler) begins
only after E-5 + DE-4 and `naga` remains until it closes; the SDL3 carve
(`sdl3`/`sdl3-sys`/`sdl3-src` + `bitflags`/`libc`/`windows-link` + the C build
toolchain) is the sole sanctioned registry surface** (the 2026-12-07
FUTURE-DEPS-AT-SCALE ruling — the rulings live in the Dependency rulings
section above; the original `FUTURE-DEPS-AT-SCALE.md` is readable at
`4d0fd29`).

#### The census, remeasured at this tree

`bash scripts/dep-census.sh` at `983efa4` (the wave-2d branch head at Ergo
review — a reachable commit; re-confirmed 2026-12-09 after the review
fixes, none of which touch a manifest or lock, so the dependency graph is
unchanged), clean tree; the workflow's Linux target configuration —
x86_64-unknown-linux-gnu, the host resolution the pins describe — exit 0,
all five green:

| Shape | MEASURED (2026-12-08, ×1 run, gate exit 0) | E-0 snapshot (`bb80fe0`) |
|---|---|---|
| default (sqlite + presentation) | **7** | 30 |
| presentation, no sqlite | **7** | 22 |
| local-only (`--no-default-features`) | **0** | 15 |
| default incl. build-deps | **45** | 62 |
| Cargo.lock unique externals | **55** | 81 |

The gate's own pins (`scripts/dep-census.sh` `expected_*`: 7/7/0/45/55) match
the remeasurement — the E-4 re-pin held from `26498ea` through this tree.
Evidence: `~/.local/state/opencode/wave-2d-evidence/fa01-census-rerun.log`
and the Ergo-review re-run `fa01-ergo-census-rerun.log`.

#### The feature graph, audited against the manifests (2026-12-08)

The seven default-shape externals and their referrers (`cargo tree -i`,
default shape; the presentation-no-sqlite shape resolves the IDENTICAL set —
E-4's "default equals the presentation tree" holds, the SQLite provider
carries zero registry crates):

| External | Referrer chain | Disposition |
|---|---|---|
| `ash` 0.38.0 | engine-renderer | **E-5's target — present until E-5 closes** |
| `libloading` 0.8.9 | ash | leaves with E-5 (the raw-handle seam) |
| `cfg-if` 1.0.5 | libloading, ash | leaves with E-5 (no other referrer in the graph) |
| `bitflags` 2.13.2 | sdl3 | the SDL3 carve |
| `libc` 0.2.191 | sdl3 (+ the C toolchain) | the SDL3 carve |
| `sdl3` 0.20.0 | engine-renderer, engine-shell | the SDL3 carve |
| `sdl3-sys` 0.7.2+SDL-3.4.18 | engine-renderer, engine-shell, sdl3 | the SDL3 carve |

- **local-only = 0** — the campaign's named ZERO, re-confirmed: the
  headless local-only product shape carries NO registry crates (the graph is
  the four engine crates alone).
- **build-deps delta over default = 38** — `naga` 29.0.4 + its tree (the
  shader compiler: `indexmap`, `hashbrown` ×2 resolved, `syn` ×2, `half`,
  `zerocopy`, ...) + the SDL3 C build tooling (`cmake`, `cc`, `pkg-config`,
  `vcpkg`, `sdl3-src`, ...). **`naga` is build-graph-only and remains until
  E-6 closes** (DE-6 reopened; sequenced after E-5 + DE-4).
- **engine-persist carries ZERO registry dependencies** post-E-4 (the
  vendored SQLite 3.54.1 amalgamation through its own zero-dependency FFI).
- Manifest cross-check: `engine-slice` `default = ["sqlite", "presentation"]`,
  `presentation = ["dep:engine-renderer", "dep:engine-shell"]` (the two
  graphics edges resolve only through it); `engine-renderer` declares `ash`,
  `sdl3`, `naga` (build) + `naga` (dev); `engine-shell` declares `sdl3`,
  `sdl3-sys`. No manifest declares a dependency the census does not see.

#### Duplicate-version families, per removal (2026-12-08)

`cargo tree -d` (default shape and the build-inclusive graph resolve
identically) + the lock's multi-version name families, remeasured:

| Family | Present versions | Referrer chain | Leaves with |
|---|---|---|---|
| `hashbrown` ×3 | 0.16.1, 0.17.1, 0.15.5 | 0.16.1 ← naga (direct build-dep); 0.17.1 ← indexmap ← naga; 0.15.5 ← petgraph ← naga's OPTIONAL analysis path (lock-only, unresolved on this host) | **E-6 (all three)** |
| `foldhash` ×2 | 0.2.0, 0.1.5 | 0.2.0 ← hashbrown 0.16.1; 0.1.5 ← hashbrown 0.15.5 (the petgraph path, lock-only) | **E-6 (both)** |
| `syn` ×2 | 2.0.119, 3.0.9 | 2.0.119 ← zerocopy-derive ← zerocopy ← half ← naga; 3.0.9 ← thiserror-impl ← thiserror ← naga | **E-6 (both)** |

- **E-5 (ash) removes NO duplicate family** — ash's tree (`ash`,
  `libloading`, `cfg-if`) carries no duplicated name.
- **E-6 (naga) removes ALL THREE remaining families** — every referrer
  chain roots at naga (direct, via indexmap, or via the optional petgraph
  path). After E-6 the lock carries no multi-version family of these three.
- The rusqlite-side duplicates left with **E-4 (LANDED, PR #202, `26498ea`)**
  — confirmed: no rusqlite-side referrer remains in the lock (the wasm
  sqlite-wasm-rs stack and its support crates are gone; the lock census
  70→55 measured at that landing). The register's NOV29-SHELL-20 row
  ("syn 2/3, hashbrown ×3, foldhash ×2") is therefore accurate for the
  POST-E-4 tree, and its "most leave with E-4" half is complete: what
  remains is entirely naga-side, and E-6 takes all of it.
- `sdl3-sys` appears twice in the `cargo tree -d` output at the SAME version
  (0.7.2+SDL-3.4.18, reached via engine-renderer / engine-shell / sdl3 and
  sdl3's build-dep) — a multi-path listing, NOT a version duplicate; the
  lock carries exactly one `sdl3-sys`.

#### The current-facing defect this section answers (FA-01)

`docs/engineering-excellence/README.md`'s engagement paragraph (lines
57-62 at this tree) still describes the campaign as "executed to its end
state: all five registry targets (`ash`, `rusqlite`, `sha2`, `bytemuck`,
`font8x8`) gone from the five engine crates" — while `ash` remains declared
(E-5 in flight) and `naga` until E-6. **The README correction is
orchestrator-owned** (README/register edits go through the orchestrator, per
the wave-2d brief); the prepared text for that landing:

> **GOVERNING ENGAGEMENT SINCE 2026-12-06 (depelim, at main `bb80fe0`):** the
> **dependency-elimination campaign** — the owner-ratified D-EE-13 ladder
> ([FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md)) — IN FLIGHT:
> `font8x8`, `bytemuck`, `sha2` and `rusqlite` are gone (E-1/E-2/E-3/E-4
> landed; the local-only product build is at ZERO external registry crates);
> **`ash` remains until E-5 closes and `naga` (build-graph-only) until E-6
> closes**; SDL3 is the one owner-carved exception. The measured census at
> the current tree is 7/7/0/45/55 (default / presentation / local-only /
> build-deps / lock — `scripts/dep-census.sh`, re-run 2026-12-08); the
> historical E-0 baseline (30/22/15/62/81 at `bb80fe0`) is labeled by tree
> in this baseline. Owner brief of record:
> `OWNER-BRIEF-2026-12-05-DEPELIM.md`.

Every number in this section is a remeasured actual with its command, tree
and exit status; nothing is inherited from the E-0 table or the brief's
estimates. Evidence logs: `fa01-census-rerun.log`,
`fa01-feature-graph-audit.log`, `fa01-duplicate-families.log` (all under
`~/.local/state/opencode/wave-2d-evidence/`).

---

Every number below was MEASURED by this lane at this tree (the brief's §3
re-measure law: "never inherit this brief's numbers unmeasured"). Where the
brief's §2/§5 estimates diverge from the measurements, the divergence is
recorded with its reconciliation — never silently repined, never
reinterpreted. The census gate (`scripts/dep-census.sh`, wired into
`engine-ci.yml` by this lane) pins the original record's Part A values
(`depelim-baseline.md` §A, readable at `4d0fd29` via the Original-record
permalink at this section's head); the count-gate selftest enforces the
§A.4 arithmetic and the gate's structural shape.

---

## Vulkan migration

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-e5-design.md)

Owner brief `OWNER-BRIEF-2026-12-05-DEPELIM.md` §9 (E-5.1: design doc →
owner ratification before ANY implementation); rulings row DE-3. This
document tables the design for the owner's ruling. It consumes the E-5.0
inventory ([docs/depelim-e5-inventory.md](#vulkan-inventory), landed
at main `2a62023`) — every scope number below is that inventory's
measurement, re-derived at nothing.

**No E-5.2..n lane dispatches before the ruling lands in
`docs/depelim-rulings.md`.** Nothing in this document is implemented,
branched, or scheduled by existing it.

### 1. The measured scope the design must cover (from the inventory)

- **The wrapper surface** (RE-PINNED 2026-12-09 to the 99-command
  re-census — the inventory §3's re-measurement note; the original
  line-regex histograms undercounted multiline method chains):
  Entry 2 methods / 4 sites; Instance 9 commands (+ `handle`) / 16+
  sites; Device 74 / 430+ sites. Plus the bootstrap:
  `loader_stack::open()` acquires the entry by exactly two forms
  (the hand-rolled `Entry::open_by_name` / `Entry::open_by_path` —
  the system + bundled arms the original `Entry::load()` /
  `Entry::load_from(&loader)` formed).
- **The extension loaders**: khr::surface 5 fns / 9+ sites (the
  re-census added `vkGetPhysicalDeviceSurfaceCapabilitiesKHR` ×2 —
  swapchain.rs:149/456);
  ext::debug_utils 2 fns / 5 sites; khr::swapchain 5 fns / 8 sites
  (create_swapchain, get_swapchain_images, acquire_next_image ×2,
  queue_present ×3, destroy_swapchain).
- **Queues carry no receiver methods** — they ride as arguments
  (`device.queue_submit(ctx.graphics_queue, …)`,
  `swapchain_ext.queue_present(ctx.graphics_queue, …)`). Queues are
  therefore plain handle types in the new module.
- **The type surface**: 159 unique `vk::`-qualified symbols over 21
  files (2,416 lines / 2,474 occurrences), plus their transitive
  parameter/field closure.
- **The version pins**: the renderer requests **Vulkan 1.1**
  (`context.rs:440`, `vk::make_api_version(0, 1, 1, 0)` — unchanged, the
  tie-break law: no version bumps); ash is locked `0.38.0+1.3.281`, so
  the **registry cross-check pin is spec 1.3.281**.
- **The census stake**: the final landing removes `ash` AND its
  `libloading` edge (one elimination, two registry crates out of every
  presentation-carrying shape; the sdl3 `ash` feature leaves with it).

### 2. The FFI core (module layout, the loaders, the bootstrap, the seam)

A new module tree `crates/engine-renderer/src/vulkan/ffi/`, declared
from `vulkan.rs`:

- `ffi/platform.rs` — the hand-rolled library loading, **raw extern
  blocks, zero new dependencies** (the DE-3 law: no `libloading`):
  `cfg(unix)` declares `dlopen`/`dlsym`/`dlclose`/`dlerror`; `cfg(windows)`
  declares `LoadLibraryA`/`GetProcAddress`/`FreeLibrary`. A `LibraryHandle`
  owns the open handle with the fail-closed refusal surface
  (`RendererError::NoLoader`, the loader_stack law).
- `ffi/types.rs` — the `repr(C)` transcriptions (§4).
- `ffi/tables.rs` — the function-pointer tables (§3).
- `ffi/wrappers.rs` — the Entry/Instance/Device wrappers (§6).

**The bootstrap chain** (what replaces ash's `Entry`):

1. `LibraryHandle::open_by_name(soname)` — the system arm
   (`libvulkan.so.1` / `vulkan-1.dll` / the macOS loader name) — or
   `LibraryHandle::open_by_path(path)` — the bundled arm.
2. `dlsym`/`GetProcAddress` → **`vkGetInstanceProcAddr`** (the one
   symbol loaded raw from the library; the loader's own entry point).
3. The entry-level commands (`vkEnumerateInstanceExtensionProperties`,
   `vkCreateInstance`) via `vkGetInstanceProcAddr(NULL, name)`.
4. The instance table via `vkGetInstanceProcAddr(instance, name)`.
5. The device table via `vkGetDeviceProcAddr(device, name)` — the
   dispatch-correct path for device-level commands; the exact choice
   ash makes is verified as a cross-check at implementation, and any
   divergence is stop-and-record.

**The seam**: `loader_stack::open()` keeps its signature, contract, and
the whole `StackPlan` machinery (the scan, the plan, the refusals, the
ICD self-configuration, the SDL arm — all untouched); only the two
`Entry` acquisition forms swap to the hand-rolled bootstrap. The
module's 887-line RATIFIED record (pp2m) survives verbatim; the
`open_sdl_loader` arm already calls raw `sdl3::sys::vulkan` and is
untouched.

### 3. The function-pointer tables

One table struct per wrapper level, fields typed
`unsafe extern "system" fn(…) -> …` over the transcribed types:

- **`EntryTable`** — the measured 2 entry commands + the proc-address
  bootstrap itself.
- **`InstanceTable`** — the re-census's 9 instance commands
  (`vkCreateDevice`, `vkEnumeratePhysicalDevices`,
  `vkEnumerateDeviceExtensionProperties`,
  `vkGetPhysicalDeviceProperties`,
  `vkGetPhysicalDeviceImageFormatProperties`,
  `vkGetPhysicalDeviceQueueFamilyProperties`, `vkDestroyInstance`, …)
  + the device-level fetch path (`vkGetDeviceProcAddr` — loaded via
  GIPA with a valid instance: it is NOT one of the spec's four global
  commands, so GIPA(NULL) is not the spec-legal fetch; ash's exact
  chain).
- **`DeviceTable`** — the re-census's 74 device commands (the
  mechanical snake_case ↔ `vk*` mapping of the inventory's histogram:
  `free_memory` → `vkFreeMemory`, `cmd_pipeline_barrier` →
  `vkCmdPipelineBarrier`, `queue_submit` → `vkQueueSubmit`, …).
- **The three extension tables** (§5).

Total: **99 unique commands** (RE-PINNED 2026-12-09 to the re-census:
entry 2 + bootstrap 2 + instance 9 + device 74 + surface 5 +
debug_utils 2 + swapchain 5 — the original ~85 estimate (2 + 8 + 64 +
11) was the line-regex undercount; the inventory §3's
re-measurement note carries the methodology + the authoritative
command list). The lane enumerated the exact `vk*` names against the
registry (ash's tables as the cross-check), loads each with a
null-check, and refuses construction on any missing entry (fail-closed,
never a null-deref). The derivation rule is the design's commitment:
**a command enters the tables only if the inventory's call surface (or
the bootstrap chain) requires it** — no speculative coverage of the
Vulkan API.

### 4. The `repr(C)` transcription plan

- **Source of record: the Khronos Vulkan registry, Apache-2.0, pinned
  at spec 1.3.281** (ash's own pin — the cross-check alignment). ash's
  tables are a **cross-check only, never a source** (the DE-3 law;
  provenance stays registry-clean).
- **Per-type citation**: every transcribed type carries a doc comment
  naming its registry provenance and introduced-version (e.g. `/// VK
  1.0 · registry 1.3.281 · Khronos Vulkan registry, Apache-2.0`), the
  `font8x8`/SDL vendoring precedent's discipline.
- **The rules**: `#[repr(C)]` structs; `#[repr(transparent)]` handles
  over `NonNull<c_void>`; flags as plain newtype constants (no new
  dependencies); s-type arrays fixed `[T; N]`; every union the surface
  touches transcribed `#[repr(C)]` with the accessor discipline the
  registry defines.
- **The scope**: the 159 measured symbols plus the transitive
  parameter/field closure — enumerated by the implementation lane
  against the pinned registry, cross-checked against ash's definitions,
  with the count recorded at the lane (never extrapolated here). The
  binding constants the surface reads (`StructureType` tags, the
  `vk::Result` codes `vulkan.rs` maps) are part of the closure.
- **Byte-identity law**: transcribed layout is verified against ash's
  `size_of`/`align_of` for every type at the first FFI landing (a
  mismatch is stop-and-record) — the cross-check's one structural use.

### 5. The extension loaders

Three loader structs mirroring the measured shape (constructed at
`context.rs:568/569/760`, held in the context fields at `:67-69`):

- **`SurfaceLoader`** (khr::surface): `destroy_surface` (6 sites),
  `get_physical_device_surface_support`, `…_present_modes`, `…_formats`,
  and (the re-census's 5th command — RE-PINNED 2026-12-09)
  `…_capabilities_khr` ×2 (swapchain.rs:149/456).
- **`DebugUtilsLoader`** (ext::debug_utils): `create_debug_utils_messenger`,
  `destroy_debug_utils_messenger` (4 sites).
- **`SwapchainLoader`** (khr::swapchain): `create_swapchain`,
  `get_swapchain_images`, `acquire_next_image` (2),
  `queue_present` (3), `destroy_swapchain`.

Each holds its table (loaded through the instance/device proc-address
chain under the `VK_KHR_*`/`VK_EXT_*` names) plus the parent handle.
The extension absence refusal keeps the existing fail-closed shape.

### 6. The Entry/Instance/Device wrappers

Thin, lifetime-carrying, **exactly the measured method surface** (2/8/64
+ the loader constructors) — no speculative methods:

- **`Entry`** — the `LibraryHandle` + `EntryTable`; the two acquisition
  constructors (`open_by_name` / `open_by_path`) sit at the
  loader_stack seam.
- **`Instance`** — the handle + `InstanceTable`; destruction semantics
  match ash's exactly (the renderer calls `destroy_instance` explicitly
  at 7 sites — the wrapper's Drop behavior is verified against ash's
  at the first landing and never invents a second destroy).
- **`Device`** — the handle + `DeviceTable`; **queues are plain handle
  types** (no receiver methods measured; they ride as arguments).
- The error surface stays `RendererError::vk` (the existing typed
  mapping at `vulkan.rs`).

### 7. The sdl3 `ash`-feature re-point (EARLY — the arc's first landing)

The inventory bounds the coupling to the feature flag
(`Cargo.toml:32`) + exactly TWO wrapper consumers
(`context.rs:353` `vulkan_instance_extensions()` — extension NAMES, no
handle typing — and `context.rs:575`
`window.vulkan_create_surface(instance.handle())`). The re-point:

1. Drop `"ash"` from the sdl3 feature list.
2. `context.rs:575` passes the **raw instance handle** (the wrapper's
   `handle().as_raw()` form) to the surface-creation call.
3. The call's shape is a **lane verification with two candidate forms**:
   (a) sdl3's non-`ash` API exposes the raw-handle surface directly;
   (b) a direct `sdl3::sys::vulkan::SDL_Vulkan_CreateSurface` extern —
   the exact precedent already live at `loader_stack.rs:473`
   (`SDL_Vulkan_LoadLibrary` is raw sys today). Either form severs the
   type coupling; the lane picks the smaller surface and records it.

This landing is independent of the FFI core (it needs no new module —
ash remains the renderer's dependency until the final landing; only
the TYPE coupling to sdl3 dies here). Census effect: none (the tree
still carries ash; the feature flag is not a tree edge).

### 8. The migration order (module-by-module)

Principle: **one module per landing, switched wholly, seams at its pub
interfaces only**; the creation path migrates with the FFI core; leaves
before hubs; the largest draw passes late; the residue with its
consumers.

1. **L1 — the sdl3 re-point** (§7; bounded, first).
2. **L2 — the FFI core + the loader_stack seam + `context.rs`'s
   creation path** (the `:440`–`:760` cluster: instance/device/queue/
   loader construction). The first landing carrying the bootstrap
   teeth.
3. **L3.. — the consumers outward**: the small passes first
   (`scene_record` 19 → `sky_draw` 47 → `corner` 56 → `proxy_draw` 64),
   then the mid modules (`capture` 51, `swapchain` 61, `resources` 73,
   `context`'s residue 98, `staging` 163, `descriptors` 29,
   `textures` 186, `frame` 145, `pipelines` 271), then the large draw
   passes (`shadow_draw` 203, `skinned_draw` 219,
   `reflection_draw` 258, `post_draw` 405), with the type-literal
   residue (`config` 35, `scene_description` 7, `renderer.rs` 1,
   `vulkan.rs` 25) riding the landings that own their types. The exact
   sequence within a band is the lead's dispatch order, refined at
   each landing (the standing campaign flexibility), always one writer
   per file.
4. **The final landing — the ash removal**: `ash` (and `libloading`)
   leave `Cargo.toml`/`Cargo.lock`; every remaining seam dies with
   them. Carries the DE-4 rig gate.

### 9. The coexistence strategy (ash lives until the final landing)

- `ash` stays a dependency until the final landing (the DE-3 law); the
  hand-rolled module and ash coexist by **raw-handle seams**: a
  migrated module's pub interfaces convert handles to/from the raw
  form where they meet un-migrated callers (both sides already expose
  `as_raw`/`from_raw`-equivalents). The seams are temporary, named,
  and collapse as neighbors migrate; the final landing removes ash and
  every remaining seam atomically.
- **Rejected on the record**: type-aliasing ash's types from the new
  module (it would couple the migration to ash's definitions and
  undermine the registry-as-source provenance law).
- The `unsafe_code` discipline: the scoped, documented exception shape
  the engine already ratifies (SHELL-15, the E-2 pod precedent) —
  `ffi/` carries the scoped allow with per-block SAFETY comments; the
  transcribed types carry their provenance comments (§4).

### 10. The teeth (every landing; the final landing's rig gate)

- **Every landing**: the renderer shard **411/0/9 BOTH profiles**
  byte-identical; the capture/publication oracles EXACT; the fp/save
  UNMOVABLE pins untouched; fmt + clippy `-D warnings` 0; the census
  gate; the count pins moved only from measured actuals; **RED-first
  doctors at the new seams** (a doctored table entry or a transcribed
  field offset must turn the dependent battery RED before the landing
  is believed); the DE-5 determinism law on every pinned surface;
  SPIR-V pins untouched (naga unchanged).
- **The final landing only**: the DE-4 named owner-rig gate — the
  capture-publication byte-equality proofs (S1g, plain + composed),
  GPU timestamps live, the Vulkan allocation census byte-identical,
  the CD-05 corner route on the physical GPU. **No merge before the
  rig session**; CI/lavapipe is correctness-only (the paired protocol).

### 11. What this document is not, and the ask

No implementation, no branch beyond this doc, no dispatch, no
schedule. The ask recorded for the owner: **ratify this design or
amend it** — the module layout and bootstrap chain (§2), the table
derivation rule and the fail-closed loading (§3), the
registry-as-source transcription plan with the 1.3.281 pin (§4), the
loader/wrapper shapes (§5–§6), the sdl3 re-point as the first landing
with its two candidate call forms (§7), the migration order and the
raw-handle coexistence (§8–§9), and the per-landing teeth with the
DE-4 rig gate (§10). The ruling lands in `docs/depelim-rulings.md`
DE-3; no E-5.2..n lane exists before it.

## Vulkan inventory

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-e5-inventory.md)

Owner brief `OWNER-BRIEF-2026-12-05-DEPELIM.md` §9 (E-5.0: read-only, any
time after E-0); rulings row DE-3 gates the E-5.1 design doc and every
implementation lane after it. This document is the measured foundation the
E-5.1 design doc will consume: the FULL used surface of `ash` in
engine-renderer, re-measured by the relay lead at main `2482eea`
(2026-12-06) with the baseline §B.4's own commands.

**The headline: the surface is UNMOVED through the E-1/E-2/E-3 landings.**
Every §B.4 number reproduces exactly (the E-0 baseline was measured at
`bb80fe0`; the font8x8/bytemuck/sha2 eliminations touched renderer files
but never a `vk::`-carrying line — verified by this re-measurement, not
assumed).

Nothing here dispatches anything: no E-5.2..n lane exists before the DE-3
ruling lands in `docs/depelim-rulings.md`.

### 1. The `vk::` surface — 2416 lines / 2474 occurrences / 21 files

| file | lines | occurrences |
|---|---|---|
| `config.rs` | 35 | 35 |
| `descriptors.rs` | 29 | 29 |
| `renderer.rs` | 1 | 1 |
| `scene_description.rs` | 7 | 7 |
| `textures.rs` | 186 | 195 |
| `vulkan/capture.rs` | 51 | 53 |
| `vulkan/context.rs` | 98 | 106 |
| `vulkan/frame.rs` | 145 | 148 |
| `vulkan/passes/corner.rs` | 56 | 59 |
| `vulkan/passes/post_draw.rs` | 405 | 411 |
| `vulkan/passes/proxy_draw.rs` | 64 | 64 |
| `vulkan/passes/reflection_draw.rs` | 258 | 264 |
| `vulkan/passes/scene_record.rs` | 19 | 19 |
| `vulkan/passes/shadow_draw.rs` | 203 | 208 |
| `vulkan/passes/skinned_draw.rs` | 219 | 223 |
| `vulkan/passes/sky_draw.rs` | 47 | 50 |
| `vulkan/pipelines.rs` | 271 | 273 |
| `vulkan/resources.rs` | 73 | 80 |
| `vulkan.rs` | 25 | 25 |
| `vulkan/staging.rs` | 163 | 163 |
| `vulkan/swapchain.rs` | 61 | 61 |

The brief §2's "1,145 refs / 13 files" reconciles exactly as the
non-`passes/` subset: 1145 lines over 13 files (config +
descriptors + renderer + scene_description + textures + capture + context
+ frame + pipelines + resources + staging + swapchain + vulkan.rs); the
inventory carries the FULL 21-file surface per the E-0 finding.

**159 unique `vk::`-qualified symbols** (sorted; the test files
introduce no new ones):

`vk::AccessFlags`, `vk::ApplicationInfo`, `vk::AttachmentDescription`, `vk::AttachmentLoadOp`, `vk::AttachmentReference`, `vk::AttachmentStoreOp`
`vk::BlendFactor`, `vk::BlendOp`, `vk::Bool32`, `vk::BorderColor`, `vk::Buffer`, `vk::BufferCopy`
`vk::BufferCreateInfo`, `vk::BufferImageCopy`, `vk::BufferMemoryBarrier`, `vk::BufferUsageFlags`, `vk::ClearColorValue`, `vk::ClearDepthStencilValue`
`vk::ClearValue`, `vk::ColorComponentFlags`, `vk::ColorSpaceKHR`, `vk::CommandBuffer`, `vk::CommandBufferAllocateInfo`, `vk::CommandBufferBeginInfo`
`vk::CommandBufferLevel`, `vk::CommandBufferResetFlags`, `vk::CommandBufferUsageFlags`, `vk::CommandPool`, `vk::CommandPoolCreateFlags`, `vk::CommandPoolCreateInfo`
`vk::CompareOp`, `vk::CompositeAlphaFlagsKHR`, `vk::CullModeFlags`, `vk::DebugUtilsMessageSeverityFlagsEXT`, `vk::DebugUtilsMessageTypeFlagsEXT`, `vk::DebugUtilsMessengerCallbackDataEXT`
`vk::DebugUtilsMessengerCreateInfoEXT`, `vk::DebugUtilsMessengerEXT`, `vk::DependencyFlags`, `vk::DescriptorBufferInfo`, `vk::DescriptorImageInfo`, `vk::DescriptorPool`
`vk::DescriptorPoolCreateInfo`, `vk::DescriptorPoolSize`, `vk::DescriptorSet`, `vk::DescriptorSetAllocateInfo`, `vk::DescriptorSetLayout`, `vk::DescriptorSetLayoutBinding`
`vk::DescriptorSetLayoutCreateInfo`, `vk::DescriptorType`, `vk::DeviceCreateInfo`, `vk::DeviceMemory`, `vk::DeviceQueueCreateInfo`, `vk::DeviceSize`
`vk::DynamicState`, `vk::Extent2D`, `vk::Extent3D`, `vk::FALSE`, `vk::Fence`, `vk::FenceCreateFlags`
`vk::FenceCreateInfo`, `vk::Filter`, `vk::Format`, `vk::FormatFeatureFlags`, `vk::Framebuffer`, `vk::FramebufferCreateInfo`
`vk::FrontFace`, `vk::GraphicsPipelineCreateInfo`, `vk::Handle`, `vk::Image`, `vk::ImageAspectFlags`, `vk::ImageCreateFlags`
`vk::ImageCreateInfo`, `vk::ImageLayout`, `vk::ImageMemoryBarrier`, `vk::ImageSubresourceLayers`, `vk::ImageSubresourceRange`, `vk::ImageTiling`
`vk::ImageType`, `vk::ImageUsageFlags`, `vk::ImageView`, `vk::ImageViewCreateInfo`, `vk::ImageViewType`, `vk::IndexType`
`vk::InstanceCreateFlags`, `vk::InstanceCreateInfo`, `vk::MemoryAllocateInfo`, `vk::MemoryBarrier`, `vk::MemoryMapFlags`, `vk::MemoryPropertyFlags`
`vk::Offset2D`, `vk::Offset3D`, `vk::PhysicalDevice`, `vk::PhysicalDeviceType`, `vk::Pipeline`, `vk::PipelineBindPoint`
`vk::PipelineCache`, `vk::PipelineCacheCreateInfo`, `vk::PipelineColorBlendAttachmentState`, `vk::PipelineColorBlendStateCreateInfo`, `vk::PipelineDepthStencilStateCreateInfo`, `vk::PipelineDynamicStateCreateInfo`
`vk::PipelineInputAssemblyStateCreateInfo`, `vk::PipelineLayout`, `vk::PipelineLayoutCreateInfo`, `vk::PipelineMultisampleStateCreateInfo`, `vk::PipelineRasterizationStateCreateInfo`, `vk::PipelineShaderStageCreateInfo`
`vk::PipelineStageFlags`, `vk::PipelineVertexInputStateCreateInfo`, `vk::PipelineViewportStateCreateInfo`, `vk::PolygonMode`, `vk::PresentInfoKHR`, `vk::PresentModeKHR`
`vk::PrimitiveTopology`, `vk::PushConstantRange`, `vk::QUEUE_FAMILY_IGNORED`, `vk::QueryPool`, `vk::QueryPoolCreateInfo`, `vk::QueryResultFlags`
`vk::QueryType`, `vk::Queue`, `vk::QueueFlags`, `vk::Rect2D`, `vk::RenderPass`, `vk::RenderPassBeginInfo`
`vk::RenderPassCreateInfo`, `vk::Result`, `vk::SUBPASS_EXTERNAL`, `vk::SampleCountFlags`, `vk::Sampler`, `vk::SamplerAddressMode`
`vk::SamplerCreateInfo`, `vk::SamplerMipmapMode`, `vk::Semaphore`, `vk::SemaphoreCreateInfo`, `vk::ShaderModule`, `vk::ShaderModuleCreateInfo`
`vk::ShaderStageFlags`, `vk::SharingMode`, `vk::SubmitInfo`, `vk::SubpassContents`, `vk::SubpassDependency`, `vk::SubpassDescription`
`vk::SurfaceCapabilitiesKHR`, `vk::SurfaceKHR`, `vk::SwapchainCreateInfoKHR`, `vk::SwapchainKHR`, `vk::ValidationFeatureEnableEXT`, `vk::ValidationFeaturesEXT`
`vk::VertexInputAttributeDescription`, `vk::VertexInputBindingDescription`, `vk::VertexInputRate`, `vk::Viewport`, `vk::WriteDescriptorSet`, `vk::api_version_major`
`vk::api_version_minor`, `vk::api_version_patch`, `vk::make_api_version`

### 2. The `ash::` direct paths — 39 grep tokens (38 code paths + the brace import)

| count | path |
|---|---|
| 27 | `ash::vk` |
| 3 | `ash::vk::Handle` |
| 2 | `ash::vk::Format::R8G8B8A8_UNORM` |
| 1 | `ash::vk::Format::R8G8B8A8_SRGB` |
| 1 | `ash::vk::Extent2D` |
| 1 | `ash::khr` |
| 1 | `ash::ext` |
| 1 | `ash::Entry` |
| 1 | `ash::Device` |
| 1 | `ash::` |

The `39` tokens = the baseline's 38 path-form occurrences plus
the brace-form import `use ash::{Device, Entry, Instance}`
(vulkan/context.rs:16), which the path-form census folds differently. The
two explicit type-path sites: `use ash::Entry` (vulkan/loader_stack.rs:92)
and `device: &ash::Device` (vulkan/staging.rs:1457). `use ash` import
sites: 34 across the surface.

### 3. The Entry/Instance/Device wrapper call surface (the FFI scope)

Methodology: histograms over `entry.` / `instance.` / `device.`
method-call tokens in engine-renderer/src (`grep -roh | sort | uniq -c`);
the ash-genuine subset is identified by ash-0.38 API membership, with
non-ash same-name locals excluded and named below. Per-site receiver
typing is E-5.1 design work; these are the measured bounds.

> **RE-MEASUREMENT NOTE (2026-12-09 — the 99-command re-census, E-5
> L2a/L2b).** The histograms and lists below are the ORIGINAL
> line-regex measurement: they grep `device\.[a-z_]*` per LINE and miss
> every multi-line method chain (the receiver ends its line,
> `.method(` starts the next). A receiver-typed multiline-aware
> re-census (each hit inspected against ash-0.38 API membership) finds
> **99 unique commands**: entry 2 + bootstrap 2 + instance 9 + device
> 74 + surface 5 + debug_utils 2 + swapchain 5. The authoritative
> command list + the closure enumeration live in the durable evidence
> (`~/.local/state/opencode/wave-e5-evidence/l2a-tools/command-list.txt`
> + `closure-report.txt`), including the per-command additions.
> Confirmed example sites: `create_graphics_pipelines` ×14
> (pipelines.rs ×5 + the pass families ×9), `wait_for_fences` ×8,
> `map_memory` ×2 (resources.rs); the device additions also include
> `free_command_buffers` ×5, `begin_command_buffer`/`end_command_buffer`
> ×4 each, `create_semaphore` ×3, `reset_fences`/
> `destroy_pipeline_cache`/`cmd_reset_query_pool` ×1. The
> unique-command counts below are RE-PINNED to the re-census; the site
> histograms remain the original measurement (the re-census also found
> additional sites for several existing commands — e.g. `queue_submit`
> 1→5, `cmd_bind_vertex_buffers` 8→17, `destroy_pipeline_layout`
> 10→17 — same line-regex cause; only the unique-command set matters
> for the tables).

**The bootstrap (what the hand-rolled FFI replaces first):**
`vulkan/loader_stack.rs::open() -> Result<Entry, RendererError>` (:364)
acquires ash's `Entry` by exactly two forms — `Entry::load()` (:388, the
platform default search) or `Entry::load_from(&loader)` (:406, the
explicit bundled path). The module (887 lines, the pp2m RATIFIED record)
opens BOTH entry points — ash's `Entry` and SDL's
`SDL_Vulkan_LoadLibrary` handle — under the ordering contract: SDL holds
the loader open before the window's `vulkan_instance_extensions` query.

**Entry methods — 2 unique / 4 sites:** `enumerate_instance_extension_properties` ×2,
`create_instance` ×2. (Excluded: `entry.is_finite` ×4 — float locals, not
ash.)

**Instance methods — 9 unique Vulkan commands (+ `handle`) / 16+ sites
(RE-PINNED to the re-census — see the note above):** `create_device`,
`enumerate_physical_devices`, `enumerate_device_extension_properties`,
`get_physical_device_properties` ×2,
`get_physical_device_image_format_properties` ×2,
`get_physical_device_queue_family_properties`,
`get_physical_device_format_properties` ×3 (context.rs:2183-2200, the
depth-format selection — added by the re-census),
`get_physical_device_memory_properties` ×1 (resources.rs:36-37,
memory-type selection — added by the re-census), `destroy_instance` ×7,
`handle` ×1 (the raw-handle pass to SDL's surface creation,
context.rs:575). (Excluded: `instance.validate` ×3, `instance.spans` ×1,
`instance.is_dense` ×1 — scene locals.)

**Device methods — 74 unique (RE-PINNED to the re-census — the
histogram below is the ORIGINAL 64-command line-regex measurement; see
the note above) / 430+ sites**, the full histogram:

| method | sites | method | sites |
|---|---|---|---|
| `device.free_memory` | 39 | `device.destroy_buffer` | 37 |
| `device.destroy_pipeline` | 29 | `device.unmap_memory` | 23 |
| `device.destroy_shader_module` | 20 | `device.cmd_pipeline_barrier` | 18 |
| `device.update_descriptor_sets` | 15 | `device.cmd_draw` | 15 |
| `device.destroy_descriptor_pool` | 14 | `device.create_pipeline_layout` | 14 |
| `device.cmd_bind_descriptor_sets` | 13 | `device.destroy_pipeline_layout` | 10 |
| `device.get_fence_status` | 8 | `device.cmd_bind_vertex_buffers` | 8 |
| `device.cmd_bind_pipeline` | 8 | `device.get_image_memory_requirements` | 7 |
| `device.destroy_fence` | 7 | `device.cmd_set_viewport` | 7 |
| `device.get_buffer_memory_requirements` | 6 | `device.destroy_descriptor_set_layout` | 6 |
| `device.cmd_set_scissor` | 6 | `device.cmd_end_render_pass` | 6 |
| `device.cmd_begin_render_pass` | 6 | `device.destroy_render_pass` | 5 |
| `device.destroy_image_view` | 5 | `device.create_render_pass` | 5 |
| `device.cmd_copy_buffer_to_image` | 5 | `device.allocate_descriptor_sets` | 5 |
| `device.device_wait_idle` | 4 | `device.destroy_image` | 4 |
| `device.create_sampler` | 4 | `device.create_buffer` | 4 |
| `device.bind_image_memory` | 4 | `device.bind_buffer_memory` | 4 |
| `device.destroy_semaphore` | 3 | `device.destroy_command_pool` | 3 |
| `device.create_image_view` | 3 | `device.create_descriptor_set_layout` | 3 |
| `device.create_command_pool` | 3 | `device.cmd_push_constants` | 3 |
| `device.cmd_draw_indirect` | 3 | `device.cmd_draw_indexed` | 3 |
| `device.allocate_command_buffers` | 3 | `device.destroy_sampler` | 2 |
| `device.destroy_framebuffer` | 2 | `device.destroy_device` | 2 |
| `device.create_image` | 2 | `device.create_framebuffer` | 2 |
| `device.create_descriptor_pool` | 2 | `device.cmd_write_timestamp` | 2 |
| `device.cmd_update_buffer` | 2 | `device.cmd_copy_image_to_buffer` | 2 |
| `device.cmd_copy_buffer` | 2 | `device.cmd_bind_index_buffer` | 2 |
| `device.reset_command_buffer` | 1 | `device.queue_submit` | 1 |
| `device.get_query_pool_results` | 1 | `device.get_device_queue` | 1 |
| `device.destroy_query_pool` | 1 | `device.create_shader_module` | 1 |
| `device.create_query_pool` | 1 | `device.create_pipeline_cache` | 1 |
| `device.create_fence` | 1 | `device.allocate_memory` | 1 |

(The `device.queue_submit` site is the v1_0 raw-command form taking the
queue as its first argument — frame.rs:1787
`ctx.device.queue_submit(ctx.graphics_queue, &[], fence)` — a genuine
Device-table call.)

### 4. The extension loaders (the FFI surface's first consumers)

- `khr::surface::Instance::new(&entry, &instance)` — context.rs:568
- `ext::debug_utils::Instance::new(&entry, &instance)` — context.rs:569
- `khr::swapchain::Device::new(&instance, &device)` — context.rs:760
- the context fields carrying them: context.rs:67-69

### 5. The tests (the migration companions) — 3 files, 57 lines / 59 occurrences

`tests/capture_publication_witness.rs` 19/21, `tests/color_contract.rs`
36/36, `tests/scene_replacement.rs` 2/2. The brief §2's "~32 test refs"
stands as the E-0-recorded divergence (measured 59; recorded, not
repined).

### 6. The named sdl3-ash coupling (the re-point surface — bounded)

`crates/engine-renderer/Cargo.toml:32`:

`sdl3 = { version = "=0.20.0", default-features = false, features = ["build-from-source-static", "ash"] }`

— the `ash` feature makes sdl3's `VkInstance`/`VkSurfaceKHR` types alias
ash's handles directly (the manifest comment at :30-31). The consumers
(the entire re-point surface):

- context.rs:353 — `.vulkan_instance_extensions()` (the SDL extension
  names query feeding instance creation)
- context.rs:575 — `window.vulkan_create_surface(instance.handle())`
  (surface creation from ash's raw instance handle)
- loader_stack.rs:473 —
  `sdl3::sys::vulkan::SDL_Vulkan_LoadLibrary(raw_path)` (ALREADY a raw
  sys call — no ash typing rides it)

The re-point is therefore TWO wrapper calls plus the feature flag (and
whatever handle plumbing those two sites carry) — bounded, early in the
arc per the brief ("the sdl3 re-point early").

### 7. The loader records (consumed first, per the brief)

- `vulkan/loader_stack.rs` — 887 lines, the pp2m RATIFIED record (the
  recorded trade lives at
  [P2 macOS runtime](DECISIONS.md#p2-macos-runtime)): the
  bundled-stack detection, the self-configuration, the fail-closed
  refusals, both loader entry points, the ordering contract. The FFI
  bootstrap's home.
- `.github/workflows/macos-molvk-research.yml` — 62 lines, the read-only
  non-gating research probes of the hosted macOS runner (SDK/MoltenVK
  availability, brew formulas, LunarG reachability); workflow_dispatch
  only.

### 8. The census position

`ash` + its `libloading` edge sit in every presentation-carrying shape
(the post-E-2 census on main: 15/7/0/51/70). The final ash-removal
landing takes both out of every tree shape; local-only is already ZERO
(E-3's named landing). Expected deltas are the E-5 lanes' own
measurements, never extrapolated here.

### What this document is not

No design, no implementation, no dispatch, no ruling. The E-5.1 design
doc (DE-3's deliverable — the FFI core, the function-pointer tables, the
`repr(C)` transcription plan from the Khronos registry, the
extension-loader shape, the Entry/Instance/Device wrappers, the
module-by-module migration order, the coexistence strategy, the sdl3
re-point) consumes this inventory and tables for the owner's
ratification; no E-5.2..n lane dispatches before that ruling lands in
`docs/depelim-rulings.md`.

## Vulkan ownership and seams

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-e5-l2-bootstrap.md)

### 1. The Drop/destroy ownership comparison (ash measured vs ours)

#### 1a. ash's measured posture (source-verified)

- **`ash::Entry` holds the library by `Arc`** — `entry.rs:18-24`:
  `pub struct Entry { static_fn, entry_fn_1_0, entry_fn_1_1, _lib_guard:
  Option<alloc::sync::Arc<Library>> }` (the `_lib_guard` at `entry.rs:23`,
  `#[cfg(feature = "loaded")]`). The Entry is `Clone` (`entry.rs:17`); the
  library stays open until the LAST Entry clone drops — then libloading's
  `Library::drop` runs `dlclose` (`libloading-0.8.9/src/os/unix/mod.rs:372-378`).
  **Entry has NO `Drop` impl of its own** — the close is the Arc's refcount
  reaching zero.
- **`ash::Instance` / `ash::Device` have NO Drop** — `instance.rs:14-20`
  (handle + three fn tables, nothing else), `device.rs:12-19` (handle +
  four fn tables). **Zero `impl Drop` in the entire ash 0.38.0+1.3.281
  source tree** (`grep -rn "impl Drop" ash-0.38.0+1.3.281/src/` = 0
  matches, verified at the L2b session). Destruction is ONLY via the
  explicit methods: `Instance::destroy_instance` (`instance.rs:391`),
  `Device::destroy_device` (`device.rs:991`). Dropping an ash Instance or
  Device destroys NOTHING — the handles leak by design until the renderer's
  explicit destroy calls run (the renderer's 7 `destroy_instance` + 2
  `destroy_device` sites — the inventory §3's measured count; the
  teardown manifest is the 7th-instance-site owner at runtime).
- **The consequence ash's posture encodes:** the `Entry` (library) must
  outlive every function pointer and every dispatchable handle's use —
  ash's own docs say it: "No Vulkan functions loaded directly or indirectly
  from this `Entry` may be called after it is dropped" (`entry.rs:41-42`,
  the `Entry::load` safety doc).

#### 1b. Our posture (the L2b wrappers)

- **`ffi::platform::LibraryHandle`** (`ffi/platform.rs:250-378`) — the
  owning `dlopen`/`LoadLibraryA` reference; `Drop` closes the library
  (`platform.rs:355-378`: `dlclose`/`FreeLibrary`, exactly-once, the OS
  reference-counted semantics documented there); `Clone` deliberately
  ABSENT (a second owner could close the library under live pointers —
  the minimal honest form; ash's `Arc` duplication existed for Entry
  clones this surface never makes). This is the ash `Arc<Library>` parity:
  one owner, close-on-last-drop, no user-level Drop.
- **`ffi::wrappers::Entry`** (`ffi/wrappers.rs`) — owns the `LibraryHandle`
  + the `EntryTable`; **NO Drop of its own** (the handle's Drop does the
  close — the same division as ash). The context's `entry` field IS the
  lifetime guard: `VulkanContext.entry` (`context.rs`'s field seam, the
  load-bearing never-read field with the item-level `dead_code` allow —
  the contract the field doc states). Drop order note: `entry` is the
  FIRST declared field, so at context drop the library closes BEFORE the
  instance/device veneer fields drop — sound because by then `destroy()`
  has run (every Vulkan object destroyed, no pointer can be called) and
  the veneer fields have no Drop of their own (nothing calls through them
  after the close). This is the ash-era order exactly (ash's `Entry` was
  the first field too; its Arc dropped the same way).
- **`ffi::wrappers::Instance` / `Device`** — the raw handle + table,
  **NO Drop** (ash's exact posture). `Instance::destroy_instance` /
  `Device::destroy_device` are the ONE destruction owners each (wrappers.rs
  — the method docs state the single-owner law). The render path calls
  them at exactly the sites the ash era called ash's equivalents: the
  partial-init ladders (our chain, §2 below) and the teardown manifest
  (L3h: OUR chain TOO — the manifest's cache/device/instance rungs
  flipped off the ash veneers; every rung's order unchanged); never
  twice on any path.
- **The extension loaders** (`SurfaceLoader` / `DebugUtilsLoader` /
  `SwapchainLoader` — the third lands at L3f) own no resources beyond the
  parent handle copy + the fn tables — nothing to drop; their destroy
  methods (`destroy_surface`, `destroy_debug_utils_messenger`,
  `destroy_swapchain`) are the single owners of their objects, called at
  the same sites as the ash era (the swapchain object's create/destroy
  lifecycle — including the recreation create+destroy cycle — is documented
  in the migration report's ownership table).

#### 1c. The optional-capability rule (the DebugUtils law)

`DebugUtilsTable` is the one table that does NOT refuse on a missing
entry (`ffi/tables.rs` — the optional-capability law, stated in the
struct doc + the load doc): constructed UNCONDITIONALLY — when
VK_EXT_debug_utils is off, its two entries load as guarded panic
trampolines (ash's exact posture for missing extension entry points —
ash's generated loaders install the same panic trampolines; verified at
`ash-0.38.0+1.3.281/src/extensions_generated.rs`'s `InstanceFn::load`
shape). Every call site guards exactly as the ash-era code did:
`create_debug_utils_messenger` ONLY when `validation_active` (the
instance was created with VK_EXT_debug_utils in the enabled list —
creation success implies the extension is supported AND enabled, so the
entry loaded); `destroy_debug_utils_messenger` ONLY when the messenger
handle is non-null (it exists only if create ran). Verified at the
context sites: the validation attempt chains the messenger create inside
`if want_validation` with `validation_active` set ONLY on success
(`context.rs`'s new(), the validation-attempt arm); the four destroy
sites all guard on the non-null messenger (the ladders + the teardown
manifest). Reach semantics: the trampolines are `extern "system"` — the
language's panic-at-the-FFI-boundary law makes a reached trampoline an
ABORT (a typed stop, never UB, never a null call) — unreachable by the
guards above. (The L2b session measured a related toolchain fact while
doctoring: Debug-formatting a NULL fn pointer crashes this rustc build —
a doctor-only artifact; the production path never holds a null fn
pointer, since every non-optional table refuses construction instead.)

The `SurfaceTable` is REQUIRED at load (fail-closed like the core
tables): the renderer's surface path is unconditional, and every surface
extension depends on VK_KHR_surface — a live surface implies the
extension implies all five pointers. The loader is constructed AFTER the
window surface exists (the creation cluster, `context.rs`'s new()) so
the fail-closed load is a true backstop and the pre-surface corner keeps
the SDL surface error as the user-facing refusal (the ash-era shape
exactly — the ash-era loaders were constructed pre-surface but could not
fail; the observable refusal sequence is unchanged).

### 2. The failure-path evidence (every rung, exactly once, correct owner)

The creation cluster (`VulkanContext::new`, `context.rs`) walks the
partial-init cleanup ladder (corrective finding G) unchanged in ORDER and
exactly-once discipline — now through the hand-rolled chain's owner for
each object. Every rung below is the migrated code at the L2b working
state (line numbers from the current tree):

| # | Failure point | Objects alive at the rung | Destroyed (in order) | Owners |
|---|---|---|---|---|
| 1 | SDL surface creation fails (`context.rs:648`) | instance | instance | `Instance::destroy_instance` (our chain) |
| 1a | **`InstanceTable::load` refuses after `vkCreateInstance` succeeded** (the Ergo review round's finding 3 — a loader present but missing one instance-level entry; `wrappers.rs`'s create rung) | instance | instance | `Instance::destroy_instance` resolved through the bootstrap's GIPA and called INSIDE the constructor (the wrapper created the handle and cannot return it — it is the one owner on this path; the handle never leaves the scope, so no caller can double-destroy). Witness: `failure_rungs::instance_table_failure_destroys_the_created_instance_exactly_once` (the scripted-GIPA battery). |
| 1b | `SurfaceLoader::new` refuses (the pathological arm — a spec-violating loader returning NULL for enabled extension functions; unreachable with a conforming loader: a live surface implies VK_KHR_surface implies all five pointers). **RESTATED at L3f** (seam 3's collapse): the ash `surface_ext` loader that used to own `vkDestroySurfaceKHR` on this arm is DEAD — the one-shot destroy fn now resolves through OUR instance GIPA chain (`instance.get_proc_addr(c"vkDestroySurfaceKHR")` — the same path `SurfaceLoader::new` walks; the 1a/5a create-succeeded/table-failed rungs' destroy-resolution precedent). If our own chain cannot resolve even that entry (the loader lies about the destroy command itself — a deeper violation), the surface CANNOT be released: a bounded leak confined to an arm unreachable with any conforming loader (the spec's object model wants children released before the parent; the refusal is typed and recorded here). | surface, instance | surface (best-effort — one-shot GIPA resolution), instance | surface: the `vkDestroySurfaceKHR` fn resolved one-shot through the instance's GIPA on this arm (the exactly-once law: ONE attempt, then the instance — never twice); instance: `Instance::destroy_instance` (our chain) |
| 2 | messenger creation fails (`context.rs:728-729`) | surface, instance | surface, instance | `SurfaceLoader::destroy_surface` + `Instance::destroy_instance` (our chain) |
| 3 | `pick_physical_device` errors (`context.rs:753-756`) | messenger?, surface, instance | messenger (if non-null), surface, instance | `DebugUtilsLoader::destroy_debug_utils_messenger` + surface/instance owners (our chain) |
| 4 | no qualifying device (`context.rs:766-769`) | messenger?, surface, instance | same as rung 3 | same as rung 3 |
| 5 | `create_device` errors (`context.rs:858-861`) | messenger?, surface, instance | same as rung 3 (the device does not exist — the failure is pre-construction) | same as rung 3 |
| 5a | **`DeviceTable::load` refuses after `vkCreateDevice` succeeded** (the Ergo review round's finding 3 — the device EXISTS but the table cannot load; without this rung the caller's ladder would destroy the INSTANCE with a live device attached — the spec's object-model violation the review named) | messenger?, surface, instance, DEVICE | messenger (if non-null), surface, instance + the DEVICE FIRST | `Device::destroy_device` resolved through the instance's GIPA (`vkDestroyDevice` is device-level but GIPA(instance) resolves any dispatchable command) and called INSIDE `create_device` — then the normal ladder rung for the caller's objects. Witness: `failure_rungs::device_table_failure_destroys_the_created_device_exactly_once`. |
| 5b | **`SwapchainLoader::new` refuses** (L3f — the fail-closed KHR_swapchain table load; unreachable with a conforming loader: VK_KHR_swapchain is enabled unconditionally by the device extension plan) | messenger?, device, surface, instance | messenger (if non-null), device, surface, instance | `DebugUtilsLoader` + `Device::destroy_device` (our chain) + `SurfaceLoader`/`Instance` owners (our chain) — the loader builds AFTER the device exists, so its refusal destroys the device it would have served. No scripted witness on this path (the load resolves through the live instance's GDPA — no injection seam); the fail-closed refusal ITSELF is witnessed at the table level: `a_missing_swapchain_table_entry_refuses_construction_naming_the_command`. |
| 6 | pipeline-cache creation fails (`context.rs:921-925`) | messenger?, device, surface, instance | messenger (if non-null), device, surface, instance | `DebugUtilsLoader` + `Device::destroy_device` (our chain) + surface/instance owners |
| 7 | the teardown manifest (`destroy()`, `context.rs:1791+`) | messenger?, pipeline_cache, device, surface, instance | messenger (if non-null) → pipeline_cache → device → surface → instance | messenger: our `DebugUtilsLoader`; surface: our `SurfaceLoader`; pipeline_cache/device/instance: **L3h — OUR chain** (the last three ash-veneer rungs flipped: the cache destroy via the Device wrapper's grown `destroy_pipeline_cache`, the device + instance via their ONE-destruction owners; the same raw handles, the same loader pointers — each object still destroyed exactly once by its manifest rung; the rung's order + guards unchanged) |

**Exactly-once invariants (the law each rung upholds):**

- The instance is destroyed on EXACTLY ONE path: either a creation-path
  ladder (rung 1-6 — the context is never built, the field never exists)
  or the teardown manifest (rung 7 — the context was built). The two
  paths are mutually exclusive by construction (the ladders all
  `return Err` before the context literal; the manifest runs only on a
  built context).
- The device likewise: rung 6's `destroy_device` (our chain) OR the
  manifest (the veneer) — never both (rung 6 returns before the context
  literal).
- The messenger: destroyed by its non-null guard at every rung — the
  guard (`!messenger.is_null()`) is the same predicate the ash era used
  (`messenger != vk::DebugUtilsMessengerEXT::null()`), on the same
  handle value.
- The surface: destroyed by the loaders/manifest at every rung after its
  creation succeeded; rung 1 (the creation failure) destroys nothing
  surface-wise (the surface does not exist) — the ash-era shape exactly.
  L3f restatement: on rung 1b's pathological arm the destroy fn resolves
  one-shot through the instance's GIPA (seam 3's ash owner is dead); if
  even that resolution fails, the surface cannot be released — the
  bounded, typed, documented leak (the arm is unreachable with a
  conforming loader).
- The library (`entry`): closed ONLY at context drop (the field's
  LibraryHandle Drop) — after `destroy()` ran (the Renderer's drop ladder:
  frames → swapchain → pipes → `ctx.destroy()` → the context's field
  drops; `renderer.rs:2120` + the field-drop order). The ash-era Arc
  semantics, preserved.

**The cross-referenced batteries.** The teardown discipline is pinned by:

1. **The code structure itself** — the finding-G ladders (each rung's
   contract comment) + the destruction-order manifest (`destroy()`'s
   SAFETY block, `context.rs`) — the same pins the ash era carried (the
   brief's law: the ladders stay EXACTLY as they are, now through the
   correct owner).
2. **The lifecycle batteries** (the state machines around teardown —
   CPU-side, the legs this pod runs): `vulkan.rs`'s 12 lib tests —
   including `device_lost_is_typed_at_the_conversion_choke_point`,
   `the_renderer_lifecycle_poisons_terminal_slot_and_stuck_fence_errors`,
   `the_fence_poll_classifications_table_every_arm` — and `renderer.rs`'s
   `the_attach_drain_failure_outcome_table` +
   `ripple_uniform_packing_known_answers` (2 tests). The integration
   witnesses exercise the owned-resource release paths end-to-end:
   `resource_growth_witness` (11), `scene_replacement` (11),
   `population_sparse` (15), `capture_publication_witness` (13),
   `color_contract` (17), `indexed_culling_witness` (11),
   `population_identity` (4) — 82 integration tests, all green at the
   L2b state (the full-suite count: 441/0/0 — §4 below).
3. **What those batteries do NOT pin (disclosed):** the actual Vulkan
   destroy CALLS need a loader + device — the CPU legs never construct a
   `VulkanContext` (`VulkanContext::new`'s only caller is `renderer.rs:742`,
   unexercised without a runtime). The Vulkan-side creation/destroy path
   is gated by the CI/lavapipe correctness legs (paired protocol) and —
   for the final landing — the DE-4 owner-rig gate (design §10). The L2b
   legs' own teeth for the bootstrap are the table batteries (§4) + the
   RED doctors (the evidence files).

**The RED doctors (captured BEFORE the landing is believed — the
evidence files `~/.local/state/opencode/wave-e5-evidence/l2b-red-doctor*.txt`):**

- **Doctor 1 — the corrupted loader name** (`l2b-red-doctor-tables.txt`):
  the `DeviceTable` load's `free_memory` entry doctored to request
  `vkDestroyBuffer` (the wrong symbol name — the field type stays). The
  roundtrip battery went RED — the asked-set check caught the drift
  (`vkFreeMemory` never asked, `vkDestroyBuffer` asked twice) AND the
  fail-closed witness for the device table went RED (the denied name was
  never requested, so no refusal fired). `test result: FAILED. 7 passed;
  2 failed` — captured, reverted, 9/9 green again.
- **Doctor 2 — the neutered fail-closed check** (`l2b-red-doctor-failclosed.txt`):
  the `load_field!` macro's None arm doctored to load a fake entry
  (0x1234) instead of refusing. ALL FOUR fail-closed batteries went RED
  (each `expect_err` failing with the doctored table dumped in the
  panic message — the fake 0x1234 entry visible in each). `test result:
  FAILED. 5 passed; 4 failed` — captured, reverted, 9/9 green again.
  (A null-valued variant of this doctor was tried first and crashed the
  test process — Debug-formatting a NULL fn pointer on this toolchain;
  the fake-pointer variant gives the clean RED evidence above. Doctor-
  only artifact; see §1c's note.)
- A third doctor class is STRUCTURAL, not runtime: the typed PFN fields
  make cross-signature wiring swaps a COMPILE error (the L2b session
  measured this while arming doctor 1 — swapping `free_memory` ↔
  `destroy_buffer` assignments fails compilation: the field types carry
  the handle parameters). The runtime roundtrip battery covers the
  same-signature class.

*(Restored 2026-12-12, verbatim from `4d0fd29` —
`git show 4d0fd29:docs/depelim-e5-l2-bootstrap.md` §2 — dropped by the 2026-12-11
consolidation; heading levels adapted. Section 1b's "our chain, §2 below", seam 3's
"§2's L3f restatement", seam 6's "rung-1b destroy owner restated (§2)" and the
L3f-2 row's "§2's 5b" resolve here.)*

---

### 3. The seam inventory (design §9's raw-handle coexistence — each named, each with its collapse landing)

| # | Seam | What rides it | Collapse landing |
|---|---|---|---|
| 1 | `VulkanContext.instance: ash::Instance` — the veneer REBUILT FROM OUR PROC CHAIN (`Instance::load_with` — the PUBLIC ash 0.38 constructor, `instance.rs:30`; the closure rides our `Instance::get_proc_addr` → our GIPA; the pointers identical to what ash would load) | every cross-file consumer's instance-level call: `resources.rs:36-37` (memory properties), `textures.rs:626/:1085` (image format properties), the pass families' instance queries (`shadow_draw.rs:402`, `corner.rs:749`, `sky_draw.rs:143`, `reflection_draw.rs:309`, `skinned_draw.rs:180`), `pick_depth_format` (renderer.rs:789) | module-by-module through L3.. — the field dies when the last ash-typed instance consumer migrates; the final landing removes it with ash. **PARTIAL COLLAPSE at L3h** (context-residue landing — §3a rows L3h-1..4): the context's `ffi_instance` field + accessor landed (the L3c ruling's form — the `create_instance` local BECOMES the field); the interior trio COLLAPSED (sky_draw's + corner.rs's property queries + resources.rs `find_memory_type`'s memory-properties query — the wrapper's regrown methods); `pick_depth_format` flipped onto `&FfiInstance` (renderer.rs:789's one-line caller conversion). Remaining riders: **shadow_draw retired at L3n and skinned_draw retired at L3o — both property queries ride `ctx.ffi_instance()`; reflection_draw's identical query RETIRED at L3p** (its own landing — the query rides `ctx.ffi_instance()` now, the context field's ash handle converting at that named edge). **SEAM 1'S FIELD HALF COLLAPSED at L3p**: that query was the ash `instance` veneer's LAST reader, so the `VulkanContext.instance` field + its `Instance::load_with` construction DIED with their last consumer (design §9's collapse law — the field's own design §8 trigger; `ffi_instance` is the surviving face; the final landing removes the ash types themselves) — textures.rs ×2 (image format properties) RETIRED at L3k: both sites flipped onto `ctx.ffi_instance()` + the regrown Instance wrapper method (the §3a row L3k-2's growth) |
| 2 | `VulkanContext.device: ash::Device` — the veneer twin (`Device::load_with` — `device.rs:29`; the closure rides our GDPA via `Instance::get_device_proc_addr` — ash's exact device-level fetch path) | every cross-file device call (the passes, staging, capture, frame, swapchain — the 74-command surface's consumers) | same — L3.. module-by-module. **Audited at L3m** (the mid band's closer): staging/capture/frame/swapchain/resources/descriptors/textures/context/pipelines' rides all retired with their own migrations (the pipelines aggregate — the render pass, the five pipeline families, the scene buffers, the destroy manifests — wholly on our chain at L3m; the L3m record rows are the receipts); **Audited at L3n** (the final band's opener): shadow_draw's ride retired (its 42 receiver-typed device sites + the instance-veneer property query wholly on our chain — the L3n record rows are the receipts); **audited at L3o**: skinned_draw's ride retired (its 44 receiver-typed device sites + its one instance-veneer property query wholly on our chain — the L3o record rows are the receipts); **audited at L3p**: reflection_draw's ride retired (its 51 receiver-typed device sites across the same 29 methods + its one instance-veneer property query wholly on our chain — the L3p record rows are the receipts; the ash `instance` field itself died with that last query, seam 1's field half); **audited at L3q**: post_draw's ride retired (its 64 receiver-typed device sites across the same 27 methods wholly on our chain — the L3q record rows are the receipts); **RETIRED at the residue sweep**: `VulkanContext::allocate_memory`'s info seam, seam 8's context faces, and seam 9's error surface all flipped to the ffi transcription; the `VulkanContext.device` field + its `Device::load_with` construction DIED with their last reader (`allocate_memory`, the L3g-6/L3h-7/L3k-3 bastion — the wrapper's grown `allocate_memory` consumed the table field and retired its mask; `ffi_device` survives). The LAST draw pass's interior is ffi now |
| 3 | `VulkanContext.surface_ext: ash::khr::surface::Instance` — KEPT for the CROSS-FILE consumers: `swapchain.rs:149/:456` (the capabilities queries) + `pick_surface_format` (context.rs, called from swapchain.rs:557). Rebuilt from an ash Entry constructed on OUR GIPA (`Entry::from_static_fn` + the public `StaticFn` field — both verified at source; NO second dlopen — `Entry::load` was NOT called; the transient ash Entry holds only the pointers). It ALSO served as the `vkDestroySurfaceKHR` owner for rung 1b's ladder (§2's L3f restatement). **Divergence record:** the brief's §2d premise ("surface_ext's call sites are ALL context-internal") is falsified by the tree — swapchain.rs's two capabilities sites are cross-file; swapchain.rs is not in this phase's ownership, so the field stayed ash for those consumers and the context-internal sites (the creation cluster's support/formats/present-modes queries + EVERY destroy_surface site) rode our `SurfaceLoader` instead. Two surface loaders coexisted; neither double-destroyed (only our loader destroyed on every normal path — the ash loader's sole destroy site was rung 1b's pathological arm, where it was the only available owner). | the brief's §2d intent (context-internal sites on our chain) is honored; the ash field was the named temporary | **COLLAPSED at L3f** (the swapchain landing — §3a rows L3f-1..): the capabilities method joined our `SurfaceLoader` (`get_physical_device_surface_capabilities`), swapchain.rs's two probes + `pick_surface_format` rerouted through it, and the ash field DIED with its transient Entry (seam 6) |
| 4 | `VulkanContext.swapchain_ext: ash::khr::swapchain::Device::new(&instance_veneer, &device_veneer)` (context.rs's new() — the `(&Instance, &Device)` signature verified at `extensions_generated.rs:9788`; its proc source: the instance veneer's `get_device_proc_addr` — our GDPA) | the 8 cross-file swapchain consumers (swapchain.rs's create/images/destroy trio + frame.rs's acquire ×2 + queue_present ×3) | **COLLAPSED at L3f** — `SwapchainTable` + `SwapchainLoader` landed (the five PFNs + table fields + signature probes pre-existed as L2 material — the 99-command surface; the wrapper/loader/method surface is this landing's growth); the loader's table resolves through the instance's `vkGetDeviceProcAddr` (ash's exact device-level fetch path — its generated swapchain loader's receivers verified at source: `extensions/khr/swapchain.rs`'s methods ride `self.handle` = the DEVICE) |
| 5 | `VulkanContext.entry: ffi::wrappers::Entry` — OUR type (the lifetime guard; the load-bearing never-read `library` field) | the library's whole lifetime | never collapses — it IS the survivor (the final landing removes ash, not this) |
| 6 | The transient ash Entry inside `new()` (`Entry::from_static_fn` on our GIPA — seam 3's construction vehicle) | the ash surface_ext construction only | **COLLAPSED at L3f with seam 3** — the `Entry::from_static_fn`/`StaticFn` block died with the field; `Entry::bootstrap_gipa` (built as ITS vehicle — the doc named the ash-veneer reconstruction) was removed as dead material (zero remaining callers; the ash Instance veneer's reconstruction rides **`Instance::get_proc_addr`** — context.rs's `load_with` closure, the actual path; the L2-era `Entry::instance_proc_addr` method named here originally was ITSELF dead — zero callers, masked by the module-level dead_code allow — deleted at the L3f review's seam audit, the seventh finding, with the doc truth-upped). The rung-1b destroy owner restated (§2). |
| 7 | `capture.rs`'s `validation_callback` — the four parameter types + return now the ffi transcriptions (`types::DebugUtilsMessageSeverityFlagsEXT` / `MessageTypeFlagsEXT` / `*const types::DebugUtilsMessengerCallbackDataEXT` / `-> types::Bool32`); the signature parity was proven by L2a's battery (`debug_utils_callback_pfn_signature_shape`) and re-proven by the compiler at the `Some(validation_callback)` coercions in `context.rs` (the ffi `DebugUtilsMessengerCreateInfoEXT.pfn_user_callback` field) | the validation messenger's callback chain | already collapsed (the signature is ffi-native; no ash type rides it) |
| 8 | The raw-handle conversions at the destroy/field sites — `types::DebugUtilsMessengerEXT::from_raw(messenger.as_raw())` (the manifest's messenger destroy), `types::SurfaceKHR::from_raw(surface.as_raw())` (the manifest + ladders' surface destroys), the context-literal conversions (physical_device/graphics_queue/pipeline_cache/messenger/supported_present_modes: ffi → ash via `from_raw`) | the ash-typed fields meeting our loaders' currency | **COLLAPSED at the residue sweep**: the context's `physical_device`, `surface`, `messenger`, `supported_present_modes`, and `pipeline_cache` fields are the ffi transcriptions (graphics_queue had flipped at L3l); every listed conversion is DELETED, and the reads/destroys are same-typed handoffs. The `Device` veneer itself died with `allocate_memory`'s wrapper growth (§3a RES-3) — the final landing now removes only the ash dependency + its ffi battery |
| 9 | `RendererError::DeviceSelection.error: ash::vk::Result` — the selection ladder's typed errors convert our `types::Result` via `vk::Result::from_raw(error.as_raw())` (`context.rs`'s `device_query_failed` — the value-identical raw seam; both shapes are the registry's i32 codes, the L2a parity battery pins the variant values) | the fail-closed selection refusals + their Display consumers | **COLLAPSED at the residue sweep**: `DeviceSelection.error` and `RendererError::vk`'s payload are the ffi `types::Result`; `device_query_failed` assigns it directly, and every `vk::Result::from_raw` normalization is DELETED. The Display/text is byte-identical through `VkResultText` (all 47 ash Debug-named result values + the raw-integer unknown fallback — RES-2, completed at the RES-2a remediation). The `RendererError::vk` name survives (the constructor is the CA-13 choke; its payload is the transcription) |
| 10 | The three creation-path message sites (`create_instance`/`create_device`/`messenger`) moved from ash's `Result` Display (human-readable descriptions) to our `Result`'s Debug (ash-identical variant names — L2a's message-shape design; the same form `RendererError::vk` itself uses). Same codes, same refusals, same arms — the text form changed, recorded here as the bounded intentional text change (the brief's no-drift list — Vulkan 1.1, extension plan, validation gating, teardown order — is untouched) | the refusal messages | never — the house form IS the variant-name Debug (the ash Display sugar was ash's own). **RESIDUE-SWEEP NOTE**: the form is preserved for EVERY registry result value by `VkResultText` (the FULL 47 ash Debug-named values + the raw-integer fallback — the remediation completed the 10 extension-tail arms; the parity is pinned IN-TREE by abi.rs's `result_debug_adapter_matches_ash_for_every_named_constant`, which walks ash's own constants so the 37-vs-47 class cannot recur); the format strings themselves are byte-identical |

**The bootstrap-chain divergence record (the brief's §2a table split,
spec-corrected):** the brief places "the bootstrap proc-address fns"
(plural) in `EntryTable`. The registry's `vkGetInstanceProcAddr`
behavior table (fetched at the L2b session, KhronosGroup/Vulkan-Docs
v1.3-extensions man page) lists exactly FOUR global commands
(`vkEnumerateInstanceVersion`, `vkEnumerateInstanceExtensionProperties`,
`vkEnumerateInstanceLayerProperties`, `vkCreateInstance`) —
`vkGetDeviceProcAddr` is NOT among them, so `GIPA(NULL,
"vkGetDeviceProcAddr")` is not spec-guaranteed (pre-1.2 loaders may
return NULL). The spec-legal fetch is GIPA with a VALID instance —
which is ash's exact chain (its `InstanceFnV1_0` loads
`get_device_proc_addr` via `GIPA(instance, name)` — `instance.rs`'s
`load_with` closure + `tables.rs`'s InstanceFnV1_0). The landed shape:
`EntryTable` = GIPA (the dlsym'd bootstrap) + the 2 entry commands;
`InstanceTable` = the 9 instance commands + `get_device_proc_addr` (the
10th field, loaded via GIPA(instance)); `DeviceTable` via GDPA(device)
(ash's exact choice — `device.rs:22-27`'s `Device::load` rides
`instance_fn.get_device_proc_addr`; the generated device-level extension
loaders do too — `extensions_generated.rs`'s `Device::new` at :9788
rides `instance.get_device_proc_addr`). The design §3's own wording
("the proc-address bootstrap ITSELF", singular) is what the landed shape
follows; the brief's plural phrasing is recorded here as superseded by
the spec table + ash's source.

### 4. The landing's gate numbers (the record)

#### 4a. The CI fix round (2026-12-09, post-push — the lavapipe + windows teeth doing their work)

The first CI run on PR #216 caught three defects the local pod could not
see (no lavapipe device locally; the sdl3-sys MSVC build script walls off
local windows-target checks):

1. **`queueCount = 0` in the migrated `DeviceQueueCreateInfo`** — the
   lavapipe validation layer refused device creation
   (`VUID-VkDeviceQueueCreateInfo-queueCount-arraylength` +
   the follow-on `vkGetDeviceQueue` queueIndex error — exactly 2
   validation errors, both this root cause). ash's `queue_priorities(&[1.0])`
   builder derived the count from the slice; our manual construction
   stated the pointer but not the count. **The standing law this sets for
   EVERY later consumer landing: a manual `*CreateInfo` construction must
   state each count/pointer pair explicitly (count = the same slice's
   `len()` as the pointer rides) — ash's builder sugar enforced this
   invisibly, the transcription does not.** The fix names the pair at the
   site; every other count/pointer pair in the migrated cluster was
   audited correct (`enabled_extension_count`/`pp_enabled_extension_names`,
   `enabled_layer_count`/`pp_enabled_layer_names`,
   `enabled_validation_feature_count`/`p_enabled_validation_features`,
   `queue_create_info_count`/`p_queue_create_infos` — all `.len()`-derived
   from the same slice the pointer reads).
2. **The windows arm's `c_int` import was unused** (the unix externs use
   it; the windows arm typed `FreeLibrary`'s BOOL return as bare `i32`) —
   fixed by typing it `c_int` (the C truth; keeps the shared import live
   on both arms). Caught by windows clippy, which compiles the cfg arm
   the Linux pod never sees.
3. **A doc comment on the windows extern block** (the same defect class
   as the unix one fixed pre-landing) — converted to a regular comment.

The validation-enabled smoke leg catching a real construction defect at
the FIRST real-device execution of the hand-rolled chain is the paired
protocol working as designed: CI/lavapipe is correctness-only, and it
earned its keep before any rig time was spent.

**Round 2 (bd29903): the count-symmetry law.** CI round 2 caught the
Windows renderer legs at 439 vs 441 — the platform battery was cfg-gated
per arm (the fail-closed test cfg(unix); the flags pair split
linux-family/apple with no Windows arm), breaking the crate's standing
zero-cfg-gated-tests law (the workflow's cross-platform count inference
grep-verifies it) and leaving the LoadLibraryA arm — the DE-4 rig's arm
— untested. Ruling (lead, with the standing orchestrator): EQUALIZE,
never per-OS pins. The restructure: the fail-closed test runs everywhere
(its body was already platform-independent); the flags tests merged into
one `loading_configuration` test with cfg statements inside — unix
`OPEN_FLAGS == RTLD_LAZY`, apple `1 | 4`, Windows the ANSI loader-name
form. Three platform tests on every platform; the count is 441
everywhere. **Standing law for every future landing: no `#[cfg]`-gated
`#[test]` in engine-renderer — per-platform arms ride cfg statements
inside one test, and the push-time gate includes a grep for cfg-gated
tests.**

- **Test suite:** 432/0/0 at base `e412f88` (the L2a landing's measured
  baseline — `l2b-baseline-tests.txt`) → **441/0/0 at the L2b state**
  (`l2b-tests-final.txt`). The +9, itemized (every added test named):
  the `ffi::tables` battery (9 tests — `tables.rs`'s test module):
  1. `the_entry_table_roundtrip_places_every_command_under_its_registry_name`
  2. `the_instance_table_roundtrip_places_every_command_under_its_registry_name`
  3. `the_device_table_roundtrip_places_every_command_under_its_registry_name`
  4. `the_surface_table_roundtrip_places_every_command_under_its_registry_name`
  5. `the_debug_utils_table_loads_unconditionally_with_guarded_trampolines`
  6. `a_missing_entry_table_entry_refuses_construction_naming_the_command`
  7. `a_missing_instance_table_entry_refuses_construction_naming_the_command`
  8. `a_missing_device_table_entry_refuses_construction_naming_the_command`
  9. `a_missing_surface_table_entry_refuses_construction_naming_the_command`
  No existing test weakened or removed; the capture/publication oracles
  EXACT (the 82 integration tests byte-unchanged — their counts move
  13/17/11/4/15/11/11 + the lib's 350→359).
- **A tenth candidate test was NOT landed:** a should_panic test calling
  the debug-utils trampoline — measured: the trampoline is
  `extern "system"`, so the language's panic-at-the-FFI-boundary law
  makes it an ABORT (uncatchable by should_panic). The trampoline
  witness is the field-equality battery (#5) + the documented reach
  semantics (§1c). Recorded, not faked.
- **fmt:** `cargo fmt --all -- --check` exit 0.
- **clippy:** `cargo clippy --locked --workspace --all-targets -- -D
  warnings` exit 0 (`l2b-clippy-run4.txt`). The `ffi/mod.rs` module-level
  `dead_code` allow is KEPT, dated + refreshed for L2b: the unconsumed
  remainder after L2b is the L3-phase transcription types + the table
  fields without wrapper methods yet (the design's derivation rule —
  the table carries all 99 commands; the methods grow per landing) +
  the swapchain-adjacent PFNs. The allow's collapse law stands (removed
  the moment the remainder is empty; MUST NOT survive the final landing).
- **CI gate scripts:** `scripts/ci-count-gate-selftest.sh` exit 0 +
  `scripts/ci-docs-gate.sh` exit 0 (`l2b-ci-count-gate.txt` /
  `l2b-ci-docs-gate.txt`).
- **The workflow count pin is STALE at base (pre-existing, disclosed):**
  `.github/workflows/engine-ci.yml` pins `expected=411` (the renderer
  shard, :2013 + the release step :649) while the base `e412f88`
  measures 432 (the L2a landing's +21) — the pin update belongs to the
  lead's PR assembly (workflows are outside this lane's file ownership;
  recorded here so the lead's gate run does not attribute the mismatch
  to L2b). The L2b state measures 441 — the pin must move 411→441 (or
  the lead's chosen landing-time number) with the itemized reason above.
- **Refusal-string equivalence (both loader arms — the brief's §2c
  duty):** the library-open failure path is byte-identical in shape —
  ash's `LoadingError::LibraryLoadFailure(libloading::Error)` Display
  delegates to libloading's `Error::DlOpen { desc }` Display = the raw
  `dlerror()` text (`libloading-0.8.9/src/error.rs`'s `DlOpen` arm +
  `os/unix/mod.rs:205`'s capture; `ash`'s `LoadingError` Display at
  `entry.rs:378-386`); our `LoadError`'s Display writes the captured
  text verbatim with libloading's `DlOpenUnknown` fallback wording
  (`ffi/platform.rs:199-228` — L2a's verified parity). System arm:
  `no_stack_refusal(&format!("{error}"), ...)` folds it into
  "no system Vulkan loader ({text})..." — unchanged composition
  (`loader_stack.rs`). Bundled arm: "the bundled Vulkan loader {path}
  could not be opened ({text}); restore the alpha's original files" —
  unchanged composition. NEW failure class (recorded): a missing
  required entry (the `EntryError::Missing` arm) surfaces the typed
  refusal DIRECTLY ("Vulkan error: the Vulkan loader did not provide the
  required entry point vkX — refusing to construct") rather than folded
  into a NoLoader parenthetical — the loader is present but incomplete,
  and "no system Vulkan loader available" would misdescribe it. The
  bundled arm's CStr conversion of the loader path gains an
  interior-NUL impossible-corner typed refusal ("the bundled Vulkan
  loader path is not a C string" — the same discipline
  `open_sdl_loader` already applies to the same path; impossible on the
  POSIX filesystems the bundled arm runs on).
- **The census re-pin:** inventory §3 + design §1/§3/§5 re-pinned to the
  99-command re-census (entry 2, bootstrap 2, instance 9, device 74,
  surface 5, debug_utils 2, swapchain 5) with the dated
  re-measurement note — the surgical-edits-only law honored (the
  original histograms stand as the original measurement; the note
  supersedes the unique counts + carries the methodology + the
  evidence pointers). Site-count citation correction (the brief's
  examples vs the measured tree): `create_graphics_pipelines` ×14
  TOTAL (pipelines.rs ×5 + the pass families ×9 — the brief's "×14
  pipelines.rs" reads as pipelines.rs-only); `map_memory` ×2
  (resources.rs:245/:472 — the brief's "×27 staging.rs" does not match
  the tree at `e412f88`; `rg -c "\.map_memory\(" vulkan/` = 2, measured
  at the L2b session); `wait_for_fences` ×8 (6 files). The durable
  note cites the MEASURED numbers.

*(Restored 2026-12-12, verbatim from `4d0fd29` —
`git show 4d0fd29:docs/depelim-e5-l2-bootstrap.md` §4 — dropped by the 2026-12-11
consolidation; heading levels adapted. Section 2's "§4 below" references, §4b's
"the law's second extension" label and the L3f-2/L3j rows' "the L2b
count/pointer-pair law" resolve here.)*

---

### 5. What this artifact does not claim

- No Vulkan-side runtime verification happened (no loader on this pod —
  the CPU legs only); the creation path's first live exercise is the CI/
  lavapipe correctness legs + the owner's rig. The bootstrap's teeth
  here are the table batteries + the RED doctors + the fail-closed
  construction law.
- The seam inventory is the L2b state's seams — L3's landings add/close
  seams as neighbors migrate; the final landing removes ash AND every
  remaining seam atomically (design §9).
---

#### §4b — the law's second extension (2026-12-11, the L3j smoke catch)

The CI offscreen smoke SEGV'd on the L3j head (exit 139, no validation
error — a raw crash): the atlas binding's manual transcription left
`descriptor_count` at Default (0) while `p_immutable_samplers` rode a
1-sampler array. **ash's `immutable_samplers(&slice)` builder derives
`descriptor_count = slice.len()`** (definitions.rs:3537-3538 — the
`queue_priorities` sugar's exact twin), so the original binding was
descriptorCount=1; the landing's "the builder left it unset" reading
was a rationalization, and the crash was the proof. **The
count/pointer-pair law EXTENDS to every BUILDER-DERIVED count in
NESTED structs** — not just create-info-level pairs: any field a slice
pointer rides, in any struct of the construction, states its count
explicitly from that slice's len (immutable_samplers now joins
queue_priorities and the descriptor-write pairs). The other two
binding sites of the landing were verified correct (corner states 1
explicitly; shadow's converter copies the builder-derived value).

#### §3a — the consumer-band seam inventory (the L3.. landings' rows; folded as each lands)

| # | Seam | What rides it | Collapse landing |
|---|---|---|---|
| L3a-1 | `VulkanContext.ffi_device` (OURS) coexisting with `VulkanContext.device` (the ash veneer) — ONE `create_device` call, ONE DeviceTable load, two wrapper faces | the migrated passes' device surface vs every un-migrated caller's | the LAST consumer's landing — the veneer and the accessor die together (design §9) |
| L3a-2 | frame.rs's seam pair (the SceneTargetPipelines construction + the record_corner_scene call) | the main frame pass's ash-typed pipelines/cmd/sets meeting scene_record's ffi pub interface | frame.rs's own migration (the design §8 mid band) — **ARRIVED at L3l**: the command + the proxy-sets half COLLAPSED (same-typed handoffs — the L3b truth-up law); the SceneTargetPipelines literal's seven pipelines-face conversions stay NAMED (pipelines.rs's own migration owns those fields) — **ARRIVED + COLLAPSED at L3m** (pipelines.rs's own migration — this row's designated owner): the pipelines' construction currency flipped with the module (PipelineState's faces are the ffi transcription's now); frame.rs's L3l-4-designated 14 `pipes.*` from_raw edges are same-typed handoffs (the era's conversions DELETED, not accumulated — §3a row L3m-4's record); the LAST band's sources (shadow_draw/skinned_draw's vk faces) keep their named conversions at their edges (their own migrations own those flips) |
| L3a-3 | post_draw.rs's seam pair (the same two shapes, the HDR arm) | the HDR pass's ash-typed pipelines/cmd/sets meeting the same interface | post_draw.rs's own migration (the design's LAST band item) — **COLLAPSED at L3q**: the HDR arm's pipelines/cmd/sets are same-typed handoffs now (the era's raw conversions DELETED, the L3b truth-up law) |
| L3a-4 | scene_record's 15 interior crossings | scene_record's ffi types meeting 7 un-migrated callee modules (reflection_draw, proxy_draw, corner, sky_draw, shadow_draw, skinned_draw, pipelines) | each callee's own landing (each site's comment names it) — **reflection_draw's crossing COLLAPSED at L3p**: the wet-receiver command conversion is DELETED (a same-typed handoff; the module's `ash::vk`/`Handle` imports died with it — scene_record is wholly on the ffi chain now); every other callee's crossing collapsed at its own landing (proxy/corner/sky/shadow/skinned/pipelines) |
| L3b-1 | sky_draw's interior crossings — the migrated state meeting un-migrated producers + context fields: `create_mapped_buffer` (resources.rs — the ash-typed usage flag + the returned buffer/memory handles), `create_sets` + the ash-typed `DescriptorSetLayoutBinding`/`DescriptorPoolSize` construction feeding it (descriptors.rs — the returned pool/layout/set; **COLLAPSED at L3j — the descriptors migration**: sky_draw's construction is ftypes-currency now and the pool/layout/set assignments are same-typed handoffs, the write-block's identity round-trip folded per the L3b truth-up law — §3a row L3j-3), `create_shader_module` (resources.rs — the returned module), the ash Instance veneer's property query (`ctx.instance`/`ctx.physical_device`), and `ctx.pipeline_cache` (ash-typed field) | sky_draw's ffi-typed state meeting the ash-typed helpers + context fields — each conversion a value-identical raw round-trip named at sky_draw's edge | PARTIAL COLLAPSE through the owners' landings: resources.rs's seam COLLAPSED at L3g (L3g-3); the descriptors.rs seam COLLAPSED at L3j (§3a row L3j-1..4); the context-residue landing closed the instance-query + pipeline_cache halves (L3h-1..5 rows) — the remaining sky_draw seams: NONE (every named crossing on this row has a collapse record now) |
| L3b-2 | scene_record.rs's sky bind (:406 `set_and_layout` — L3a-4 crossing #4's designated collapse point) | sky_draw's ffi returns meeting scene_record's bind call | **COLLAPSED** — the lead's ruling (2026-12-09) extended ownership to the site (the census had found it outside the named three; STOP-AND-RECORD held the landing); the L3b follow-up truth-up commit folded the identity round-trip into the same-typed handoff (the landing that made a seam stale owns its truth-up) |
| L3b-3 | frame.rs's SceneTargetPipelines sky field (:2687 `pipes.sky…map(…s.pipeline()…)`) | sky_draw's ffi pipeline handle meeting frame.rs's ffi SceneTargetPipelines field | **the site's conversion COLLAPSED** — the ruling + the L3b follow-up truth-up commit (same class as L3b-2); the site stays NAMED as part of frame.rs's seam, awaiting frame.rs's own migration for its REST of crossings (the design §8 mid band) — **ARRIVED at L3l**: frame.rs migrated — the command/sets crossings at the record_corner_scene call are same-typed handoffs now; the SceneTargetPipelines literal's pipelines-face conversions stay NAMED (pipelines.rs's own migration owns them) — **COLLAPSED at L3m** (the L3a-2 row's designated owner's arrival): the lit/proxy/rain sources are same-typed handoffs now (the L3b truth-up law's deletions); the sky field was already same-typed since L3b |
| L3b-4 | pipelines.rs's seam pair (:1013 `ensure_sky_resources`'s render_pass conversion + :1301 `set_and_layout().1` → `ensure_sky_hdr`'s layout conversion) | pipelines' ash-typed render pass + post_draw's ash-typed layout parameter meeting sky_draw's ffi surface | pipelines.rs's own migration (the design §8 mid band; the ensure_sky_hdr parameter half collapses at post_draw.rs's landing) — **ARRIVED at L3m, PARTIAL**: the :1042-1045 render_pass pair COLLAPSED (pipelines.rs's own render pass is the ffi transcription's now — sky_draw's face is ffi too: a same-typed handoff, the era's conversion DELETED); the ensure_sky_hdr PARAMETER half **COLLAPSED at L3q** (post_draw's own migration — the parameter is the ffi transcription's now; pipelines' call is a same-typed handoff, the era's raw-value conversion DELETED) |
| L3c-1 | corner.rs's interior crossings — the migrated state meeting un-migrated producers + helpers + context fields: `create_mapped_buffer` + `create_device_local_buffer_pair`/`_staged`/`_with_data` (resources.rs — the ash-typed usage flags + the returned buffer/memory handles), `create_sets_sized` + the ash-typed `DescriptorSetLayoutBinding`/`DescriptorPoolSize` construction feeding it (descriptors.rs — the returned pool/layout/sets; **COLLAPSED at L3j — the descriptors migration**: corner's construction is ftypes-currency now and the pool/layout/sets assignments are same-typed handoffs; the scene_sampler's textures.rs sampler face keeps its named edge — `ftypes::Sampler::from_raw(scene_sampler.as_raw())` at the construction, collapsing at textures.rs's landing — §3a row L3j-3), `Texture::upload*`/`create_pooled_image`/`generate_mip_chain` (textures.rs — the ash extents + views), `SamplerPool::with_address_mode`/`ensure_for`/`nearest` (textures.rs — the samplers), the staging batch edges `StagingDestination`/`record_buffer_copy`/`record_tiled_texture_copy` (staging.rs — flipped to the ffi faces at L3i; corner's buffer/record sites are same-typed handoffs now, its image/spec sites convert the Texture's ash handles at their edges — named, collapsing at textures.rs's landing), and the ash Instance veneer's property query (`ctx.instance`/`ctx.physical_device`) | corner's ffi-typed state meeting the ash-typed helpers + context fields — each conversion a value-identical raw round-trip named at corner's edge | each owner's landing: resources.rs + descriptors.rs + textures.rs + staging.rs (the design §8 mid-module band) — PARTIAL COLLAPSE at L3i (the staging migration): staging.rs's edges COLLAPSED (the faces are ffi now — the L3i-3 row's dispositions; the remainder keeps its named seams). PARTIAL COLLAPSE at L3j (the descriptors migration): the descriptors.rs edges COLLAPSED (the faces are ffi — the L3j-3 row's dispositions; corner's construction is ftypes-currency now, its sampler edge keeps the named textures.rs seam). The instance query → the context-residue landing (the lead's L3c RULING: our Instance wrapper ALREADY carries `get_physical_device_properties` — what is missing is the context's Instance face (no field, no accessor; the FfiInstance is a `new()` local); the accessor would add coexistence machinery for ONE site, so the query stays the sky_draw interior-seam form — sky_draw's IDENTICAL query collapses at the same landing, in one stroke) |
| L3c-2 | frame.rs's `validate_proxy_materials` (:1083-1085 — `material_set` ×3 → the `[vk::DescriptorSet; 3]` return feeding the proxy draws) | corner's ffi sets meeting the ash-typed return proxy_draw.rs consumes | proxy_draw.rs's landing (design §8's small-pass band — the next consumer) — premise corrected by L3d-4 (the array is frame.rs's plumbing currency, not the binder's) and EXECUTED at L3l (the array flipped with frame.rs's migration; the three from_raw round-trips DELETED — the L3b truth-up law) |
| L3c-3 | scene_record.rs's two `draw` crossings (:465 the shadowed arm — layout/sets from shadow_draw's ash-typed `shadowed()`; :653 the ordinary arm — `pipes.lit_layout`) | the L3a-4 row's designated corner collapse point — ARRIVED at this landing | the cmd argument COLLAPSED here (same-typed ffi handoff — the lead's L3b truth-up law); the layout/sets arguments stay named conversions — the shadowed arm's collapse at shadow_draw.rs's landing (L3c-5's owner), the ordinary arm's at pipelines.rs's landing (L3c-4's owner) — **the ordinary arm's EXECUTED at L3m** (pipelines.rs's own migration: `pipes.lit_layout` is a same-typed handoff now — the era's conversion DELETED); **the shadowed arm's EXECUTED at L3n** (shadow_draw.rs's own migration — shadow_draw's row: `shadowed()` returns the ffi tuple now; the layout + the sets are same-typed handoffs — the era's conversions DELETED, the L3b truth-up law) |
| L3c-4 | pipelines.rs's `assemble_corner_pipeline_objects` (:1821 — `corner.layout` → the ash `create_pipeline_layout`'s set-layouts slice) | corner's ffi layout field meeting pipelines' ash-typed layout creation (the group's scoped owner, unchanged) | pipelines.rs's own migration (the design §8 mid band) — **EXECUTED at L3m**: the lit-layout creation rides our chain with the ffi set-layouts slice (the era's `from_raw` round-trip DELETED — the L3b truth-up law); the scoped-owner discipline is byte-unchanged |
| L3c-5 | shadow_draw.rs's corner seams (:445 `repeat_sampler` → the ash immutable-sampler binding; :481 `albedo_view` → the ash image write; :833/:886 `mesh`/`index_binding` → the ash vertex/index buffer binds; the two pure-Option `index_binding` reads at the visible-plan arms compile through unchanged) | corner's ffi handles meeting shadow_draw's ash binding/binding-path currency (the whole-object `&CornerResources` passes are crossings-free) | shadow_draw.rs's own migration (the design §8 LAST band — the large draw passes) — **EXECUTED at L3n** (all four designated sites: the sampler's immutable-samplers binding + the albedo write + the vertex/index binds are same-typed handoffs now — the era's round-trips DELETED, the L3b truth-up law; the two pure-Option `index_binding` reads compile through unchanged exactly as the row predicted) |
| L3c-6 | reflection_draw.rs's corner seams (:414 `repeat_sampler`; :968/:992 the lit pass's `mesh`/`index_binding` binds; :1225/:1257 the ground re-draw's; :1606 `albedo_view` → the ash image write; :1671 `frame_buffer` → the ash buffer write; the two pure-Option `index_binding` reads compile through unchanged) | corner's ffi handles meeting reflection_draw's ash binding/write currency | reflection_draw.rs's own migration (the design §8 LAST band) — **EXECUTED at L3p**: every designated seam is a same-typed handoff now (the sampler/vertex/index/albedo/frame-buffer round-trips DELETED, the L3b truth-up law; the two pure-Option index_binding reads compile through unchanged exactly as predicted; the descriptor writes + record binds ride the ffi handles directly) |
| L3c-7 | skinned_draw.rs's corner seams (:403/:1242 `nearest_sampler` → the ash immutable-sampler bindings; :433/:1267/:1366 `texture_view` → the ash image writes; :436/:439/:1269/:1368 `uniform_buffer` → the ash buffer writes; `frame_params_size`/`material_offset` are CPU — no crossing) | corner's ffi handles meeting skinned_draw's ash binding/write currency (the `shadows.frame_buffer()`/`retained.pose_buffer()` reads are the shadow/skinned states' own — no crossing) | skinned_draw.rs's own migration (the design §8 LAST band) — **EXECUTED at L3o**: all ten nearest_sampler/texture_view/uniform_buffer conversions are same-typed handoffs now; the era's round-trips are DELETED, not accumulated |
| L3d-1 | proxy_draw.rs's interior crossings — the migrated state meeting un-migrated producers + helpers: `create_mapped_buffer` (resources.rs — the ash usage flag + the returned buffer/memory handles, ×2 sites: the indirect carve's construction + the instance carve's creation), `create_device_local_buffer_staged`/`_with_data` (resources.rs — the three mesh-VBO pairs, each a staged/monolithic tournament), `ScopedMappedBuffer::create`/`commit` (resources.rs — the CA-11 growth guard, ash-typed committed handles), and the staging batch edges (`begin_staging_batch`/`flush` — CPU-typed at proxy's edge; the VBO destination registrations live INSIDE the un-migrated helpers) | proxy_draw's ffi-typed state meeting the ash-typed helpers — every conversion a value-identical raw round-trip named at proxy_draw's edge (helper arguments keep the ash usage flags — the sky_draw seam #2 form); the surviving `vk::` code reads are exactly these nine usage flags + the Handle trait import | each owner's landing: resources.rs (+ staging.rs registrations) — the design §8 mid-module band |
| L3d-2 | scene_record.rs's proxy family — 7 COLLAPSES (the draw_opaque_kinds/draw_rain_kind cmd crossings — the L3a-4 class's proxy half, ARRIVED; ProxyPipelines ×2 arms — SceneTargetPipelines is ffi since L3a; shadowed arm's rain_bind.set + ordinary arm's vehicle/rain bind sets — the proxy_sets array has been ffi-typed since L3a) + 7 NEW named conversions at the caller's edge (the shadowed family's layout/set from skinned_draw.rs's ShadowedProxyResources bind accessors; the ordinary arm's retained pipeline_layout/set — the base "NO L3a seam" premise inverted by this landing, the value crosses the ffi chain now; the bind-struct layouts from pipelines.rs's `proxy_layout` ×3) | proxy_draw's ffi bind structs meeting skinned_draw.rs's + pipelines.rs's un-migrated currency — each conversion value-identical (the lead's L3b truth-up law applied to the collapses) | skinned_draw.rs's landing (family layout/set + the retained accessors) + pipelines.rs's landing (proxy_layout) — designs §8 mid/LAST bands — **the pipelines.rs half EXECUTED at L3m**: the three `pipes.proxy_layout` conversions (the shadowed arm's rain bind + the ordinary arm's vehicle/rain binds) are same-typed handoffs now (the era's round-trips DELETED); the two L3a-era `pipes.rain_pipeline` fallback conversions (the shadowed + ordinary arms) COLLAPSED with them (their own comments named this landing); **the skinned_draw.rs half EXECUTED at L3o**: the shadowed family's layout/set and the ordinary arm's retained pipeline/set + skinned pipeline accesses are same-typed handoffs now — all seven conversions DELETED; post_draw's three HDR producer reads also collapse here |
| L3d-3 | skinned_draw.rs's record_depth_casts proxy seams ×6 — bind_kind_buffers's cmd ×2 (ffi cmd parameter), the instance carve's handle ×2 (`proxy.instances()` → this file's ash bind currency), the indirect buffer's handle ×2 (`indirect.buffer()` → this file's ash cmd_draw_indirect) — plus the `ftypes` import the cmd conversions ride | proxy_draw's ffi handles meeting skinned_draw's un-migrated ash recording signatures (the depth-cast path's WHOLE-STATE param passes carry no handle crossing) | skinned_draw.rs's own migration (the design §8 LAST band — the file takes all six) — **EXECUTED at L3o**: the cmd handoff + both instance-buffer binds + both indirect-buffer draws + shadow_draw's producer-side cmd conversion are same-typed now; all six conversions are DELETED |
| L3d-4 | frame.rs's validate_proxy_materials :1083-1099 — the L3c-2 seam's premise REFUTED by this landing's tree-walk: the binder migrated, but the `[vk::DescriptorSet; 3]` return never fed it — the array is frame.rs's OWN plumbing currency (the scene recorder's feed at the record_corner_scene call edge — the L3a-2 pair — and the post chain's recorder through post_draw.rs's `PostFrameInputs.proxy_sets` field, same class) | corner's ffi sets validated into frame's ash-typed array; the corpus of consumers is scene_record + post_draw, both via their own edges | frame.rs's own migration (the design §8 mid band — with the L3a-2 pair); the three from_raw conversions stay NAMED (comment truth-up folded into the L3d landing — the truth-up law) — **ARRIVED at L3l**: the array flipped to the ffi transcription with frame.rs; the three from_raw round-trips are DELETED (the L3b truth-up law); the scene-record edge is a same-typed handoff now; the post chain's `PostFrameInputs` edge **COLLAPSED at L3q** (post_draw's own migration — the extent + proxy-sets array are same-typed handoffs now; the literal's conversions DELETED, the L3b truth-up law) |
| L3e-1 | capture.rs's interior crossings (the L3d-1's exact class, one module later): `create_mapped_buffer` (resources.rs — the ash `TRANSFER_DST` usage flag + `DeviceSize` cast ride its un-migrated signature; the returned buffer/memory pair round-trips value-identically to ffi at ensure's construction — the sky_draw seam #2 / L3d-1 form), the swapchain `swapchain.format` read (ensure's footprint arg + the reuse/matches format comparisons — swapchain.rs is the un-migrated mid-band NEIGHBOR: `capture_format_footprint(format: vk::Format)`'s ash signature face is the seam, matching() converts its parameter inside), frame.rs's ash `in_flight` fence feeding the ffi `wait_for_fences` wrapper (the take-path fence-proof edge — same-typed handoff at frame.rs's migration), the `RendererError::vk` error-result seam (the wrapper's ffi Result converts through `vk::Result::from_raw` at take_capture's map_err — the L2b artifact seam #9's exact shape; the error surface's own migration is the final landing's), and shadow_draw.rs's ash `readback_buffer()` meeting the ffi `ShadowReadbackState.buffer` identity compare in take_shadow_readback (the L3c-7 class — the LAST band) | capture.rs's ffi-typed readback state + record/take functions meeting the un-migrated producers/helpers — each conversion a value-identical raw round-trip named at its edge; the module's own device surface (4 sites — unmap/destroy_buffer/free_memory via L3b members + wait_for_fences grown this landing) wholly on `ctx.ffi_device()` | each owner's landing: resources.rs (the usage-flag/handle halves — the L3d-1 owner), swapchain.rs (the format face, this band's NEXT), frame.rs (the fence + in_flight — the L3a-2 pair), shadow_draw.rs (the readback pair — the LAST band — **EXECUTED at L3n**: shadow_draw's readback face is the ffi transcription's now — the identity compare is same-typed and the `readback_depths` fence edge is a same-typed handoff; both era conversions DELETED), the error surface (the final landing) |
| L3e-2 | frame.rs's capture-path conversion region ×3 — the DEST-buffer round-trip at `cmd_copy_image_to_buffer` (the :3044 call's buffer arg), the same handle at the buffer-barrier's `.buffer(...)` (:3058), and the ffi `shadow_readback.buffer` publish assignment (:3153 — the shadow state's ash `readback_buffer()` output; collapse rides shadow_draw.rs's migration). The `matches(..., swapchain.format, ...)` call (:2998) needs NO conversion this landing — both faces ash until swapchain.rs migrates (named at capture.rs's interior seam instead) | capture.rs's ffi-typed readback-state fields meeting frame.rs's un-migrated ash record/barrier/publication currency | frame.rs's own migration (the design §8 mid band — the L3a-2 pair's file); shadow_draw.rs for the :3153 half — **PARTIAL at L3l**: the DEST-buffer round-trip (the copy-dest arg) + the buffer-barrier `.buffer(...)` conversions are DELETED (same-typed handoffs — the L3b truth-up law); the shadow-state publish half stays NAMED (the L3e-2 record stands — shadow_draw.rs's migration owns it; `RecordedCaptures.shadow`'s vk face holds with it) — **the publish half COLLAPSED at L3n** (shadow_draw.rs's own migration — this row's designated owner): `RecordedCaptures.shadow`'s face flipped to the ffi transcription, the record-side assignment + the `publish_recorded_captures` handshake assignment are same-typed handoffs now (the era's round-trip DELETED, the L3b truth-up law) |
| L3e-3 | wrappers.rs's L3e growth — EXACTLY ONE method (`wait_for_fences`: the four-site receiver-typed set minus the three L3b members already on the surface; the survey's fourth member is a multiline chain — the L2a/L3b/L3c/L3d class, caught once more; table field :369 + load :785 + roundtrip witness :1563 + signature probe signatures.rs:374-384 all pre-existed as L2 material — the wrapper was the only missing piece; the count/pointer pair law stated — fenceCount = the slice's len(); waitAll = VK_TRUE/VK_FALSE 1/0; the Result rides UNMAPPED the create_pipeline_cache shape) + the module doc's L3e clause | the capture take's fence-wait (the take path's fence proof — the only wait this module performs; the tree's other `wait_for_fences` sites ride the ash veneer until their owners' landings) — ZERO Instance methods grew (capture carries no instance-level query — the proxy_draw §2d pattern) | the final landing (the ash veneer dies with its last consumer — L3a-1's collapse law) |
| L3e-4 | the pub-shape holding (this landing's distinctive law — the DE-4 harness commitment): capture.rs's FIVE pub items (`CapturedFrame`, `CaptureFormat`, `CaptureHandshake`, `CaptureFrameEvent`, `capture_publication`) are pure-CPU — zero vk:: rides them — and byte-identical before/after (the diff-level listing: `wave-e5-evidence/l3e-pub-shape.txt`, 23 declarations, extractor diff exit 0); the engine-slice/engine-shell harness consumes them via the lib.rs re-export chain — the pub-shape is HELD with no seam needed at the pub edge. `capture_format_footprint`'s `vk::Format` parameter (the brief's named tripwire) verified: pub(crate) — ZERO external consumers, structurally impossible in engine-slice/engine-shell (compiler-enforced) — internal-only reads (ensure + the module's own tests); its signature HELD as an ash face (the swapchain.rs seam, L3e-1) rather than churned | the DE-4 capture harness + every engine-slice render leg (the request/take veneer on renderer.rs — untouched — carries the CapturedFrame values; capture_publication_witness + census_composition legs compile/execute unchanged); the policy_tests' cache-validation pair adapted WIRING-ONLY (field currencies to the ffi transcriptions — the same handle value `from_raw(1)` and the same format codes; the matches/footprint calls ride the kept ash faces — zero semantic movement, zero weakened assertions) | n/a — the seam IS the record (this row's evidence); the harness's pub contract survives every remaining mid-band landing unchanged |
| L3f-1 | swapchain.rs's pub FACE holds its ash currency (the brief's "wholly ffi" premise falsified by the ownership wall — the fifth landing's census-correction class): `SwapchainState`'s fields, `new()`'s params, `drawable_extent`'s return stay `vk::`-typed; the frame-currency boundary conversions (handles/enums ↔ ffi, all value-identical raw round-trips, named at each site) collapse only when the field-currency consumers migrate. Consumers: renderer.rs (owns the state; ::new; destroy; present_mode/alpha/format/extent reads), frame_prepare.rs (extent/generation/views/depth_format/drawable_extent), pipelines.rs (:1231/:1312 format+depth_format args), capture.rs (format/extent/transfer_src reads — the L3f-4 record: byte-identical, ZERO edits, outside ownership), frame.rs (acquire/present — L3f-3) — ALL outside this landing's file ownership except frame's seam sites (the review's correction: capture.rs is byte-identical and never an ownership exception — only the frame seam sites belong); dropping the field types here would have forced edits into four forbidden files. ONE intentional pub-crate signature flip: `surface_extent_unavailable`'s parameter (vk → ffi — zero external consumers, not re-exported by vulkan.rs; only drawable_extent + the module's own tests call it; the evidence `wave-e5-evidence/l3f-pub-shape.txt`: 28 declarations, this is the sole diff) | the pub face vs the un-migrated callers' currency | **COLLAPSED at L3l** (the frame migration — this row's designated landing): `SwapchainState`'s eleven vk-typed fields flipped to the ffi transcriptions (frame.rs's migration executed the collapse — the decl-file edits + the consumer edges are §3a rows L3l-1..4's record, the L3h-4/L3k-§4.1 ownership-extension class disclosed there); `new()`'s `old_swapchain` param flipped (the pre-ruled renderer.rs :820 site — the lead's; its vk route: textures.rs's disclosure-class re-export); `new()`'s four creation-input params KEEP their vk face (their upstreams hold — `pick_surface_format`'s return, `PipelineState.render_pass`, the depth pick — the L3f-1 clause; each converts ONCE at the module's head, named); `drawable_extent`'s return flipped (its own record named frame.rs's migration). Every former boundary conversion is a same-typed handoff now (DELETED, not accumulated — the L3b truth-up law) |
| L3f-2 | the three L2-era seams COLLAPSED (§3's rows 3/4/6): `surface_ext` + the transient ash Entry (seam 6; `bootstrap_gipa` — its vehicle — removed as dead material, zero remaining callers), `swapchain_ext` (seam 4) → `SwapchainLoader::new(&instance, &device)` with its own fail-closed ladder rung (§2's 5b); the capabilities method joined `SurfaceLoader` (`get_physical_device_surface_capabilities`) and `pick_surface_format` rerouted through it (the offered pairs convert to the decision function's ash-typed currency inside — `textures::surface_format_decision` stays ash until textures.rs's landing) | context.rs's surface/swapchain loader fields vs every former ash seam site | DONE (this row IS the collapse; the rung-1b owner restated at §2) |
| L3f-3 | frame.rs's acquire/present quintet — the named conversions at the seam sites: the swapchain/semaphore/queue handles convert vk→ffi (`from_raw` — the state's fields stay ash currency until frame.rs's own migration); the three `PresentInfoKHR` constructions are now MANUAL (TWO count/pointer pairs — `wait_semaphore_count` = the wait slice's `len()` riding `p_wait_semaphores`, and `swapchain_count` = the swapchain slice's `len()` riding `p_swapchains` AND bounding `p_image_indices` (the registry's own pairing — there is no third image-index count; the review's correction); the L2b count/pointer-pair law; `p_results` null, ash parity); the result arms normalize `types::Result` → `vk::Result` at the call edge (value-identical — both chains carry the registry's own codes; the `RendererError::vk` choke point + the ERROR_OUT_OF_DATE/TIMEOUT match arms unchanged) | the migrated loader calls vs frame.rs's own ash recording currency (the scene_record/post_draw seams on the same file stay named for frame.rs's own migration) | frame.rs's own migration (design §8 mid band — the L3a-2 pair's file; every conversion then a same-typed handoff) — **ARRIVED + COLLAPSED at L3l**: all five quintet conversions are same-typed handoffs now (DELETED, not accumulated); the three `PresentInfoKHR` constructions stay MANUAL exactly as built (the count/pointer pairs — the L2b law); the result arms keep their `types::Result`→`vk::Result` normalization (the error surface's own migration — the final landing's, seam 9) |
| L3f-4 | L3e-1's footprint-face seam (#1/#2/#4) stays NAMED, not collapsed: the brief's expected capture-side update ("footprint's param goes ffi") was premised on swapchain being wholly ffi — falsified by L3f-1 (swapchain.format stays `vk::` because pipelines.rs's `ensure_post_resources` args + frame.rs's `matches` edge + renderer.rs's Debug read consume that face outside this landing's ownership). `capture_format_footprint`'s param + ensure's interior conversion + matches' ash face hold byte-identical; capture.rs got ZERO edits this landing (the census correction the five-landing pattern banks) | capture.rs's kept ash faces vs the held swapchain.format currency | the format-face flip merges into frame.rs's/pipelines.rs's migrations (§8 mid band — one consumer set, one flip) — **ARRIVED at L3l**: `capture_format_footprint` + `matches`'s format params flipped to the ffi transcription (the faces' own records named this landing — "this signature then flips … at the frame.rs band"); ensure's interior conversions + matches' ash face collapsed (same-typed comparisons — DELETED, not accumulated); pipelines.rs's `ensure_post_resources` format faces stay vk (its own migration owns them — the call sites convert at their named edges); the state's format field flipped with the L3f-1 collapse — **the pipelines.rs half EXECUTED at L3m** (pipelines.rs's own migration — this row's named owner): `ensure_post_resources`'s format/depth faces flipped to the ffi transcription; the two in-module call sites convert no more (same-typed handoffs); the swapchain recreate call site converts `pick_surface_format`'s held vk face at its named edge (§3a row L3m-3's record) |
| L3f-5 | the test-surface corrections (the DISCLOSED class): tests/scene_replacement.rs ZERO edits — the brief's predicted flip did not materialize (its two `vk::` lines are `plan_texture_upload` format asserts — textures.rs currency, un-migrated here — not `resolve_composite_alpha` consumers; that fn's signature is untouched, config.rs outside ownership). The landing's ONLY test movement: swapchain.rs's policy_tests `capabilities()` helper rebuilds its input in the ffi transcription (the pure-policy sites consume it now) — WIRING-ONLY, every assertion line byte-identical (evidence `wave-e5-evidence/l3f-test-flip-proof.txt`: 11 assertion lines identical before/after; surface_probe_tests byte-identical; the suite count moved only by the two new table batteries) | the pure-policy helpers' input currency | DONE |
| L3f-6 | the table/loader/wrapper growth (the census receiver-typed, multiline-aware): `SwapchainTable` (5 fields — the 99-command material pre-existed; generator `l2b-tools/gen-tables.py` extended to emit it + its roundtrip/fail-closed batteries, RED-doctor captured: corrupted loader name → roundtrip RED "asked-command set drifts" → reverted → 11/11 green); `SwapchainLoader` (the five methods; the queue rides as an argument per design §1 — no receiver methods on queues; acquire/present reproduce ash's exact SUBOPTIMAL_KHR→Ok(true) result mapping — verified at `extensions/khr/swapchain.rs:66-91`); `SurfaceLoader::get_physical_device_surface_capabilities`; the Device wrapper's NINE-method L3f set (`create_image`, `create_image_view`, `get_image_memory_requirements`, `bind_image_memory`, `create_framebuffer`, `destroy_framebuffer`, `destroy_image`, `destroy_image_view`, `device_wait_idle` — every table field + signature probe pre-existed); the wrapper-module doc's L3e clause truth-upped (`device_wait_idle` no longer rides the veneer) | swapchain.rs's wholly-ffi call surface vs the wrapper surface | the final landing (the ash veneer dies with its last consumer — L3a-1's collapse law) |
| L3g-1 | resources.rs's instance-query SHAPE verified pre-edit (the brief's "verify the current context surface first — the L3c ruling's form"): the L3c ruling's shape HOLDS — the context carries the ash Instance veneer field (`ctx.instance`), the ffi Device accessor (`ctx.ffi_device`), and NO hand-rolled Instance face (no field, no accessor — the FfiInstance is a `new()` local). The brief's wrapper premise corrects at the METHOD level: the Instance wrapper carries NO `get_physical_device_memory_properties` method (only the L2-era table FIELD at tables.rs:153 loads — the 9-instance-command surface); growing the method would leave it with ZERO reachable callers (the design §6 derivation rule + the audit clause's no-dead-methods law) — so the query rides the ash veneer EXACTLY as sky_draw's/corner.rs's identical property queries do (the L3c ruling's recorded form), named as an interior seam, flagged to collapse at the context-residue landing in one stroke. STARS converged: the context surface was unchanged since L3c; no STOP-AND-RECORD fired. Context-method interior seams verified as ruled: `VulkanContext::allocate_memory` keeps its vk-typed info face (the un-migrated callers constrain the signature — the L3f report's interior-seam row); `find_memory_type`'s flags face FLIPPED here (this landing owns it — the L3f report named it resources.rs's vk-flags consumer) | the resources.rs instance query (`find_memory_type`'s memory-properties read) vs the missing context Instance face | **DONE at L3h** (this row IS the collapse — the context's `ffi_instance` field + accessor landed per the ruling's deferred shape; resources.rs's query rides the wrapper's grown `get_physical_device_memory_properties` method — the zero-caller analysis that deferred it is REVERSED by consumption, its one caller being the flip itself; sky_draw's/corner.rs's identical property queries collapsed in the same stroke — §3a rows L3h-1..4) |
| L3g-2 | the Device wrapper's FOURTEEN-method L3g set (the census receiver-typed, multiline-aware — the module's EIGHTEEN-method device surface across 39 call sites (the review's correction — the method multiplicities' sum); FOUR already on it: `unmap_memory`/`destroy_buffer`/`free_memory` (L3b) + `wait_for_fences` (L3e); the survey's three multiline `ctx.device`⏎`.method(…)` chains — begin/end/queue-submit + create_fence — caught once more, the L2a/L3b/L3c/L3d/L3e class): `create_shader_module`, `create_command_pool`, `allocate_command_buffers` (the null-seeded Vec form — the Info's own count the vector's length; the PFN writes every slot; the Err arm drops unobserved), `begin_command_buffer`, `end_command_buffer`, `create_fence`, `queue_submit` (the count/pointer pair from the submit slice), `destroy_fence`, `destroy_command_pool`, `create_buffer`, `get_buffer_memory_requirements`, `bind_buffer_memory`, `map_memory`, `cmd_copy_buffer` (the region slice's count/pointer pair) — every table field + signatures.rs probe pre-existed as L2 material (the 99-command surface; all fourteen probes verified before the edit); the wrapper-module doc gained the L3g clause + the Instance-section parenthetical truth-upped (the memory-properties ride's collapse owner stated — the wrappers.rs module doc's L3c-ruling record); ZERO Instance methods grew (L3g-1's census) | resources.rs's wholly-ffi device surface vs the wrapper surface | the final landing (the ash veneer dies with its last consumer — L3a-1's collapse law) |
| L3g-3 | the five migrated callers' EDGE COLLAPSES (the L3b truth-up law — the landing that made a seam stale owns its truth-up; every site's old "Collapses at resources.rs's own landing" comment replaced with the collapse record): sky_draw (create_mapped_buffer + create_shader_module — ftypes flags/handoffs, the two from_raw round-trips DEAD), corner (the chunked mesh/index pair arms + the monolithic vertex/index arms + the mapped uniform — the indices match's two-arm currencies UNIFIED on ffi (the Some arm's vk round-trip deleted; the staging edges keep their named vk conversions), the four from_raw-pair assignments → same-typed handoffs), proxy_draw (the indirect carve + the three mesh-VBO pairs + the instance carve + the ScopedMappedBuffer growth — ALL NINE usage-flag sites the L3d-1 row recorded are ffi-typed now; the file's `use ash::vk` + `use ash::vk::Handle` DIED — the nine flags + the trait import WERE its entire ash read surface (measured: zero `vk::` reads remain), deleted-not-accumulated), capture (the readback destination — the from_raw pair dead, the field assignment a handoff), swapchain (the depth attachment's find_memory_type flags — vk→ffi `from_raw` at the call edge, the L3f-1 field-hold's currency kept) | the migrated consumers of resources.rs vs the module's now-ffi faces | DONE (each collapse IS the record) |
| L3g-4 | the NINE un-migrated consumers' seam sites — the named, collapse-commented edge conversions (the L3c-5..7 consumer-edge class, inverted direction — the producers migrated HERE): textures.rs (`find_memory_type` ×3 flag conversions + the two `with_upload_commands` closure heads shadow the ffi cmd into its ash twin — one conversion per closure; `use super::ffi::types` added), context.rs (the region-statics attach's two helper calls — flags ffi at the call, the pair converts to the field's ash currency at ONE named edge each; the file's existing `types` import ridden), pipelines.rs (the scene VBO/IBO pairs + the region growth guard + commit + the initial carve + the SEVEN module creations — each module's round-trip at its creation edge so the drain + stage reads ride the ash value; `ftypes` ridden — **ALL COLLAPSED at L3m** (pipelines.rs's own migration): the module's faces are the ffi transcription's now; every round-trip is a same-typed handoff — the L3b truth-up law's deletions), shadow_draw (find_memory_type + the frame uniform pair + the readback pair + the two modules — **ALL COLLAPSED at L3n** (shadow_draw's own migration): the find_memory_type flags are the same-typed constant now, the two mapped-buffer pairs are same-typed handoffs (the era's round-trips DELETED), and both shader modules ride the ffi face directly), post_draw (find_memory_type + the params pair + the SEVEN modules — **ALL COLLAPSED at L3q** (post_draw's own migration): the flags are the same-typed constant now, the mapped-buffer pair is a same-typed handoff, and all seven shader modules ride the ffi face directly), reflection_draw (find_memory_type + the params pair + the three modules — **ALL COLLAPSED at L3p** (reflection_draw's own migration): the flags are the same-typed constant now, the mapped-buffer pair is a same-typed handoff (the era's round-trip DELETED), and all three shader modules ride the ffi face directly), skinned_draw (the growth guard + commit pair + the initial mapped pair + the FIVE modules — **ALL COLLAPSED at L3o** (skinned_draw's own migration): the scoped owner + mapped-buffer pairs are same-typed handoffs and every shader module rides the ffi face directly), staging.rs (the backing growth + the lazy first backing — the Backing fields' ash currency kept; `types` + the Handle trait imports added), frame.rs (the overlay slot's carve — the struct literal's two fields convert, the raw pointer rides — **COLLAPSED at L3l**: the slot's pair is the ffi currency now — same-typed handoff, the conversions DELETED). Every conversion value-identical; every site named with its collapse landing (the consumer's own migration / the context-residue landing for allocate_memory's face) | the un-migrated consumers of resources.rs vs the module's now-ffi faces | each consumer's own migration (design §8 — frame/pipelines/textures mid band; the pass families LAST band); allocate_memory's info face at the context-residue landing |
| L3g-5 | the pub-shape verdict (the L3e/L3f extractor's rule): resources.rs's fourteen declarations captured before (1c4d356) vs after — the diff is the NINE intentional signature flips (the usage-flag params + the returned handles + the callback's command-buffer type + find_memory_type's flags param — every one a `vk::`→`types::` transcription of the same value); the FIVE pure-CPU items (`advance_target_fault_plan`, `advance_lifecycle_fault_plan`, the struct/impl/Drop headers) BYTE-IDENTICAL; the whole surface is `pub(super)` — PRIVATE to the vulkan module tree (the vulkan.rs:208-212 import block is a private binding; lib.rs re-exports NONE of it) — ZERO external consumers structurally impossible (compiler-envided externality, the workspace compile the witness). Evidence `wave-e5-evidence/l3g-pub-shape.txt` (14 declarations ×2, the nine flips listed) | the pub edge vs the un-migrated callers | n/a — the seam IS the record; no external consumer existed to collide |
| L3g-6 | the test surface + the allow audit: tests/ ZERO edits (git-diff empty — no test wiring moved; the L2b/PR-#232's disclosure class did not fire); the suite HELD 449/0/0 debug (the eight-two integration witnesses byte-untouched — resource_growth_witness's source-read legs green on the migrated texts; the lib's eight fault-seam tests byte-identical (the two batteries ×4) — the advance plans' region untouched, the brief's byte-identity requirement met by deletion-not-modification); the masking test (the charter's audit clause): `#![allow(dead_code)]` removed from ffi/mod.rs → clippy → the remaining masked set = the legitimate not-yet-consumed surface ONLY: the Instance-table fields awaiting the textures/context-residue landings (`get_physical_device_image_format_properties`, `get_physical_device_memory_properties` — L3g-1's record), the Device-table fields without wrapper methods yet (the 99-command surface's remainder), the unconsumed transcription types/constants, the battery-only constants — ZERO dead methods created or left by this landing (the fourteen grew AND ride resources.rs; the Instance-method non-growth per L3g-1 kept the surface clean); the allow restored (the collapse law stands — it MUST NOT survive the final landing) | the ffi module's inert-phase allow | the final landing (the allow's removal law) |
| L3h-1 | the FfiInstance field + accessor (context.rs — the L3c ruling's deferred shape, landed): the `create_instance` local BECOMES the context field `ffi_instance` (ONE construction, no re-resolution — the bootstrap's instance and the context's handle/table are the SAME objects the veneer was rebuilt from); `ffi_instance()` accessor mirrors `ffi_device()`; the ash `instance` veneer field SURVIVES (mid band's remainder holds ctx.device/instance sites — seams 1/2 stand until their last consumers); the context's OWN query (`pose_binding_limits`) flips through the accessor. The field's doc states the coexistence + the mutual death law (L3a-1's shape, instance-level twin) | the context's instance reads + the collapsed interior trio's queries vs the missing hand-rolled Instance face | DONE (this row IS the landing — §3 seam 1's PARTIAL COLLAPSE record) |
| L3h-2 | the wrapper regrowth (ffi/wrappers.rs — THREE methods, EVERY one consumed the moment it landed — the audit law's no-dead-method clause; the table fields tables.rs:146/:153/:387 + the signature probes signatures.rs:104/:116 + the roundtrip witnesses all pre-existed as L2 material — verified pre-edit): `Instance::get_physical_device_format_properties` (the de4c333 deletion's REGROW condition met — the depth pick consumes it, the fold's named condition), `Instance::get_physical_device_memory_properties` (find_memory_type consumes it — L3g-1's zero-caller analysis REVERSED by consumption: its one caller is the flip itself), `Device::destroy_pipeline_cache` (the manifest's cache rung consumes it — the destroy_device sibling the L3e/L3f notes left pending, retired here); the module doc gained the L3h clauses + the two pending-half retirements truth-upped | the three migrated reads (depth pick ×3 probes / find_memory_type / manifest rung) vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3h-3 | the depth pick onto the wrapper (context.rs + renderer.rs): `pick_depth_format`'s instance param flips `&ash::Instance` → `&FfiInstance` (the pub-shape extractor's ONLY diff — 55→56 declarations: the new `ffi_instance` accessor (additive) + this param flip; every other declaration byte-identical — l3h-pub-shape evidence); the three probes ride the wrapper with the types' registry-format constants (D32=126 / D24_S8=129 / D16=124 — the identical bits) + ONE physical-device handle conversion at the fn head (`types::PhysicalDevice::from_raw` — the param's vk face + the `vk::Format` return face HELD: config's negotiate/resolve + renderer.rs's consumers hold the vk currency — the type-literal residue, design §8); the bools cross unchanged into `config::negotiate_depth_format`/`resolve_depth_format`; renderer.rs:789's ONE-LINE caller conversion (`&ctx.instance` → `ctx.ffi_instance()`) — the lead's PRE-RULED seam (the brief's :820 `vk::SwapchainKHR::null()` untouched — it rides the frame band's currency flip) | the depth-format pick (construction-time, once per renderer) vs the instance face | DONE (the pub-crate flip's sole consumer converted at the pre-ruled edge) |
| L3h-4 | the interior trio COLLAPSED (the L3c ruling's + L3g-1's designated collapse point — sky_draw.rs, corner.rs, resources.rs): each site's `ctx.instance.get_physical_device_*(ctx.physical_device)` (unsafe ash block) → `ctx.ffi_instance().get_physical_device_*(<types>::PhysicalDevice::from_raw(ctx.physical_device.as_raw()))` (the wrapper carries the unsafe inside — the callers' unsafe blocks + SAFETY comments die; the manifest's Lifetime invariant unchanged); the seam paragraphs → COLLAPSED records; resources.rs's loop round-trip (`from_raw(...).contains(...)`) deleted — the queried flags are that module's own currency now (the identical subset formula, one conversion less). **THE OWNERSHIP RECORD (the brief's tension, resolved + disclosed):** the FILE OWNERSHIP line named context.rs/wrappers.rs/renderer.rs:789/docs, while §1+§2 commanded the trio's collapse with "each site's comment updates to COLLAPSED" and the L3c ruling/L3g-1 designated THIS landing as the collapse point — the three site edits executed here (the L3b/L3c precedent's ownership-extension pattern, recorded for review; STOP-AND-RECORD's ambiguity trigger considered — the commands' specificity + the wake template's "<N> interior seams COLLAPSED" slot resolved it toward executing the command) | the trio's migrated queries vs the context Instance face | DONE (each COLLAPSED comment IS the record) |
| L3h-5 | the residue's remaining device/instance call flips (context.rs — the census's device-call list): `destroy_target_image`/`_image_view`/`_framebuffer`/`free_target_memory` ×4 — edge handle conversions (`types::*::from_raw(x.as_raw())` — value-identical raw seams; the pass families' ash currency is THEIR migrations') + the destroys ride `ffi_device()` (the `unsafe fn` signatures HELD — API + contract exact; the census counters unchanged); `device_wait_idle` ×2 (`release_staged_scene_resources`' rollback idle + `device_idle`) onto `ffi_device()` with the choke-point conversion (`vk::Result::from_raw` — seam 9's shape; the classifying `RendererError::vk` unchanged); the teardown manifest's LAST THREE veneer rungs (pipeline_cache → device → instance) onto our chain — the cache handle converts at its rung edge, the order + guards EXACT (rung 7's row restated in §2), the outer `unsafe` block retires (the wrappers carry the unsafe inside — the SAFETY contract text rides on as a comment); the region-statics local (attach_region_statics): the resources helper's pair is a SAME-TYPED handoff now (the L3g edge conversions deleted, not accumulated), the NotSubmitted arm's release flipped, the install converts at the field's ONE named edge — `RegionStaticsResources`' vk field faces HELD (frame.rs:2885's `cmd_bind_vertex_buffers` binds the vk face — the field flip merges into frame.rs's own migration, L3f-1's face-hold class) | the context's own device/instance calls vs the veneers | DONE for the named flips; the field-face holds named (frame.rs's + textures.rs's own migrations) — **frame.rs's half EXECUTED at L3l** (the L3h-5 record's designated merge): `RegionStaticsResources`'s pair flipped to the ffi transcription (the install's round-trips + frame.rs's bind are same-typed now; the struct's `release` rides our chain); textures.rs's half stands (its own record) |
| L3h-6 | `create_flags`' face flip (the plan helper's last vk:: return — `types::InstanceCreateFlags`, the same 0x1/0x0 bits) + its TWO create-info call sites (`from_raw(...as_raw())` conversions dead) + the FOUR policy-test assertion rewires (`.as_raw()` comparison — the established ffi-flag pattern, abi.rs:2064's form; the flag types derive no Debug; same-value comparisons, zero weakened assertions — the L3f-5 wiring-only class, IN-FILE tests only; tests/ ZERO edits) | the instance-create flags face vs the plan helper's consumers | DONE |
| L3h-7 | the HELD faces (the census's enumerated residues — unflipped, each with its owner): `allocate_memory` (vk info face — textures.rs ×3 + swapchain.rs pin the signature; the L3g-6 clause STANDS: the DeviceTable.allocate_memory field stays masked until those consumers migrate; the def's doc now names the seam); `create_target_image`/`_image_view`/`_framebuffer` + `allocate_target_memory` (vk info faces pinned by the pass families' construction currency — their interiors ride the veneer); `init_atlas`'s args (`Texture::upload`'s textures face); `pick_surface_format`'s return + `depth_aspect` (renderer/swapchain/post/reflection consumers hold the vk faces — the type-literal residue); `device_query_failed`'s error conversion + the context-literal conversions + the veneer constructions (seams 8/9/10 — the error surface + the kept fields' faces — the final landing). The ALLOW AUDIT (gate 7): the masking test's item-level delta vs HEAD — ZERO regressions; the three regrown methods' table fields LEAVE the masked set (consumed); the allow restored (git diff empty on ffi/mod.rs); the suite HELD 449/0/0 debug+release (the 82 witnesses byte-untouched — no new batteries; the +0 is the measured actual) | the un-migrated consumers' pinned faces vs the migration | each owner's landing (textures/frame/pipelines/the pass families — design §8) + the final landing for the error surface |
| L3i-1 | the staging migration's census (receiver-typed, multiline-aware, tree 0b699d4): staging.rs measures **166 `vk::` lines** (the design §8 inventory's "~163" is its own line-regex histogram's axis — the L3e/L3h census-correction class); the device surface = **TWENTY methods across 45 device-call sites** — SIXTEEN already on the wrapper surface from L3b/L3e/L3f/L3g (27 sites: destroy/free/unmap family, the fence family, the L3g pool/command-buffer/fence/submit chain, `wait_for_fences`, `cmd_copy_buffer`), FOUR grown here (18 sites: `get_fence_status` ×4, `free_command_buffers` ×5, `cmd_pipeline_barrier` ×6, `cmd_copy_buffer_to_image` ×3 — the survey's line grep missed the five `ctx.device`⏎`.method(…)` / `self.ctx`⏎`.device`⏎`.method(…)` multiline chains — the L2a..L3g class, caught once more; every table field + signature probe + roundtrip witness pre-existed as L2 material — the 99-command surface). The `execute_records` bare-`&ash::Device` parameter class (the inventory's :1457 naming): a PRIVATE fn with ONE caller (the flush) — flipped to `&FfiDevice` in-landing (the census decides each; no pub face carries it). The pub-consumer census (tree-walk): textures.rs (UN-MIGRATED) / corner.rs + resources.rs (MIGRATED — their named interior seams) / the dispatch-level consumers (context.rs, renderer.rs, vulkan.rs, resource_growth.rs, pipelines.rs, proxy_draw.rs — dispatch-level API only). NO consumer outside the census; the surface is pub(crate) via vulkan.rs's private binding chain (lib.rs re-exports NONE of the vulkan tree) — ZERO external consumers structurally possible (the STOP-AND-RECORD trigger unfired) | the staging module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3i-2/3/4) |
| L3i-2 | the wrapper regrowth (ffi/wrappers.rs — FOUR methods, EVERY one consumed the moment it landed — the audit law's no-dead-method clause; the table fields tables.rs:186/:207/:249/:372 + the signature probes signatures.rs:365/:819/:1001/:1045 + the roundtrip witnesses all pre-existed as L2 material — verified pre-edit): `get_fence_status` (the classified-poll surface — ash's exact SUCCESS→true/NOT_READY→false mapping verified at source `device.rs:2447-2454`; the other results ride UNMAPPED the `wait_for_fences` shape — the classifiers' device-loss typing unchanged), `free_command_buffers` (the retire surface — the count/pointer pair from the slice, the L2b law), `cmd_pipeline_barrier` (the replay executor's barrier commands — THREE count/pointer pairs, each from its own slice; the empty slices ride zero counts; the registry's OWN parameter list — the documented `too_many_arguments` allow), `cmd_copy_buffer_to_image` (the replay executor's image copies — the region count from the slice); the module doc gained the L3i clause | the staging pool's retire/drain/teardown chains + the flush's recording sequence + the replay executor vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3i-3 | the pub-face dispositions (the module's distinctive risk — the census's enumeration): the FACE FLIPS (vk::→types:: — the consumer set rules, every edge named): the STAGING_* constants' DeviceSize face (u64 aliases — zero-visible to consumers), `plan_mip_levels`' base param, `record_buffer_copy`/`record_texture_copy`/`stage_mip_chain`/`record_texture_mip_chain`'s handle/extent params, `StagedRegion`/`PlannedMipLevel`/`TiledTextureCopySpec`/`StagingRecord`/`UploadTicket.fence`/`StagingDestination`'s field faces (the extractor's field-exclusion rule; every consumer enumerated). The consumer edges: **corner.rs + resources.rs (MIGRATED) — their named interior seams COLLAPSED here** (the same-typed handoffs — the L3b truth-up law; the sites' own comments named this landing); **textures.rs (UN-MIGRATED) — the named edge seams** (the base-extent locals + the Texture handles' from_raw conversions, collapse-commented at textures.rs's own landing — its Texture/MipLevel fields flip with it; **COLLAPSED at L3k** — §3a row L3k-4); the dispatch-level consumers **ZERO edits** (FlushMode/FlushDisposition/tickets/census reads — unchanged; the constants' aliases zero-visible). The HELD faces (named, each with its owner): the ERROR SURFACE's 13 `vk::Result::from_raw` choke-point conversions (the classifiers' + `RendererError::vk`'s vk::Result currency — shared with the un-migrated frame/pipelines bands; seam 9's final-landing owner), the context's ash-typed `graphics_queue` field (converted at the flush's ONE edge — resources.rs's `with_upload_commands` queue edge's exact shape; the frame band owns the field's flip — **EXECUTED at L3l** (the frame migration flipped `graphics_queue` to the ffi transcription; the flush's + `with_upload_commands`'s convert-at-edge round-trips are DELETED — same-typed handoffs, the L3b truth-up law; staging.rs's module-doc hold retired with them), the tests' `generate_mip_chain` vk face (textures.rs's own currency). The Debug-derive drops (PlannedMipLevel/TiledTextureCopySpec/StagingRecord/UploadTicket/UploadTicketAggregate/FlushDisposition/StagingDestination — the transcriptions carry no Debug; the landed ffied-state structs' precedent — ZERO consumers format these types, grep-verified) | the pub faces vs the consumers' currencies | textures.rs's landing (the named seams' collapse) + the frame band (the queue field) + the final landing (the error surface) |
| L3i-4 | the behavior-pinned machinery (byte-identical — the CI/lavapipe legs pin; the owner-rig rows ride UNCHANGED): the arena/bump discipline, the 16 MiB chunk budget (`STAGING_CHUNK_BUDGET_BYTES`), the stuck-fence protocol (the classified polls + the timeout arms + the quarantine + the drain's release sweep), the availability typing (`StagingAvailability`/`classify_backing_failure`), the UploadTicket identity scheme (the pool-minted ids + the fence — the aggregate untouched); the ownership table (report §1e — the pool's buffers/memories/fences/command pools: creator → ONE destroyer → holding state; the manifest's staging-destroy rung rides via `StagingPool::destroy` — the call site byte-unchanged); the in-file test rewires (WIRING-ONLY, disclosed: the mip oracle's literals to the ffi faces; `generate_mip_chain`'s vk face kept — textures.rs's currency); **tests/ ZERO edits** (git-diff empty — the 82 witnesses byte-untouched); the suite HELD **449/0/0** debug+release (no new batteries — the +0 is the measured actual); the two RED doctors captured (the corrupted loader name → the roundtrip battery RED "asked-command set drifts"; the structural wiring swap → COMPILE E0061 — both reverted, green again); the pub-shape extractor's 49→49 declarations, the 9 diffs ALL the intentional flips (the l3e..l3h rule); the dead-doc-link truth-up (the `staging_destroy_idle_failure` dangling intra-doc reference — pre-existing, no such method on the tree; the field's doc restated to the current truth) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3i-report.md §3) |
| L3j-1 | the descriptors migration's census (receiver-typed, multiline-aware, tree 7ef6e54): descriptors.rs measures **29 `vk::` lines — the design §8 inventory's figure EXACT** (the L3e/L3h correction class did not fire — the module is small enough that the histogram axis matched the receiver-typed walk); the device surface = **6 methods across 15 device-call sites** (`update_descriptor_sets` ×1 — the atlas write; `destroy_descriptor_set_layout` ×5 — the foundation destroy + the two helpers' failure arms; `destroy_descriptor_pool` ×3 — the same arms; `create_descriptor_set_layout` ×2 / `create_descriptor_pool` ×2 / `allocate_descriptor_sets` ×2 — the two helpers' creation chains), THREE (the L3b destroy/update siblings) already on the wrapper surface; the survey's line-grep-miss class caught once more (the `ctx`⏎`.device`⏎`.create_descriptor_set_layout(…)` let-chains in both helpers; shadow_draw's `create_sets::<{ MATERIAL_COUNT * 2 }>(` arg-split call — the line grep's blind spot, the census's duty). The PUB-consumer census (tree-walk): the module is **RE-EXPORTED — lib.rs:56 `pub use vulkan::{descriptors, textures}`** (this landing's distinctive fact — the L3e..L3i surfaces were pub(crate)-only; the compiler-enforced externality claim does not apply here) — the whole-workspace tree-walk found **ZERO external consumers** (`DescriptorFoundation` appears ONLY inside engine-renderer; the engine-persist/engine-slice grep hits are the unrelated `equivalent_location_descriptors` symbol); in-crate consumers: context.rs (the field + `Default` + construct + the manifest destroy rung — ALL type-neutral, **the file got ZERO edits**), pipelines.rs:1489 (the `.layout` read), frame.rs:2968 (the `.set` read), the four passes — **EIGHT call sites** (sky_draw :190, corner :872 sized, shadow_draw :492 + :561, skinned_draw :450 + :1217 + :1308 + :1411). The wrapper premise verified PRE-EDIT: every table field + signature probe + roundtrip witness pre-existed as L2 material (the 99-command surface) — the THREE wrapper methods were the only missing piece (the L3g/L3h/L3i pattern) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3j-2/3/4) |
| L3j-2 | the wrapper regrowth (ffi/wrappers.rs — THREE methods, EVERY one consumed the moment it landed — the audit law's no-dead-methods clause): `create_descriptor_set_layout` (the foundation + per-family layouts — create_pipeline_cache's shape: null-seeded out-param, the UNMAPPED Result (the caller's choke keeps the device-loss typing), allocator null), `create_descriptor_pool` (the pool — the ONE destruction owner of its sets, per the L3b destroy siblings' docs), `allocate_descriptor_sets` (the one-shot allocation — the L3g `allocate_command_buffers`' EXACT shape: the count from the info's own `descriptor_set_count`, the null-seeded vec the PFN fills every slot, the Err arm drops unobserved); the module doc gained the L3j clause (the SIX create/allocate sites + the L3b trio's pre-existence). Consumers: the two helpers' creation chains — descriptors.rs's create_sets/create_sets_sized are the ONLY reachable riders (the STOP-AND-RECORD trigger unfired; zero consumers outside the census) | the descriptors module's create/allocate surface vs the wrapper surface | the final landing (the veneer dies with its last consumer — L3a-1's collapse law) |
| L3j-3 | the pub-face dispositions (the extractor's 6→6 verdict — l3j-pub-shape.txt; the two declaration diffs are the ONLY diffs): the TWO helper parameter flips (`create_sets`/`create_sets_sized`'s binding + pool-size params vk::→ftypes::) + the THREE struct field faces (pool/layout/set vk::→ftypes:: — the extractor's field-exclusion rule; every consumer enumerated by the census: pipelines.rs:1489 + frame.rs:2968 + context.rs's type-neutral sites) + the `new`'s params **HELD** (the vk::ImageView/vk::Sampler faces pinned by textures.rs's UN-MIGRATED view/sampler currency — the L3h-7 hold class; new()'s interior carries the TWO named value-identical raw round-trips — the sampler's immutable-samplers edge + the atlas view's write edge — collapsing at textures.rs's landing (**COLLAPSED at L3k**: new()'s params flipped to the ffi faces, both round-trips DELETED — §3a rows L3k-3/L3k-4; the L2a size/align battery pins the handle parity either way) + the ERROR SURFACE's SIX choke points (the two helpers' create/alloc arms — `vk::Result::from_raw(e.as_raw())` at each map_err — seam 9's shape, the final landing's owner). The consumer edges: **sky_draw + corner (MIGRATED) — their named interior seams COLLAPSED here** (the bindings/pool-sizes construction flipped to ftypes currency — builders to struct literals; the returned handles are same-typed handoffs now — the `from_raw` triples DELETED, not accumulated; the write-block identity round-trips folded per the L3b truth-up law); **shadow_draw + skinned_draw (UN-MIGRATED) — the named edge conversions** (TWO file-private `ffi_binding`/`ffi_pool_size` helper pairs — the value-identical raw round-trips incl. the pointer-identical immutable-sampler array reads (the pointer-sized dispatchable handles, both transcriptions' layouts pinned); the SIX call sites' args converted at the calls (the review's correction: shadow_draw ×2 + skinned_draw ×4 — the clause's original 'eight' wrongly folded in the sky/corner COLLAPSED seams, which are same-typed handoffs, not call-edge conversions; L3j-1's four-pass total and report §1d tally correctly); the returns converted BACK to this-currency ash handles right at each destructure — every downstream read (the state fields, the pipeline-layout slices, the ash writes, the teardown guards) BYTE-UNCHANGED — **shadow_draw's half COLLAPSED at L3n** (shadow_draw's own migration — the designated owner): both file-private helper pairs are DELETED (the constructions are the ftypes face directly — the §4b immutable-sampler binding's `descriptor_count` STATED from the samplers' own len() — the L3j SEGV lesson's own rule); the returns are same-typed handoffs (the era's round-trips DELETED, the L3b truth-up law); **skinned_draw's half COLLAPSED at L3o** (its own migration): its four call sites construct directly on the ftypes face, both file-private helpers are DELETED, and the returns are same-typed handoffs; **pipelines.rs + frame.rs (UN-MIGRATED) — the single-site edge conversions** (the `.layout`/`.set` reads convert at their one site each — the collapse-comments name their own migrations). The externallity note: the field flips are crate-ROOT-visible in principle (the re-export) — ZERO external consumers verified; the raw bits are identical (u64 non-dispatchable handles) even for a hypothetical reader. The Debug posture: the transcriptions carry no Debug for the flipped handle types; DescriptorFoundation derives only Default (required by the fields) — ZERO consumers format the type (grep-verified) | the pub faces vs the consumers' currencies | textures.rs's landing (the `new` params' collapse + corner's sampler edge) — **ARRIVED at L3k** (the params flipped; corner's sampler edge COLLAPSED — §3a row L3k-4) + shadow_draw's/skinned_draw's/pipelines.rs's/frame.rs's own migrations (the named edges) — **frame.rs's edge EXECUTED at L3l** (the `.set` read at the overlay bind is a same-typed handoff now — the L3j-era round-trip DELETED); **pipelines.rs's edge EXECUTED at L3m** (the foundation layout read in `assemble_pipelines` is a same-typed handoff now — the L3j-era round-trip DELETED) — + the final landing (the error surface) |
| L3j-4 | the behavior-pinned machinery (byte-identical — the CI/lavapipe legs pin; the owner-rig rows ride UNCHANGED): the foundation's atlas capacity (POOL_SETS=2 — one live + one spare), the atlas layout's COMBINED_IMAGE_SAMPLER binding (**TRUTH-UP at db2e59b — this row's original claim was FALSE**: the landing read "the ash-era builder left the binding's descriptor_count at ash's Default 0" and emitted Default-0 — but the ash-era chain's `.immutable_samplers(&slice)` builder DERIVES `descriptor_count = slice.len()` (definitions.rs:3537-3538, the queue_priorities sugar's twin), so the original binding carried descriptorCount=1; the zero-descriptor binding + non-null immutable list SEGV'd the offscreen smoke (exit 139 — CI round 1 on PR #239); FIXED by stating the pair explicitly (`descriptor_count: samplers.len() as u32`, the Default tail removed — all five fields explicit); the LAW EXTENDED at §4b (builder-derived counts in NESTED structs join the count/pointer-pair law); the landing author's source-verified sweep of every builder in the landing found ZERO further instances (report §8b — image_info/buffer_info/bindings/pool_sizes/set_layouts all stated len()-derived, max_sets + the plain setters derivation-free, the shadow/skinned converters copy runtime values); the create_sets pair's counter + failure discipline (descriptor_pools +1 after the pool succeeds and BEFORE the alloc — the alloc-failure arm destroys pool+layout WITHOUT decrementing the counter — the ash-era's EXACT shape, preserved bit-for-bit; the error-message strings identical ("create descriptor set layout"/"create descriptor pool"/"allocate descriptor sets")), the destroy orders (destroy(): layout-then-pool; the helpers' alloc-failure arm: pool-then-layout — both exactly as the ash era ran). **The ownership table** (report §1e): the FOUNDATION pool/layout/set — creator `DescriptorFoundation::new` (the init_atlas chain — context.rs:1446) / destroyer `DescriptorFoundation::destroy` (the manifest's rung — context.rs:1955's `std::mem::take(&mut self.descriptors).destroy(self)` — call site BYTE-UNCHANGED; context.rs got ZERO edits); the PER-FAMILY pools/layouts/sets — creator `create_sets`/`create_sets_sized` (the EIGHT call sites) / destroyer the OWNING state's release (sky_draw :419-421 + corner :1317-1318 — our chain since their own landings; shadow_draw :1269-1276 + skinned_draw :1006-1010/:1753-1762 — the ash veneer until their own migrations — the L3a-1 law); **post_draw/reflection_draw's descriptor machinery is OUTSIDE this landing's surface** (their own ash create/destroy paths — they never rode descriptors.rs's helpers; their own landings); **reflection_draw's own machinery COLLAPSED onto our chain at L3p** (its pool/layout/set create + allocate + destroy family, both the `alloc_sets` fixed-N and `alloc_sets_sized` dynamic forms — the manual count/pointer pairs, the counter + failure orders preserved, the error strings verbatim; post_draw's machinery **COLLAPSED onto our chain at L3q** (its pool/layout/set create + allocate + destroy family, the manual count/pointer pairs — the counter + failure orders preserved, the error strings verbatim — the LAST band's closer); the sets' writes: the exactly-once fresh-set write discipline (update_descriptor_sets at creation — the wrapper's count/pointer pair from the write slice). The gates: suite **449/0/0 HELD debug+release** (NO count movement — no new batteries; the three grown methods ride the pre-existing L2 table fields/probes/witnesses; tests/ **ZERO edits** — git-diff empty; the 82 integration witnesses byte-untouched); fmt 0; clippy 0 (the 0-cfg-lines diff grep — every changed line cfg-neutral; the windows arm walls off locally per the L2b record — the standing disclosure); the count+docs CI gates 0+0; the TWO RED doctors (the corrupted loader name → the device-table roundtrip battery's asked-set drift RED — "vkCreateDescriptorPool never asked, vkDestroyDescriptorPool asked twice"; the structural wiring swap → E0061+E0308 compile RED); the extractor's 6→6 PROCEED; the allow audit **ZERO wiring regressions** (8 retirements — 5 consumption proofs + 3 cluster-granularity retractions; 2 cluster-duplicate re-attributions; 407→401; the allow RESTORED — git-diff empty on ffi/mod.rs) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3j-report.md §3) |
| L3k-1 | The textures migration's census (receiver-typed, multiline-aware, tree 8b719fb): textures.rs measures **188 `vk::` lines / 197 occurrences** (the design §8 inventory's ~186/~195 is its line-regex histogram axis — the L3e/L3h correction class; the receiver-typed walk is the measured actual); the device surface = **18 methods across 41 device-call sites** + the **2 instance queries** (4 sites — `get_physical_device_image_format_properties` ×2 + `get_physical_device_properties` ×2); FIFTEEN device methods already rode L3b/L3e/L3f/L3g; the three grown take the sampler pair + the unmappable-VRAM fallback (every table field + probe + witness pre-existed — verified pre-edit); the module is **the RE-EXPORT MODULE** (lib.rs:56 — the L3j flag's full circle): the whole-workspace tree-walk's external consumers are the **five engine-slice pure-CPU reads** (TextureRole variants ×3, `ColorSemantics::decode_texel`, `srgb_encode_unit`) — **ZERO vk:: readers; the collision trigger UNFIRED**; the `pub use ash::vk` re-export is HELD with a named owner — `capture_publication_witness`'s `vk::CompositeAlphaFlagsKHR` reads ride config.rs's ash face (`resolve_composite_alpha`/`CompositeAlphaChoice` — the type-literal residue, design §8: config is outside this landing), and the re-export is their only crate-reachable path (it dies with that residue — the final landing); `surface_format_decision`'s census verdict: **FLIPPED** (the L3f-2 record named this landing as its collapse — `pick_surface_format` converts at its OWN exit, its renderer/swapchain consumers hold the vk faces with ZERO edits — L3f-1's face-hold class) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3k-2..6) |
| L3k-2 | The wrapper regrowth (ffi/wrappers.rs — FOUR methods, EVERY one consumed at landing — the audit law): `create_sampler` (the pool pair's creation half — the create_image shape: null-seeded out-param, UNMAPPED Result, allocator null), `destroy_sampler` (the pool's ONE destruction owner), `cmd_update_buffer` (the retained paths' unmappable-VRAM fallback — the data slice IS the count/pointer pair's source: `dataSize` = the same slice's `len()` its pointer rides, the L2b law; ash's own `&[u8]` helper form matched — the FK's parameter list verified at signatures.rs:1032-1044 + the tables' roundtrip at :1549-1551), `Instance::get_physical_device_image_format_properties` (the LAST instance-table property field without a wrapper method — the L3h clause's pending half retired: the regrow condition's consumer set = the module's own two probes; UNMAPPED Result — the caller's choke keeps the device-loss typing; the plain copy feeds the extent-ceiling check); the module doc gained the L3k clauses + the L3h clause's pending-half retirement. Consumers: textures.rs's call sites ONLY (zero riders elsewhere — the census's closure) | the module's device/instance surface vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3k-3 | The pub-face dispositions (the re-export module's distinctive risk — the brief's census rule: flip where the consumer set rules, name the edge where it doesn't): **FLIPPED** — every vk-typed face of the contract + the states (display_transfer_for's params, the two SUPPORTED tables, surface_format_decision's offered/return, TextureUploadPlan.format, ColorSemantics::vulkan_format, MipLevel.extent, generate_mip_chain's extent param, texel_bytes, Texture's five fields, SamplerPool's three fields + every method's faces) — vk::→types::, every consumer enumerated by L3k-1's walk; **the three-type re-export ADDED** (`pub use super::ffi::types::{ColorSpaceKHR, Extent2D, Format}` — the disclosure class's access route: the integration witnesses + scene_description's in-file generator test name the transcription types through textures' re-export chain — the ffi tree itself stays private (vulkan.rs's `mod ffi`); named items only; zero external consumers read them — the tree-walk). **HELD + NAMED** (each with its owner): (a) the `pub use ash::vk` re-export — the capture witness's config reads (the config type-literal migration owns its death); (b) `VulkanContext::allocate_memory`'s vk-info face — the three texture-alloc sites ride it with named comments at each site (swapchain.rs's own edge still constrains the signature — the L3g-6/L3h-7 clause stands; DeviceTable.allocate_memory stays masked with it); (c) the error surface's **19 choke-point conversions** (`vk::Result::from_raw(e.as_raw())` at every device-result `map_err` — seam 9's shape, the final landing's owner); (d) `ctx.physical_device`'s ash-handle edges at the two instance queries (the field's currency is the last band's face). The Debug posture: TextureUploadPlan + MipLevel's Debug derives DROPPED (the flipped fields carry no Debug; ZERO formatters — grep-verified across src/ + tests/); the TWO error-message shapes are bounded intentional text changes (seam 10's form — same codes, same refusals, same arms): surface_format_decision's refusal renders the supported tables by their registry NAMES (the literals tied to the tables' own bytes — the G5 contract's words) + the offered pairs as registry codes (unknown formats stay honest), generate_mip_chain's extent renders WIDTH×HEIGHT (the RECORD-02 refusal's both-sides-naming text + its witnesses' substring pins byte-kept) | the pub faces vs the consumers' currencies | textures.rs's landing (this row) + the config type-literal migration (the re-export) + swapchain/error-surface landings (the named holds) |
| L3k-4 | The consumer edges (the ten-landing pattern): **COLLAPSED** — corner.rs's NAMED seams (generate_mip_chain's extent literal, the two `extent_2d` construction literals, the REPEAT sampler arg, the binding's sampler-write edge, the albedo image_view write, the tiled-copy's image edge, BOTH staging-destination clusters, + the four accessor round-trips texture_view/nearest_sampler/albedo_view/repeat_sampler — each site's comment was THIS landing's name; the value-identical raw seams DELETED, not accumulated — the L3b truth-up law; corner's `use ash::vk` DIED — its ash read surface is the physical_device edge's Handle import alone now, re-documented); descriptors.rs's `new` params flipped + its TWO interior seams collapsed (the L3j-3 designated point — sampler edge + atlas write edge same-typed handoffs; its Handle import died with its last from_raw); context.rs's `init_atlas` (the atlas call's format/extent args are the ffi faces now + the new()-call comment) + `pick_surface_format` (the offered vector stays ffi — the down-convert map deleted; the chosen pair converts back at ONE named exit edge); post_draw.rs's display_transfer_for call site (the format arg converted at the edge while swapchain.format's face held per L3f-1 — **at L3q** both faces are the ffi transcription's and the call is same-typed; the error's `{swapchain_format:?}` Debug read is preserved via the named ash-format conversion, the text byte-identical); scene_description.rs's in-file tests (the three format asserts to as_raw + the generator's extent literal through the re-export); staging.rs's in-file tests (the two extent literals + `use ash::vk` deleted + the module doc's seam sentence truth-upped — textures' row now COLLAPSED). The dispatch-level consumers — ZERO edits (renderer.rs/vulkan.rs/frame.rs's Texture/SamplerPool imports are type-neutral private bindings) | the migrated module's pub faces vs every consumer's currency | DONE (each collapse IS the record) |
| L3k-5 | The test surface (the DISCLOSURE class — the brief's enumeration): tests/color_contract.rs + tests/scene_replacement.rs flip their WIRING — vk literals to the re-exported transcription names (`vk::Format::` → `Format::` etc.), the non-Debug comparisons to the same-bit as_raw form (the established ffi-type pattern — L3h-6), the two `expect_err` sites to match-form rewires (expect_err's exact semantics — the Debug-free Ok types), PASS_THROUGH_EXT to `from_raw(1_000_104_013)` (the registry's own code — offset 13 of extension 105; the named-constants set carries only measured variants; the RC round's correction: the original from_raw(2) was an undefined value wearing a false provenance comment), and ONE source-read leg truth-upped (`.mip_level(` → `mip_level: level as u32` — the ash builder's mechanism is gone; the field-set states the same invariant, the leg's string tracks the surviving construction — recorded line-by-line in the disclosure proof l3k-disclosure-proof.txt); **capture_publication_witness: ZERO edits** (its `vk` import rides the HELD re-export — its config reads are unchanged); the 82 witnesses' COUNTS hold (the seven integration binaries sum 82 — 13+17+11+4+15+11+11; the FULL suite is 367 lib + 82 = 449; the review's correction: this line's original '= 449 total' conflated the integration sum with the suite total); zero cfg-gated tests (the 0-cfg-lines diff grep); the suite's 449/0/0 HELD (the §3 gates) | the contract witnesses' currency vs the module's flip | DONE (the disclosure proof IS the record) |
| L3k-6 | The behavior-pinned machinery + the ownership table (byte-identical where pinned; the CI/lavapipe legs + the atlas routes are the texture gates): the creation sequence (validate → image → allocation → bind → view), the barrier pair + the ONE copy per path (the staging replay executor's idiom transcribed 1:1 — the barrier base + its two derived snapshots mirror the ash builder's consume-by-value chain), the per-level region construction (buffer_offset + mip_level + per-level extent), the UpdateBuffer fallback's chunk arithmetic (64 KiB/4-word rules + the partial-tail's last-buffer form) + the chain's per-level offsets, `texture_allocations`/`sampler_creations`' +1 points + the staging-tail recording, every error string verbatim, the counters' failure orders, the destroy orders (view→image→memory; sampler nearest→trilinear) + the `mem::take` ownership-reset discipline. **The ownership table**: the SamplerPool's samplers — creator `with_address_mode` (nearest, at new) + `ensure_for` (trilinear, lazily) → ONE destroyer `SamplerPool::destroy` (the manifest rung — context.rs's `std::mem::take(&mut self.samplers).destroy(self)` — call site BYTE-UNCHANGED); the Texture states' image/view/memory — creator `create_image_levels`/`upload_pooled`/`upload_unpooled`/`upload_mip_chain`/`upload_mip_chain_in` (the pooled forms' destroy-on-failure arms + the manifest rung context.rs's `std::mem::take(&mut self.texture).destroy(self)` — BYTE-UNCHANGED; the partial-init ladder releases through the same destroy) → ONE destroyer `Texture::destroy`; the quarantine-destination rule UNCHANGED (batch.register_destination's quarantine move; the in-flight-destination comment carried verbatim — a submitted copy's image belongs to the ticket's quarantine, never the caller's destroy); the create-infos MANUAL (the L2b law + the §4b builder-derived-count extension — the ash-source sweep: EVERY setter the landing's chains used is a plain field assignment (verified at definitions.rs — the image/view/sampler/buffer/barrier/copy builders derive NOTHING); the queue-family pairs (ImageCreateInfo/BufferCreateInfo) ride the EXCLUSIVE-sharing zeros — stated as 0/null at each info, mirroring the Default the builder-era left); the staging pool's own machinery is outside this surface (L3i's record stands). The gates: suite 449/0/0 debug+release HELD; fmt 0; clippy 0; count/docs 0; the RED doctors (l3k-red-doctor-*.txt); the extractor's verdict (l3k-pub-shape.txt); the allow audit's item-level delta (l3k-allow-audit.txt) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3k-report.md §3) |
| L3l-1 | The frame migration's census (receiver-typed, multiline-aware, tree ce35fed): frame.rs measures **154 `vk::` lines** (the design §8 inventory's ~145 is its line-regex histogram axis — the L3e/L3h/L3i correction class); the device surface = **35 distinct methods across 61 receiver-typed call sites** — TWENTY already on the wrapper surface from L3b/L3e/L3f/L3g/L3i; the FIFTEEN grown here take the rest. **The census correction of the landing's own first pass**: `cmd_copy_image_to_buffer` (the capture readback's image→buffer copy — NOT its buffer→image twin) had NO wrapper method (the frame rode the ash veneer for it); its table field (tables.rs:324) + signature probe (signatures.rs:1017) + abi parity (abi.rs:449) pre-existed as L2 material — the first build caught the gap (E0599 — the honest-record class); the wrapper-module doc's clause records the correction. The pub-consumer census (tree-walk): the SwapchainState field consumers = frame.rs / frame_prepare.rs / pipelines.rs / capture.rs / renderer.rs (the L3f-1 record's set — every site enumerated + dispositioned in rows L3l-3/4); the FrameState fence consumers = frame.rs (own) / frame_prepare.rs + renderer.rs (via `GrowthWindow`/`ensure_frame_targets_and_resources` — pipelines.rs's edges) / capture.rs (`readback_depths`'s fence edge); NO consumer outside the census + the pre-ruled set (the worktree-wide compile + the named-items walk — the external-surface check: the ONLY crate-visible addition is `crate::textures::SwapchainKHR` — the disclosure-class route for the pre-ruled renderer.rs :820 site; ZERO external readers — the tree-walk). **The ownership-extension records (the L3h-4/L3k-§4.1 class — commands executed + disclosed):** swapchain.rs (the L3f-1 DECL file — the row + its own seam comments ("collapses at the field-currency landing (frame.rs's migration's band)") named this landing; the field flip is unexecutable without it), context.rs (the L3h-5 designated `RegionStaticsResources` merge + the L3i-3 designated `graphics_queue` flip — both rows name the frame band), resources.rs + staging.rs (their own graphics_queue-edge comments named the frame band — the retirements are the L3b truth-up law's deletions), textures.rs (the re-export extension — the pre-ruled :820 site's only route), renderer.rs's :842/:850 reads (§0's "renderer.rs's reads" enumeration — the config/error-surface faces hold; the conversions are the named edges), pipelines.rs's `GrowthWindow`/`slot_fences` (the FrameState fence-surface edges — the field's flip forces them; pipelines.rs is the brief's named seam file). The wrapper premise verified PRE-EDIT (all fifteen fields + probes + witnesses pre-existed — the 99-command surface; the L3g/L3h/L3i/L3j/L3k pattern). `STOP-AND-RECORD` triggers weighed and UNFIRED (no external consumer; no census-external site; the ownership tensions resolved per the standing precedent + disclosed here) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3l-2..7) |
| L3l-2 | The wrapper regrowth (ffi/wrappers.rs — FIFTEEN methods, EVERY one consumed the moment it landed — the audit law's no-dead-methods clause): `create_semaphore` (the create_fence shape: null-seeded out-param, UNMAPPED Result, allocator null), `destroy_semaphore`, `reset_fences` (the count/pointer pair from the slice — the L2b law), `create_query_pool`, `destroy_query_pool`, `get_query_pool_results` (the typed-slice derivation: queryCount = the slice's len(), dataSize = the slice's own byte span — the clippy-endorsed `size_of_val`, stride = the u64 element size under TYPE_64), `reset_command_buffer` (the registry's NO-device-arg form; the caller discards the Result deliberately — the fail-visible-next-begin shape), `cmd_reset_query_pool`, `cmd_write_timestamp`, `cmd_begin_render_pass` (the begin-info's count/pointer pair is the caller's create-info discipline), `cmd_end_render_pass`, `cmd_set_viewport` + `cmd_set_scissor` (each count from its own slice), `cmd_push_constants` (the `cmd_update_buffer` form — the byte slice IS the count/pointer pair's source), AND `cmd_copy_image_to_buffer` (the image→buffer copy — the census correction of L3l-1; the region count from the slice). The module doc gained the L3l clause (with the correction's account). Consumers: frame.rs's call sites ONLY (the census's closure) | the frame module's device surface vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3l-3 | The L3f-1 pub-face COLLAPSE (the landing's central duty — the row's designated point): `SwapchainState`'s ELEVEN vk-typed fields flipped to the ffi transcriptions (swapchain/images/views/framebuffers/depth_images/depth_memories/depth_views/extent/format/present_mode/depth_format); `new()`'s `old_swapchain` param flipped (the pre-ruled renderer.rs :820 — `crate::textures::SwapchainKHR::null()` via the disclosure-class route — textures.rs's re-export extended with ONE named item, the L3k pattern); `new()`'s four creation-input params KEEP the vk face (their upstreams hold — pick_surface_format's return / PipelineState.render_pass / the depth pick; each converts ONCE at the module's head — named, value-identical); `build()`/`destroy()`'s interiors became same-typed (the L3f-era edge round-trips DELETED — the L3b truth-up law; the allocate_memory seam's named edge HOLDS — the L3g-6/L3h-7/L3k-3 bastion records stand); `drawable_extent`'s return flipped (its own record named this landing); `recreate_swapchain`'s format comparison + the two pipelines-face call edges convert at their named edges. The consumer edges: **frame.rs** — the five swapchain/semaphore handle conversions + the images/framebuffers reads collapse (same-typed); **frame_prepare.rs** — the extent/views/depth_format edges into post_draw/reflection_draw's vk faces convert at their named edges — **the reflection half COLLAPSED at L3p** (reflection's own migration — the L3l-3 named holds): reflection's extent/depth_format are same-typed handoffs now (the era's conversions DELETED; the coordinated release + ensure pass the swapchain's ffi extent/format directly); post_draw's extent/views edges **COLLAPSED at L3q** (its own migration — the swapchain's ffi extent/views pass directly; the L3l-era `views_ash` mirror and its consumer edge are DELETED, the L3b truth-up law); **pipelines.rs** — the two `ensure_post_resources` format/depth arg edges convert (the method's vk faces hold — pipelines.rs's own migration owns them) — **EXECUTED at L3m** (the method's faces flipped with the module migration; the two edges are same-typed handoffs now — §3a row L3m-3's record; the swapchain recreate call site converts its held vk face at its named edge); **capture.rs** — `capture_format_footprint`/`matches`'s format params flipped (their records named this landing), ensure's interior conversions collapsed, the `readback_depths` fence edge converts (shadow_draw's vk face — the LAST band — **COLLAPSED at L3n** (shadow_draw's own migration — this row's named hold): the face is the ffi transcription's now; the edge is a same-typed handoff, the era's conversion DELETED, the L3b truth-up law); **renderer.rs** — :820 (the pre-ruled flip) + the :842/:850 reads convert at their named edges (the config/error-surface faces hold). The `graphics_queue` + `RegionStaticsResources` field flips (context.rs — the L3i-3/L3h-5 designated points) + the resources.rs/staging.rs edge retirements close L3i-3's/L3g-4's frame holds | the pub faces vs the consumers' currencies | frame.rs's landing (this row) + pipelines.rs / shadow_draw / the config+error residues / the final landing (the named holds — **the shadow_draw hold EXECUTED at L3n** (shadow_draw's own migration): the `readback_depths` fence edge + the readback identity compare are same-typed handoffs now) |
| L3l-4 | The frame module's migration (frame.rs wholly — the pub-face collapse's consumer side): the device surface rides `ctx.ffi_device()` (the wrappers carry the unsafe inside — the frame's own call sites' `unsafe` blocks retired with their contract comments preserved); the create-infos are MANUAL (the L2b law — the pool/allocate/semaphore/fence/query infos state every value the builders derived; the §4b builder-derived-count audit: NONE of the frame's constructions carries a builder-derived nested count — every count is a stated literal or a slice's own len()); the error surface HOLDS its vk::Result normalization (the acquire/present result arms + `record_present_result`'s face + every `map_err` choke's `vk::Result::from_raw` — seam 9's shape; the final landing's owner); the sub-recorders' unsafe-fn calls (shadow_draw/reflection_draw/post_draw/scene_record — design §8's LAST band) keep their own `unsafe` blocks at their call sites (the frame's former whole-cascade block's contract, redistributed + re-commented) — **L3n**: shadow_draw's recording faces flipped with its own migration (the sub-recorder fns stay `unsafe` — their contracts unchanged; the frame's call-site unsafe blocks PRESERVED + re-commented exactly as this row's law prescribes — the L3l-4 redistributed contracts); the skinned_draw pass-through call inside the migrated `record_depth_pass` kept its own unsafe block at its edge through L3n; **at L3o the cmd face flipped while the sub-recorder's `unsafe` contract stayed — the direct handoff keeps that block and its SAFETY note**; **at L3p** reflection's three recording faces flipped to the ffi transcriptions (the frame's command/extent edges same-typed — the era's conversions DELETED; the HDR pass + the shared-depth image HOLD post_draw's vk faces) while the frame's reflection call-site unsafe blocks stay PRESERVED + re-commented, the sub-recorder fns' `unsafe` contracts unchanged; **at L3q** post_draw's recording face + the HDR/shared-depth faces flipped (the frame/record.rs post call-site conversions DELETED — same-typed; its unsafe block PRESERVED + re-commented, the sub-recorder fn stays `unsafe`); the L3a-2 pair's frame half + the L3c-2/L3d-4 arrays + the L3e-2 capture-destination edges + the L3f-3 quintet + the L3g-4 overlay carve + the L3h-5 statics bind + the L3j-3 descriptor-set bind + the graphics_queue edges — all COLLAPSED to same-typed handoffs (DELETED, not accumulated); the vk faces that remain are exactly the named holds (the pipelines' construction currency + its swapchain-format faces — pipelines.rs's own migration; **EXECUTED at L3m** — §3a row L3m-3; the LAST band's record faces; the context's physical_device/surface/allocate_memory faces — seam 8/the final landing; the error surface — seam 9) | the module's wholesale surface vs the wrapper surface + the held faces | the named holds' owners (rows L3l-1..3 + the final landing) |
| L3l-5 | The ownership table (the pattern — the manifest's rungs BYTE-UNCHANGED): the frames' command pool + per-slot command buffers — creator `FrameState::build` (the create_command_pool/allocate pair, count FRAMES_IN_FLIGHT) → ONE destroyer `FrameState::destroy` (the pool's destroy releases the buffers — the manifest order: query pool → in_flight fences → present semaphores → acquire semaphores → capture pair → overlay slots → command pool LAST); the slot/per-image fences — the SLOT fences (`in_flight`) are created SIGNALED in `build` (the frames-in-flight contract); the PER-IMAGE fences (`images_in_flight`) are NOT separately created/destroyed — they are null-seeded ALIASES of slot fences (frame.rs's `vec![Fence::null(); count]` at `build`/`resize_images`, written by the acquire path's `mut_at` at :1443-:1453 — the review's correction of this row's original 'sync_present_semaphores as a fence creator' misnaming; `sync_present_semaphores` creates SEMAPHORES only) → ONE destroyer `destroy` for the slot fences + the aliases die with the table (exactly-once per slot handle; the CA-10 drain proof precedes every replacement); the acquire/present semaphores — creator `build`/`sync_present_semaphores` (never removed — the finding-C rule) → destroyer `destroy` (post-idle only); the timestamp pool — creator `build` (when the family supports timestamps — finding E) → destroyer `destroy` (the ladder's first rung); the overlay slots' pairs — creator `OverlaySlot::reserve` (create_mapped_buffer — the fenced-slot growth rule) → ONE destroyer `OverlaySlot::destroy` (unmap→destroy_buffer→free_memory — the order + the capacity-guard EXACT); the swapchain state's objects — L3f's table stands byte-unchanged (the currency flip is type-level; every creator/destroyer pairing + the build ladder's order); the DE-4 harness's publication legs ride UNCHANGED (the capture handshake code — zero movement) | the frames' objects | the destroy ladder + the CA-10 disposition |
| L3l-6 | The behavior-pinned machinery (byte-identical where pinned — the CI/lavapipe legs + the frame batteries are the gates): the slot machinery, the submission cascade, the fence/semaphore lifecycle, the acquire-to-submit handshake, the CA-10 deferred-reset posture, the T06 classification arms (the L3i staging shape copied 1:1 — the ffi poll + the vk choke + the same arm structure), the capture publication wiring (the R1 boundaries), the population-stamp protocol (untouched — pure CPU), every error string verbatim (the two conversion sites' vk-face Debug renders keep the text byte-identical — renderer.rs's surface_format + the capture refusal's format term); the in-file test rewires (the DISCLOSED class — frame.rs's semaphore-replacement test + capture.rs's three format tests; the same registry bits; the assertion VALUES unmoved; tests/ ZERO edits — the 82 witnesses byte-untouched, the suite's 449 = 367 + 82 HELD debug+release); the TWO RED doctors (l3l-red-doctor-corrupted-name.txt — the corrupted loader name → the device-table roundtrip battery's asked-set drift RED ("vkCreateSemaphore never asked, vkDestroySemaphore asked twice"); the fail-closed witness stayed GREEN — both names are real commands, the drift is the roundtrip's catch — the honest record; l3l-red-doctor-structural.txt — the structural wiring swap → COMPILE RED E0308 ×2, self-describing — both reverted, tables.rs git-diff empty); the pub-shape extractor's verdict (l3l-pub-shape-diff.txt — frame 75→75 / swapchain 28→28 / capture 40→40 / pipelines 49→49 / context 94→94 / textures 51→51 / staging 56→56 / resources 12→12 / frame_prepare 3→3 / renderer 136→136 declarations; wrappers 96→111 = the +15 grown methods (all consumed); every diff the intentional flip/addition — PROCEED, triggers unfired; the extractor's line-head limitation disclosed — the multi-line `matches`/`ensure_frame_targets_and_resources` param flips are recorded here + in the code comments); the allow audit (l3l-allow-audit.txt — ZERO wiring regressions; 15 constant retirements = consumption proofs; the DeviceTable field cluster's re-rendering attributed (the three inline names verified non-consumed in BOTH trees — the allocate_memory bastion + the render-pass pair); the allow RESTORED — git-diff empty on ffi/mod.rs) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3l-report.md) |
| L3l-7 | The seam rows this landing truth-upped (the L3b truth-up law — the landing that made a seam stale owns its truth-up): L3f-1 (COLLAPSED — the row's designated point), L3a-2 (the frame half collapsed; the pipelines faces named), L3b-3 (the site's REST collapsed; the pipelines targets named), L3c-2 (executed + the premise correction recorded), L3d-4 (the array flipped; the post edge named), L3e-2 (the destination edges collapsed; the shadow publish named), L3f-3 (the quintet collapsed; the normalization held), L3f-4 (the format faces flipped — the row's own prediction), L3g-4 (the frame carve collapsed), L3h-5 (the frame half executed — the record's designated merge), L3i-3 (the graphics_queue flip executed — the record's named owner), L3j-3 (the `.set` edge collapsed). The row L3a-1 stands (the veneers live until their last consumers — frame's ride retired here; the passes'/pipelines'/textures'-era riders remain). The named holds after this landing: the error surface (seam 9 — the final landing); the pipelines' construction currency + its swapchain-format faces (pipelines.rs's migration) — **EXECUTED at L3m** (§3a rows L3m-3/L3m-4); the LAST band's record faces (shadow_draw/readback/reflection/post — **shadow_draw + the shadow readback pair RETIRED at L3n**; **skinned_draw retired at L3o**; **reflection_draw retired at L3p** (its own migration — the frame/scene_record/frame_prepare edges are same-typed now; the HDR pass + shared-depth faces HOLD post_draw's): post_draw retired at L3q (its own migration — the LAST band's closer)); the context's physical_device/surface/allocate_memory faces (seam 8 — the final landing); `pick_surface_format`'s vk return + config's present/composite faces (the type-literal residue); `pub use ash::vk` in textures.rs (the capture witness's config reads) | — | the named owners (the designs' bands) + the final landing |
| L3m-1 | The pipelines migration's census (receiver-typed, multiline-aware, tree abf4d28 — the post-#247-merge base): pipelines.rs measures **285 `vk::` lines / 50 distinct symbols — the lead's survey's figures EXACT** (the L3e/L3h/L3i/L3l correction class did NOT fire; the inventory §1 histogram's 271/273 is its line-regex axis); the device surface = **10 distinct methods across 45 receiver-typed call sites** — `create_graphics_pipelines` ×5 (ALL multiline `ctx.device`⏎`.create_graphics_pipelines(…` chains — the line-grep-miss class at its purest), `create_pipeline_layout` ×4, `create_render_pass` ×1, `destroy_render_pass` ×1, `destroy_pipeline` ×11, `destroy_pipeline_layout` ×8, `destroy_buffer` ×5, `free_memory` ×5, `unmap_memory` ×3, `destroy_shader_module` ×2; **ZERO instance/extension queries** (the L3e/L3d proxy pattern — verified); the GrowthWindow machinery already rode `ctx.ffi_device()` since L3l (wait_for_fences/get_fence_status — untouched). The wrapper premise verified PRE-EDIT (the standing law): EIGHT methods pre-existed from L3b (`create_pipeline_layout`/`create_graphics_pipelines`/`destroy_shader_module`/`destroy_pipeline`/`destroy_pipeline_layout`/`destroy_buffer`/`free_memory`/`unmap_memory`); the TWO grown take the render-pass pair — every table field (tables.rs:240/:246) + signature probe (signatures.rs:758/:771) + roundtrip witness (tables.rs:1414-1426) pre-existed as L2 material (the 99-command surface); the l3l-allow-audit's non-consumed render-pass-pair record retires by consumption (the audit law). The pub-consumer census (tree-walk): PipelineState's vk-typed faces' consumers = frame.rs (the 14 `pipes.*` from_raw edges — the L3l-4 record's designated collapses), swapchain.rs (the region_vbo null-compare + the recreate's new()/ensure_post_resources/render_pass edges), frame_prepare.rs (the 3 per-frame ensure callers + the post/reflection vk-face edges — HOLD, final band), renderer.rs (the config-currency new() args — hold + the :818 render_pass read into SwapchainState::new's kept vk param), scene_record.rs (the SceneTargetPipelines sources + the bind-struct layouts — L3d-2/L3c-3's designated points), capture.rs (the shadows Option read — type-neutral), the passes (proxy_layout's L3d-2 half + the LAST band's construction faces — named). **NO consumer outside the census + the pre-ruled set**; the module is `pub(crate)` via vulkan.rs's private binding chain (lib.rs re-exports NONE of the vulkan tree) — ZERO external consumers structurally possible (the worktree compile the witness). **STOP-AND-RECORD triggers weighed and UNFIRED** (no census-external site; the ownership tensions resolved per the standing precedent + disclosed in row L3m-4) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3m-2..7) |
| L3m-2 | The wrapper regrowth (ffi/wrappers.rs — TWO methods, EVERY one consumed the moment it landed — the audit law's no-dead-methods clause): `create_render_pass` (the create_pipeline_cache shape: null-seeded out-param, UNMAPPED Result — the RendererError::vk choke keeps the device-loss typing, allocator null, the single-owner contract) + `destroy_render_pass` (the destroy_pipeline sibling: the ONE destruction owner, null handles valid spec no-ops, the destroy-ladder ordering contract); the module doc gained the L3m clause (the ten-method measured set, the eight pre-existing, the two grown). Consumers: pipelines.rs's call sites ONLY (the census's closure) | the pipelines module's device surface vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3m-3 | The pub-face dispositions (the charter's consumer-set rule — flip where the consumer set rules, HOLD + name where upstreams hold): **FLIPPED** — PipelineState's sixteen vk-typed fields (render_pass + the five pipeline handles + the four layouts + the six buffer/memory handles) → the ffi transcriptions; `ensure_post_resources`'s format/depth faces → ftypes::Format (the L3l-3 record's designated flip — the two in-module call sites feed swapchain.format/depth_format, ffi since L3l: same-typed handoffs, the era's conversions DELETED); the RetiringRegionCarve fields + CornerPipelineGroup's five fields (the module-internal aggregates). **HELD + NAMED** (each with its owner): (a) `PipelineState::new`'s color_format/depth_format params HOLD vk (the config-currency holds — renderer.rs's construction-time pick + the swapchain recreate's pick_surface_format return both hold their upstream faces; THE L3l-3 creation-input precedent: the conversion happens ONCE at the module's head — `assemble_pipelines`'s head, named); (b) the LAST band's construction faces: shadow_draw/skinned_draw/shadowed_proxy/reflection_draw's `new` render_pass params + PostResources::new's format/lit_layout/proxy_layout params + ensure_rain_hdr/ensure_sky_hdr's layout params — vk-typed (design §8's LAST band), each conversion at pipelines' named edges — **the shadow_draw half EXECUTED at L3n** and **the skinned_draw + shadowed_proxy halves EXECUTED at L3o** (their own migration): `ShadowResources::new`, `SkinnedProxyResources::new`, and `ShadowedProxyResources::new` params are ffi-typed now; their pipelines edges are same-typed handoffs (the era's conversions DELETED, the L3b truth-up law). The two pipeline HDR edges are same-typed handoffs now (post_draw's HDR face flipped at L3q); **reflection_draw's `new` main_render_pass param FLIPPED at L3p** (its own migration — the pipelines edge is a same-typed handoff now; the era's conversion DELETED, the L3b truth-up law); reflection_draw's `hdr_pass` param + PostResources::new's + the ensure_shadowed_hdr/ensure_rain_hdr/ensure_sky_hdr params **FLIPPED at L3q** (post_draw's own migration — the pipelines edges are same-typed handoffs now, the era's conversions DELETED, the L3b truth-up law); (c) SwapchainState::new's four creation-input params HOLD vk (the L3f-1 clause — its own record; the render_pass edge converts at renderer.rs's named read + swapchain.rs's recreate read); (d) the error surface's vk::Result normalization (seam 9 — EVERY grown call's `map_err` chokes through `vk::Result::from_raw(error.as_raw())`; the final landing's owner); (e) the context's `pipeline_cache` ash-typed field — the FIVE pipeline creations' raw round-trip at their named edges (the L3b sky-era precedent's form; the context-residue landing owns the field's type); (f) renderer.rs's `format`/`depth_format` construction args (the type-literal residue's owners). The census's `swapchain.rs :785` null-compare is same-typed now; capture.rs's shadows read is type-neutral (zero edits); frame_prepare.rs's 3 per-frame callers pass &mut PipelineState (signature unchanged — the zero-allocation hot path: `ensure_frame_targets_and_resources`'s post/wet branches now take their format args with ZERO conversions — no allocation site added or removed on any path) | the pub faces vs the consumers' currencies | the named holds' owners (the config/error/context-residue landlords + the LAST band + the final landing) |
| L3m-4 | The consumer edges (the ten-landing pattern — every conversion value-identical + named; the ownership-extension records disclosed per the L3h-4/L3k-§4.1 class): **frame.rs — the L3l-4 record's fourteen designated collapses EXECUTED** (the region_vbo bind + the scene_layout push + the render_pass begin-info + the lit/proxy/rain SceneTargetPipelines fields + the scene_pipeline/scene_layout binds-pair ×2 branches + the scene_vbo/scene_ibo binds + the overlay_pipeline/overlay_layout binds — all same-typed handoffs now; the era's round-trips DELETED, not accumulated; the seam comments truth-upped); **scene_record.rs — six collapses** (the L3d-2 proxy_layout ×3 — the shadowed arm's rain bind + the ordinary arm's vehicle/rain binds; the L3c-3 ordinary arm's lit_layout draw arg; the TWO L3a-era rain_pipeline fallbacks — the shadowed + ordinary arms; every site's own comment named this landing); **swapchain.rs — three edges** (the region_vbo null-compare same-typed; the recreate's ensure_post_resources call — new_format converts at the named edge — pick_surface_format's held face — the depth arg same-typed; the render_pass_for_new read converts into SwapchainState::new's kept vk param — the L3f-1 clause); **renderer.rs — one edge** (:818's render_pass read converts into SwapchainState::new's kept vk param — the ash Handle trait import rides for it). The files beyond the literal module: frame.rs/scene_record.rs/swapchain.rs/renderer.rs — every edit a census-enumerated consumer edge or a designated collapse point (the rows' designations resolved toward executing, the L3l precedent; a revert of those hunks would leave the seams stale — the landing's headline false) | the migrated module's pub faces vs every consumer's currency | DONE (each collapse IS the record) |
| L3m-5 | The create-infos MANUAL — the arc's LARGEST such surface (the §4a count/pointer-pair law + the §4b BUILDER-DERIVED-NESTED-COUNT extension at EVERY array; the ash-source sweep verified EVERY builder setter the era chained at ~/.cargo/registry/src/index.crates.io-*/ash-0.38.0+1.3.281/ — the L3j-4/L3k-6 discipline): the render-pass create info (THREE pair: attachment/subpass/dependency — each count from its own slice's len()); the FOUR pipeline-layout create infos (set_layout_count or push_constant_range_count — each construction states ITS pair; the counterpart stays the zero the era's builder left); the FIVE GraphicsPipelineCreateInfo clusters (stage_count from the stages slice; the nine state pointers; the layout/render_pass/subpass; the vertex-input pair's BOTH counts from their own slices at six sites; the blend attachment_count from its slice at four sites; the dynamic-state count from its slice at two sites); the SubpassDescription (color_attachment_count from the color-references slice; p_depth_stencil_attachment the single pointer — no count); the attachment descriptions (the era's field setters stated explicitly; the depth's stencil DONT_CARE pair kept verbatim — corrective finding 4's VU pin); the viewport state's count-1/scissor-1 pair (the era's SCALAR setters left the pointers null — the manual form states the counts and leaves the pointers null; the bytes are the era's exactly — the sky-era precedent's own wording); the §4b audit: EVERY count-deriving setter the sweep found (color_attachments/vertex_binding_descriptions/vertex_attribute_descriptions/dynamic_states/attachments/set_layouts/push_constant_ranges/stages) is STATED at every construction; every other setter the era chained is a plain field assignment (verified at definitions.rs) — NO builder-derived nested count left unstated (the L3j SEGV class cannot recur); the byte-identity spine: every transcription's Default matches ash's (the GraphicsPipelineCreateInfo base_pipeline_handle/index zero-fill included — `..Default::default()` tails reproduce the era's bytes; the two full-field blend-attachment literals carry no tail — clippy's struct-update check verified at the gate); the partial-init/replacement/destroy discipline finding-G-exact (the handled states' +1/failure orders, the destroy orders — destroy()'s rung-for-rung order BYTE-UNCHANGED, the CA-01 group staging + the fault-knob sequence + the census-pair counts untouched, the error strings verbatim — "create_render_pass"/"scene layout"/"overlay layout"/"scene pipeline"/"overlay pipeline"/"lit layout"/"lit pipeline"/"proxy layout"/"proxy pipeline"/"rain pipeline"); the pure machinery UNTOUCHED (GrowthWindow, plan_frame_arenas dispatch, the retirement/adoption protocol, drain_region_pressure, the availability classifications) | the construction/destroy surface vs the transcription laws | DONE (the gates' evidence — l3m-report.md) |
| L3m-6 | The gates (the standing battery): suite **450/0/0 debug + release HELD** — the census CORRECTION of the charter's 449: the base abf4d28 is the post-#247-MERGE state; main's scene_culling test (merged at the lead's rebase — the lead's 7791b12 gates record: "450 = 449 + main's scene_culling test") lifts the count; NO count movement this landing (no new batteries; tests/ ZERO edits — git-diff empty; the 82 integration witnesses byte-untouched; the source-read legs all survive: resource_growth_witness's GrowthWindow/plan_frame_arenas/retiring pins green on the migrated text, capture_publication_witness's frame/swapchain/renderer pins + indexed_culling_witness's scene_record pin green); fmt 0; clippy --locked --workspace --all-targets -D warnings 0 (ONE DEFECT caught + fixed before the green: the two full-field blend-attachment literals' ineffective struct-update tails — clippy's struct_update-has-no-effect; removed, re-verified; 0 cfg lines in the diff — the zero-cfg-gated-tests law; the windows arm walls off locally per the L2b record — the standing disclosure); the TWO RED doctors captured + reverted (doctor 1: the corrupted loader name — create_render_pass's table load doctored to vkDestroyRenderPass → the device-table roundtrip battery's asked-set check RED, fail-closed unaffected — both names real commands, the honest record's form; doctor 2: the structural wiring swap — create/destroy_render_pass's table assignments crossed → COMPILE RED, self-describing; tables.rs git-diff empty vs HEAD re-verified); the allow audit (the masked-set item-level delta vs base: the render-pass-pair retirement = the consumption proof — the l3l-allow-audit's non-consumed record retires exactly as predicted; allow RESTORED — git-diff empty on ffi/mod.rs); the extractor's pub-shape verdict (wrappers' +2 regrown methods, every declaration diff the intentional flip/addition — PROCEED); count/docs gate scripts 0+0 post-rows; the HEAD attestation at the commit (clean tree + suite + fmt + clippy) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3m-report.md §3) |
| L3m-7 | The seam rows this landing truth-upped (the L3b truth-up law — the landing that made a seam stale owns its truth-up): L3a-2 (the pipelines-face half COLLAPSED — the row's designated owner's arrival), L3b-3 (the lit/proxy/rain sources COLLAPSED), L3b-4 (the render_pass pair COLLAPSED; the ensure_sky_hdr PARAM half HOLDS — post_draw's), L3c-3 (the ordinary arm's lit_layout COLLAPSED), L3c-4 (EXECUTED), L3d-2 (the proxy_layout ×3 + the rain_pipeline ×2 fallbacks COLLAPSED), L3f-4 (the pipelines half EXECUTED — the row's named owner), L3g-4 (the pipelines' named edges ALL COLLAPSED), L3j-3 (the `.layout` read COLLAPSED), L3l-3 (the ensure_post_resources edges EXECUTED), L3l-4 (the holds' pipelines clause EXECUTED), L3l-6/L3l-7 (the named-holds lists' pipelines entries retired), §3 seam 2 (the device-veneer rider list audited — the pipelines' ride retired; the LAST band's draw passes are the remaining riders — **Audited at L3n and L3o**: shadow_draw's interior ride retired at L3n, skinned_draw's at L3o (the passes' remaining interiors: post_draw/reflection_draw + the existing named holds)). The row L3a-1 STANDS (the veneers live until their last consumers — the pipelines' own device-face ride retired here; the passes' interiors + the existing named holds remain). The named holds after this landing: the error surface (seam 9 — the final landing); the LAST band's record + construction faces (shadow_draw/skinned_draw/reflection_draw/post_draw's vk faces — their own landings — **the shadow_draw entry EXECUTED at L3n**, **the skinned_draw entry EXECUTED at L3o**, and **the reflection_draw entry EXECUTED at L3p** (their own migrations): their record + construction faces are the ffi transcription's now; post_draw retired at L3q (the LAST band's closer); the context's physical_device/surface/allocate_memory faces (seam 8) + the ash-typed pipeline_cache field (the context-residue landlord); `pick_surface_format`'s vk return + config's present/composite/format faces (the type-literal residue — PipelineState::new's format params ride them); `pub use ash::vk` in textures.rs (the capture witness's config reads) | — | the named owners (the designs' bands) + the final landing |
| L3n-1 | The shadow_draw migration's census (receiver-typed, multiline-aware, tree f8dfa0eb — the post-#253-merge base): shadow_draw.rs measures **226 `vk::` OCCURRENCES / 88 distinct symbols (221 vk:: LINES — the line axis; the design §8 inventory's 203/208 is its line-regex histogram axis — the correction class expected again, the lead's survey figures EXACT)**; the device surface = **28 distinct methods across 42 receiver-typed call sites — ALL on the ash veneer (ffi_device sites: 0)** + ONE instance-veneer query (:443 `get_physical_device_properties` — the shadow family's property-query class, the L3h-4 form) + the descriptor-write/creation families' full inventory (create_graphics_pipelines ×2, create_pipeline_layout ×2, create_render_pass ×1, update_descriptor_sets ×2, bind_image_memory, get_image_memory_requirements, the cmd_* draw/bind/barrier/copy family, the destroy ×2 clusters :1257-:1297, the fence wait). **The wrapper premise verified PRE-EDIT (the standing law): ALL 28 methods + the instance method pre-existed — every table field + signature probe + roundtrip witness pre-existed as L2 material (the 99-command surface) — the expected wrapper growth ZERO is VERIFIED (no E0599 honest-record event; the lead's survey's spot-check list confirmed complete)**. The pub-consumer census (tree-walk): ShadowResources's vk-typed faces' consumers = frame.rs (the record_depth_pass/record_readback/write_frame call sites — the L3l-4 redistributed contracts; the RecordedCaptures.shadow field + the publication + the take compare — the L3e-2 held edge; the shadowed target read — the L3m named edge), scene_record.rs (the shadowed arm's layout/sets draw args — the L3c-3 designated point), capture.rs (the readback identity compare + the readback_depths fence edge — the L3e-1/L3l-3 named holds), pipelines.rs (the new() construction edge — the L3m-3 (b) designated point; the shadowed(slot).1 → ensure_shadowed_hdr edge — post_draw's held vk face), skinned_draw.rs (the ten accessor-consumption conversions — the L3c-7 class, its own landing owns the flips), post_draw.rs/frame_plan.rs/submission.rs (ShadowFrameParams — pure-CPU, ZERO edits). **NO consumer outside the census**; the module is `pub(crate)` via vulkan.rs's private binding chain (lib.rs re-exports NONE of the vulkan tree) — ZERO external consumers structurally possible (the worktree compile the witness). **STOP-AND-RECORD triggers weighed and UNFIRED** (no census-external site; no external consumer; the ownership tensions — the six consumer files — resolved per the standing precedent + disclosed in row L3n-4) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3n-2..8) |
| L3n-2 | The wrapper regrowth: **NONE — ZERO grown (the census's verified prediction, the standing law's null-growth instance)**: every method the module rides pre-existed on the Device/Instance wrapper surfaces (the L3b/L3e/L3f/L3g/L3i/L3j/L3m growths carry the full 42-site + 1-query set); the module-doc's method lists need no L3n clause (no new methods). The allow audit's item-level delta (row L3n-7) carries the consumption proofs the landing owes instead: 3 retirements (LATE_FRAGMENT_TESTS + SAMPLED_IMAGE + Framebuffer::as_raw — this landing's own constants/edges consuming previously-masked transcriptions) + 2 re-masks (Buffer::from_raw + Fence::as_raw — the DELETED identity round-trips at frame.rs's publication + capture.rs's fence edge were their sole consumers — the transcriptions stay unconsumed; NO new wiring consumes them; the module allow's collapse law stands) | the module's device/instance surface vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3n-3 | The pub-face dispositions (the consumer-set rule — flip where it rules, HOLD + name where upstreams hold): **FLIPPED** — every vk-typed face of the module's contract (the extractor's 11 signature diffs: `new`'s main_render_pass param; `record_depth_pass`/`record_readback`'s cmd param; `map_view`/`frame_buffer`/`depth_render_pass`/`depth_layout`/`depth_set`/`readback_buffer`'s returns; `shadowed`'s tuple; `readback_depths`'s fence param) + the module's twenty private struct fields (the state's currency) + frame.rs's `RecordedCaptures.shadow` field (the L3e-2 held edge). **HELD + NAMED** (each with its owner): (a) the context's target-helper family — `create_target_image`/`_image_view`/`_framebuffer`/`allocate_target_memory`'s vk info faces + the destroy/free family's vk handle params (the L3h-7 bastion record STANDS — pinned now by the context-residue landlord's own faces (post_draw/reflection_draw's construction currency flipped at L3q/L3p; the helpers' vk info faces REMAIN — the L3h-7 bastion); the COUNTER RIDE STAYS at this landing: the rig's census_vram target-counter rows (2,2,2,2) count the shadow maps THROUGH these helpers — bypassing them would move the allocation census and break the byte-identity law; the era's constructions ride byte-for-byte at the seams, the handles convert at the registration/drain edges — value-identical raw seams); (b) the context's ash-typed `pipeline_cache` field — the two pipeline creations' raw round-trip at their named edges (the context-residue landlord — the L3b sky-era precedent's exact form); (c) the error surface's seam-9 normalization ×7 (every grown call's `map_err` chokes through `vk::Result::from_raw`; the final landing's owner); (d) the `record_depth_casts` cmd edge inside `record_depth_pass` (skinned_draw's vk face — its own landing owns the flip; the L3d-3 class inverted) — **COLLAPSED at L3o** (direct same-typed cmd handoff; the sub-recorder's unsafe contract unchanged); (e) SHADOW_FRAME_PARAMS_SIZE's u64 face (type-neutral); (f) skinned_draw's ShadowedProxyResources bind accessors (the charter's named hold — SKINNED's landing; ten consumer sites convert at THEIR edges inside skinned_draw.rs, zero skinned-face edits) — **COLLAPSED at L3o**: the whole skinned module and its direct consumer reads are ffi-typed now | the pub faces vs the consumers' currencies | the named holds' owners (the target-helper/context-residue landlords, the LAST band's passes, the final landing) |
| L3n-4 | The consumer edges (the twelve-landing pattern — every conversion value-identical + named; the ownership-extension records disclosed per the L3h-4/L3k-§4.1 class): **frame.rs — FIVE** (the record_depth_pass + record_readback command conversions DELETED — same-typed handoffs; the two call-site unsafe blocks PRESERVED + re-commented per the L3l-4 redistributed contracts — the sub-recorder fns stay unsafe, their contracts unchanged; the RecordedCaptures.shadow field flip + the record-side + publication assignments same-typed (the L3e-2 held edge collapsed); the shadowed-target read same-typed (the L3m named edge collapsed); the Handle import SURVIVES — skinned_draw's named edges + the seam-9 normalizations still read through it); **capture.rs — TWO** (the readback identity compare + the readback_depths fence edge — same-typed; the `ash::vk::Handle` import DIED with its last reader — deleted-not-commented); **scene_record.rs — ONE region** (the shadowed arm's layout + sets args — same-typed; the L3c-3 designated point executed); **pipelines.rs — TWO** (the new() param handoff — the L3m-3 (b) point; the ensure_shadowed_hdr edge converts INTO post_draw's held vk face — the L3m ensure_post_resources sibling's form — **COLLAPSED at L3q**: post_draw's parameter is the ffi transcription's now, the edge a same-typed handoff); **skinned_draw.rs — TEN named conversions** (the frame_buffer ×3 + depth_render_pass ×2 + depth_layout ×2 + depth_set ×1 + map_view ×2 — the LAST band's inverse-direction edges; the file keeps its vk currency; its own landing owns the flips) — **ALL TEN COLLAPSED at L3o** (skinned_draw's migration made producer and consumer one currency; the round-trips are DELETED). The files beyond the literal module: every edit a census-enumerated consumer edge or a designated collapse point (the rows' designations resolved toward executing, the L3l/L3m precedent; a revert of those hunks would leave the seams stale — the landing's headline false) | the migrated module's pub faces vs every consumer's currency | DONE (each collapse IS the record) |
| L3n-5 | The create-infos MANUAL (the §4a count/pointer-pair law + the §4b builder-derived-nested-count extension at EVERY array; the ash-source sweep verified EVERY builder setter the era chained at ~/.cargo/registry/src/index.crates.io-*/ash-0.38.0+1.3.281/ — the L3j-4/L3k-6/L3m-5 discipline): the depth render-pass info (THREE pair: attachment/subpass/dependency — each count from its own slice's len()); the TWO pipeline-layout infos (set_layout_count from the slice; the push_constant counterpart stays the zero the era's builder left); the TWO GraphicsPipelineCreateInfo clusters (stage_count from the stages slice; the vertex-input pair's BOTH counts ×2 clusters; the dynamic-state count ×2; the blend attachment_count — the shadowed cluster; the state pointers; the `..Default::default()` tails reproduce the era's zero-fill bytes — base_pipeline_handle/index included, the L3m-5-verified form); the descriptor writes ×5 (the shadowed quad + the light write — each descriptor_count from its own slice's len(), the p_image_info/p_buffer_info same slice); the RenderPassBeginInfo's clear pair; the immutable-sampler binding's `descriptor_count` STATED (= the samplers' own len() = 1 — the §4b law at the L3j SEGV class; the era's chain both stated 1 explicitly AND derived the same 1 through `immutable_samplers` — identical bytes); the viewport/scissor count-1 scalar form (the era's count-only setters left the pointers null — the manual form states the counts, the tails leave the pointers null — the sky-era precedent's own wording); the DepthState's `depth_test_enable: ftypes::TRUE` == the era's `bool→TRUE` conversion (verified at definitions.rs:4921-4924); the §4b nested-count audit: EVERY count-deriving setter the sweep found (attachments/subpasses/dependencies/set_layouts/stages/vertex_binding_descriptions/vertex_attribute_descriptions/dynamic_states/attachments(blend)/image_info/buffer_info/immutable_samplers/clear_values) is STATED at every construction; every other setter the era chained is a plain field assignment (verified at definitions.rs — the AttachmentDescription/SubpassDescription/SubpassDependency/ImageCreateInfo/ImageViewCreateInfo/FramebufferCreateInfo/MemoryAllocateInfo/pipeline-state families) — NO builder-derived nested count left unstated (the L3j SEGV class cannot recur) | the construction surface vs the transcription laws | DONE (the sweep's evidence — l3n-ash-sweep.txt) |
| L3n-6 | The behavior-pinned machinery + the ownership table (byte-identical — the CI/lavapipe legs + the rig's rows pin): the device/helper call sequence MECHANICALLY RE-DERIVED HEAD→landing: **63/63 IDENTICAL** (every create/destroy/fault-check/helper call in the era's order — the evidence's own diff); the destroy orders rung-for-rung (unmap ×2 → readback buffer/memory → shadowed pipeline/layout/pool/set-layout → depth pipeline/layout/pool/set-layout → the framebuffer/view/memory/image drains (INDEPENDENT — finding-8's comment verbatim) → depth render pass → frame buffer/memory); the error strings verbatim ×12 ("shadow render pass"/"bind shadow image"/"shadow depth layout"/"shadow depth pipeline"/"shadowed layout"/"shadowed pipeline"/"wait_for_fences (shadow readback)"/"no DEVICE_LOCAL memory"/"corner material out of table"/the material-table refusal/the two capture drop strings); the counters' +1/failure orders UNCHANGED (the target-helper family rides — the rig's census_vram (2,2,2,2) + the allocation census pin them); the fault-knob sequence (Image→MemoryLookup→Memory→Bind→View→Framebuffer per slot) byte-unchanged; the immediate-registration discipline (corrective finding 8); the ping-pong/synchronization doc block + the known-answer path doc untouched; the quarantine/readback-ticket interplay UNCHANGED (the handshake lives in FrameState — capture's S1g chain reads it through the same-typed faces now; the buffer-identity generation pin compares ffi-to-ffi); the mapped-region writes (write_frame + the material tail) untouched (pure pointer writes); ZERO-ALLOCATION posture: every per-frame construction (record_depth_pass's begin-info/viewport/clear, record_readback's barriers/copy) is a stack local — the Copy handle moves allocate nothing (the era's allocation posture — the CI's render_instanced mapping_allocs pins have no new site) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3n-report.md) |
| L3n-7 | The gates (the standing battery): the baseline suite at f8dfa0eb measured BEFORE any edit (clean detached worktree — the honest-record discipline): **450/0/0** (368 lib + 82 integration; the charter's count HELD); suite **450/0/0 HELD debug+release** (tests/ ZERO edits — git-diff empty; the 82 witnesses byte-untouched; the source-read legs all survive: indexed_culling_witness's `SurvivingRanges` pin green on the migrated text, capture_publication_witness's frame/recording pins green on the migrated text); fmt 0; clippy --locked --workspace --all-targets -D warnings 0 (TWO defects caught + fixed before the green: the two full-field DescriptorBufferInfo literals' ineffective struct-update tails — clippy's struct_update-has-no-effect — removed, the bytes unchanged, the era's chain stated the same three fields — the L3m form exactly; 0 cfg lines in the diff — the zero-cfg-gated-tests law; the windows arm walls off locally per the L2b record — the standing disclosure); the TWO RED doctors captured + reverted (doctor 1: the corrupted loader name — create_render_pass's table load doctored to `vkDestroyRenderPass` → the device-table roundtrip battery's asked-set check RED — "vkCreateRenderPass never asked / vkDestroyRenderPass asked twice" verbatim in the assertion diff; the fail-closed witness stayed GREEN — both names are real commands, the drift is the roundtrip's catch — the honest record; doctor 2: the structural wiring swap — the create/destroy_render_pass PFN assignments crossed → COMPILE RED E0308 ×2, self-describing; tables.rs git-diff empty vs HEAD re-verified + 1/1 green after); the allow audit ZERO wiring regressions (342→341 — 3 retirements consuming-proofs + 2 re-masks attributed + 4 line re-renders; the allow RESTORED — git-diff empty on ffi/mod.rs); the extractor's pub-shape verdict PROCEED (field-inclusive tooling: shadow_draw 27→27 = the 11 intentional signature flips; frame 81→81 = the 1 field flip; capture 42→42 / scene_record 13→13 / pipelines 53→53 / skinned_draw 40→40 / wrappers 123→123 IDENTICAL — zero wrapper growth); the count/docs gate scripts 0+0 post-rows; the HEAD attestation at the commit (clean tree + suite + fmt + clippy) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3n-report.md) |
| L3n-8 | The seam rows this landing truth-upped (the L3b truth-up law — the landing that made a seam stale owns its truth-up): L3a-1 (the row STANDS — the veneers live until their last consumers; shadow_draw's device ride retired with its migration), §3 seam 2 (the device-veneer rider list audited — shadow_draw's ride retired; the remaining riders: skinned_draw/post_draw/reflection_draw's interiors + the named holds), L3c-3 (the shadowed arm's layout/sets COLLAPSED — the row's designated owner's arrival), L3c-5 (EXECUTED — all four designated sites + the two pure-Option reads unchanged exactly as predicted), L3e-1 (the readback pair EXECUTED — capture's identity compare + fence edge same-typed), L3e-2 (the shadow-state publish half COLLAPSED — RecordedCaptures.shadow flipped), L3g-4 (shadow_draw's named edges ALL COLLAPSED — find_memory_type + the two mapped-buffer pairs + the two shader modules), L3j-3 (the file-private helper pairs COLLAPSED — shadow_draw's half deleted at L3n; skinned's ×4 collapsed at L3o), L3l-3 (the `readback_depths` fence edge COLLAPSED — the row's named hold), L3l-4 (the sub-recorder contracts: the frame's unsafe blocks PRESERVED + re-commented; the skinned pass-through edge named inside the migrated module — its cmd face COLLAPSED at L3o while its unsafe contract stayed), L3l-7 (the named-holds lists' shadow_draw entries retired), L3m-3 (the (b) construction-face shadow_draw half EXECUTED), L3m-7 (the record + construction faces' shadow_draw entry EXECUTED; the seam-2 rider audit). The named holds after this landing: the error surface (seam 9 — the final landing); the LAST band's remaining interiors + construction faces (**at L3o, skinned_draw's interiors, construction faces, and ShadowedProxyResources accessors are retired**; **at L3p, reflection_draw's interiors, construction faces, and its own descriptor machinery are retired** — the frame/scene_record/frame_prepare edges same-typed, the target-helper/shared-depth/post faces held; post_draw retired at L3q (its own landing, the LAST band's closer); the context's target-helper family faces (the rig-counter ride — their owners: the remaining pass families + the context-residue landlord); the context's physical_device/surface/allocate_memory faces (seam 8) + the ash-typed pipeline_cache field (the context-residue landlord); `pick_surface_format`'s vk return + config's faces (the type-literal residue); `pub use ash::vk` in textures.rs (the capture witness's config reads) | — | the named owners (the designs' bands) + the final landing |
| L3o-1 | The skinned_draw migration's census (receiver-typed, multiline-aware, tree 0dfef461 — the post-#254-merge base): skinned_draw.rs measures **268 `vk::` OCCURRENCES / 46 distinct symbols across 264 vk:: lines (2081 total lines; the lead's 268/46 figures EXACT on the occurrence axis)**; the device surface is **16 distinct methods across 44 receiver-typed sites — ALL on the ash veneer (ffi_device: 0)** plus **ONE instance-veneer query** (`ctx.instance.get_physical_device_properties`, call spanning :214-:215 — the lead's line cite is the `ctx.instance` receiver line). The lead's 52 raw-seam figure is corrected to the measured **49 paired `from_raw`/`as_raw` conversion expressions** (the census script's 98-hit row is its token axis: each paired expression contributes two matches). Every Device method and the Instance property method pre-existed at `wrappers.rs:653/:934-:1561` with its L2 table field, load, roundtrip witness, and signature probe: **expected wrapper growth ZERO — VERIFIED (no E0599 event; wrappers 123->123)**. The module is `pub(crate)` through vulkan.rs's private binding chain; NO external consumer is structurally possible. The tree-walk enumerated every in-tree consumer (pipelines/context/frame/scene_record/shadow_draw/post_draw + tests' source-read references); STOP-AND-RECORD triggers UNFIRED | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3o-2..8) |
| L3o-2 | The wrapper regrowth: **NONE — zero methods grown** (the census's verified prediction; the L3b/L3e/L3f/L3g/L3i/L3j/L3m/L3n surfaces already carry every method this module rides). The sketches' 16-method / 44-site closure moved veneer 44 -> **0** and our chain 0 -> **44 across the same 16 methods**; the instance query moved veneer 1 -> **0** and `ffi_instance()` 0 -> **1**. `wrappers.rs`, `tables.rs`, `types.rs`, and `ffi/mod.rs` are byte-identical to HEAD | the module's device/instance surface vs the wrapper surface | DONE (`l3o-wrapper-precheck.txt` + `l3o-census-postedit.txt`) |
| L3o-3 | The pub-face dispositions (consumer-set rule): **FLIPPED** — all three state structs' 27 Vulkan-handle private fields, the 21 producer-method signatures (construction/render-pass/layout/set/pipeline/command-buffer faces), and every direct consumer read that could become same-typed. `record_depth_casts` remains an `unsafe fn` (the command-buffer recording contract is unchanged; only its ffi wrappers' internal unsafe moved). **HELD + NAMED**: the context's `physical_device` field (seam 8 final landing) + `pipeline_cache` field (context-residue landlord) + seam 9's five `vk::Result` normalizations + post_draw's held vk HDR render-pass face (the two pipelines call sites convert into skinned's ffi face until post_draw's landing — **COLLAPSED at L3q**: both faces are the ffi transcription's now) + reflection/post's remaining module faces (retired at L3p/L3q respectively). The extractor's seven-file verdict is PROCEED: skinned_draw 40->40 declarations (21 intentional signature flips; 27 private field flips supplied separately), all consumer declaration counts unchanged, wrappers 123->123 | the pub faces vs the consumers' currencies | DONE (`l3o-pub-shape-diff.txt`) |
| L3o-4 | The consumer edges (every former conversion value-identical and named; this landing's sixteen deletions + two held-edge insertions): **skinned_draw — 42 raw expressions DELETED** (the 49-expression base leaves seven designated held edges); **pipelines — two construction conversions DELETED** and two named post_draw HDR-edge conversions INSERTED (post remains vk); **shadow_draw — record_depth_casts cmd conversion DELETED** (L3d-3's inverted class resolves; the unsafe sub-recorder block/contract preserved); **scene_record — seven L3d-2 skinned-half conversions DELETED** (shadowed layout/set x2 each + ordinary pipeline/layout/set); **frame — three pipeline reads DELETED**; **post_draw — three HDR producer reads DELETED** (the L3n ShadowedProxyResources hold resolves). The census's named consumer set is exhaustive; no out-of-census site | the migrated module's pub faces vs every consumer's currency | DONE (`l3o-seam-collapse.txt` + code truth-ups) |
| L3o-5 | The create-infos MANUAL (the §4a count/pointer-pair law + §4b nested-count extension at EVERY array; pinned ash-source sweep): 23 writes across 7 update calls (each `descriptor_count` from its own image/buffer slice); 15 layout bindings (the three immutable-sampler bindings state `samplers.len()` + ride the same pointer); 4 pipeline-layout infos (`set_layout_count` from the one-element slice); the single graphics cluster (stage/vertex-binding/vertex-attribute/blend-attachment/dynamic-state counts stated); viewport/scissor retain the era's count-1/null-pointer scalar bytes; `ftypes::TRUE` reproduces both bool conversions. No builder-derived nested count remains unstated. Evidence: `l3o-ash-sweep.txt` + `l3o-create-info-audit.txt` | the construction surface vs the transcription laws | DONE |
| L3o-6 | The behavior-pinned machinery + ownership/zero-allocation proof: device/helper call sequence mechanically re-derived base->landing **61/61 IDENTICAL** (name axis; line shifts excluded); all 28 quoted literals byte-identical; destroy orders unchanged (retained: layout -> pool -> set-layout -> unmap -> buffer -> memory; shadowed: pipelines -> pipeline layouts -> pools -> set-layouts); the scoped pose replacement's CA-11 guard, allocation epoch, GrowthWindow drain-before-rewrite, idle-before-shadowed-rebind, and arena-growth counter order are unchanged. Creator->one-destroyer table: pose buffer/memory mapped by `create_mapped_buffer`/`ScopedMappedBuffer::create` and released by `SkinnedRetained::release`/the scoped guard; descriptor pools/layouts/sets by `create_sets` and released by their owning state; shader modules by resources.rs and drained exactly once by their builder; pass-bound pipelines by the two builders and released by their state. The pose-tier rewrites (`update_descriptor_sets` x7) use stack arrays only; the fixed `[DescriptorSet; 6]::map` is not a heap collection — no conversion allocates where ash did not | the migration's behavior surface + the pinned contracts | DONE (`l3o-call-sequence-{base,head}.txt` + `/tmp/opencode/l3o-base-strings.txt` equivalence + report §1f) |
| L3o-7 | The gates (the standing battery): baseline measured at 0dfef461 before edits: **450/0/0** (368 lib + 82 integration); suite **450/0/0 HELD debug+release** (tests/ ZERO edits; source-read witness legs green); `cargo fmt --all -- --check` 0; `cargo clippy --locked --workspace --all-targets -- -D warnings` 0 (no warning was suppressed; 0 cfg lines added); count-gate selftest + docs gate 0+0 after rows; Cargo.toml/Cargo.lock byte-identical (ash STAYS). TWO RED doctors captured + reverted: corrupted `create_graphics_pipelines` loader name -> device-table asked-set drift RED (`vkCreateGraphicsPipelines` missing / `vkCreatePipelineCache` duplicated) with restore green; graphics-PFN wired to the cmd-draw PFN type -> self-describing COMPILE RED E0308; `tables.rs` git-diff empty after restore. The allow audit found zero wiring regressions (one STORAGE_BUFFER_DYNAMIC consumption retirement; one PipelineLayout::from_raw re-mask from the deleted scene conversions; cluster re-renders attributed; allow restored); extractor + call-sequence/string-equivalence + create-info audit recorded | the migration's behavior surface + the pinned contracts | DONE (`l3o-tests-*`, `l3o-{clippy,count-gate,docs-gate,red-doctor-*,allow-audit,pub-shape-diff}.*`) |
| L3o-8 | The seam rows this landing truth-upped (the L3b truth-up law): §3 seams 1/2 (the instance/device rider audited — skinned retired, reflection remains); L3c-7 (all ten corner seams collapsed); L3d-2 (the skinned half + post_draw's three HDR reads collapsed); L3d-3 (all six depth-cast seams + shadow's producer-side cmd edge collapsed); L3g-4 (skinned's growth/map/module edges collapsed); L3j-3 (both file-private helper pairs deleted; four ftypes construction sites +same-typed returns); L3l-4 (the pass-through's cmd face collapsed while its unsafe contract stayed); L3l-7/L3m-3/L3m-7 (the skinned named-hold entries retired); L3n-3/L3n-4/L3n-8 (the record_depth_casts + ShadowedProxyResources holds and skinned's ten conversions resolved). Named holds after L3o: seam 8's physical_device/surface/allocate_memory faces, pipeline_cache, seam 9's error normalization, reflection_draw/post_draw's remaining interiors/faces, the config/type-literal residue, and textures' held re-export. **At L3p, reflection_draw's entries retired** (its own migration — the 29-method/51-site surface wholly on the ffi chain; its own descriptor machinery, sampler, pipeline pair, and mapped UBO flipped; the frame/scene_record/frame_prepare edges same-typed; the ash `instance` field died with its last query). The remaining LAST-band hold is post_draw's interior/faces (its own landing — the closer) — **RETIRED at L3q** (its own migration: the interior/faces are the ffi transcription's now) | — | the named owners (the final band + final landing) |
| L3p-1 | The reflection_draw migration's census (receiver-typed, multiline-aware, tree 1fc6eb6f — the post-#255-merge base): reflection_draw.rs measures **278 `vk::` OCCURRENCES / 85 distinct symbols across 272 `vk::` lines (1923 lines; the lead's 278/85 figures EXACT on the occurrence axis; the design inventory's 258/264 is its line-regex axis — the standing correction class)**; the device surface = **29 distinct methods across 51 receiver-typed call sites — ALL on the ash veneer (ffi_device: 0)** + **ONE instance-veneer query** (`ctx.instance.get_physical_device_properties` — the mapped-UBO alignment pick; the L3h-4 form). **The wrapper premise verified PRE-EDIT: ALL 29 methods + `get_physical_device_properties` pre-exist (every table field + load + signature probe + roundtrip witness pre-existed as L2 material — the 99-command surface); expected wrapper growth ZERO — VERIFIED (no E0599 event; wrappers 123->123)**. The consumer tree-walk: frame.rs (the three reflection record edges + the sub-recorder unsafe blocks), frame_prepare.rs (the L3l-3 extent/depth_format edges), pipelines.rs (the L3m `new` render_pass hold), scene_record.rs (the wet-receiver command edge — the L3a-4 designated point); post_draw's faces (the HDR pass + the shared-depth family) HOLD for the LAST band's closer; **NO consumer outside the census**; the module is `pub(crate)` via vulkan.rs's private binding chain — ZERO external consumers structurally possible. **The compiler-witnessed consequence**: reflection's query was the ash `VulkanContext.instance` field's LAST reader — the field + its `Instance::load_with` construction were REMOVED (design §9's collapse law; the L3p context edit; `ffi_instance` is the surviving face) — a dead-code warning, not a census guess, proved the last-reader fact. **STOP-AND-RECORD triggers weighed and UNFIRED** (the instance-field removal is seam 1's own designated collapse, not an out-of-census edit) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3p-2..8) |
| L3p-2 | The wrapper regrowth: **NONE — ZERO methods grown** (every method the module rides pre-existed on the Device/Instance wrapper surfaces). Closure proof (the census's own delta): ash-veneer device sites **51 -> 0**; our chain **0 -> 51 across the same 29 methods**; instance-veneer query **1 -> 0** and `ffi_instance()` **0 -> 1** (the `as_raw` hit the post-edit census reports at `ctx.physical_device.as_raw()` is the tool's fold artifact — the L3n class, verified at the line). `wrappers.rs`, `tables.rs`, `types.rs`, and `ffi/mod.rs` are byte-identical to HEAD (the allow RESTORED) | the module's device/instance surface vs the wrapper surface | DONE (`l3p-census-base.txt` + `l3p-census-postedit.txt` + `l3p-wrapper-precheck.txt`) |
| L3p-3 | The pub-face dispositions (consumer-set rule — flip where it rules, HOLD + name where upstreams hold): **FLIPPED** — the state's Vulkan-handle private fields (the pipeline pair, the descriptor pool/layout/set family, the sampler, the mapped-buffer pair, the per-slot target vectors, `depth_aspect`, the framebuffers), `new`'s `main_render_pass` param, `ensure_targets`'s extent/depth_format, `release_stale_targets`'s extent, and the three record faces' command/extent (the extractor's 7 signature diffs; `record_reflection_pass`'s hdr_pass, `record_read_barrier`'s shared_depth_image, and `ensure_targets`'s shared_depth stay). **HELD + NAMED** (each with its owner): (a) post_draw's faces — the HDR render pass (post's `hdr_render_pass()`), the shared-depth `SharedDepthTargets` type + `create_shared_depth_view` + `images()` (the LAST band's closer) — **FLIPPED at L3q** (post_draw's own migration: all same-typed handoffs now; the era's raw edges DELETED); (b) the context's `physical_device` field (seam 8 — the final landing; the instance query converts at its named edge); (c) the context's ash-typed `pipeline_cache` field — the two pipeline creations' raw round-trip at their named edges (the context-residue landlord); (d) the context target-helper family's vk info faces (the L3h-7 bastion — the counter ride; the era's constructions ride byte-for-byte, the handles convert at the registration/drain edges); (e) the error surface's seam-9 normalization (every grown call's `map_err` chokes through `vk::Result::from_raw`; the final landing's owner); (f) `super::depth_aspect`'s vk face (the L3h-7 record's type-literal residue) | the pub faces vs the consumers' currencies | the named holds' owners (post_draw + the target-helper/context-residue landlords + the final landing) |
| L3p-4 | The consumer edges (the standing pattern — every conversion value-identical + named): **frame.rs — the command/extent conversions DELETED at the three reflection edges** (record_reflection_pass, record_read_barrier, record_ground_redraw — same-typed handoffs; the HDR pass + shared-depth image are same-typed handoffs at L3q (post_draw's faces flipped); the sub-recorder unsafe blocks PRESERVED + re-commented per the L3l-4 contract — the frame's former whole-cascade block stays redistributed, the sub-recorder fns stay `unsafe`); **frame_prepare.rs — the reflection extent/depth_format edges COLLAPSED** (the L3l-3 named holds: the swapchain's ffi extent/format pass directly; post_draw's extent/views edges COLLAPSED at L3q); **pipelines.rs — the `new` main_render_pass conversion DELETED** (the L3m-3 (b) point: `self.render_pass` is a same-typed handoff; post's HDR face is a same-typed handoff at L3q); **scene_record.rs — the wet-receiver command conversion DELETED** (the L3a-4 designated point; the file's `ash::vk` + `Handle` imports died with it — scene_record is wholly on the ffi chain now); **context.rs — the ash `instance` field + its `Instance::load_with` veneer construction REMOVED** (seam 1's field half — the last reader retired; the `ffi_instance` face survives; the `Instance` import died). Every edit is a census-enumerated consumer edge or a designated collapse point | the migrated module's pub faces vs every consumer's currency | DONE (the L3l-3/L3l-4/L3m-3/L3a-4 rows truth-upped in place) |
| L3p-5 | The create-infos MANUAL (the §4a count/pointer-pair law + the §4b builder-derived-nested-count extension at EVERY array; the ash-source sweep at every construction — `l3p-ash-sweep.txt`, pinned `ash-0.38.0+1.3.281`): the SamplerCreateInfo (plain setters; the Default tail); the descriptor-layout bindings ×7 (the reflected binding 0's `descriptor_count = samplers.len()` + `p_immutable_samplers` — the §4b class; the other six state 1) and the 2 layout infos' binding pairs; the 2 pipeline-layout infos' set-layout pairs (the push-constant counterpart stays the zero the era's builder left); the TWO GraphicsPipelineCreateInfo clusters (stage_count from the stages slice; the vertex-binding + attribute pairs ×2; the blend attachment pair ×2; the dynamic-state pair ×2; the state pointers; the Default tails reproduce the era's zero-fill — base_pipeline_handle/index included); the RenderPassBeginInfo's clear pair; the 2 descriptor-pool infos' pool-size pairs; the 2 allocate infos' set-layout pairs; the descriptor writes ×7 (each descriptor_count from its own image/buffer slice — the §4b extension included); the 2 ImageMemoryBarrier transcriptions (plain nested structs — no count rides them). The context target-helper family's ImageCreateInfo/MemoryAllocateInfo/ImageViewCreateInfo/FramebufferCreateInfo stay the era's ash builders byte-for-byte (the L3h-7 bastion — the counter ride; their builder-derived counts ride the era's own chain). The sweep's count-deriving setters (immutable_samplers/bindings/set_layouts/pool_sizes/stages/vertex_binding_descriptions/vertex_attribute_descriptions/attachments/dynamic_states/image_info/buffer_info/clear_values) are STATED at every manual construction; `descriptor_count`/`viewport_count`/`scissor_count`/`name` are the heuristic's plain-scalar/pointer over-matches (bodies verified); every other setter is a plain assignment — NO builder-derived nested count left unstated (the L3j SEGV class cannot recur) | the construction surface vs the transcription laws | DONE (`l3p-create-info-audit.txt`) |
| L3p-6 | The behavior-pinned machinery + ownership/zero-allocation proof: the device/helper call sequence mechanically re-derived base->landing **69/69 IDENTICAL** (every create/destroy/fault-check/helper call in the era's order — `l3p-call-sequence-{base,head}.txt`); the string-literal multiset **33/33 IDENTICAL (24 distinct — every error string verbatim, the debug format string included byte-for-byte)**; the destroy orders rung-for-rung (targets' framebuffers -> ground/reflected pools -> the independent depth/color memory/image/view drains; the state's targets -> unmap -> params buffer/memory -> sampler -> ground_main/ground_hdr/lit_reflected pipelines -> the ground/reflected pipeline-layout + set-layout pairs); the counters' +1/failure orders (descriptor_pools +1 after the pool succeeds and BEFORE the alloc; the alloc-failure arm destroys the pool WITHOUT decrementing — the era's exact shape; descriptor_sets +N/+count only on success); the fault-knob sequence (Image->MemoryLookup->Memory->Bind->View->Framebuffer per slot) byte-unchanged; the immediate-registration discipline (the handles convert at the registration edges — a fault after any create still finds the handle in the partial vectors); the partial-failure discipline (the IIFE-less `?` paths release through the state's partial release — the era's shape). Ownership: the reflection state owns its pipelines/layouts/sampler/params/descriptor machinery (ONE destroyer — `release`); the target-helper family owns the image/view/framebuffer/memory counters (the era's counter ride); post_draw owns the shared-depth bundle (the commit converts at that named edge); the frame flow owns the record calls (the unsafe contracts). ZERO-ALLOCATION: the three record fns + write_frame gained NO collection (all stack locals/Copy handles — `l3p-zero-allocation.txt`); the shared-depth commit's two conversion Vecs + the one reusable view scratch are build-time only (the per-frame law holds — the L3l CI lesson) | the migration's behavior surface + the pinned contracts | DONE (`l3p-call-sequence-*` + `l3p-string-equivalence.txt` + `l3p-zero-allocation.txt`) |
| L3p-7 | The gates (the standing battery): the base count at 1fc6eb6f is the charter's **450/0/0** (the L3n/L3o measured 450 baseline carried through #255's merge — no test-count movement in this band); suite **450/0/0 HELD debug+release** (tests/ ZERO edits — git-diff empty; the 82 integration witnesses byte-untouched; the source-read legs green on the migrated text); `cargo fmt --all --check` 0; `cargo clippy --locked --workspace --all-targets -- -D warnings` 0 (no warning suppressed; 0 cfg lines in the diff; the `instance`-field dead-code warning was RESOLVED by removing the field, not by an allow); the TWO RED doctors captured + reverted (doctor 1: create_sampler's loader name doctored to `vkDestroySampler` -> the device-table roundtrip's asked-set check RED — "vkCreateSampler" missing / "vkDestroySampler" asked twice — restore green 1/1; doctor 2: the create/destroy_sampler PFN assignments crossed -> COMPILE RED E0308 x2, self-describing; tables.rs git-diff empty after both); the allow audit ZERO wiring regressions (343->339 extractor rows — 4 retirements = consumption proofs [SamplerAddressMode::CLAMP_TO_EDGE + CompareOp::EQUAL + DescriptorType::SAMPLER + ImageAspectFlags::from_raw], 0 re-masks, cluster line re-renders only; the allow RESTORED — git-diff empty); the extractor's 7-file verdict PROCEED (reflection 21->21 = the 7 intentional signature flips; context 97->96 = the 1 intentional field removal; frame 81->81 / frame_prepare 3->3 / pipelines 53->53 / scene_record 13->13 / wrappers 123->123 IDENTICAL); the count/docs gates 0+0 post-rows; Cargo.toml/Cargo.lock byte-identical (ash STAYS); the HEAD attestation at the commit (clean tree + suite + fmt + clippy) | the migration's behavior surface + the pinned contracts | DONE (`l3p-tests-*`, `l3p-{clippy,fmt,count-gate,docs-gate,red-doctor-*,allow-audit,pub-shape-diff}.*`) |
| L3p-8 | The seam rows this landing truth-upped (the L3b truth-up law — the landing that made a seam stale owns its truth-up): §3 seam 1 (the `instance` field + its veneer construction COLLAPSED — the last reader retired; `ffi_instance` survives), §3 seam 2 (the device-veneer rider list audited — reflection's 51 sites retired; post_draw's ride retired at L3q (the LAST band's final interior rider — its 64 sites across the same 27 methods on our chain)), L3a-4 (the wet-receiver crossing COLLAPSED — scene_record wholly ffi), L3c-6 (EXECUTED — all six designated corner seams + the two pure-Option reads unchanged), L3g-4 (reflection's named edges ALL COLLAPSED — find_memory_type + the mapped-buffer pair + the three shader modules), L3j-4 (the module's own descriptor machinery COLLAPSED — the fixed-N + dynamic alloc forms on our chain; post_draw's machinery COLLAPSED at L3q), L3l-3 (the frame_prepare extent/depth_format edges COLLAPSED — the named holds; post_draw's extent/views COLLAPSED at L3q), L3l-4 (the sub-recorder contracts: the frame's unsafe blocks PRESERVED + re-commented; reflection's three record faces flipped), L3m-3 (the (b) `new` main_render_pass half EXECUTED — the HDR param HOLDS post_draw's face), L3m-7 + L3n-8 + L3o-8 (the named-holds lists' reflection entries retired). The named holds after this landing: the LAST band's final pass — post_draw's interior/faces **RETIRED at L3q** (its own landing, the closer — the ffi transcription's now); the context's physical_device/surface/allocate_memory faces (seam 8) + the ash-typed pipeline_cache field (the context-residue landlord); the context target-helper family's vk info faces (post_draw + the context-residue landlord — the counter ride); the error surface (seam 9 — the final landing); `pick_surface_format`'s vk return + config's faces (the type-literal residue); `pub use ash::vk` in textures.rs (the capture witness's config reads) | — | the named owners (the LAST band's closer + the context-residue landlord + the final landing) |

| L3q-1 | The post_draw migration's census (receiver-typed, multiline-aware, tree 64766cfb — the #252 codex merge; post_draw.rs + frame_prepare.rs verified ZERO content diff vs **94e68f6f — the #256 merge, the L3p base** [review LOW truth-up: the earlier "vs the lead's 0dfef461 survey tree" named the WRONG baseline — 0dfef461..94e68f6f changes both files (28+33 lines, the L3p landing itself); the 419/89/413 census figures hold at BOTH trees, so no functional impact]): post_draw.rs measures **419 `vk::` OCCURRENCES / 89 distinct symbols across 413 `vk::` lines (2515 lines — the lead's figures EXACT on the occurrence/symbol axes; the inventory's 405/411 is its line-regex axis)**; the device surface = **27 distinct methods across 64 receiver-typed call sites — ALL on the ash veneer (ffi_device: 0)** + **NO instance queries** (the context's ash instance field died at L3p, tree-wide). **The wrapper premise verified PRE-EDIT: ALL 27 methods pre-exist (every table field + load + signature probe + roundtrip witness — the 99-command surface; create_render_pass the L3m growth); expected wrapper growth ZERO — VERIFIED (no E0599 event; wrappers 123->123)**. The consumer tree-walk: frame/record.rs (the codex-split sub-recorder file — the L3l-4 unsafe-block contracts re-ported there by the owner's integration), frame_prepare.rs (the L3l-3 extent/views edges + the views_ash mirror), pipelines.rs (the L3m/L3n/L3o/L3b-4 construction faces), reflection_draw.rs (the L3p held HDR/shared-depth faces), swapchain.rs (the views_ash mirror's owner), frame.rs (type-neutral). **NO consumer outside the census**; the module is `pub(crate)` via vulkan.rs's private binding chain — ZERO external consumers structurally possible. **STOP-AND-RECORD triggers weighed and UNFIRED** (the views_ash removal is the mirror's own designated collapse, not an out-of-census edit) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3q-2..8) |
| L3q-2 | The wrapper regrowth: **NONE — ZERO methods grown** (the census's verified prediction). Closure: ash-veneer device sites **64 -> 0**; our chain **0 -> 64 across the same 27 methods**; instance veneer 0 -> 0 (no query existed). Post-edit residual: **63 `vk::` lines / 21 symbols — exactly the named holds** (62 code lines + the module-doc mention) (seam 9's `vk::Result` x13; the context target-helper family's ash infos + registration/drain conversions [ImageCreateInfo/MemoryAllocateInfo/ImageViewCreateInfo/FramebufferCreateInfo + ImageSubresourceRange/Extent3D + the handle edges]; `depth_aspect`'s vk face; the pipeline_cache round-trips; the presentation-contract error's ash-format Debug edge; the `vk::Handle` import). `wrappers.rs`, `tables.rs`, `types.rs`, and `ffi/mod.rs` are byte-identical to HEAD | the module's device/instance surface vs the wrapper surface | DONE (`l3q-census-base.txt` + `l3q-census-postedit.txt` + `l3q-wrapper-precheck.txt`) |
| L3q-3 | The pub-face dispositions (consumer-set rule — flip where it rules, HOLD + name where upstreams hold): **FLIPPED** — PostFrameInputs' extent/proxy_sets; PostResources' Vulkan-handle private fields, `new`'s format/depth/layout params, the three ensure_* layout params, `hdr_render_pass`, `ensure_targets`' extent/views, `release_stale_targets`' extent, and `record`'s command; SharedDepthTargets' images/memories + `new`/`images` + `create_shared_depth_view`'s image/format/views; reflection_draw's L3p-held hdr_pass/shared_depth_image/shared_depth params (same-typed now). **DELETED** — swapchain's `views_ash` mirror field (its consumer edge collapsed; the extractor's one intentional field removal). **HELD + NAMED** (each with its owner): (a) the context's `physical_device` field (seam 8 — the final landing); (b) the context's ash-typed `pipeline_cache` field — the three pipeline creations' raw round-trip (the context-residue landlord); (c) the context target-helper family's vk info faces (the L3h-7 bastion — the counter ride; the era's constructions ride byte-for-byte, the handles convert at the registration/drain edges); (d) the error surface's seam-9 normalization (13 `vk::Result::from_raw` chokes — the final landing's owner); (e) `super::depth_aspect`'s vk face (the L3h-7 record's type-literal residue); (f) the presentation-contract error's ash-format Debug read (L3k's recorded edge — the text byte-identical). The extractor: post_draw 36->36 (the intentional signature/field flips), reflection 21->21, frame_prepare 3->3, frame/record 4->4, frame 76->76, pipelines 53->53, swapchain 30->29 (the views_ash removal), context 96->96, wrappers 123->123, tables 118->118, types 2186->2186 — PROCEED | the pub faces vs the consumers' currencies | DONE (`l3q-pub-shape-diff.txt`) |
| L3q-4 | The consumer edges (the standing pattern — every conversion value-identical + named): **frame/record.rs — the L3l-4/L3d-4/L3a-3 edges COLLAPSED** (the PostFrameInputs extent/proxy_sets literal + the record command conversion DELETED — same-typed; the post call-site unsafe block PRESERVED + re-commented, the sub-recorder fn stays `unsafe`; the HDR pass + shared-depth image same-typed); **frame_prepare.rs — the L3l-3 post edges COLLAPSED** (the extent/views are same-typed handoffs; the L3l-era `views_ash` mirror and its consumer edge DELETED — the swapchain's own ffi views slice passes by reference, zero allocations); **pipelines.rs — the L3m/L3n/L3o/L3b-4 named edges COLLAPSED** (PostResources::new's format/depth/layout args, ensure_shadowed_hdr/ensure_rain_hdr/ensure_sky_hdr's layout args, and the two HDR render-pass edges — all same-typed); **reflection_draw.rs — the L3p-held post faces COLLAPSED** (hdr_pass/shared_depth_image/shared_depth/create_shared_depth_view are same-typed; the L3p-era build-time conversion Vecs + the reusable ash view scratch DELETED); **swapchain.rs — the views_ash field/its rebuild/its clear DELETED** (the mirror's last consumer collapsed). Every edit is a census-enumerated consumer edge or a designated collapse point | the migrated module's pub faces vs every consumer's currency | DONE (the L3b-4/L3d-4/L3g-4/L3j-4/L3l-3/L3l-4/L3m-3/L3m-7/L3n-3/L3n-4/L3n-8/L3o-3/L3o-8/L3p-3/L3p-4/L3p-8 rows truth-upped in place) |
| L3q-5 | The create-infos MANUAL — THE BAND'S LARGEST such surface (the §4a count/pointer-pair law + the §4b builder-derived-nested-count extension at EVERY array; the ash-source sweep at every construction — `l3q-ash-sweep.txt`, pinned `ash-0.38.0+1.3.281`): the THREE render-pass infos (attachment/subpass/dependency — each count from its own slice's len()); the SamplerCreateInfo (plain setters; the Default tail); the 5 descriptor-layout bindings (descriptor_count stated 1; p_immutable_samplers stays the Default null — the §4b class does not arise); the 2 pipeline-layout infos' set-layout pairs (the push-constant counterpart stays the era's zero); the THREE GraphicsPipelineCreateInfo clusters (stage_count; the vertex-binding + attribute pairs; the blend attachment pair; the dynamic-state pair; the viewport/scissor count-1/null-pointer scalar form; the Default tails reproduce the era's zero-fill — base_pipeline_handle/index included); the descriptor-pool + allocate infos' pool-size/set-layout pairs; the descriptor writes (bloom ×3 per slot + post ×4 per slot — each descriptor_count from its own image/buffer slice); the RenderPassBeginInfo clear pairs (HDR from the clear slice; bloom/post 0/null stated). The context target-helper family's ImageCreateInfo/MemoryAllocateInfo/ImageViewCreateInfo/FramebufferCreateInfo stay the era's ash builders byte-for-byte (the L3h-7 bastion — the counter ride; their builder-derived counts ride the era's own chain). The sweep's count-deriving setters (image_info/buffer_info/bindings/pool_sizes/set_layouts/stages/vertex_binding_descriptions/vertex_attribute_descriptions/attachments/subpasses/dependencies/dynamic_states/clear_values) are STATED at every manual construction; `descriptor_count`/`name` are the heuristic's plain-scalar/pointer over-matches (bodies verified); every other setter is a plain assignment — NO builder-derived nested count left unstated (the L3j SEGV class cannot recur) | the construction surface vs the transcription laws | DONE (`l3q-create-info-audit.txt`) |
| L3q-6 | The behavior-pinned machinery + ownership/zero-allocation proof: the device/helper call sequence mechanically re-derived base->landing **post_draw 111/111 IDENTICAL + reflection_draw 66/66 IDENTICAL** (every create/destroy/fault-check/helper call in the era's order); the string-literal multiset **post 60/60 + reflection 33/33 IDENTICAL** (every error string verbatim, the presentation-contract debug format string included byte-for-byte via the named-argument form); the counters' +1/failure orders (descriptor_pools +1 after the pool succeeds and BEFORE the alloc; the alloc-failure arm destroys the pool WITHOUT decrementing; descriptor_sets +N only on success); the fault-knob sequence (Image->MemoryLookup->Memory->Bind->View->Framebuffer per slot) byte-unchanged; the immediate-registration discipline (the ffi handles convert at the registration edges — a fault after any create still finds the handle in the partial vectors); the destroy orders rung-for-rung (targets' framebuffers -> pools -> independent memory/image/view drains; the state's targets -> unmap -> params buffer/memory -> sampler -> post/blur/bright pipelines -> sky/rain/shadowed/proxy/lit pipelines -> passes -> descriptor layouts -> pipeline layouts); the HDR replacement discipline + the GrowthWindow/replacement/arena interplay UNTOUCHED (the ensure ladder, the coordinated stale release, the shared-depth commit/reuse protocol). Ownership: the post state owns its passes/pipelines/layouts/sampler/params/targets (ONE destroyer — `release`); the shared-depth bundle owns the aliased depth pair (ONE destroyer — `release`, framebuffer-first order); the context target-helper family owns the image/view/framebuffer/memory counters (the era's counter ride); the frame flow owns the record calls (the unsafe contracts). ZERO-ALLOCATION: `record` gained NO collection (all stack locals/Copy handles — `l3q-zero-allocation.txt`); ensure_targets' warmed gate sees a bare ffi slice (no per-frame conversion — the views_ash mirror deleted); post_draw's collection-construct count 28 -> 28; the L3p-era build-time conversion Vecs + ash view scratch are DELETED (build-time only either way) | the migration's behavior surface + the pinned contracts | DONE (`l3q-identity.txt` + `l3q-zero-allocation.txt`) |
| L3q-7 | The gates (the standing battery): base count at 64766cfb is the charter's **450/0/0** (the L3n/L3o/L3p measured 450 baseline carried through #256's merge and the #252 integration); suite **450/0/0 HELD debug+release** (tests/ ZERO edits — git-diff empty; the 82 integration witnesses byte-untouched; the source-read legs green on the migrated text); `cargo fmt --all --check` 0; `cargo clippy --locked --workspace --all-targets -- -D warnings` 0 (no warning suppressed; 0 cfg lines in the diff); the TWO RED doctors captured + reverted (tables.rs git-diff empty after both); the allow audit ZERO wiring regressions (restored); the extractor's 11-file verdict PROCEED (L3q-3's counts); the count/docs gates 0+0 post-rows; Cargo.toml/Cargo.lock byte-identical (ash STAYS); the HEAD attestation at the commit (clean tree + suite + fmt + clippy) | the migration's behavior surface + the pinned contracts | DONE (`l3q-tests-*`, `l3q-{fmt,clippy,count-gate,docs-gate,red-doctor-*,allow-audit,pub-shape-diff}.*`) |
| L3q-8 | The seam rows this landing truth-upped (the L3b truth-up law — the landing that made a seam stale owns its truth-up): §3 seam 2 (the device-veneer rider list audited — post_draw's ride retired; only the named holds remain), L3a-3 (the HDR seam pair COLLAPSED), L3b-4 (the ensure_sky_hdr PARAMETER half COLLAPSED), L3d-4 (the PostFrameInputs edge COLLAPSED), L3g-4 (post_draw's find_memory_type/params/seven-module edges ALL COLLAPSED), L3j-4 (post_draw's own descriptor machinery COLLAPSED), L3k-4 (the display_transfer_for edge same-typed; the Debug read preserved), L3l-3 (the post extent/views edges COLLAPSED — the views_ash mirror deleted), L3l-4 (post_draw's recording face flipped; the frame/record.rs unsafe block PRESERVED + re-commented), L3l-7 (the named-holds list's post entry retired), L3m-3 (the construction faces FLIPPED) + L3m-7, L3n-3/L3n-4/L3n-8 (the target-helper bastion note + the ensure_shadowed_hdr edge + the post entry), L3o-3/L3o-8 (the HDR face + the remaining LAST-band hold retired), L3p-3/L3p-4/L3p-8 (the held post faces flipped; the named-holds list updated). The named holds after this landing (the residue sweep's inputs): the context's physical_device/surface/allocate_memory faces (seam 8 — the final landing) + the ash-typed pipeline_cache field (the context-residue landlord); the context target-helper family's vk info faces (the L3h-7 bastion — the counter ride); the error surface (seam 9 — the final landing); `pick_surface_format`'s vk return + config's faces (the type-literal residue); `pub use ash::vk` in textures.rs (the capture witness's config reads). The LAST band is CLOSED — post_draw was the final pass; the type-literal residue sweep + the final-removal prep (the owner's DE-4 rig gate) follow | — | the named owners (the residue sweep + the final landing) |

| RES-1 | The residue census (receiver-typed, multiline-aware, tree `9e9a2eb6`): raw `vk::` spelling outside `vulkan/ffi/` = **450 lines / 476 occurrences / 25 files** — 22 src files (429 lines / 451 occurrences; the lead's histogram EXACT on the line axis) + 3 test files (21 lines / 25 occurrences, all the `textures::vk` re-export surface or comments). The alias-excluding token axis is 443 occurrences / 31 distinct symbols; raw `vk::Result` = **196** outside ffi (208 tree-wide incl. the parity battery's 12 — the lead's 208 weight EXACT); `physical_device` = 31 lines tree-walked with **15 direct field readers**; `pipeline_cache` = 34 lines with **11 raw round-trips**. The lead's '~380' headline is the line/occurrence axis correction class (its own histogram sums 429); no census-external consumer was found | the complete remaining surface vs the five hold classes | DONE (`residue-census-base.txt` + `residue-census-postedit.txt`; post-edit: ZERO `ash::` spellings and ZERO `vk::` tokens anywhere in src; the only remaining raw `vk::` spellings are the three test files — the `textures::vk` re-export surface (19 lines / 21 occurrences) + two comment lines — with tests/ byte-identical) |
| RES-2 | The error currency (seam 9 — the load-bearing text): `RendererError::vk`'s payload, `DeviceSelection.error`, the fence classifiers, `FencePoll`/`FenceTimeoutClass`, and every `map_err` normalize to `types::Result`; all `vk::Result::from_raw(x.as_raw())` round-trips DELETED; `VkResultText` reproduces ash's `Result` Debug for ALL 47 named result values plus the raw-integer unknown fallback (**REVIEW REMEDIATION at RES-2a: the original claim said 37 — ash 0.38.0+1.3.281 names 47 and the first table raw-fell the 10-name extension tail [ERROR_IMAGE_USAGE_NOT_SUPPORTED_KHR, the five VIDEO_*_NOT_SUPPORTED_KHR, ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT, ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT, ERROR_INVALID_VIDEO_STD_PARAMETERS_KHR, ERROR_INVALID_OPAQUE_CAPTURE_ADDRESS — a CHANGED ERROR STRING the #263 review's BLOCKER caught]; the table completed to the 47-name set + the FULL ash-parity battery walks every constant [abi.rs's `result_debug_adapter_matches_ash_for_every_named_constant`, RED-at-head on the 10, retained]); CA-13's `ERROR_DEVICE_LOST → DeviceLost { operation }` typing is preserved exactly at the single choke; `DeviceSelection`'s Display, the context/frame direct-result message sites, and `RendererError`'s hand-written Debug (the derived shape preserved, with `DeviceSelection`'s error routed through the same ash-compatible adapter) keep their original format strings/text byte-identical | the public error surface + every message consumer | DONE (`abi.rs`'s `result_debug_adapter_matches_ash_for_every_named_constant`: the FULL 47-constant walk + the raw-unknown fallback against ash, RED-at-head on the 10-name tail retained at `residue-red-at-head-result-debug.txt`; `residue-tests-debug-*.txt`: the existing `device_lost_is_typed_at_the_conversion_choke_point`, device-selection text, capture/policy fragments all green) |
| RES-3 | The context residue (seam 8 + the L3a device twin): `VulkanContext.physical_device`, `surface`, `messenger`, `supported_present_modes`, `pipeline_cache` are the ffi transcriptions; the 15 physical-device readers + 11 pipeline-cache round-trips + the messenger/surface conversions are direct same-typed handoffs; `pick_depth_format`/`pick_surface_format`/`depth_aspect` flip their params/returns; the ash `Device` field + `Device::load_with` construction are DELETED (the compiler-witnessed last-reader collapse — a grep of `self.device` is empty). **The sanctioned wrapper growth**: `FfiDevice::allocate_memory` (the `DeviceTable.allocate_memory` field + signature probe pre-existed as L2 material; the wrapper is the pure transport: same PFN, same args, allocator null, result UNMAPPED) — its consumption retires the table field's dead-code mask, and the context's `allocate_memory` keeps the exact +1-on-success counter point and failure arm | the context's last ash owner + all field readers | DONE (the lead's blocker ruling — wrapper growth is the standing landing pattern; `residue-census-base.txt` + the allow audit) |
| RES-4 | The L3h-7 target-helper bastion (the counter ride): `create_target_image`/`_image_view`/`_framebuffer`/`allocate_target_memory` take `types::ImageCreateInfo`/`ImageViewCreateInfo`/`FramebufferCreateInfo`/`MemoryAllocateInfo`; the create-infos are MANUAL at every caller with every count/pointer pair stated — `queue_family_index_count = 0` / `p_queue_family_indices = null` for EXCLUSIVE, `attachment_count = attachments.len()` / `p_attachments = attachments.as_ptr()` from the same slice; all other fields reproduce the ash builders' Default tails; the returned handles/destroys are direct. **The census_vram counter pins do not move**: same helpers, same +1 points, same failure arms, same immediate-registration and independent-drain orders | the target helper family + all pass-family callers | DONE (`residue-counter-sequence-identity.txt`: context 122 counter/fault identifiers identical, post 14, reflection 16, shadow 6, skinned 4; `residue-call-sequence-identity.txt`: every Vulkan/helper call order identical) |
| RES-5 | The type-literals + the re-export surface: config's format/present-mode/composite-alpha currency, scene_description's format/topology/index types, renderer.rs's render-pass/present/format reads, `vulkan.rs`'s `pub(crate) use ffi::types` binding, `depth_aspect`, capture's format Debug, and `textures`' `vk` re-export (now `pub mod vk` exposing the transcription's `CompositeAlphaFlagsKHR` under the historical module name — tests/ untouched, the witness's `vk::CompositeAlphaFlagsKHR::*` names + source text byte-identical). The missing composite-alpha PRE/POST/INHERIT constants + ash-compatible Debug renderings for Format/PresentMode/ImageAspect/CompositeAlpha are provided at the vulkan root/re-export surface, with the ffi boundary files untouched; the public `RendererError` payload flip and re-export changes are the pub-face law's intentional events | all remaining literals + the public re-export surface | DONE (`residue-pub-shape-diff.txt`; tests/ ZERO edits — `git diff --exit-code HEAD -- crates/engine-renderer/tests`) |
| RES-6 | The pub-face law + zero-allocation posture: the only public-surface type change is the intentional `RendererError` payload/DeviceSelection currency + the `textures::vk` re-export's backing; every consumer named by the census compiles, and the extractor verdict is recorded. No per-frame path gains a collection: raw conversion `.as_raw()`/`from_raw` round-trips are DELETED (not replaced); the context's supported-present-mode map/collect collapses to a direct Vec; the target-helper constructions are stack locals of Copy transcription values; the error-formatting helpers write into the caller's existing `format!` buffer | the pub-face law + priority 6 | DONE (`residue-pub-shape-diff.txt` + `residue-allocation-constructs.txt`; the call-sequence and counter identities in RES-4/RES-7) |
| RES-7 | The behavior-identity proof: the Vulkan/helper call-sequence multiset+order is IDENTICAL base→landing for every changed consumer file (config 7, descriptors 21, renderer 18, textures 84, capture 7, context 98, frame 61, frame/record 33, post 120, reflection 91, shadow 69, skinned 53, sky 17, pipelines 85, resources 75, staging 66, swapchain 48, vulkan.rs 15); the counter/fault identifier sequence is IDENTICAL (context 122 incl. every target counter + `check_target_fault`); every pre-existing runtime string literal is retained (the only ADDITIONS are the Debug spelling tables' registry-name/format literals in `vulkan.rs` + `textures.rs`, whose rendered output is parity-tested against ash); the Error surface's CA-13/device-loss/refusal fragments stay green | byte-identical behavior + error text | DONE (`residue-call-sequence-identity.txt`, `residue-counter-sequence-identity.txt`, `residue-string-literal-identity.txt`, `residue-debug-parity-tmp.txt`) |
| RES-8 | The gates (the standing battery; base tree `9e9a2eb6`): the BASE measures **455/0/0** (373 lib + 82 integration — the #258 FA-19 +5 is in this base; the charter's 450 is the pre-#258 figure; the workflow pins are 455) and the landing HELD 455/0/0 debug+release (tests/ ZERO edits); `cargo fmt --all --check` 0; `cargo clippy --locked --workspace --all-targets -- -D warnings` 0; `scripts/ci-count-gate-selftest.sh` + `scripts/ci-docs-gate.sh` 0+0; RED doctors ×2 captured + reverted (the loader-name asked-set drift class + the structural wiring/compile class, including the grown `allocate_memory` seam); the allow audit's DeviceTable.allocate_memory retirement attributed to this landing's consumption (the L3o lesson); Cargo.toml/Cargo.lock byte-identical (ash STAYS for the final landing); the HEAD attestation | the landing's teeth | DONE (`residue-tests-*`, `residue-fmt.txt`, `residue-clippy.txt`, `residue-count-gate.txt`, `residue-docs-gate.txt`, `residue-red-doctor-*.txt`, `residue-allow-audit.txt`, `residue-head-attestation.txt`) |

## The final-removal prep (E-5's DE-4 dossier — frozen tree `03fad870`, 2026-12-13)

The complete dossier (the surface search, the census both sides, the rig-session
brief, the retirement manifest) lives at
`~/.local/state/opencode/wave-e5-evidence/final-removal-prep.md`; the repo-side
digest:

- **The surface**: the manifest's `ash = "0.38.0"` line + description + T-03
  comment; the lock's ash + libloading (pull-chain verified: engine-renderer →
  ash → libloading, nothing else); `vulkan/ffi/abi.rs` WHOLLY (the parity
  battery retires with ash — its job was transcription-vs-ash validation); two
  doc-comment truth-ups (wrappers.rs:709, platform.rs:174); the tests'
  `textures::vk` re-export surface — 19 re-export lines/21 occurrences
  (byte-identical assertions) + two comment-only lines across three files
  (capture_publication_witness, color_contract :41, scene_replacement :43).
  The two allows DISPOSITIONED (vulkan.rs:117's unsafe_code RETAINS;
  ffi/mod.rs:42's dead_code is a REQUIRED REMOVAL per its own collapse law).
  sdl3's `ash` feature is ALREADY OFF — no feature change.
- **The census (both sides)**: dep-census green at 7/7/0/45/55; post-removal
  **EMPIRICALLY MEASURED at 4/4/0/43/52** (the #264 post-merge audit's
  scratch-archive run — the original 5/5/0/43/53 prediction was WRONG:
  **cfg-if** leaves default/presentation [its only normal path was
  libloading→ash] while SURVIVING builddeps via half→naga [43 holds];
  **windows-link** leaves the lock [its only dependent was libloading, the
  Windows-target edge]; the duplicate families are naga-side, unchanged);
  the script's EXPECTED values move in the same commit as the removal; the
  renderer suite pin moves 456→437-predicted (abi.rs's 19 in-file parity
  tests die with it + its `#[cfg(test)] mod abi` declaration at
  ffi/mod.rs:50-51).
- **The DE-4 paired protocol**: reference tree = pre-removal main; candidate =
  the removal PR head; the ONLY inter-tree delta is the removal. Legs L-A..L-E
  per `depelim-e5-de4-rig-plan-draft.md` (the #213 `--capture-frames` harness
  closed the gap long before the reference commit): the maximal corner route
  (digests + the allocation census byte-identical + GPU timestamp
  completeness), the capture-publication SHA-256 equality (plain + composed),
  the W7 battery set, the corner argv matrix. Gates are EQUALITY, never
  timing. **§5 item 3: the owner's physical sign-off precedes the final
  removal's merge — CI/lavapipe is correctness-only.**

## The final removal record (E-5's landing — the DE-4 dossier's execution)

**Status: COMPLETE — the owner's DE-4 physical sign-off received; #266 merged at `57fc375f` (2026-12-14).**
The nine-item retirement manifest executed on base 45d01f24 (the DE-4
reference tree; the ONLY inter-tree delta is the removal itself):

1. The manifest: `ash = "0.38.0"` retired; the description reworded; the T-03
   comment truth-upped (the historical rationale named as interim).
2. The lock: ash + libloading + windows-link leave (regenerated from the
   manifest; cfg-if survives via naga's build-deps).
3. `vulkan/ffi/abi.rs` RETIRED WHOLLY (the parity battery's job was
   transcription-vs-ash validation — with ash gone there is nothing to compare
   against) + its `#[cfg(test)] mod abi;` declaration.
4. The two doc-comment truth-ups (wrappers.rs's depth-pick face; platform.rs's
   soname provenance named ash-era).
5. The tests' re-export surface re-pointed: `textures`' `pub mod vk` wrapper
   retired; `CompositeAlphaFlagsKHR` joins the top-level named re-export; the
   capture witness's 19 lines/21 occurrences re-pointed (assertions
   byte-identical — the same registry bits); the two comment truth-ups
   (color_contract :41, scene_replacement :43).
6. The dep-census pins: **4/4/0/43/52** (the empirically-measured actuals, the
   #264 audit's scratch-archive run confirmed on this tree; cfg-if and
   windows-link tracked) — the same commit as the removal.
7. The renderer suite pin 456→437 (abi.rs's 19 in-file parity tests die with
   the module; MEASURED) — the workflow's both sites + the selftest's shard-sum
   mirror (2180→2161) in the same commit.
8. **The dead_code collapse law executed**: `ffi/mod.rs`'s module-level
   inert-phase allow REMOVED; the unconsumed fraction it masked RETIRED with it
   (the battery-only constants + api_version_variant + ~225 unconsumed identity
   methods across the handle transcriptions — the raw-handle seam machinery
   whose consumers all collapsed at the residue sweep); the 8 identity methods
   whose remaining consumers are the in-file test batteries are `#[cfg(test)]`-
   gated (the lib target stays warning-clean in both passes); the
   `Entry.library` lifetime-guard field keeps its own ITEM-level exception
   (the L2b contract — load-bearing, never read); `vulkan.rs`'s
   `#![allow(unsafe_code)]` RETAINS (the hand-rolled chain's scoped exception).
9. This record.

## The E-5 completion record (2026-12-14 — the arc closed at 57fc375)

**THE ASH-REMOVAL ARC IS COMPLETE.** PR #266 (the final removal) merged
2026-12-14T02:03:32Z as `57fc375` — the DE-4 physical sign-off received, the
independent review APPROVE, CI 21/21 at the qualified head `ef58ea5c` (the
SHA-pinned tree the rig evidence compared; never rebased).

- **The removal's outcome**: ash + libloading + windows-link out of the lock;
  the dep-census at the measured **4/4/0/43/52** (verified green on merged
  main); the renderer suite at the measured **437/0/0**; the 2299-line
  transcription-vs-ash parity battery retired with its declaration; the
  dead_code collapse law executed (the unconsumed identity-method fraction
  retired; the 8 test-consumed methods cfg(test)-gated; the Entry.library
  lifetime-guard's item-level exception retained; vulkan.rs's scoped
  unsafe_code allow retained).
- **The DE-4 qualification**: the owner's physical rig session (RTX 5070 Ti,
  the paired protocol — reference `45d01f24` vs candidate `ef58ea5c`, the only
  inter-tree delta the removal itself); the six protocol rulings recorded
  verbatim in the arc's dossier addendum
  (`~/.local/state/opencode/wave-e5-evidence/final-removal-prep.md` — the
  allocation gates' exact equality w/ the two informational fields, the
  validation-on routes, the composed three-frame proof via the external CLI
  harness, the de4-protocol lane's W7 reconciliation, the VK_IMPLICIT_LAYER_PATH
  override, the no-rebefore-evidence rule). **The de4-qualification archive's
  SHA-256:
  0CCC4F261D3CADC51F7F566924DA539D5F077ABAE51DF4C13FE30508EF1BC7D1.**
- **Open for the owner's disposition**: the #266 review's 3 LOW doc-truth
  findings (reported, not folded — the qualified tree governs); the
  post-qualification cleanup ledger (81 empty impls + stale comments)
  deferred to the owner's call.

## The E-6 completion record (2026-12-18 — the arc closed at `40c77918`)

**Status: COMPLETE.** PR #291 merged at `40c77918` as the 98th landing, officially deleting naga from the build graph, dev graph, and Cargo.lock. The owner’s signed physical pixel-identity verdict authorized the merge. Current main is now PR #359 at `5e58d811`; `bash scripts/dep-census.sh` re-measured **4/4/0/12/18** there on 2026-12-28.

### Arc and qualification

- **E6-0 (#280):** the four legacy GLSL scene/overlay pairs moved to WGSL; the authored corpus became 100% WGSL.
- **E6-1 (#282):** the std-only `engine-wgslc` frontend landed for the measured corpus.
- **E6-2 (#284):** the WGSL memory-layout calculator landed, with the Uniform-class remediation and byte-identical layout pins.
- **E6-3 (#285):** the deterministic SPIR-V emitter landed with fixed ID allocation and instruction order.
- **E6-4 (#290, `f30aeea0`):** the emitter was byte-identical to the pinned naga 29.0.4 output for the whole measured corpus; the build switched to `engine_wgslc::emit` and the recorded-digest oracle became the permanent contract.
- **E6-5 (#291, `40c77918`):** naga and its 32-name oracle chain left build, dev, and lock graphs. The census moved from 4/4/0/12/50 to **4/4/0/12/18**.

The physical gate used four frozen, porcelain-clean trees: reference `8f4cb3d944a6cd26a7c97f102a08a02003b899e8`, candidate `5918a366e14d1af507c3683b963bd7d40484c097`, pre-port `eda8bb1d8a20a09feffdaef62ea62b9e20f1a2fa`, and post-port `9df501ac106d3174d234c812301b6f5ce1957701`. On the owner’s RTX 5070 Ti (driver 621.47, Vulkan 1.4.357), L-A through L-D passed: all 20 module digests matched, capture digests were equal, behavior/rain/ripple digests and the Vulkan allocation census matched, and validation was 0/0 on every leg. Lavapipe was not the arbiter.

> **E65 PIXEL-IDENTITY VERDICT: PASS** — reference `8f4cb3d9` vs candidate `5918a366`; L-A..L-D green; all capture digests equal; validation 0/0 on every leg — signed off Willpatpost (owner), 2026-12-18T16:56:43-05:00.

The decision package’s outer SHA-256 is `5a9d9bfb5c37875d1a606ed11b1896e0cb1c13e2b79f5d245134a5a877343ade`; the executor’s inner evidence zip is preserved byte-for-byte at SHA-256 `daaa1298750014ce2f4a616922b9673b86895395ba6333ecaae4019cc5caf725`.

### Named residual and follow-on law

The unused legacy overlay vert/frag GLSL pair initially remained an explicit open coverage item because the rig session did not draw it. That item **closed on 2026-12-20**: the focused `legacy_overlay_draws` test passed on both physical adapters at main `5a89be96` (`rtx/legacy exit=0` and `amd/legacy exit=0`). Production text remains on the atlas; the signed E65 scope was not expanded.

New WGSL syntax in future renderer features needs compiler tests first. The corpus is the living spec, and every emitted-module digest pin moves only from a measured actual on a reviewed lane; a pin adjustment is never the fix for a divergence.

The authoritative public records are [RULINGS](RULINGS.md#2026-12-18--e65-the-owners-pixel-identity-verdict-signed-pass--pr-291-approved-naga-officially-deleted) and [DECISIONS](DECISIONS.md#e-6-completion--the-hand-rolled-wgsl-shader-compiler-naga-deleted-2026-12-18-the-arc-e60e65-merged-40c77918-the-98th-landing). The original pod-local evidence package is not present in the reset workspace; its custody and retrieval status is recorded in [EVIDENCE-RETENTION](EVIDENCE-RETENTION.md).
