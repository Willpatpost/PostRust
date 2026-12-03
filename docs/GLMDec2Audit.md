# GLMDec2Audit — the December 2026 deep-analysis record

**Status:** SOLIDIFIED RECORD. Produced 2026-12-02 at tree `5c9d9d9` (merge of PR #140,
`ee/wf1-frontdoor-vcruntime`), working tree clean, `origin/main` in sync. Named per owner
directive. This file and `GLMForwardPlanDec2.md` are the **only writes** of the session
that produced them; the session was otherwise strictly read-only because a concurrent
agent session owned the checkout. Nothing was built, tested, formatted, or linted — see
§16 for the exact boundaries that imposes on every claim below.

**What this is:** the consolidated record of a full-repository deep analysis:

- six parallel per-crate source analyses (engine-core split into its spine and gameplay
  halves; engine-persist; engine-renderer; engine-shell + engine-animation; engine-slice),
  each reading essentially the entire source of its crate with `file:line` anchors;
- a cross-cutting layer over git history, campaign registers, decision documents, CI
  mechanics, strategy docs, experiments, and the alpha packaging records;
- a lead-level re-verification pass in which **every claim that appears as a defect in
  §12 was personally re-checked against the tree** before being recorded here.

It is the factual base that `GLMForwardPlanDec2.md` (the cleanup + forward plan) is
built on.

**Verification tiers used in this document:**

- **[V]** — re-verified directly by the analysis lead in this session (read the exact
  lines, re-derived the arithmetic, or re-ran the read-only scan).
- **[A]** — read and anchored by a per-crate analysis pass; cross-checked by the lead
  where load-bearing (all §12 defect claims are [V]; most mechanism claims are [A] with
  anchors).
- **[R]** — record claim: taken from the repo's own documentation/registers/campaign
  records (docs are load-bearing in this project, but these were not re-derived here;
  measurement claims in particular were never re-run — §16).

---

## 1. Executive summary

PostRust is a deterministic game-development engine and editor in six Rust crates,
~300k lines of source plus in-tree test batteries, built on two owner-ratified pillars:
**determinism as the product** (byte-identical fingerprints and save bytes across
platforms; replay/time-travel debugging as a shipping feature) and **dependency
minimization** (engine-core carries zero external dependencies, hand-rolling its own
SHA-256 and collision core; the whole engine carries six direct dependencies).

The analysis read essentially the entire source tree at depth. The headline results:

1. **The central engineering claim survives adversarial reading.** The one-directional
   crate layering holds with no reimplementation found anywhere; the determinism
   disciplines are enforced *by construction* (canonicalization, superset arguments,
   restoration-as-reconstruction, shared gates), not merely by testing; the doc culture
   — "a doc that lies is a defect" — holds with a defect density of **five documentation-
   precision items across ~300k lines**, zero of them on any wire, fingerprint, or
   deterministic path (§12).
2. **The measurement culture is real.** Zero-allocation laws are enforced by a counting
   `#[global_allocator]` (which also counts `realloc`), not asserted; CI enforces
   exact-count test pins with centralized expectation variables, and a cargo-free
   selftest pins the gate itself; performance landings carry medians/p99 from named
   workloads or did not happen.
3. **The genuine exposure is structural, not correctness:** monolith files
   (`crossing.rs` 7,336 lines, `player.rs` 5,945, `vulkan/frame.rs` 4,557, …), a
   handful of unratified policy behaviors already operating on destructive persistence
   paths, two documented-but-unenforced footguns (`WIRE_MAXIMUM = u64::MAX`, the
   `RandomState` scratch key), and a renderer clippy gap (the workspace
   `undocumented_unsafe_blocks` lint does not reach the one crate holding ~401 unsafe
   blocks). All are enumerated with anchors in §13.
