# depelim-rulings — the owner ruling log for the dependency-elimination campaign

**Status:** RULING LOG (living), seeded at lane E-0 from the owner brief
`OWNER-BRIEF-2026-12-05-DEPELIM.md` (§0: "Where this brief marks a
recommendation, handing it down constitutes the owner's ruling unless the owner
strikes the row at hand-off"). Each entry records an owner decision — made,
pre-ruled by the brief's own hand-down clause, or explicitly pending — with
date and scope. Rulings made after this seed record here first and fold onto
the register rows in `depelim-campaign.md` as each docs vehicle lands. This
file is lead-maintained; remote sessions never edit it. Owner rulings arrive
as commits on main — pull before acting on a gated item.

Row IDs: DE-1.. (depelim ruling rows; the numbering is this campaign's own,
independent of the dec2 CD- series).

## 2026-12-05 — the campaign authority set (the brief itself, handed down at dispatch)

The brief is the authority of record for the whole campaign: the five targets
(`ash`, `rusqlite`, `sha2`, `bytemuck`, `font8x8`), the SDL3 family as the one
owner-carved runtime exception, the end state (local-only
`--no-default-features` at ZERO external registry crates), and the OUT-OF-SCOPE
line (SDL3, `naga` pending §10, any NEW dependency of any kind including dev-
and build-deps — "a new dependency is an owner decision, and this owner is
saying no"). Recorded here so the gates below cite one authority.

## 2026-12-06 — the seeded gate set (E-0's seed; every known gate, its state at campaign start)

| # | Gate | State at seed |
|---|---|---|
| DE-1 | E-2 design recommendation (bytemuck replacement shape) | **PRE-RULED by brief §6, handed down unless the owner strikes it at hand-off**: (1) hand-written `unsafe impl Pod/Zeroable` per type, each with its per-type SAFETY comment (all-fields-Pod, no padding, no invalid repr) — NOT an in-workspace proc-macro; (2) the traits + the `cast_slice`/`bytes_of` helpers live in **engine-animation** (the SkinnedVertex byte boundary is the owner-justified site; renderer already depends on animation; engine-core stays pure); (3) engine-animation inherits workspace `unsafe_code = "deny"` — one scoped, documented exception for exactly this module (the SHELL-15 precedent shape: crate-level comment naming the exception, item-level allows, nothing else uncovered). The E-2 lane still tables its design note as a confirm row before implementation; any divergence from this shape is stop-and-record |
| DE-2 | E-4 rusqlite shape (Shape A delete-the-provider vs Shape B hand-rolled FFI over a vendored amalgamation) | **SHAPE-GATED PENDING — the owner's alone.** Brief §8 records Shape B as RECOMMENDED (preserves every ratified product contract — the front-door presentation+SQLite contract, D-EE-10 §4 sqlite default-on — while ending the registry dependency; the SDL precedent's pinned, statically linked, reviewed-once C snapshot, a second pinned-C asterisk, NOT a registry dependency). A recommendation is not a ruling on this row: both shapes, with measured surface numbers, are tabled in the E-4 design note ([docs/depelim-e4-design.md](depelim-e4-design.md), landed 2026-12-06 at main `44b8367` by the relay lead — the §B.5 surface re-verified unmoved there); the ruling lands HERE before any implementation. If Shape B: the C-subset inventory (open_v2, prepare_v2, bind_*, step, column_*, finalize, exec, errmsg, extended_result_codes, busy_timeout, limit, backup_init/step/finish, close_v2) transcribed against a pinned public-domain SQLite release; the transaction contract (`BEGIN IMMEDIATE`, the typed ROLLBACK path, the WAL snapshot read) is the load-bearing invariant and its existing 5,236 measured test lines are the teeth |
| DE-3 | E-5.1 ash design doc | **REQUIRES owner ratification before any implementation.** The design doc (the FFI core — bootstrap via `vkGetInstanceProcAddr` with hand-rolled library loading, `LoadLibraryA`/`dlopen` raw externs, NO `libloading`; function-pointer tables; `repr(C)` struct transcription from the Khronos Vulkan registry, Apache-2.0, spec version cited per struct, ash's tables a cross-check only; the extension-loader shape; the Entry/Instance/Device lifetime wrappers; the module-by-module migration order; the coexistence strategy — `ash` leaves `Cargo.toml` only at the final landing; the sdl3 `ash`-feature re-point early) tables for ratification; no E-5.2..n lane dispatches before the ruling lands here. The measured foundation — the E-5.0 read-only inventory — landed 2026-12-06 ([docs/depelim-e5-inventory.md](depelim-e5-inventory.md); the surface re-verified UNMOVED at main `2482eea` through the E-1/E-2/E-3 landings: 2,416 lines/2,474 occurrences/21 files, 159 unique `vk::` symbols, 38 `ash::` code paths, the Entry/Instance/Device wrapper histograms, the bounded sdl3 re-point surface); the design doc consumes it. The design doc LANDED 2026-12-06 ([docs/depelim-e5-design.md](depelim-e5-design.md) — TABLED FOR RATIFICATION: the FFI core and bootstrap chain, the table derivation rule with fail-closed loading, the registry-as-source `repr(C)` transcription at the 1.3.281 pin, the loader/wrapper shapes over the measured 2/8/64+11 surface, the sdl3 re-point as the first landing with its two candidate call forms, the migration order, the raw-handle coexistence, the per-landing teeth + the DE-4 rig gate); the ruling is requested here |
| DE-4 | The final ash-removal landing's owner-rig gate | **NAMED, binding:** the capture-publication byte-equality proofs (the S1g machinery, plain + composed captures), GPU timestamps live, the Vulkan allocation census byte-identical, the CD-05 corner route re-run on the physical GPU. CI/lavapipe is correctness-only (the paired protocol); **no merge of the final landing before the rig session.** Explicitly NOT in scope anywhere in E-5: no Vulkan version bumps, no feature additions, no incidental improvements |
| DE-5 | Determinism + test-law posture for every lane | **Inherited standing law, restated by the brief §1/§3:** every landing byte-identical on every determinism surface; zero test weakening; count pins move only from measured actuals; no performance claims (CD-18 — any allocation-census effect measured and reported, never advertised); every landing RED-first teeth; the divergence law (any byte difference on any pinned surface is stop-and-record) |
| DE-6 | `naga` (brief §10 — build+dev dependency, outside the five) | **TABLED UNRULED — the owner's call, NO lane without a ruling.** The ladder's end-state sentence ("literally free of registry dependencies") would require it. The feasible mechanism, if ruled: commit the precompiled SPIR-V blobs (already byte-pinned by the existing layout-pin machinery) with a checksum gate, keep naga as a dev-only regeneration tool. Do not act unruled |

## 2026-12-06 — the E-0 baseline divergence, RECONCILED (record-truth outcome, disclosed for the owner; not a ruling)

The brief's §2 baseline table does not reproduce on the LINUX host at the base
of record `bb80fe0`: measured with the commands of record and the documented
extraction rule, the default shape is **30** external crates (brief: 31),
presentation-no-sqlite **22** (brief: 23), local-only **15** (brief: 15 —
matches), default incl. build-deps **62** (brief: 63), Cargo.lock unique
externals **81** (brief: 81 — matches). The divergence is RECONCILED, not
open: re-measured at the Windows targets, `x86_64-pc-windows-msvc` AND
`x86_64-pc-windows-gnu` resolve **exactly 31/23/15/63** — the brief's numbers
are the WINDOWS-host resolution (`windows-link` is the one target-gated
external the Windows graphs add; the owner's rig is Windows), while the census
gate pins the LINUX resolution because its CI step runs on the Linux leg
(`cargo tree` resolves for the host target). local-only and the lock census
are platform-independent and match on both hosts. Before the reconciliation
every alternative extraction rule was probed and ruled out (full-line
uniqueness, `--target all`, `-e all`, `--all-features`, `-e normal,dev`, the
workspace union — none reproduces the brief's row either); one further
platform variance is recorded (aarch64-apple-darwin local-only 16, sha2's
cpufeatures pulling libc there — no CI exposure: the census step is
Linux-only by design). Disposition per the brief's own re-measure law
("never inherit this brief's numbers unmeasured") and the tie-break law (pins
only from measured actuals): the census gate pins the MEASURED LINUX values,
the reconciliation is recorded — never silently repined, never reinterpreted.
The full probing record lives in `depelim-baseline.md` §A. The per-target
inventories carry the same class of delta (persist sha2 files: 8 measured vs
"~10"; bytemuck files: 13 measured vs "~30"; the ash 1,145 reconciles exactly
as the non-`passes/` 13-file line subset of the full 2,416-line/21-file
surface; the rusqlite surface reconciles exactly on nonblank lines; the
ash "~32 test refs" estimate vs 59 measured occurrences over 3 renderer
test files) — each recorded in the manifest with its measured value as the
scope of record. The owner may strike or correct any row here; nothing below
depends on the brief's unmeasured numbers.

## 2026-12-06 — the Phase 1 rulings (DE-2, DE-3, DE-6; the owner's, after the Phase 1 verification)

The Phase 1 report was verified first-hand before these rulings were taken:
merges #189–#195 confirmed against remote and API, the three eliminations
confirmed in the manifests and sources, the census gate green at
15/7/0/51/70 on the CI Linux leg, the named local-only ZERO re-measured on
the owner's Windows host, all four determinism pins exact, and the platform
reconciliation closed by direct measurement (the Windows and Linux-target
graphs differ by exactly `windows-link` ↔ `cfg-if` on the presentation-
carrying shapes, a clean +1/−1 cancel). The E-4/E-5/§10 register rows fold
in this same landing.

### DE-2 — RULED: Shape B, the vendored amalgamation + hand-rolled FFI, pinned at SQLite 3.54.1

Shape B (the brief §8 recommendation, now the ruling): the existing facade
and `sqlite/` modules keep their contracts; the rusqlite calls re-point at
an in-tree FFI over a pinned, statically linked, reviewed-once SQLite
amalgamation — the SDL precedent, a second pinned-C asterisk, NOT a
registry dependency.

- **The pinned release of record: SQLite 3.54.1** (released 2026-10-16,
  public domain, the current upstream release at ruling time). The lane's
  OPENING GATE, before the amalgamation lands: verify the applicability of
  the 2026 SQLite information-disclosure advisory (CVE-2026-50813 as
  recorded in the vulnerability databases) to 3.54.1 against the upstream
  record. If 3.54.1 is in the affected range, STOP-AND-RECORD with the
  affected-range evidence and table the pin choice back to the owner — the
  pin moves only by owner re-ruling, never by lane substitution. A newer
  upstream release alone does not move the pin.
- The C subset of record is the design note's list (open_v2, prepare_v2,
  bind_*, step, column_*, finalize, exec, errmsg, extended_result_codes,
  busy_timeout, limit, backup_init/step/finish, close_v2), transcribed
  against the pinned amalgamation.
- The load-bearing invariant, unchanged in force: the transaction
  contract — `BEGIN IMMEDIATE`, the typed ROLLBACK path, the WAL snapshot
  read — with the 5,236-line oracle as the teeth, byte-identical and
  unweakened.
- Gates at the lane: every persist SQLite battery green unregressed; the
  W5 paired-60Hz persistence harness re-run with the CD-18 budget
  unchanged or explained; the front-door contract tests unregressed; the
  census re-measured with the script's own commands of record (expected
  default 15→7, the measured sqlite tree of 8; presentation 7 and
  local-only 0 unmoved; build-deps and lock per the baseline §A.5
  survivor law — the lane's own measurements, never extrapolated).
- E-4 is dispatchable on this ruling; persist stays single-writer (no
  other persist lane may run concurrently).

### DE-3 — RULED: the E-5.1 design RATIFIED as tabled, with two pinned expectations

The design doc ([docs/depelim-e5-design.md](depelim-e5-design.md)) is
ratified as tabled — §1–§10 in full: the FFI core and bootstrap chain
(§2), the table derivation rule with fail-closed loading (§3), the
registry-as-source `repr(C)` transcription at the 1.3.281 pin (§4), the
loader/wrapper shapes (§5–§6), the sdl3 re-point as the first landing
(§7), the migration order and raw-handle coexistence (§8–§9), and the
per-landing teeth with the DE-4 rig gate (§10). Two expectations are
PINNED INTO the ruling (additions to the design, not amendments of it):

1. The wrapper Drop/destroy-semantics verification (design §6) is a
   NAMED GATE ARTIFACT of the first FFI landing (the design's L2): a
   written expectation in the lane's teeth list with its evidence,
   never an intent — the wrapper's destroy behavior is verified against
   ash's at that landing and the record shows it.
2. The §7 sdl3 re-point call form is DELEGATED to the lane: pick the
   smaller measured surface of the two candidate forms — (a) sdl3's
   non-`ash` raw-handle API, (b) the direct
   `sdl3::sys::vulkan::SDL_Vulkan_CreateSurface` extern (the
   `loader_stack.rs:473` precedent) — and record the choice with its
   rationale in the lane record. Either form satisfies this ruling.

The scope law rides unchanged: no Vulkan version bumps (the 1.1 request
stays), no feature additions, no incidental improvements; SPIR-V pins
untouched (naga unchanged). E-5.2 — the design's L1, the sdl3 re-point —
is dispatchable on this ruling; every later landing follows the design's
migration order (§8); the final ash-removal landing carries DE-4
unchanged (no merge before the owner's rig session; CI/lavapipe is
correctness-only, the paired protocol).

### DE-6 — RULED (disposition): DEFERRED, explicitly

No naga lane, no preparation, no partial steps. The ladder's literal
"free of registry dependencies" end-state sentence is not pursued at this
time: the campaign's delivered end state is the local-only product-shape
ZERO (achieved at E-2, census-pinned), with naga a build/dev-only
asterisk outside the product surface. The precompiled-blob mechanism
recorded in the seed row (commit the byte-pinned SPIR-V blobs with a
checksum gate, keep naga as a dev-only regeneration tool) remains the
feasible shape if a future owner ruling reopens it; reopening is the
owner's alone.

## 2026-12-07 — DE-6 REOPENED AND RULED: the full hand-rolled WGSL shader compiler

The owner reopened DE-6 (the reopen right reserved above) and ruled the
destination: **full replacement — naga leaves the build graph, the dev
graph, and the lock entirely.** The precompiled-blob interim is NOT taken
(throwaway against the ruled destination). The ruled shape:

- **WGSL-only.** The arc's first step migrates the four legacy GLSL shaders
  (the scene/overlay variant pairs) to WGSL; the compiler implements ONE
  frontend. (39 of 43 authored shader files are WGSL today; every SPIR-V
  pin moves in this arc regardless, so the migration adds no pin churn
  beyond the arc's own.)
- **Sequencing (hard):** the arc begins only after E-5 completes and the
  DE-4 rig gate closes — E-5's verification law is "SPIR-V pins untouched
  (naga unchanged)"; this arc moves every SPIR-V pin of record. One writer
  on the pin field.
- **The landing gate:** an owner-rig pixel-identity session across the
  corner routes on the physical GPU (the DE-4 shape) — "valid SPIR-V" is
  not "renders identically"; the driver is the only oracle for that. No
  merge before the rig session.
- **Pins and census:** every SPIR-V digest pin and spv-in round-trip test
  moves with measured rationale; the census drops the naga tree (build
  graph and lock, including the gated petgraph/crunchy resolutions);
  local-only stays ZERO; the pinned-compiler law ("naga unchanged")
  becomes unnecessary — there is no compiler left to pin.
- **Charter:** `docs/engineering-excellence/FUTURE-DEPS-AT-SCALE.md`
  section 4 (the full lane brief is written at dispatch time, not now —
  the lightweight-source law; register row E-6).

The same 2026-12-07 session ruled the scripting stack (the hand-rolled
WASM interpreter; rhai and wasmi never enter — wasmi sanctioned only as the
interpreter arc's temporary dev-only differential-fuzz oracle, deleted
before landing). That ruling's record of record is
`docs/engineering-excellence/FUTURE-DEPS-AT-SCALE.md` (it amends
`FUTURE-SCRIPTING-AND-DEPS.md`, the D-EE-13 ladder); it is noted here
because the two rulings together fix the dependency end state the campaign
is building toward: the SDL3 carve as the sole remaining registry surface.