4. **The project's position:** 1,778 commits since 2026-10-16 across three eras
   (October bootstrap, November stage work, the agent-campaign era from Nov 23 — 1,288
   commits in nine days); the nov29audit engagement closed 109/109 findings; the
   M3→M4→M5 editor milestone chain landed Dec 1 (PRs #125–#140); the product sits
   exactly at the **alpha-distribution gate** (owner walkthrough remaining; distribution
   itself a §4 hard stop).
5. **Capability vs. the incumbent engines** (§17): PostRust already holds four axes none
   of Godot/Unity/Creation/Unreal structurally offer (cross-platform deterministic
   replay, measured flat-cost simulation, a 12.2 MB self-contained portable exe,
   crash-verified project durability), and lacks the triad that makes an "engine"
   credible to outside users: scripting, skinned characters, physics — plus asset
   pipeline, UI toolkit, networking, and platform breadth. That inventory is the input
   to the forward plan.

---

## 2. Method and evidence basis

**Per-crate passes** (all read-only; full-file reads, targeted greps, read-only shell
inspection; each delivered an architecture map, mechanism traces, invariant→battery
mappings, determinism/allocation discipline, defects with anchors, and an honest
not-verified section):

| Crate | Coverage |
|---|---|
| engine-core (spine half) | `spine.rs` (16,539 lines, end-to-end), `npc_world_save.rs` (3,308), `event.rs`, `clock.rs`, `timing.rs`, `fingerprint.rs`, `diag.rs`, `sha256.rs`, `wire.rs`, `world_config.rs`, `cell_grid.rs`, `lod.rs`, `lib.rs` |
| engine-core (gameplay half) | `player.rs`, `collision.rs`, `combat.rs`, `weapons.rs`, `adversary.rs`, `interaction.rs`, the six-module NPC stack (`npc_perception/memory/schedule/behavior/execution/locomotion`), `particle.rs`, `weather.rs`, `ripple.rs`, `audio_mix/synth/triggers.rs` |
| engine-persist | all 75 files under `src/` (journal, medium, chain_walk, local/*, sqlite/*, pipeline, reclaim stack, recovery, rotation, residency, migrate, encounter, composite/dark surface) + `tests/` inventory |
| engine-renderer | all public/private modules incl. `vulkan/*`, `passes/*`, shaders + `build.rs` composition, `config.rs`, unsafe census |
| engine-shell + engine-animation | every src file + integration batteries (`audio`, `input_dispatch`, `lifecycle`, `soak`, `window_state`; `tests/common/host_alloc.rs`) |
| engine-slice | all 73 src files (78,808 lines) + all 81 test binaries (73,172 lines, 746 `#[test]`, 87 `#[ignore]`) + `build.rs` + CI manifest |

**Cross-cutting layer** (lead): git log/branch/tag archaeology; `docs/nov29audit.md` +
register (branch `origin/docs/nov29audit`); `docs/engineering-excellence/` (README,
DECISIONS D-EE-01..13, FUTURE-SCRIPTING-AND-DEPS, FUTURE-APP, ALPHA-PORTABLE,
NEXT-STEPS, IDEA-BOARD, DIRECTIVE charter structure, WORKLOG-SOL, RIG-SESSION
2026-11-30/12-01, DECISION-M4); `docs/EDITOR-ROADMAP.md`; `docs/ENGINE-REVIEW-2026-11-29.md`;
`docs/PLAYER-INPUT.md`; `.github/workflows/engine-ci.yml` (pin mechanics, shard legs)
+ `macos-molvk-research.yml`; `scripts/ci-count-gate-selftest.sh`, `scripts/ci-docs-gate.sh`;
`experiments/sim-lod-local` + `e5-lab-local` (Python harnesses + results);
`sample/` (crate-mesh.glb, FIRST-RUN.txt, generator, README); `.cargo/config.toml` +
`build/msvc-sdl3-crt.cmake`; Cargo.lock (91 packages).

**Lead re-verification pass [V]:** every §12 defect claim; `crossing.rs` production-half
zero-unwrap scan; the three libm sin/cos sites; the `cell_grid`→`player` constant
inversion; `WIRE_MAXIMUM`; player's documented NaN-`d` class; the renderer
attach/retirement landing; the pipeline `expect` census (refined 3→4); `corner_content.rs`
absence (repo-wide, 0 hits); git state stability (HEAD `5c9d9d9`, clean, throughout).

---

## 3. Project identity, history, and current position

### 3.1 Identity

- Deterministic game-development engine + editor; the app IS the editor (the
  Godot-Project-Manager / Unity-Hub class of product, per FUTURE-APP / D-EE-13) [R].
- Toolchain: Rust 1.99.1 pinned, MSRV 1.91 [R]. CI: GitHub Actions, five pin-carrying
  jobs (§11.5).
- Windows-first (MSVC; SDL static via vendored CMake with the CRT toolchain fix at
  `build/msvc-sdl3-crt.cmake` + `.cargo/config.toml`); Linux CI on lavapipe (software
  Vulkan); macOS exists as a research workflow (`macos-molvk-research.yml`), not a port.

### 3.2 The three eras (git timeline [V])

| Era | Dates | Commits | Character |
|---|---|---|---|
| Bootstrap | Oct 16 – Oct 31 | ~245 | spine prototype, player/combat demos, Python harness validation of the persistence design (`experiments/`, under review requirements R1–R7) |
| Stage work | Nov 1 – Nov 22 | ~245 | renderer stages (S3/S4/S5/S6), persistence eras (PP-B1..B5), soak/scenario work, the Nov 29 engine review's eight findings |
| Agent campaigns | Nov 23 – Dec 1 | 1,288 (peak 215/day on Nov 30) | orchestrator-relay lanes (`ee/*` branches, ~46 preserved), the project-review campaign (38/38 closed + audited at `aad7bf3`), nov29audit (109/109 closed at `ae6c6bf`, 2026-12-01 01:58Z), the M3/M4/M5 chain |

Tag `pre-excellence-5b93167` marks the pre-campaign baseline. Authors: the owner
("William Poston" / "Willpatpost") plus lane identities. [V]

### 3.3 Campaign records [R]

- **nov29audit** (branch `origin/docs/nov29audit`): 109 findings — 12 P2 / 33 P3 /
  64 P4, **no P1** — all landed and verified; includes an "explicitly checked and found
  sound" negative-results section and owner evening-ratification records.
- **Project-review campaign**: 38/38 findings closed + audited through `aad7bf3`
  (recursive audit chain AUDIT-1..11, all ACCEPT or ACCEPT-WITH-NOTES; P5 wave
  CI-verified, run 46297191422, five jobs green).
- **Owner rig sessions** (2026-11-30, 2026-12-01, RTX 5070 Ti + Windows, release
  builds): closed IDEA-BOARD §1 device bars — e.g. row 17 X2 git-worktree witness
  (`build_provenance` 10/10 GREEN, 0.67 s), row 14 S4 offscreen smoke + Windows count
  (`history_retention` 9/9 GREEN; Windows count 9/0/0 = the CI pin), row 12 P4 capture
  latency. Environment fact: the rig's NVIDIA Win32 driver does not implement
  `VK_EXT_headless_surface` — offscreen is lavapipe/CI-only; the rig route is
  `SDL_VIDEODRIVER=windows`. Owner ruling on the decision brief: "I agree with all of
  your recommendations."
- **`docs/ENGINE-REVIEW-2026-11-29.md`**: the pre-campaign review's eight issues
  (backup/restore — including the P1 restore-can-overwrite-its-own-database on
  case-insensitive volumes, fixed by exclusive-create claims on both destinations —
  player presentation, Vulkan frame handling); these seeded the campaign work.

### 3.4 Current position [V]

- HEAD `5c9d9d9` = merge of PR #140 (`ee/wf1-frontdoor-vcruntime` — `vcruntime140.dll`
  joins the alpha copy list). The M-chain: M3 (inspector/outliner/undo) → M4 (play
  mode, journal-as-undo, the replay fixture — the first shareable deterministic bug
  report) → M5 (assets-as-files, glTF static import, portable alpha, sample project),
  landed Dec 1 via PRs #125–#140.
- **The alpha**: a self-contained 4-file portable directory (12.2 MB exe + README +
  `crate-mesh.glb` + `vcruntime140.dll`); SDL static, SQLite bundled, shaders embedded,
  Vulkan loader system-provided; verified on the pod. Projects are **location-bound**
  (journal root binds the absolute creation path; a relocated copy refuses ordinary
  recovery — owner-ruled design consequence, ALPHA-PORTABLE). Distribution is a §4
  hard stop; the owner's clean-machine walkthrough is the remaining exit.
- Remaining owner items per the control plane: rig/device verification rows,
  `docs/nov29audit` branch ratification rows, and the alpha walkthrough.

---

## 4. Architecture map

### 4.1 Crate layering (one-directional, verified [A])

```
engine-core          0 external deps. The simulation spine (scheduler/lanes/watermarks/
                     suspension/compaction/retention/fingerprints/save), gameplay
                     mechanics, hand-rolled SHA-256 + collision + spatial grid.
    ↑
engine-animation     bytemuck only. Pure deterministic pose core (sin_cos_turn
                     polynomial, skeleton/skinning/sampling, R8 admission tier).
    ↑
engine-persist       sha2 (+rusqlite under the `sqlite` feature). T1 journal → T2
                     medium (local | SQLite over one shared walk core) → T3 commit
                     pipeline; reclamation V1/V2, rotation, residency, migration.
    ↑
engine-renderer      ash 0.38, sdl3 =0.20.0, font8x8, bytemuck; naga =29.0.4 (build).
                     Vulkan; typed scene admission, Copy submission bundles, layout
                     pins; ~401 executable unsafe blocks, all in the vulkan subtree.
    ↑
engine-shell         sdl3 =0.20.0 (vendored 3.4.18 static). Window/input/audio platform
                     shell; the counting allocator lives in its test commons.
    ↑
engine-slice         Composition crate (the only place composition happens): CLI,
                     editor app (hub/viewport/inspector/outliner/edit/play/journal/
                     gltf/sample), the crossing/recovery spine, backup, soaks; 81 test
                     binaries. rusqlite only as dev-dependency.
```

Whole-engine direct dependencies: six (the ratified count; `naga` is build-only).
Cargo.lock: 91 packages total [V].

### 4.2 File-scale inventory (the maintainability register; line counts as measured [A])

| File | Lines | Notes |
|---|---|---|
| engine-core `spine.rs` | 16,539 | production 1–7524; `mod tests` 7525+ (~90 batteries) |
| engine-slice `crossing.rs` | 7,336 | production 1–4677 (zero unwraps [V]); six concerns + six co-located test modules |
| engine-core `player.rs` | 5,945 | five change reasons; ~3,600 lines of co-located tests |
| engine-renderer `vulkan/frame.rs` | 4,557 | internally well-phased (named Phase 1–9) |
| engine-slice `app/hub.rs` | 4,880 | cohesive (the run loop) |
| engine-renderer `scene_description.rs` | 4,467 | typed admission layer + R4 generalization |
| engine-slice `persist_demo.rs` | 4,085 | |
| engine-renderer `submission.rs` | 3,984 | Copy borrow bundles, admission, cadences |
| engine-slice `app/gltf.rs` | 3,790 | JSON DOM + number reader + glTF subset in one file |
| engine-core `combat.rs` / `npc_memory.rs` / `npc_locomotion.rs` / `npc_perception.rs` / `adversary.rs` | 3,256 / 2,993 / 2,616 / 1,665 / 2,608 | |
| engine-shell `audio.rs` | 2,448 | two surfaces (legacy cues + device mixer) |
| engine-animation `lib.rs` / `asset.rs` | 2,672 / 2,106 | source ≈ 1–1577 / 1–1000, batteries after |
| engine-persist `journal.rs` / `pipeline.rs` | 242 KB / 270 KB | cores 1–4027 / 1–3330 |
| engine-slice `main.rs` | 2,690 | typed CLI parse + dispatch |

### 4.3 The layering law under adversarial reading [A]

- **No reimplementation found in the composition crate**: engine-slice composes the
  accepted mechanisms verbatim (module docs state it; batteries pin it). The two
  hand-rolls that exist (SHA-256 via engine-persist's `sha2` usage on the persist side
  and engine-core's own crate-private `sha256.rs`; the glTF/JSON subset reader) are
  deliberate zero-dependency positions documented in place.
- **Gameplay is spine-free except `adversary.rs`**, which is *the* deliberate
  composition seam for adversaries (spine-installable `World`). The NPC stack is fully
  decoupled in implementation — the game layer owns per-NPC state and re-arms via
  `ctx.schedule_at`.
- **One inversion to know before any refactor [V]**: `cell_grid.rs:35-37` imports the
  grid constants (`GRID_CELL_LIMIT`, `GRID_CELL_SIZE`, …) *from* `player.rs` — the
  CORE-09 dedup left the constants behind. Any player.rs split must carry the constants
  with the grid family or the dependency inverts.
- engine-renderer re-points 19 pure-core animation items at `engine-animation`
  (E-S3 stability contract); GPU packing stays renderer-side [A].

---

## 5. engine-core — the simulation core

### 5.1 `spine.rs` — the scheduler [A]

**Identity and priority.** Identities are densely allocated `seq ∈ [0, next_seq)`;
`Pending` orders by `(due, seq)` (spine.rs:1446) so same-due work executes in schedule
order. Two lanes (`Field::Near`/`Far`) are `Plain` (std `BinaryHeap`) until the first
class-keyed call, then `Keyed` (`IndexedLaneHeap`, buffer + positions map maintained
through every sift); adoption is lazy and wire-invisible; the keyed lane is pinned
against the std-heap oracle by seeded op sequences **including seeded-mutant tests that
prove the oracle catches regressions**.

**Admission (T08).** `validate_admission` (3104) checks pre-mutation, in fixed order:
dense frontier, the D cap (raw dependency-list length), the F cap
(`over_cap_prerequisite`). Refused specs mint no identity and move no counter;
follow-ups inside a handler face the per-execution K cap via `ExecCtx::admit`,
counted-cropped, never silent. Over-cap declarers never exist ⇒ dependency cycles are
**structurally impossible** (pinned at spine.rs:10216).

**The tick.** `run_tick` (4817) advances the clock (saturating) then runs four drain
phases: near-guaranteed, far-guaranteed, near-extra, far-extra — the documented
"three-phase policy" where phase 3 (redistribution) is near-first, implemented as two
drains. Parked events don't consume execution budget; each park and each waiter-release
attempt costs one housekeeping unit, bounded per phase by `housekeeping_cap = cap +
cap/2` — whole-tick ceiling `4.5·budget + 4F` (arithmetic re-derived and confirmed [A];
the 1.5× multiple is an explicitly marked `[ASSUMPTION]` resting on the measured
healthy ratio of 1.00).

**Causality.** Due events with unmet dependencies park; waiters register on each unique
unmet dependency; `try_unblock` is O(1); execution → synchronous waiter release is
atomic (`execute_now`, all-or-nothing, may overshoot the allowance with the loop bound
gating the next iteration). Executed membership is a complement (`unfinished` BTreeSet);
`execute_now` removes from `unfinished` *before* the handler so follow-ups can depend
on the currently-executing event.

**Watermarks.** `max_executed_due` O(1) from an incrementally maintained index;
`min_pending_due` O(log n) over lane peeks + blocked/held indexes (never a map scan);
`processed_through = min(max_executed_due, min_pending_due − 1)` — a live progress
measure that may retreat on late arrivals and can never advance past held overdue work
(pinned by batteries).

**Suspension/staging (SIM-04).** `collect_matching` read-only; staged exact-ID ops
validate *every* id and membership before moving any; moves are keyed lookups (cost
proportional to affected ids, never lane rebuilds); `reclassify_queue` moves obligations
between lanes; `schedule_held` re-admits held work through the same admission
validation. Conservation extends to held: `scheduled == executed + queued + blocked +
held` (enforced at restore).

**Class-locality index (CA-08).** `ClassIndex` maps `EventClass → {near, far, blocked,
held}` keyed sets, maintained at every mutation site or rebuilt in one pass by
`materialize_class_index`; cold spines answer class queries through the scan form once;
bit-identity with the predicate forms is pinned; wire-invisible by design.

**Compaction & retention.** `compact(retain)` enforces window refusals then the
consumer-frontier gate (an armed-but-empty registry holds everything — fail-closed
`min(∅)`). `compact_window` chains a running SHA-256 over each discarded record's fixed
31-byte canonical wire form; the cut is a **logical head bump** (dead prefix stays
physically present until `head >= live`; amortized drain bounds total moves by total
discards; worst residency 2× live); only the live tail serializes, so a dead-prefixed
spine and its restored tight image encode identical bytes (pinned). Retention fires on
a hysteresis (`retain + chunk`), clamped for the frontier class; the frontier never
rides the wire — consumers re-register from their own durable state after restore; the
deferred `(ordinal, digest)` ack strengthening is *recorded, not implemented*, with its
reasoning inline (an honest trust-boundary statement).

**Fingerprints.** Seven versioned FNV-1a domains (`engine-core/spine/2`, `state/2`,
`spine-lanes/1`, `state-lanes/1`, `spine-held/1`, `spine-compacted/1`,
`state-compacted/1`), all canonicalized before hashing (heap iteration order never
reaches a fingerprint); Stage-0 domains deliberately exclude lanes/held so historical
baselines stay byte-identical; full-history APIs panic loudly on compacted spines with
`try_*` mirrors returning `None`.

**Save/restore.** Fail-closed typed `SaveError`s at every gate: domain/version;
budget/near-reserve coherence; per-section count-vs-remaining stride gates using exact
wire minima (`ENTRY_MIN_BYTES = 38`, `RECORD_BYTES = 31`, `DEP_BYTES = 8` — re-derived
and confirmed [A]); identity uniqueness + frontiers; dense allocation
(`scheduled == next_seq`); structural + stated conservation; ledger/late-count
reconciliation; compacted-form gates; derived-state reconstruction **through live code
paths** (blocked obligations re-park so `remaining_deps` re-derives identically;
queues pushed in canonical order so heap layout is invisible). Notable deliberate
choice: the `declared_fan_in` rebuild does *not* enforce caps on restore (pre-cap legacy
saves restore and release once, bounded by the saved graph) — the F cap is an admission
invariant, not a restore invariant (documented, pinned).

### 5.2 `npc_world_save.rs` [A]

v1 is the frozen fixed interpretation (count must equal `NPC_COUNT` exactly; golden
byte stream authored independently in-test at the frozen formula `8·5 + 1 + 8 +
1000·50 + 8`). v2 carries `WorldConfig` on the wire with region-major blocks and the
**structural dormant shape** (a dormant block carries only record columns — 35 wire
bytes/identity vs 61 active); five decode-admission gates before every reservation
(aggregate identity budget; whole-input minimum-size proof; per-block budgets;
per-column stride ledgers; total reserve with 64-byte allocation granularity); global
uniqueness via a **bounded k-way merge** over per-block ascending tables (no per-ID
BTreeSet; merge-step allocation-free). `validate` and `restore` consult the ONE shared
position predicate (`position_admitted`) so a section that validates is exactly a
section whose encoding restores (F06). R15: validation-only worlds whose acceptance is
exactly the section codec's, so the authenticated rotation anchor cannot be handed a
weaker substitute.

### 5.3 Gameplay modules [A]

- **`player.rs`** — config-validated pitch limit (M3 fix: at exactly vertical,
  `cos(pitch)` collapses and the frame flips — the config seam refuses the degenerate
  limit); E9 presentation interpolation (first-person uses freshest yaw/pitch + pending
  look; third-person the interpolated state); `segment_aabb_t` exact-arithmetic guards
  (CORE-01: ±inf direction out-of-slab → miss; `d == 0` parallel; **NaN `d` deliberately
  falls through, ignoring the axis — the documented NaN-endpoint class [V]**);
  `CollisionWorld` with `bounds_refused` fail-closed (CORE-07); broad phase over the
  shared two-level grid with `RefCell` scratch (warm-zero-alloc); fixed-axis-order
  Y/X/Z sweeps with `try_step_up` probes; `PlayerDriver` u128 ns accumulator with
  no-discard accounting and FNV trace fingerprints.
- **`collision.rs`** — `RotatedCollider` (yaw-rotated vertical prism) with private
  geometry fields (F05 whole-value replacements), exact 2D SAT over 4 axes, cached
  `cos_yaw`/`sin_yaw` at construction (a libm site — §13.7), margin-projected pretest
  with a no-false-negatives battery.
- **`combat.rs`** — payload namespace `0xC0AB` with a documented tag table;
  `resolve_attack_over` with wall-wins-distance-ties; `CombatIndex` broad phase with
  equivalence batteries vs the linear path; invalid `Combatant` hit boxes are skipped,
  not poisoned (documented contrast with the static grid's fail-closed admission).
- **`weapons.rs`** — `FireRefusal` taxonomy, fail-early validation order (deadlines
  untouched), unnormalized fan construction (add/mul/div/sqrt only), canonical
  per-weapon cooldowns that switching never resets.
- **`adversary.rs`** — six-state machine where **cadence IS the activity level** (an
  idle adversary holds exactly one queued wake-up, zero per-frame work); spine-coupled
  by design; `fingerprint` folds state + last hit resolution with `to_bits`;
  `fresh_adversary` shared verbatim by new/reset (restoration *is* reconstruction).
  `circuit_waypoint` uses `angle.cos()/sin()` at construction (a libm site — §13.7).
- **`interaction.rs`** — pure facing/reach query; linear scan as a documented
  disposition ("P2 B06 — stay linear, with evidence"); ties to lowest id.
- **NPC stack** — perception: squared f32 distances, no sqrt, tiered budget table,
  `CensusIndex` with the superset argument for bit-identity; memory: exactly-once
  ledger with the **ONE retention order** (canonical event-key order maintained
  identically by both materialization paths; front-eviction where a newly captured
  smallest key that doesn't fit evicts *itself*); schedule: all-u64 checked arithmetic
  (unrepresentable next occurrence is `None`, never wraparound); behavior: due
  commitment short-circuits everything (schedule authority), ties draw once from the
  NPC's own SplitMix64 stream, `WitnessMatcher` gates and binds in one mechanism,
  `PINNED_DIGEST` golden; execution: payload codecs with the typed refusal where arg ≥
  2²⁴ ("a truncated EVENT IDENTITY would silently address another NPC's commitment"),
  honest re-arms anchored at the actual execution tick (a late wake skips missed
  occurrences, never bursts); locomotion: per-leg geometry precomputed at authoring
  (the module's only sqrt), `advance_batch` allocates nothing, blocked ticks revert the
  (leg, leg_distance) **pair**, u16-turn facing blend, stride-phase wrap as one floor +
  one subtraction with an inline termination proof.
- **`particle.rs` / `weather.rs` / `ripple.rs`** — fixed-array pools with stable
  compaction (zero per-tick allocation); pinned integration orders; IA-03
  finite-survivor guarantee (nonfinite integrated state is a death that tick, with a
  candid derivation of why no admission margin restores the exact-arithmetic inference
  in f32); weather's three-volume separation (observed box and overhead band follow the
  eye; the kill plane is the policy's world constant); ripple pool bound authored from
  a **measured** kill-death rate (1.475/s × 2.5 s ≈ 3.7 live rings, 8.5× headroom).
- **audio trio** — `audio_mix.rs`: 65-entry equal-power `PAN_GAINS` table frozen
  offline as literals (interpolation error ≤ 7.6e-5, measured, against a 1e-3 gain
  budget), ratio-form pan that lands in [−1,1] without sqrt, truncation-based rounding
  (never `f32::round`); `audio_synth.rs`: no runtime sin/cos/pow/exp (footstep decay =
  repeated multiplication; thump = one-pole walk; bed loop-clean crossfade pinned
  bit-exact); `audio_triggers.rs`: a *reader* of the spine event stream ("presentation
  never enters the spine"), dormant tiers never project by construction, output
  preserves observation order (never sorted).

### 5.4 The determinism inventory (engine-core) [A]

- **sqrt** (IEEE exactly-rounded ⇒ bit-safe) at: combat, interaction, locomotion
  (authoring only), adversary, weapons, player. **floor/trunc** exact. **u16 turns +
  `rem_euclid`** for headings. All-integer schedule/memory arithmetic. SplitMix64
  `mix64` as the one RNG family, own-stream per entity, deliberately duplicated
  privately per module (the price of the zero-dep pillar).
- **The residual sin/cos surface on state paths is exactly three sites [V]**:
  `player.rs` yaw/pitch frame (player's docs scope the cross-platform bitwise claim to
  libm-free scripted workloads — a documented carve-out), `collision.rs:126-127`
  (collider construction), `adversary.rs:872-879` (waypoint seeding). The latter two
  make byte-identity-style claims **without** the carve-out — doc-precision risk
  (§13.7). No atan2/pow/exp/ln on any implementation path.

### 5.5 engine-core residuals (see §12/§13)

One doc defect (audio_synth "4 ms"), one behavioral doc-overclaim (audio NaN class),
the `WIRE_MAXIMUM` footgun, the v1 near-mask gate ordering (full column walk before
mask refusal on corrupt input), the v1 predicate duplication (inlined exact-tuple rule
vs the shared `position_admitted`), monolith seams (player.rs five seams; npc_memory
three concerns with the ONE-retention-order warning).

---

## 6. engine-animation [A]

Pure deterministic pose core, `bytemuck` only, `#![deny(unsafe_code)]`.

- **`sin_cos_turn`** (lib.rs:130-152): **not a table — a polynomial**. Quadrant
  reduction on the u16 turn (1/65536-turn units), fixed-order Horner-form Taylor (sin
  to x¹¹, cos to x¹⁰), error ≤ 2e-6, pinned by exact-value/zero-crossing/half-turn-
  symmetry/range tests. The concrete libm-free technique behind the byte-packing
  determinism claim.
- **Composition**: `compose_joint_matrices` walks the hierarchy in order; the **R8
  assert** refuses parent-at-or-after-child *by panic* before any unwritten slot is
  read, with the message routing to the admission API (a deliberate pub-path panic —
  §13.5).
- **Sampling**: compat `sample_pose` with R8 totality guards + CORE-02 denominator
  admission + alpha clamp; admitted `ClipAsset::sample_into` mirror with
  `partition_point` bracket selection documented to select the same pair as the compat
  linear scan; **both delegate to the same `interpolate_joint_pose` core** — one
  interpolation implementation, two admission fronts. The **silent rest-pose totality
  guard** (non-finite t / non-positive duration → rest pose, no counter) is the crate's
  quietest failure mode (§13).
- **Skinning**: rest-identity bit-exact binds; `skin_vertex` palette-bound assert
  (CORE-06, pub-path panic by design); the rare **"contract's other half" pin** —
  `skin_vertex_zero_weight_joint_ids_are_not_consulted` pins that the refusal can never
  silently *strengthen* into consulting zero-weight lanes (preserves output
  bit-identity for valid assets).
- **Byte packing**: `POSE_STRIDE` 704 = 11 × 64 B, column-major mat4, `to_le_bytes`
  fixed order; `SkinnedVertex` is `#[repr(C)]` + Pod.
- **Asset admission (asset.rs, the R8 tier)**: `SkeletonAsset::new/import_sorted`
  (order-independent checks, topology validation, acyclicity, topological emission with
  parent-index remap), inverse binds computed once at admission, `ClipAsset` with
  `ClipAdmissionError`, `PoseLengthMismatch` typed refusal, `humanoid_admitted_rig`
  OnceLock (admit-once-retain economics — in production use by engine-slice).
- **Notable residual**: the general admission API (`SkeletonAsset::new/import_sorted`,
  `ClipAsset`, `compose_joint_worlds`, `skin_matrices_admitted`, `pack_pose_block`) has
  **zero in-tree consumers** outside its own battery and the retained rig — a staged
  surface (R8/G6, prepared for glTF skinning; the m5a importer handles static meshes
  only). Owner decision item: when the second real consumer arrives.

---

## 7. engine-shell [A]

- **Frame loop** (`ShellApp::run`): drain pump → apply events → frame callback →
  `pace_until` (hybrid sleep+spin, `SPIN_MARGIN` 2 ms — pacing precision bought with
  CPU, documented). Edge buffers reused (no per-frame edge allocation).
- **Input**: event-driven, self-owned state machine (never polls mid-frame); the M2
  desktop-editing surface — exclusive `FocusOwner` ownership with pending-interaction
  cancellation, exactly-once cancel edges (fresh Esc PRESS aborts; focus loss/minimize
  clears keys/look/text/owner while `pointer_position` survives), absolute pointer
  tracking, text accumulation drained at frame boundary. Warmed input frame allocation
  census `(0,0)`. (Registry wording nuance: m2c says "three named passthroughs"; the
  tree carries four M2-related ones — wording only.)
- **Platform init**: fail-closed checked env hints (a rejected SDL driver hint is a
  hard init failure, SHELL-02); the in-process rejection seam is test-only.
- **Audio device layer**: bounded all-at-once submit under the mutex with the refused
  tail counted in a single unheld atomic; poison recovery via `into_inner` with a
  documented structural-validity argument; **A25 lock-scope fix verified as recorded**
  (commands copied out under `try_lock` into a fixed stack array, guard released, then
  voice start runs unheld); **E6 bed fix verified** (the steal victim search skips
  every looping voice, so round-robin can never take the ambience bed; no-bed
  degeneration pinned to the pre-fix behavior); determinism in the mixer — `sqrt` used
  directly with written IEEE rationale, trig via offline-sampled table; audio-thread
  zero-allocation law **measured** under contention via `HostAllocScope`.
- **Legacy cue surface**: `CUES` table with hand-synced index constants (the known
  hazard, held shut by the SHELL-09 pin), `CueBackpressure` all-or-nothing budget
  (CA-22). Both audio surfaces have live consumers (combat/encounter vs corner demos).
- The counting allocator (`tests/common/host_alloc.rs`) — the only project `unsafe`
  in these crates — is test-only, `#[allow(unsafe_code)]` scoped, SAFETY-commented,
  and counts `realloc` (conservatively: an in-place shrink counts too).

---

## 8. engine-persist [A]

**Layering**: engine-core wire primitives at the base; codecs (hash, consequence,
envelope, record, checkpoint, composite family); `medium.rs` (the `CanonicalMedium`
contract with domain-family gates and the unforgeable `AdmittedAppend` receipt); the
**private shared walk core** `chain_walk.rs` (both providers call
`walk_chain_excluding`; all `MediumError::Chain { rule }` strings defined there and
nowhere else — the "frozen refusal rules" win); local and SQLite providers; reclamation
V1/V2; journal (T1) → pipeline (T3); recovery/rotation/session-anchor/residency/
migrate/encounter at the top. Split-by-change-reason discipline; facades keep re-export
surfaces stable.

**T1 journal**: `journal/1` domain, length-framed SHA-256 hash chain; one fsync per
transaction; `TransactionDurability` four states; `AmbiguousCommit` reconciled by
identity-vs-payload; torn-tail taxonomy (5 variants) with truncation at open-for-write;
the V2-W bound header makes a torn bound header itself damaged evidence; batched
reanchor with one pre-flip fsync; streaming `FrameReader` (O(decoded) working set)
with the whole-file oracles preserved test-gated as differential references
("FROZEN: these bodies never change again"); sidecar `TryLock` with prior-life check.

**T2 medium**: the provided `append` implements domain-family gates (snapshot,
completion-marker, reclamation-begin, ledger/plan, journal-root-binding,
ancestry-witness); `SyncTier` (`FullPosixSequence`/`ProcessCrashOnly`/
`TransactionalWalFull`) is the honesty spine every destructive gate consults (Windows
`ProcessCrashOnly` refuses reclamation — the OC-P2 tier gate). Local provider:
nine-step append under `HEAD.lock`, insert-once/verify-on-retry, `HEAD.tmp`+fsync+rename
linearization, cold-walk verification with quarantine. SQLite provider: one DB per
campaign, WAL + `synchronous=FULL` **verified by querying the actual configuration at
open**; one `BEGIN IMMEDIATE` containing every insert + the `meta.head` update; COMMIT
is the linearization; `SQLITE_BUSY` at BEGIN is typed `Contention`, never an uncertain
commit; quiescent capture via ratified `TRUNCATE` checkpoint + `VACUUM INTO`.

**T3 pipeline**: `CommitAuthority` (journal-only) + `CommitVerifier` (medium) composed
by the facade; five-state per-key lattice (`InMemory` → `JournaledT1` →
`AppliedToLivePending` → `InConfirmedChain`); canonical confirmation iff the revision
carrying the `consequence-batch/1` object is in the verified chain — never a bare
`Accepted`, never inferred from time; `confirm` re-walks and **individually validates
every key** via an ordered merge preserving exact refusal order; the P3-L6 watermark
scans only the unsettled window, fail-closed on any unconfirmed transaction; pending
slots written at uncertainty-or-acceptance before any further fallible step, with the
idempotency key = batch content hash; CA-17 bounded residency (cold ledger = directory
chain by object identity + fixed-size Bloom sketch + byte-bounded segments;
pre-restage of unresolved obligations; obligation-pin-keyed eviction; settled-coverage
shed with the never-drop-membership rule).

**Reclamation**: checkpoint protocol with the non-circular self-retirement skip;
audit-then-delete with the **reaffirmation sequence** (every ancestry file, objects
dir, HEAD, root dir fsynced, aborting typed on first failure — no deletion ever
precedes a completed sequence); destructive execution with newest-first retirement,
survivor partition via the authenticated virtual-exclusion walk, PASS 1 records then
PASS 2 hash-authenticated objects with the preserve-mismatched-evidence rule; crash
seams compile-time isolated (process exits 10/11). V2 stack: `/2` batch markers with
fixed-width preimages, `/3` range-terminal markers, C5a head-relative installation
observation, A0 witness (complete canonical preimages of retired members, sharded
under a 4 MiB ceiling), A2 authenticated historical walker, A3 exact
preservation/retirement accounting.

**Residuals** (all §13): the scratch-key entropy overclaim (§12.5); two explicitly
unratified policy behaviors operating on destructive paths (deletion-prefix resume
Option A/B/C pending; prior-batch premise trust); four `expect()` panic sites on
public pipeline paths [V: `pipeline.rs:2311, 2377, 2517, 2863` — refined from the
pass's three]; 2²⁰ traversal ceilings on many walks; cycle-check asymmetry
(`probe_confirmed`/`pipeline::walk_chain` descents have no seen-set — termination is
emergent via the SHA-256 mutual-fixed-point argument; the shared core walk does
cycle-check); dark modules `pub` in production builds (documented inert); family-prefix
triplication (pinned by tests); Windows directory-sync no-op (ratified limitation,
mitigated by tier honesty).

---

## 9. engine-renderer [A]

- **The lint-regime fact**: engine-renderer is the only workspace crate without
  `[lints] workspace = true` — deliberate (the root `unsafe_code = "deny"` passes on
  the rustc command line, which an in-source allow cannot override), so the crate
  self-denies and overrides once inside `vulkan`. **Consequence**: clippy's
  `undocumented_unsafe_blocks` does not mechanically cover the crate that holds all
  the unsafe (§13.6).
- **Scene submission contract**: `scene_description.rs` — `SceneMesh::admit_draws` six
  contracts (one range per material, start 0, non-inverted, contiguous, covering,
  triangle-aligned); the R4 generalized tier (`AdmittedPrimitive`/`IndexStream`/
  `PrimitiveGroup`/`IndexedGeometry`/`TextureAsset`/`GroundPlan`/`SceneProgram`/
  `AdmittedScene`) with the RENDER-02 per-asset texel cross-check; `SceneLedger` — the
  pure publication/retirement model (publish only after uploads/bindings ready; at most
  one live generation; retire on last submission fence; failed upload never displaces
  the live generation — the generation number burns). **Compiled-shape boundary**:
  `PASS_FAMILY_MATERIAL_COUNT = 3` plus the two-entry reflected array (the S6
  disposition; generalization is a four-step migration plan recorded in
  `scene_contract_design.rs`).
- **Submission**: all types are `Copy` borrow bundles — no Vec/Box/trait objects; all
  validation device-free and before any commit. `PopulationGenerations`: T05 source
  tokens, R1 FNV digests, RENDER-07 cohort digests; reuse cadences arithmetic over
  cohort counts (`REUSE_DIGEST_FULL_CADENCE = 64`), never wall-clock.
- **The attach transaction** [V for the landing]: lifecycle gate → T03 quarantine
  reconciliation → R10 replacement gate (swappable-shape only: any live
  scene-binding family blocks replacement with a typed refusal naming the blockers) →
  staged build with `abort_replacement` on failure (old scene restores, failed
  generation burns) → **retirement gate** (`wait_scene_reference_fences` on per-slot
  scene stamps — no device-wide idle; `classify_attach_drain_failure` splits
  TerminalLoss vs QuarantineAndRetry).
- **Frame lifecycle**: a named 9-phase discipline — materials validated before any
  sync state; target preparation before acquire (allocation failures never strand
  acquired images); fence reset deferred past the image guard; acquire retries
  OUT_OF_DATE once; per-image guard wait + timestamp read; mapped writes owned by the
  fence wait; present semaphores grown before recording and before fence commit;
  command recording returns copy intents; **slot-fence commit deferred past every
  fallible step**; captures published only after the queue accepts the command buffer;
  out-of-date present is DEFERRED not inline.
- **Residency/growth**: `resource_growth.rs` — the R10 pure model (growth planned once
  for all three arenas; replacement without device-wide idle; transient old+new
  residency bounded with typed `PressureRefused`); the P5 R3/A20 staging pool
  (persistently mapped, power-of-two growth, bump allocator, readiness retires a
  region only when its own fence *and every earlier batch's* has signaled; floor
  64 KiB, cap 64 MiB).
- **Shaders + build.rs**: T-05 GLSL→SPIR-V for four legacy shaders through pinned
  naga (=29.0.4; 30.0.1's glsl-in fails against its own IR); P4 S5 text-level WGSL
  composition — `// @core:<name>` anchors spliced byte-exact from `shaders/core/*`
  into `shaders/variants/*`, dumps to `OUT_DIR/composed/`, **LayoutPins** cross-variant
  agreement emitted as `OUT_DIR/layout_pins.rs`, Rust structs const-asserted against
  them — **shader-side layout drift fails the build, not the frame**. Current tree:
  **23 core WGSL, 11 variant shells, 91 anchors** [A, superseding an earlier 21/9
  note], plus 5 non-composed WGSL and the 4 legacy GLSL.
- **Determinism-adjacency**: byte-packing libm-free (u16 turn fractions +
  `sin_cos_turn`, `to_bits` fixed order, literal bloom weights, Schlick pow5,
  Sarrus/cofactor inverse, SplitMix64 noise, FNV-1a); digest/census work counted,
  never timed; shaders mirror CPU oracles term-for-term with one honest documented
  tolerance exception (compilers reassociate — `lit_scene.rs:17-20`); the capture path
  is the equivalence oracle (byte-equality is a rig/CI claim).
- **Unsafe census [A]**: ~412 textual `unsafe` matches, ≈401 executable (the rest are
  prose in deny-scoped files), **all confined to the `vulkan` module subtree**
  (including four src-root files mounted into `vulkan` via `#[path]`:
  `descriptors.rs`, `textures.rs`, `frame_plan.rs`, `frame_prepare.rs` — a
  discoverability cost of the split-preserving mount). ~393 SAFETY comments; files
  below parity (`proxy_draw` 17/11, `scene_record` 16/13, `uploads` 6/4, `capture`
  7/6, `context` 60/55) are not proven defects — one comment can cover multiple
  blocks — but parity is convention-maintained only (§13.6).
- **Honest boundaries in-tree**: `PoisonReason::ReleaseFailed` is a documented
  RESERVED dead arm; R7 pose half ships revision-gated whole-region writes (span API
  parked behind the G4 fence); R4 whole-object clamp parked with the wiring seam and
  re-open condition recorded; default `RegionCapacity` 36,800 documented as not
  box-aligned; public surface leaks ash types deliberately (color-contract witnesses).

---

## 10. engine-slice [A]

- **The typed CLI (E11)**: single-pass parse; shared magnitude parsers all
  clamp-or-refuse; exactly-one-mode; zero args → the AppHub front door with typed
  refusal of flag-junk; relational rules (`--audio` requires `--free-look
  --populated`); `cli_corpus.rs` pins the observable contract against the real binary
  and documents the red witnesses it protects.
- **The editor app**: project create/open/move/save/close with `JournalError::Busy` →
  "already open for writing"; authored scenes with canonical ascending-hash decode,
  parent+content-hash idempotency keys, `RejectedStaleParent` typed refusals; the hub
  (admitted-mesh envelope, journaled undo/redo, import fail-early ordering,
  never-fight key routing, the run loop); the m2c edit machine (anchor-derived drag,
  cancel edge, dirty = working≠saved); journal-as-undo (the M4 owner-ratified inverse-
  transaction design — no second journal, no rebuild-by-replay; the M5 phantom-pair
  defect already fixed in-tree at `journal.rs:136-159`); the in-memory-only op stack
  per the owner's four-part ruling; glTF import = `build_program` + `SceneProgram::
  admit` (hand-rolled JSON DOM, 45-entry POW2 exact-domain number reader,
  checked-arithmetic slice-bounds hardening); the sample generator with pinned
  identity/content and the **location-binding constraint** (journal root binds the
  absolute creation path; relocated copies refuse typed).
- **The crossing spine (`crossing.rs`)**: `journal_authority` (R4/R5), the
  `journal_flips` capture-validity generation counter, the C1 covering track;
  `RootPolicy` Authoritative/IsolatedCopy; **six-phase deactivation** (validate →
  determine read-only → persist T1 in one transaction → verify (receipt only after
  fsync) → install; pre-durable failure is a retryable soft abort, phase-5 defensive
  failure is the fail-closed halt); `activate` applies already-durable captures as
  credits and refuses incoherent ledger state; `publish_snapshot` with
  **roundtrip-validation-before-publication** and the F-14 epoch-succession guard;
  `compact_session` explicit/versioned/never-automatic; `rotate_journal` with the
  subsumption boundary derived in-crate and unresolved pointer durability failing the
  crossing closed. Crash seams compile-time isolated (`ARM_MID_INSTALL_EXIT` = exit 7,
  `ARM_AFTER_COVERING_EXIT` = exit 6). **Production half (lines 1–4677) contains zero
  `unwrap()`/`expect()` [V].**
- **Worker/orchestration/store/backup**: one dedicated thread owning the one
  connection; bounded FIFO; typed `MediumError::WorkerUnavailable` (poisoning the
  session) vs a lost append reply that is *never* definite; `StoreLocation` with no
  silent provider selection (`SqliteNotBuilt` typed refusal under no-default-features,
  CI-verified); quiescent backup (TRY-acquired sidecar lock held across the capture;
  `VACUUM INTO` over the ratified TRUNCATE checkpoint + complete T1 journal; manifest
  written LAST; proven restorable by an actual isolated-scratch recovery; bound sets
  restore only to their logical bound root). Production `expect` count in backup.rs:
  one, a constant decode.
- **Soak/scenario/evidence**: every authoritative input a pure function of
  version+seed+**logical tick number** (frame cadence cannot change logical behavior);
  the opt-in evidence collector; `build.rs` provenance stamping with the honest
  clean/dirty/UNKNOWN trichotomy.
- **Test taxonomy**: 81 binaries, all named exactly once across the CI g1/g2/g3 lists
  (49+14+18) [A]; families map to protected invariants (pp_b1–b4 persistence eras,
  s6 soak with real kill/relaunch, crossing, render_* lavapipe legs, census_*, k1/k2b
  dark differentials, replay_fixture, sample_alpha, cli_corpus, headless_surface…).
- **The counting allocator** (`tests/common/mod.rs`): thread-local `#[global_allocator]`
  wrapper counting `alloc`/`alloc_zeroed` **and `realloc`** while a `HostAllocScope`
  guard is alive; no allocation inside the allocator path; measured regions wrap sim
  step **and** render together; the batteries report the spine's own index-churn
  allocations in a dedicated scope rather than hiding them in a zero claim.

---

## 11. Cross-cutting systems

### 11.1 The determinism system (how it is actually built)

1. **Canonical-before-hash everywhere**: lanes sorted `(due, seq)`; BTreeMap orders;
   authored Vec order; heap/waiter-vec/layout state declared wire-invisible and rebuilt
   through live code paths; HashMaps lookup-only with FNV builders (the FNV constant
   deliberately triplicated to preserve that discipline).
2. **Bit-identity by construction**: the broad-phase superset argument (re-sort
   candidates to insertion order so the indexed path *is* the linear walk over a
   superset); restoration-as-reconstruction (`fresh_adversary` shared by new/reset;
   blocked obligations re-parked through live code); one shared gate per invariant
   (`position_admitted`, `validate_admission`, `compact_window`).
3. **The libm inventory is closed** (§5.4, §6, §9): sqrt direct with written rationale;
   trig hand-rolled (`sin_cos_turn`) or offline-sampled with measured error budgets;
   truncation rounding; `rem_euclid`; one-pole filters; integer-first where possible.
4. **Versioned, domain-tagged wire formats** refusing cross-presentation at the domain
   gate; strict decode with count-framing and bounded-before-allocation;
   canonical-form gates at construction and admission (the local medium re-parses
   encoded records and refuses `record-noncanonical`); ordered containers on every
   serialized path.
5. **Deterministic identities**: idempotency keys are content-derived (batch hash as
   key; MK key from SK; position-tied ledger key `SHA-256(domain‖directory‖parent)`).
6. **Differential oracles frozen in-tree**: whole-read walks, journal classifiers,
   pre-R05 collector, std-heap oracle, compat-vs-admitted samplers — with seeded
   mutants proving the oracles catch regressions.
7. **Contained, documented nondeterminism**: wall-clock timings observational only and
   excluded from fingerprints by construction; `fresh_scratch_key` transport-only
   (§12.5); crash seams compile-time isolated.
8. **Replay as product**: the M4 replay fixture (revision + scripted inputs + tick
   fingerprints) — the canonical shareable deterministic bug report and the second
   consumer that earned the scripting hooks abstraction.

### 11.2 The durability system

T1 journal (hash-chained, torn-tail taxonomy, one fsync per transaction,
`AmbiguousCommit` reconciliation) → T2 medium (domain-family gates, unforgeable
receipts, `SyncTier` honesty, one shared walk core with frozen refusal rules, two
providers) → T3 pipeline (five-state lattice, chain-inclusion-only confirmation,
watermark fail-closed, pending slots at uncertainty-or-acceptance). Crash-window
closure by construction: six-phase deactivation, capture-validity generation counters,
compile-time-isolated kill seams (exits 6/7 install/covering, 10/11 reclaim) driven by
**real child-process kill matrices** (`b4_process`, `s6_soak` re-execs and kills the
binary). The exactly-once ledger semantics were validated in Python harnesses *first*
(`experiments/sim-lod-local`, Oct 17–18, under review requirements R1–R7; recorded
results include scheduler 0.8714 µs/tick with all-NPC-dormant regions, C1
rebuild-from-pipeline equality, C2 exactly-once across duplicate deliveries and 360
replayed events with zero re-captures, C3 reactivation coherence 0 mismatches).

### 11.3 The measurement system

Counting allocator (incl. realloc, thread-local scope, honest churn attribution);
zero-alloc laws on hot paths measured under contention; K-slope/census/VmHWM batteries
per the control plane [R]; exact-count CI pins; counted-never-timed digest cadences;
`[ASSUMPTION]` markers on unproven numbers (housekeeping 1.5× multiple; Bloom
parameters "pod-measured, rig calibration pending").

### 11.4 The control plane

`docs/engineering-excellence/README.md` (status/pins/campaign state), DECISIONS
(D-EE-01..13, incl. D-EE-10 no-default local-only, D-EE-13 the engine-app front-end),
FUTURE-SCRIPTING-AND-DEPS (the scripting ladder Rust→Rhai→wasmi; the elimination
ladder hand-rolling ash/sha2/bytemuck/font8x8 with SDL3 the last dep standing; own
deterministic physics), FUTURE-APP, ALPHA-PORTABLE (§1e LAW; §4 hard stop), NEXT-STEPS
(the closure scaffold), IDEA-BOARD (§1 owner-rig device bars — the rig is the
authority; §2 parked boundaries; §3 deferred ideas; §4 recorded limitations), DIRECTIVE
(the charter), AGENTS.md (the 55KB lane/session registry), WORKLOG-SOL/REVIEW-REGISTER
(prior campaigns), RIG-SESSION records. Comments in source cite campaign finding IDs
(T08, CA-08, R10, E6, A25, F-14, CORE-xx, SHELL-xx…) — the audit tags are load-bearing.

### 11.5 CI mechanics [V/A]

`engine-ci.yml` (287KB): five pin-carrying jobs. Pin values observed in the YAML:
renderer release expected=398 / result-lines 9; core expected=713 / ignored=2 /
results=25; heavy shard g1 647 / g2 104 / g3 257 [V for the literals]; persist battery
local-only exclusion map 154 (Linux) / 153 (else); a remediation-integration battery at
1422/1370. Legs: Linux `tests-shard` matrix with `--features engine-slice/
crash-test-seams`, `fail-fast: false`; macOS heavy leg (serial, whole engine-slice
suite); lavapipe leg (selected `render_*` with `--ignored` under
`SDL_VIDEODRIVER=offscreen`); no-default-features leg (headless surface +
`SqliteNotBuilt` + clippy `-D warnings`). The count-gate design: per-shard steps derive
their printed triples AND enforced assertions from centralized expectation variables
(born from a real 74/64/72 drift incident, 2026-11-28). `scripts/ci-count-gate-
selftest.sh` (667 lines): the cargo-free meta-gate that pins the gate — gate-semantics
cases against synthetic logs (a FAILED result line excluded from the passed sum; a
missing summary parses to zero and fails; pipefail propagation) plus
workflow-agreement cases that the YAML's literals and assertions come from the same
variables.

---

## 12. Complete defect list (all five personally re-verified [V])

Across ~300k lines read at depth. **Zero correctness defects on any wire, fingerprint,
or deterministic path.** Under the repo's own law ("a doc that lies is a defect"),
these five are genuine findings:

| # | Crate | Defect | Anchor | Class / fix |
|---|---|---|---|---|
| 1 | engine-core | Footstep attack doc says "a fast linear attack (4 ms)" while the constant is `FOOTSTEP_ATTACK_SECONDS_DIVISOR = 100` → 480 samples @ 48 kHz ≈ **10 ms**; the constant's own comment documents the rig-walk corrective (250→100) the fn doc never caught | `audio_synth.rs:94` vs `:74-78` | Stale doc. Fix: update the fn doc to 10 ms (behavior is the corrected value) |
| 2 | engine-core | `pan_gains(NaN)` propagates NaN gains despite the doc claim "the mixer's guarded answer is the hard stop, never a NaN": `f32::clamp` passes NaN; `NaN as usize` = 0; both interpolation guards compare false on NaN; the lerp yields NaN. Input pathway exists via `pan_from_listener`'s `inf/inf`; `attenuation` with NaN distance also returns NaN. Contained: presentation-only (never fingerprinted); `to_i16` saturates NaN to 0 at the device boundary | `audio_mix.rs:132-157, 217-222` (doc :132-134) | Doc overclaim + contained behavior. Fix: either scope the doc claim to finite pans, or add `is_finite` gates + a counted refusal |
| 3 | engine-renderer | `SceneLedger` doc paragraph "THE WIRING BOUNDARY (honest)" says wiring the retirement half into `Renderer::attach_scene` "needs … the G8-coordinated follow-up … This ledger is the data contract that follow-up consumes" — but the follow-up **landed**: `attach_scene` → `take_live_scene` → the R10/F-3 retirement gate with `wait_scene_reference_fences`; `resource_growth.rs:49-52` itself says "landed" | `scene_description.rs:2260-2270` vs `renderer.rs:1077, 1160, 1202-1226, 1406` | Stale doc (predates the R10 landing). Fix: rewrite the paragraph to current truth |
| 4 | engine-renderer | Dangling present-tense reference "see the migration shim, `corner_content.rs`" — the file exists nowhere (repo-wide search: 0 hits). (The `scene_description.rs:22` mention is past-tense historical narration — "are DELETED" — defensible, though worth a clarifying word) | `proc_texture.rs:118` | Stale doc. Fix: reword the pointer |
| 5 | engine-persist | `fresh_scratch_key` doc claims the key is "generated in-process from the operating system's entropy (two independent OS-seeded hasher states)" — in fact two `RandomState` finishes on one thread derive from a single thread-local OS-seeded key plus a counter: not independent, not a CSPRNG. Contained: a transport MAC over spill/merge scratch bytes, never a classification input, never serialized; determinism unaffected | `ancestry_accounting.rs:809-829` | Doc overclaim, contained. Fix: correct the doc (honest scope); any strengthening is an owner decision under the zero-dep pillar |

Items 1, 3, 4 are five-minute cleanliness-gate fixes. 2 and 5 are doc-precision
corrections on contained paths (with optional hardening behind owner decisions).

---

## 13. Risk register (ranked; anchors in the per-crate sections)

1. **File-scale maintainability** (AGENTS.md priority 8 tension — "small enough to hold
   in a head"): `crossing.rs` 7,336 (≥6 concerns), `player.rs` 5,945 (five change
   reasons), `vulkan/frame.rs` 4,557, `hub.rs` 4,880, `scene_description.rs` 4,467,
   `persist_demo.rs` 4,085, `submission.rs` 3,984, `gltf.rs` 3,790 (JSON DOM + number
   reader + glTF subset), `main.rs` 2,690, `npc_memory.rs` 2,993, `audio.rs` 2,448
   (dual surface), `journal.rs`/`pipeline.rs` (242/270 KB). Split seams are mapped
   (audit §5–§10); the invariant warnings that travel with them: the ONE retention
   order in npc_memory must stay in exactly one place; the wire-invisible rebuild rules
   must each stay single; the `cell_grid` constants must move with the grid family or
   the dependency inverts.
2. **Unratified owner decisions operating on destructive persistence paths**: the
   deletion-prefix resume policy (Option A/B/C explicitly pending) and the prior-batch
   premise / completion-receipt trust policy. Honest and documented — but unratified
   behaviors on reclamation paths are process risk.
3. **`WIRE_MAXIMUM = u64::MAX`** (`npc_world_save.rs:531-534`): the default v2 restore
   relies on the whole-input minimum-size gate (~1.8× input); a future composition
   boundary that forgets `restore_with_limits` has a documented-but-unenforced
   footgun. The module doc itself flags the future v2 anchor's affordability decision
   as open.
4. **2²⁰ traversal ceilings** on walks/discovery/descents: fail-closed and typed, but
   a long-lived campaign with frequent commits could eventually hit them. Watch item.
5. **Panic surfaces on public paths**: four pipeline `expect`s [V]; the spine's
   deliberate loud full/compacted fingerprint panics (with `try_*` mirrors); the
   animation compat core's pub-path asserts (R8/CORE-06 by design — unreachable from
   in-tree callers today, but they sit oddly against the typed-refusal doctrine).
6. **Renderer clippy gap**: the workspace `undocumented_unsafe_blocks` lint does not
   reach the one crate holding ~401 unsafe blocks (deliberate for `unsafe_code` deny
   mechanics; the SAFETY-comment lint could still be adopted crate-locally). SAFETY
   parity is convention-maintained (393 comments; several files below parity).
7. **Two libm sin/cos sites without the player's carve-out** (`collision.rs:126-127`,
   `adversary.rs:872-879`): construction-time and cached, reset-reconstructs —
   same-platform replay safe; a 1-ulp cross-platform libm difference would move
   fingerprints. Doc-precision risk more than behavior.
8. **NaN propagation in the audio presentation path** (defect #2 class): the mix
   buffer can transiently poison until the i16 boundary saturates.
9. **Hand-synced `CUES` table** (SHELL-09) held shut by one test; **dual audio surface**
   in one 2,448-line file with independent consumers (cue/device split is
   consumer-justified under the project's own second-consumer rule).
10. **R8 admission tier with zero in-tree consumers yet** (staged for glTF skinning;
    owner decision on the second consumer is open).
11. **Cycle-check asymmetry**: `probe_confirmed`/`pipeline::walk_chain` descents have
    no seen-set; termination is emergent (SHA-256 mutual-fixed-point argument + finite
    chains) and the destructive path is protected by the cycle-checked survivor walk.
    A cheap seen-set would make the invariant local rather than emergent.
12. **Location-bound projects** as a UX cliff (owner-ruled design consequence; typed
    refusal strings exist but the recovery-path wording was not surveyed end-to-end).
13. **`WorkerFaultControl`/`ParkLatch`** ship `#[doc(hidden)]` but un-gated in
    production binaries (integration tests cannot see cfg(test); a `test-support`
    feature would match the RMD-03 pattern more exactly).
14. **Family-prefix triplication** in persist (`composite_manifest.rs:66`,
    `session_anchor.rs:60`, `dark_reachability.rs:88`) — pinned by tests, fail-closed
    downstream, but drift is test-caught only.
15. **Windows directory-sync no-op** (ratified limitation; mitigated by
    `ProcessCrashOnly` tier honesty and the OC-P2 reclamation refusal).
16. **Dark modules `pub` in production builds** (documented inert; dangerous halves
    feature-gated).

---

## 14. Patterns worth preserving (the transferable catalogue)

1. **Typed refusal + fail-visible counter pairs** — every clamp/drop/steal/refusal
   reports itself (`triggers_dropped`, `cap_discard`, `guard_settles`, `phase_clamps`,
   `invalid_landings`, `bounds_refused`…); nothing vanishes silently.
2. **Admission-before-write; admit-once-retain** — fallible constructors at every
   boundary; inverse binds computed once at admission; OnceLock retained rigs.
3. **Offline-sampled transcendentals with measured error budgets** (`PAN_GAINS`
   7.6e-5); polynomial `sin_cos_turn`; the written IEEE rationale at each kept sqrt.
4. **The finite-arithmetic contract** (one floor + one subtraction; never repeated
   `-= 1.0`) with inline termination proofs.
5. **The superset argument** for broad phases — bit-identity by construction.
6. **Restoration-as-reconstruction** — determinism proofs become drive/reset/replay
   tests.
7. **Blocked-state revert anchored to the pair; honest re-arms at the actual execution
   tick** — "honesty over convenience" invariants.
8. **Own-stream RNG seeded from stable identity**, reconstruction streams deliberately
   separated from selector streams.
9. **Copy-out-under-lock, work-unheld** (A25) — the canonical fix shape for lock-scope
   contention on Copy data.
10. **Compile-time test-seam isolation** (`crash-test-seams`) with exit-code
    conventions and CI artifact-absence checks.
11. **Counted-never-timed measurement**; the realloc-counting allocator with honest
    churn attribution; censuses computed from public constants.
12. **The "contract's other half" pin** (zero-weight lanes never consulted) — pins
    that a refusal can never silently strengthen.
13. **Differential oracles frozen in-tree** ("FROZEN: these bodies never change
    again"), including seeded mutants proving the oracle catches regressions.
14. **Tests as documentation**: battery names are their invariants; red-witness
    records; the meta-gate that pins the gate.
15. **Layout pins that fail the build on shader drift**; composed shaders dumped to
    `OUT_DIR/composed/` for inspection.
16. **Docs as the control plane**: provenance (command + exit status + tree SHA),
    decision docs with OWNER-RATIFICATION markers, `[ASSUMPTION]` markers on unproven
    numbers.
17. **One shared authority per gate** (`position_admitted`, `validate_admission`,
    `compact_window`, the frozen walk rules).
18. **Observational vs logical split** named in the wire spec — timings/diagnostics
    excluded from fingerprints by construction.

---

## 15. Verification ledger

**Personally re-verified by the lead [V]:** all five §12 defects (with two refinements:
the pipeline `expect` count 3→4; the `corner_content` mention at
`scene_description.rs:22` judged defensible historical narration while
`proc_texture.rs:118` is the true dangling pointer); `crossing.rs` production-half
zero-unwrap scan (0 hits, lines 1–4677); the three libm sin/cos sites; the
`cell_grid`→`player` constant import; `WIRE_MAXIMUM = u64::MAX`; player's documented
NaN-`d` fall-through; the renderer attach/retirement landing (renderer.rs:1077/1160/
1202-1226/1406); git state (HEAD `5c9d9d9`, clean, stable throughout the analysis);
commit-per-day timeline; merge history of the M-chain; Cargo.lock package count; CI
pin literals in the YAML.

**Discrepancies found between records and tree** (all minor, none behavioral):

| Record says | Tree says | Disposition |
|---|---|---|
| m2c registry: "three named passthroughs" | four M2-related passthroughs (`app.rs:422-448`) | Registry wording; the fourth's own doc cites M2/M3 |
| Earlier session note: 21 shader cores / 9 shells | 23 cores / 11 shells / 91 anchors | Tree current; note superseded |
| Earlier session note: spine.rs 16,015 lines | 16,539 (read-tool line counting; shell `Measure-Object` undercounts blank lines) | Measurement artifact |
| Persist pass: three pipeline `expect` sites | four (2311 additionally) | Count refined [V] |

**Cross-checks that held exactly as recorded:** the a25 audio lock-scope shape; the E6
bed fix; the na2 denominator/alpha guards in both samplers; `sin_cos_turn`'s technique;
the wire byte formulas (`ENTRY_MIN_BYTES` 38 / `RECORD_BYTES` 31 / `DEP_BYTES` 8; the
v1 frozen formula; v2 61/35 per-identity); the housekeeping ceiling arithmetic
(`4.5·budget + 4F`); the whole-tick conservation identities; `record_wire_bytes` ==
the save encoding; the WAL/FULL verification-at-open claim's mechanism; the
swappable-shape replacement gate; the retirement gate's no-device-wide-idle claim.

---

## 16. Not verified — the standing caveats

1. **Nothing was executed.** No builds, tests, `cargo fmt --check`, clippy, benchmarks,
   or GPU runs (read-only mandate; a concurrent session owned the checkout). All
   battery-existence claims come from reading test names/bodies; **all test outcomes
   and count claims are record citations, not re-measured facts**.
2. **Measurement claims** (K-slopes, p99s, VmHWM witnesses, the healthy housekeeping
   ratio 1.00, the 1.8× input bound, the ripple kill-death rate, CI pin recency at
   HEAD) are trusted as landed records; none re-derived or re-run.
3. **Cross-platform libm behavior** (risk §13.7) is reasoned from IEEE-754 semantics
   and std documentation, not tested empirically; the NaN semantics of `f32::clamp`
   and saturating float→int casts are cited from Rust std semantics with the code paths
   read (defect #2 is verified by reading, not by running).
4. **Partially-read bodies** persist-side (recovery/rotation/verifier internals beyond
   signatures; several test batteries surveyed by name only) and renderer-side (the
   capture byte-equality oracles are rig/CI claims).
5. **Concurrent-session drift**: anchors reflect the tree as read (HEAD `5c9d9d9`,
   clean throughout); absolute line numbers may drift after any landing.
6. **Out-of-tree consumers** of pub paths (the panicking animation asserts, the
   unconsumed admission tier, the ash-type leaks) are unknowable statically.

---

## 17. Capability inventory vs. the incumbent engines (factual base for the forward plan)

**What PostRust demonstrably has that Godot / Unity / Creation / Unreal do not
structurally offer:**

| Axis | PostRust today | The incumbents |
|---|---|---|
| Cross-platform deterministic simulation | Byte-identical fingerprints/save bytes as the house pillar; replay fixture as a product feature; flat-cost spine (bounded in population/history/world size) | None guarantee cross-platform frame/sim determinism (float paths, iteration order, physics ordering differ per platform/build); replay debugging is absent or best-effort |
| Measured performance discipline | Exact-count CI pins + the gate-pinning selftest; counting-allocator zero-alloc laws; landings carry medians/p99 from named workloads or did not happen | Perf work is real but discipline is cultural, not mechanically gated; no allocation census |
| Footprint/startup | 12.2 MB self-contained portable exe; zero-dep core; six direct deps | Editors are hundreds of MB to multi-GB; runtimes carry large dependency trees |
| Project durability | Hash-chained journal, exactly-once pipeline, crash-verified reclamation (real kill matrices), quiescent backup proven restorable | Editors crash-recover best-effort; scene/project corruption is a known pain class |

**What PostRust lacks for "engine" credibility (the gap list, in dependency order):**

1. **Scripting** — nothing today; the ratified ladder is Rust-native → Rhai → wasmi
   (FUTURE-SCRIPTING-AND-DEPS); the M4 replay fixture earned the abstraction's first
   consumer.
2. **Skinned/animated characters in production** — the R8 admission tier is landed but
   unconsumed; glTF import is static meshes only.
3. **Physics** — SAT prisms + character controller exist as gameplay code; no joints/
   rigid-body/deterministic-physics story (the ratified direction: own it).
4. **Asset pipeline breadth** — glTF subset + procedural textures + font8x8 + synthesized
   audio; no BCn/ASTC authoring, no audio import, no font selection.
5. **UI toolkit** — editor UI is custom immediate-mode; no game-facing UI system.
6. **Networking** — none; determinism enables lockstep/rollback (a structural advantage
   the plan should exploit).
7. **Scene/renderer generality** — one scene per renderer (swappable-shape replacement
   gate); `PASS_FAMILY_MATERIAL_COUNT = 3` compiled shape; the four-step migration plan
   is recorded in-tree.
8. **Platform breadth** — Windows + Linux/lavapipe CI; macOS is a research workflow;
   no mobile/console/web.
9. **External-facing docs/UX** — the alpha has not passed the owner walkthrough;
   distribution is a hard stop.

**Scaling facts already measured or pinned [R]:** NPC default 1,000 (config to 2³²,
region grid to 256); instancing `MAX_INSTANCES` 4096; `SHADOW_MAP_EXTENT` 1024; E8
courtyard statics 13,104 B/frame; FRAMES_IN_FLIGHT 2; staging pool 64 KiB–64 MiB;
capture readback with overflow-checked sizing; GPU timestamps with valid-bits masking.

---

*End of record. The forward plan that consumes this document is
`GLMForwardPlanDec2.md`.*
