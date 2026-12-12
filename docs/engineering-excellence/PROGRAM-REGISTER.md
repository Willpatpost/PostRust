# Program register

Use [live lanes](#live-lanes) for current assignments and [rulings](RULINGS.md)
for authority. Add work here. Keep an item's original ID when it crosses campaigns.

- [Audit inventory](#audit-inventory)
- [Implementation and acceptance](#implementation-and-acceptance)
- [Deferred engineering](#deferred-engineering)
- [Product direction](#product-direction)
- [December campaign and workloads](#december-campaign-and-workloads)

The original dates, proposals and dispositions below the lane table belong
to their recorded baselines. Check subsequent landings before treating an item
as open. The December 7 inventory reconciles the two foundation audits at
`a61422b`, updated through `26498ea`. Later work includes asset-inclusive backup
(FA-11), unchanged saves (FA-24), schema step 2 (#242) and the [review of
FA-02, FA-07, FA-08, FA-19, FA-26 and FA-27](DECISIONS.md#ten-priorities).
Merge history can be checked with `git log --merges --oneline 4d0fd299`
(exit 0, tree `c4436af4eedb4faf618b23f243df6d21722eb2aa`).

**Integration protocol** the lead reviews and merges every PR on
all required CI checks verified; the owner is veto-holder; lanes never merge, never
`--admin`; one dedicated worktree per lane (the integration checkout never a
write surface); one writer per file per lane; `origin/main` re-checked and
folded before every landing; the `engine-ci.yml` pen order for pin
companions stands; rulings arrive as commits on main — pull before acting on
a gated item.

## Earlier landings

- **depelim E-0..E-4** (#189–#195, #202): the census gate + baseline;
  `font8x8`, `bytemuck`, `sha2`, `rusqlite` eliminated — **4 of 5 targets**;
  census pinned **7/7/0/45/55**; local-only ZERO since E-2; E-4 lead-verified
  first-hand 2026-12-07, zero discrepancies
- **dec2 C0–C5, Harnesses, R2-D0/D1/D2, R3 prep, R4-1a, CD-11** (#144–#184):
  the audit-consolidation campaign's landed waves ([campaign findings](#december-campaign-and-workloads), the six-audit view in
  [the inventory](#audit-inventory))
- **The 2026-12-07 dependency end-state rulings** (#201):
  [Dependency rulings](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) — the hand-rolled WASM
  interpreter + the hand-rolled WGSL shader compiler, the SDL3-carve-only
  ledger
- **The docs consolidation** (pass 1 = #205, 62 files removed, permalinked at
  `a4ed3fb`; pass 2 = December 7, the register/rulings merges, the four
  source files permalinked at `79d5b04`)

## Live lanes

| Lane | Item | Branch | PR | Status |
|---|---|---|---|---|
| Ten-priority review | [Acceptance criteria and measurements](DECISIONS.md#ten-priorities) | — | #250 | Merged at `4d0fd299` |
| Editor saves and documentation | [Session verification and tests](DECISIONS.md#session-writes) | `codex/docs-and-scalability` | — | Feature branch |
| E-5 (L2..n) | the ash elimination arc, per the ratified design §8 migration order; the FINAL ash-removal landing carries DE-4 (the owner-rig gate: capture-publication byte-equality, GPU timestamps live, the Vulkan allocation census byte-identical, the CD-05 corner route re-run on the physical GPU) — **no merge before the rig session**; SPIR-V pins untouched throughout | `ee/depelim-e5*` | #199 (L1 landed 2026-12-06, the sdl3 re-point) | **IN FLIGHT** (pod cadence; [design and inventory](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration), through L3k at #245) |
| E-6 | the naga elimination — the hand-rolled WGSL shader compiler (DE-6 reopened 2026-12-07; charter [Dependency rulings](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) §4): WGSL-only (the four legacy GLSL pairs migrate first), the SPIR-V backend + WGSL layouter + coordinate epilogue, byte-identity by construction, every SPIR-V pin moves with measured rationale, closing owner-rig pixel-identity gate | `ee/depelim-e6*` | — | **QUEUED — strictly after E-5 completes + DE-4 closes** (one writer on the SPIR-V pin field); brief written at dispatch time |
| Wave-1a scene-boundary | **LANDED 2026-12-09–10** — PRs #211 (admission/no-op/publication/structural core), #221 (schema ladder step 1: definitions shared by instances), #226 (the bit-exact unification); step 2 adds durable rotation and scale with the inspector (#242, integrated by #249) | `ee/wave-1a-*` (merged) | #211, #221, #226 | **DELIVERED** (the briefs were consolidated into DEVELOPMENT-PLAN §2 — the register's brief citations are historical) |
| Wave-1b backup-binding | **LANDED 2026-12-09–10** — PRs #210 (format limits/binding/restore staging; the FA-20 equivalence owner-ruled and delivered), #217 (FA-11 asset-inclusive backup + the JOINT ACCEPTANCE TEST — the first integration cycle complete), #225 (the owner's P1 staged-asset ownership fix + the Blender loading-ramp example) | `ee/wave-1b-*` (merged) | #210, #217, #225 | **DELIVERED** (the empty-assets-dir created-bool note tracked as follow-up) |
| Wave-2a interpreter | **LANDED 2026-12-09** — PR #215 (engine-wasm: zero-dep, hostile-input hardened through 4 review rounds, corpus in CI via the Linux-leg step, the workspace's 7th member through the inventory guard's explicit review) | `ee/wave-2a-interpreter` (merged) | #215 | **DELIVERED** (the post-alpha host binding is the next consumer) |
| Wave-2b trig (F04) | **LANDED 2026-12-09–10** — PR #214 (the hand-rolled sin/cos at the five sites, ZERO pin movement on exercised paths) + PR #223 (the residual engine-slice sites; sky.rs rides E-5's arc); FA-17's finite-interpolation fallback landed as PR #220 | `ee/wave-2b-*`, `ee/trig-*`, `ee/fa17-*` (merged) | #214, #223, #220 | **DELIVERED** (the residual host tan/atan2/hypot documented at the sites) |
| Wave-2c import/M5-prep | FA-14, FA-23, FA-16 and FA-18 | — | #218 | Merged at `b07f553c` |
| Wave-2d measurement-credibility | **LANDED 2026-12-09** — PR #212 (the summarizer's route-spec verification, the build-stamp provenance, the harness locks, the worker enumeration, the census current-truth; FA-10's CI paths landed with it) | `ee/wave-2d-measurement` (merged) | #212 | **DELIVERED** (the FA-10 post-merge witness + the NOV29-DOCS-09 pair remain as orchestrator actions) |
| R4-1b/1c | Skin and animation admission after FA-17. The next interaction is push-the-crate. | — | #220, #229 | Admission merged at `3c27fafb`. Physics remains a separate step. |
| R3/M5 | the M5 distribution gate: the Windows clean-machine walkthrough + the physical-GPU legs ([Windows and GPU checklist](ALPHA-PORTABLE.md#windows-and-gpu-checklist) checklist) | — | — | OWNER-RIG (the batched rig session) |
| C4 remainder | the glTF importer split + `spine.rs` last | — | — | QUEUED after the data-safety cluster (sequencing ruled 2026-12-07) |
| Harnesses remainder | the W11 physical editor-cold/input-to-present legs + the 144/240 Hz qualification tiers + the W6/W7 remaining legs | — | — | OWNER-RIG (the batched session) |
| dec2 F-31 | the lint item queued behind the `engine-ci.yml` pen order | — | — | QUEUED (pen) |

## Standing rules (inherited, in force)

- The worktree law: one dedicated worktree per lane; the integration checkout
  is never a write surface; one writer per file per lane.
- The fold discipline: re-check `origin/main` before every landing; merge it
  into the lane branch; no-content-change folds carry their own gate re-run.
- The pen order: a lane touches `engine-ci.yml` ONLY to move its own census/
  test pin companions from measured actuals (plus the selftest literals that
  track them); anything else is stop-and-record, never a unilateral edit.
- CD-18: dependency and optimization landings make NO performance claims;
  allocation-census effects are measured and reported, never advertised.
- The determinism pins of record (move only with measured rationale):
  `engine=6504123a47cab66f`, `state=937bd3b6f56f07e0`, save-len 1209,
  save-fnv `c6c1b46c7d21843b`; census **7/7/0/45/55**.

## Device follow-ups

Reconcile the [device list](#deferred-engineering) with the dated runs before
scheduling hardware. The November 30 session left the exposed/occluded capture
comparison, matched P4 latency, X4 real runs, P5 bloom and cadence, G8 R10,
G7 pose spans, synchronization validation under load and S4 offscreen smoke.
The December 1 session records the editor sequence and the lighting and pitch
decisions. The December 4 CD-05 run leaves free-look with audio and frame
limits to the owner. The [release checklist](ALPHA-PORTABLE.md#windows-and-gpu-checklist)
and DE-4 physical-device evidence remain separate gates. See the
[session records](README.md#document-history) for measurements.

## Audit inventory

Find the [foundation findings](#2a-the-foundation-audit--fa-01fa-27-at-the-december-7-baseline),
[closed-audit residuals](#2b-qualified-remainders-from-closed-audits-counted-closed-recorded-residual-work)
and [deferred December items](#2c-dec2-program-leftovers--owner-gated--parked--queued).

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/REMAINING-AUDIT-ITEMS-2026-12-07.md)

### 1. The audit inventory — what each audit was, and what happened to it

| Audit | When / tree | Items | Final state |
|---|---|---|---|
| Pre-handover programs (strict-audit-IV `096f8d9`, INDEPENDENT-AUDIT `be910bf`, the per-crate sweeps) | Nov 27–28 | ~172 register rows (A/B/Q/CA/T/NEW) | **Retired by the owner's clean-slate handover 2026-11-28/29** — closed by owner decision, not by completion. ~100 rows were frozen short of closure ("dispositioned" ≠ closed) and were never re-adjudicated; the two later full-project audits (Nov 29/30, Dec 6) re-covered the same surfaces at later trees, so the frozen rows are superseded-as-record. Only T13/T14 were subsequently closed (via project-review PERSIST-05). **Live descendants carried in §2.E** (rig bars, parked boundaries, deferred ideas, the lane-t19 question). |
| Project review (`audits/project-review.md` + REVIEW-REGISTER.md) | Nov 28, `a21f625` | 38 findings | **38/38 LANDED (VERIFIED), zero open.** AUDIT-1..11 all ACCEPT/ACCEPT-WITH-NOTES, every material audit note corrected in-tree. Open tail is not findings: the rig bars and parked boundaries (→ §2.E). |
| nov29audit (`docs/nov29audit.md`, branch-only) | Nov 29–30, `8572b3d` | 109 findings (12 P2 / 33 P3 / 64 P4) | **109/109 closed at the owner ceiling** (108 landed + SHELL-05 superseded-by-CLI-evolution). Closed by: 2 seat-executed CI/docs PRs, na1–na5 (10), P3 waves na6–na17 (32), na25 (1), P4 waves na18–na24 (64). **12 qualified remainders → §2.B** (counted closed, recorded residual work). **Branch deleted 2026-12-07** after the item-by-item cross-reference verification — every remaining item captured; the CA-14 design record that rode the branch restored to the repo at `crates/engine-renderer/src/scene_contract_design.rs` |
| dec2 trio → `dec2consolidated.md` (CD-07 ADOPT) | Dec 2, `5c9d9d9` → executed to Dec 5 | 82 canonical rows (39 F / 18 CD / 6 C / 12 W / 7 R) | **61 resolved** (33 findings via PRs #141–#188 or ratified record; 10 CD decisions; C0–C3+C5; W1–W10+W12; D0/D1/D2; R4-1a; R0/R1). Register-lag closures verified via merge history: #166 (CD-03), #183 (F-38), #187 (F-31), #188 (F-37). **Not resolved: 21 rows → §2.B/§2.C.** |
| Foundation audit + continuation (F01–F21 + F22–F27) | Dec 6, `41bb7d6` / `3dab8db` | 27 findings | **27 open at the December 7 snapshot** — the historical code-side list → §2.A. (E-4, in flight, absorbs parts of FA-01/FA-09/FA-12.) |
| [Dependency rulings](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) (#201) | Dec 7, `d91d06a` | rulings, not findings | Governs §2.D (the dependency end-state). Also **closes dec2's CD-09 scripting-ladder gate by ruling** (rhai removed from the ladder; `wasmi` never a dependency). |
| Review-campaign AUDIT-1..10 (process audits of landings) | Nov 28–29 | verdict registers | All ACCEPT-class; pin-recompute/per-binary audits of the landing chain — no remaining items. |

---

### 2. THE REMAINING ITEMS

#### 2.A The foundation audit — FA-01…FA-27 at the December 7 baseline

Grouped by the audit's own readiness table ("when this must be fixed").

| ID | One-line (from the audit) | Severity/status | Notes |
|---|---|---|---|
| **FA-05** | A successful document save can make the project fail to reopen — admission (constructor/`with_object`) omits the reader's 4,096-reference limit and 65,536-object cap; an accepted journal revision the next open refuses | High, **reproduced** | Before relying on authored data |
| **FA-06** | Interrupted asset publication can permanently block reimport — bytes written directly to the final hash name; a prefix there reads as `Corrupt` on retry | High | Before valuable data |
| **FA-11** | A verified campaign backup omits imported asset files — `assets/<hash>` payloads not captured; restore yields `AssetError::Missing` | High for editor projects, **reproduced** | Before valuable data |
| **FA-20** | Restoring an editor project to its original folder can be refused as relocation on Windows (extended-length/verbatim path-spelling mismatch in the binding comparison) | High on Windows, **reproduced** | Before valuable data |
| **FA-21** | The durable root descriptor loses native path information (`to_string_lossy`) — distinct roots can acquire the same stored spelling | Confirmed from source | Before valuable data |
| **FA-22** | Some valid campaigns cannot produce a verified backup — manifest reader caps the campaign ID at 1,024 bytes vs the canonical 65,536 | Backup compat, **reproduced** | Same acceptance suite (continuation) |
| **FA-14** | Mesh import ceiling applied after the allocation — the whole user-selected file is read synchronously before the 64 MiB length check | High for editor responsiveness | Before expanding import/viewport |
| **FA-15** | Local HEAD and backup manifests read without a byte bound — a damaged store consumes memory ∝ a stray file | Confirmed from source | Before expanding import/viewport |
| **FA-16** | Asset verification allocates a second full copy (whole-file read to hash, even on verify-only/reimport paths) | Confirmed from source | Before expanding import/viewport |
| **FA-18** | Viewport drags depend on how SDL groups events into frames — press+release in one poll leaves `drag_in_flight=true`; same sequence split differently commits different edits | Confirmed, **replayed** | Before expanding import/viewport |
| **FA-23** | Duplicate-name checking scans all preceding JSON members — O(N²) before subset admission (28/120/496 comparisons at 8/16/32 names) | Import scalability, **measured** | ≡ noted-but-deferred at imp1 (Dec 1) — see §3 |
| **FA-04** | Replay portability — host sin/cos in player/adversary patrol; ordinary turned movement lacks the byte-identity guarantee | Known, open at the house-principle level | ≡ dec2 F-27's resolved finding; FA-04 is its live residual — see §3 |
| **FA-17** | An admitted animation clip can return NaN at its own authored keyframe — `p0 + (p1−p0)·α` overflows before the multiply (±f32::MAX keys) | **Reproduced** | Before portable-replay/finite-output claims |
| **FA-02** | Performance evidence can pass without a run — the summarizer exempts double-run routes; a header-only TSV certifies "no defects" | Confirmed (verifier defect) | Before new measurements justify optimization |
| **FA-03** | Stale build provenance — the stamp watches the slice package + git refs, so an unstaged edit in engine-core changes the binary while the stamp reads clean | **Reproduced** | Before new measurements |
| **FA-09** | Two measurement packages have stale lockfiles (`perf-w2-10k-cell`, `perf-w5-paired-60hz` fail `--locked`; built without it) | **Reproduced** | **RESOLVED by E-4** (#202: the W5 regen in-lane + the standalone W2 re-resolution `8ee2d3b`) |
| **FA-12** | The W5 persistence baseline silently skips its worker fault tests — `pp_b4_worker` invoked with `crash-test-seams` only; the fault cases need `test-support` | Confirmed | Confirmed still open after E-4 (the lane's W5 work was the CD-18 budget re-run; `scripts/perf-baseline.sh` untouched) |
| **FA-07** | Opening a document scales with unrelated history — the parent-record walk from the campaign head (1/17/257 reads at 0/16/256 unrelated records) | Confirmed, **measured** | Before scaling history/streaming |
| **FA-08** | Skeletal asset slots accumulate after release — N admit/release pairs can leave N retained slots at zero occupancy | Confirmed from source | Before scaling |
| **FA-19** | The frame visibility planner compares every material range × every surviving span (2,048/32,768/524,288 checks at 64/256/1,024 groups for 32/128/512 outputs) | **Measured** (CPU) | Before scaling grouped rendering |
| **FA-24** | Repeated saves of an unchanged document add durable history — 129 unchanged saves kill undo-after-reopen (the bounded recovery walk's revision allowance) | **Reproduced** | Continuation; affects undo after reopen |
| **FA-25** | Rotation can publish an ownership manifest its own reader refuses — serialization/publish without checking the 1 MiB / 65,536-name caps | Confirmed from source | Continuation; long rotation histories |
| **FA-26** | A dormant NPC can still expose a stale live memory view — `capture_dormant` leaves the `live` entry (mixed is_dormant/is_active/live-score state) | **Reproduced** | Continuation |
| **FA-27** | Reading shared reputation inspects unrelated NPC history — 0/64/1,024/4,096 records visited per query with zero candidates | **Measured** | Continuation |
| **FA-01** | The status page describes the dependency campaign as executed to its end state (incl. `ash`/`rusqlite` removal) while both remain declared | Confirmed | **Half-resolved by E-4** (`rusqlite` actually gone since #202); completes with E-5/E-6 + the README truth-up |
| **FA-10** | Sample-only changes bypass the tests that consume them — `sample/**` absent from both CI paths filters; `sample_alpha` runs only in heavy g1 | Confirmed from source | Maintenance |
| **FA-13** | Redundant public names for one editor operation — two enum variants, three type names, two equivalent apply methods, no distinct consumer | Low | Maintenance |

#### 2.B Qualified remainders from closed audits (counted closed; recorded residual work)

**From nov29audit (all counted within 109/109):**

| ID | Recorded remainder | Status |
|---|---|---|
| NOV29-PERSIST-02 | The broader "literal chain-reads streaming restage" stays **PARKED, owner-dispatch only** | ≡ IDEA-BOARD §2 P5 boundary #3 — one item, see §2.E |
| NOV29-PERSIST-17 | The `read_record` twin was **not converted** — an unlocked record-read surface is an owner decision | Owner decision pending |
| NOV29-PERSIST-14 | The rotation classification copy remains (the journal stays the live handle until the flip); eliminating it is an owner call | Owner call |
| NOV29-PERSIST-08 | The index-map arm not taken — a future map must be earned by a production caller | Informational |
| NOV29-PERSIST-12 | One fixture helper is total by construction rather than `Result` (rationale recorded) | Informational |
| NOV29-SLICE-11 | `DemoWorld` log/counters **unbounded by design**; a ring needs a versioned domain bump + accepted repin | Parked-by-design |
| NOV29-CORE-06 | Renderer-side typed mesh admission recorded as follow-up material (compat path keeps the bounded-palette check) | Follow-up material |
| NOV29-SHELL-10 | fifo→Fifo unification **owner-rejected-for-now**; would ride DECISION-E10 D-6 in a future presentation-options cleanup | Rejected-for-now |
| NOV29-SHELL-20 | Duplicate transitive version families (syn 2/3, hashbrown ×3, foldhash ×2) still present; "re-check at the next dep touch" | ≡ §2.D — most leave with E-4 (rusqlite tree) and E-6 (naga's indexmap) |
| NOV29-DOCS-09 | The superseded-push-cancels half: the forced-pair evidence collection plan never executed | → §2.F |
| NOV29-RENDER-10/-11/-12/-13/-16/-18 | Source fixes landed; the **device legs remain owner-rig**, never explicitly closed (CD-05 plausibly exercised some, unrecorded) | ≡ §2.E rig-bars family |
| NOV29/m5a — image decode / the WorldMaterial route | Image decode (PNG/JPEG) is OUT of the glTF subset **by recorded choice** — typed refusals; "the dependency question correctly routed to a future lane/owner decision if authored images are ever wanted"; the WorldMaterial route is the image-decode lane's | Deferred product/dependency decision (m5a, PR #135) |
| NOV29/m5c — the per-frame lit-mesh route | "An engine-renderer follow-up for the owner's list (the box gizmo covers the live drag — NOT M5-blocking)" | Renderer follow-up, unassigned |

**From dec2 (unassigned standing risks — no lane, gate, or remedy ever assigned):**

| ID | One-line | Status |
|---|---|---|
| D2-F-26 | Panic surfaces on public paths: four pipeline `expect`s (`pipeline.rs:2311/2377/2517/2863`), the spine's deliberate loud panics (with `try_*` mirrors), animation pub-path asserts (by design) | Open, unassigned (GLM §13.5 standing risk) |
| D2-F-32 | Family-prefix triplication in persist (`composite_manifest.rs:66`, `session_anchor.rs:60`, `dark_reachability.rs:88`) — pinned, fail-closed, drift test-caught only | Open, unassigned |
| D2-R4-debug | The deterministic-debugging fixtures line (capture project revision, scripted input, tick fingerprints, repro metadata) — named in the roadmap, never assigned a lane | Open, unassigned |
| D2-CD-08 | Goal posture: confirm "most optimized" stays within the tie-break law (determinism/correctness outrank speed) — executed as recommended, never formally ruled | Unruled confirmation |
| D2-CD-16 | Phase ordering (cleanup → data model → triad → breadth → differentiators → platforms) — executed as recommended, never formally ruled | Unruled confirmation |
| D2-S-03…S-07 | Baseline adjuncts never dispositioned: S-03 product/diagnostic binary separation; S-04 persist public-surface API tiers; S-05 protocol-literal documentation check; S-06 legacy overlay builders as oracles; S-07 external evidence-retention policy | Undispositioned |

#### 2.C dec2 program leftovers — owner-gated / parked / queued

| ID | One-line | Held by | Resolving looks like |
|---|---|---|---|
| D2-F-24 / CD-14 | `WIRE_MAXIMUM = u64::MAX` documented-but-unenforced; composition boundaries must remember `restore_with_limits` | Unruled; "leave open until the v2 anchor lands; then mandatory" | Make limits mandatory at the crossing once the v2 anchor lands |
| D2-F-25 / CD-15 | 2²⁰ traversal ceilings on walks/discovery/descents — fail-closed, typed | Parked watch item | Raise/configure only with measured rationale at first long-campaign symptom |
| D2-F-29 / R4-1b | R8 admission tier with zero in-tree consumers (staged for glTF skinning) | Owner-gated: the owner names the driving interaction | The glTF skinning subset (bounded skin/animation import, CPU-oracle equivalence, pose digests pinned cross-crate) — also closes NOV29-CORE-06's follow-up |
| D2-C4-glTF | `app/gltf.rs` natural-seams split (container / JSON+base64 / validation / mesh / mapping / fixtures) | Queued on the owner-gated dispatch ruling | Ownership map → pure-move split, byte-identity proof, one public entry + one typed error vocabulary |
| D2-C4-carriage | The §2.4 candidates ride feature work: `player.rs`, `pipeline.rs`, `ancestry_accounting.rs`, `persist_demo.rs`, `encounter_demo.rs`, `main.rs`, `vulkan/frame.rs` + the seven S-01 census rows | Same ruling | Per-file ownership maps when a feature lane touches the file |
| D2-C4-spine | `spine.rs` (~90 batteries) — split **last**, behind pure-move + byte-identity proof | CD-02's ruled order | Split last, all feature configs compiling, counts + fingerprint/save pins unchanged |
| D2-D3 | Multi-object/selection/asset-instance features onto the D2 editor core | Owner-gated at the R2 staircase gate (D2 landed as #184) | The D0 contract's steps, each with migration fixture + failed-migration non-destructive test + save/reopen equivalence + undo/recovery evidence |
| D2-R4-1c | Deterministic physics v0 seeded from `collision.rs` + the character controller (fixed-order, integer-first, sqrt-only) | Owner-gated (same R4 gate) | Rigid prisms + impulses, sleeping islands, fixed-tick inside the spine fingerprint perimeter |
| D2-R5 | Measured optimization — selection from W1–W12 only; renderer arc A → bindless, multithreaded recording, GPU-driven culling | Queued (no landing recorded); CD-18 budgets bind every landing | One mechanism at a time behind a differential oracle, bit-compared, under the CD-18 gates |
| D2-R5-arc-A | Parked renderer follow-ons: the R7 span writes (parked behind the G4 fence) and the R4 whole-object clamp (parked, re-open condition recorded) | Parked | Complete arc-A's four-step material-count migration first, then reopen under the recorded conditions |
| D2-R6 | Asset pipeline (BCn first), UI toolkit, renderer arc B, 2D pass family, editor hardening; then the determinism cash-ins (lockstep/rollback, time-travel debug UX, server-side replay verification) and platform breadth | Per-item owner-gated | Each item needs its own owner approval + demonstrated project requirement (+ CD-09/CD-10-class approvals where applicable) |
| D2-F-35 / CD-06 / R3 | Location-bound projects as a UX cliff (recovery-path wording never surveyed end-to-end) + the alpha prepared-not-released | CD-06 closed-until-M5-gates; R3's Windows-walkthrough + physical-GPU legs owner-rig | The clean-Windows walkthrough on the exact release tree + both semaphore branches on the physical GPU; then the distribution decision; then first-run sample authoring |
| D2-CD-12 | Scratch-key entropy (F-11's doc half landed; the entropy-source strengthening parked) | Parked | Strengthen within the zero-dep pillar only if scratch transport crosses a trust boundary |
| D2-OD-7 | Asset retention/GC — none in D1 (files never deleted); the bounded-sweep policy | Owner-gated (outside the D0/D1 ratification) | A separate owner-ruled retention/GC policy + bounded-sweep design |

#### 2.D The dependency end-state — ruled 2026-12-07, in flight (FUTURE-DEPS-AT-SCALE)

The end state: every crate hand-rolled or path-internal **except the SDL3
carve** (`sdl3`/`sdl3-sys`/`sdl3-src` + `bitflags`/`libc`/`windows-link` + the
C build toolchain).

| Item | Status | What remains |
|---|---|---|
| **E-4 — the rusqlite elimination (Shape B)** | **LANDED** — PR #202 merged 12:18:43Z at `26498ea`, CI 20/20 on the final head `f769f0e` (run 47815111817) + the merge-push run 20/20 on main (47818762188); lane closed clean at 13:0xZ (zero unresolved stop-and-records; report `depelim-e4-f769f0e.md`); an independent two-reviewer loop produced the corrective `172bf08` (+142/−109, 7 files) narrowing the `unsafe_code` exception to the FFI module only + backup parity | Resolved: the rusqlite tree (8 crates; lock 70→55), NOV29-SHELL-20's rusqlite-side duplication, FA-09 (both lockfiles), FA-01's rusqlite half. **Census pinned at 7/7/0/45/55** — the default shape now equals the no-sqlite shape: SQLite functionality at zero registry-crate cost |
| **E-5 — the ash elimination** | L1 landed (#199, the sdl3 re-point); design ratified (DE-3) | L2..n migration lanes per the ratified design; **the final landing carries the DE-4 owner-rig gate** (capture byte-equality, GPU timestamps, allocation census, CD-05 corner route on the physical GPU — no merge before the rig session) |
| **E-6 — the hand-rolled WGSL shader compiler** (DE-6 reopened) | RULED (the full replacement, not the blob demotion) | **Sequencing law: begins only after E-5 completes and DE-4 closes** (E-5's verification rides on SPIR-V pins staying still). WGSL-only; first step migrates the four legacy GLSL scene/overlay pairs (43 authored shader files / 1,604 lines / ~21 .spv modules). Closes its own owner-rig pixel-identity gate |
| **The house WASM interpreter (Wave-2)** | RULED (never `wasmi`; `rhai` removed from the ladder) | Dispatched once the data-safety lanes are in flight; fully disjoint; the official spec suite as committed test data + differential fuzzing against the `wasmi` dev-only oracle; **this ruling closes dec2's CD-09 scripting-ladder gate** |
| The SDL3 carve | RULED (the sole sanctioned registry surface) | Nothing — standing |

#### 2.E The inherited owner-side queues (from the frozen/review eras — still live)

**The open owner-rig bars** (IDEA-BOARD §1; the rig is the authority):

| Row | Bar | Note |
|---|---|---|
| 1 | G2/R6 FrameSubmit-fault witness — end-to-end transactional-admission witness on a validation-enabled device | Also settles two ratifications' device legs (D-G1-2) |
| 2 | G1 FrameSubmit-fault exercise + surface bars — against the landed capture-publication boundary | — |
| 6 | G4 replacement-peak + palette census — device scene-replacement peak vs `resident_device_bytes` | — |
| 7 | G6 skinned-vertex GPU comparison + `census_composition` | — |
| 8 | G7 pose-half span writes — the G4 F-2 fence (`skinned_draw.rs` MATERIAL_COUNT territory) | ≡ D2-R5-arc-A's parked span-write family |
| 9 | G8/R10 acceptance battery on device — three-arena growth, slow slot, >64 MiB stream, error-between-chunks retry | — |
| 10 | P1 Windows MediumSource re-run — real-I/O injection on the rig | — |
| 11 | P3 Windows public-API re-run — the bound-backup/restore arm | — |
| 13 | P5 bloom/cadence calibration — pod-measured only, `[ASSUMPTION]` label standing | ≡ P5 parked boundary #4 |
| 18 | X4 populated-route real-run series — the four-quantity RouteSeries split | — |
| **+W11** | dec2's `editor-cold-interactive` physical sessions (first usable frame, input-to-present, steady-state, VRAM + the offered maximal free-look run) | The harness + pod session landed (#180); the physical legs remain owner-rig |
| residuals | Row 3 (receding-checkerboard capture), row 4 (device world-material chain), row 16 (GPU frame-time percentiles — the retained-vs-regenerated half) | Partial |
| family | The NOV29-RENDER-10/-11/-12/-13/-16/-18 device legs | Same owner-rig class; never explicitly closed |

**Parked boundaries (decisions proceed; ratification may extend, never silently):**
- **P5's five** (DECISION-P5 §4): the generic-append family gate; ledger tiering past segment/sketch budgets; **the literal chain-reads streaming restage (≡ NOV29-PERSIST-02 — one item)**; the bloom/segment/cadence calibration (≡ rig row 13); the journal decoded-history generational bound.
- **G8's two revisitable parameters**: D-G8-1 (the 16 MiB growth budget), D-G8-4 (the scene-swap family boundary).

**Deferred engine ideas** (IDEA-BOARD §3): §3.2–3.9, §3.11, §3.12 open as future work (§3.1 lit-material and §3.10 landed).

**The lane-t19-animation question**: the stale pre-handover RUNNING row — integrate the lane's preserved work or retire it under the clean-slate plan; no action without owner direction.

#### 2.F CI health / watch items

| Item | Status |
|---|---|
| The audio-flake load-sensitivity battery | Candidate audit item (2 recorded occurrences, rerun-green both) — "a load-sensitivity battery on the CI runners; never a test weakening" |
| Known flake classes (rerun-once, never weaken) | macOS contention (6 occurrences — most recently #193); macOS spine-flatness timing; the Windows config-batteries filesystem-state gate |
| NOV29-DOCS-09's forced-pair evidence | The superseded-push-cancels half of the concurrency ruling — the collection plan (forced-pair run logs) never executed |

---

### 3. The dedupe map — repeats consolidated (the same item across audits)

1. **The parked streaming restage**: NOV29-PERSIST-02's broader scope = IDEA-BOARD §2 P5 boundary #3. One item (§2.E).
2. **Device-leg verification**: NOV29-RENDER-10/-11/-12/-13/-16/-18's owner-rig legs = the IDEA-BOARD §1 rig-bars family = W11's physical sessions. One class (§2.E).
3. **Replay portability**: dec2's F-27 was resolved; FA-04 is its live residual (the foundation audit itself cites F-27). One item (§2.A).
4. **The O(N²) duplicate-name scan**: FA-23 = the imp1 riding-minor noted at its site (Dec 1, "bounded O(n²) duplicate-member scan noted at its site"). One item (§2.A).
5. **Duplicate transitive families**: NOV29-SHELL-20 = the dependency end-state — hashbrown/foldhash leave with E-4 (the rusqlite tree) and naga's indexmap with E-6; syn 2/3 is build-graph only. One item (§2.D).
6. **The scripting ladder**: dec2's CD-09 gate is **closed by the 2026-12-07 rulings** (rhai removed; wasmi never a dependency) — its remaining work IS the interpreter arc (§2.D), not a separate decision.
7. **The distribution/installer question**: D2-F-35/CD-06/R3 is the standing "installer/Windows-alpha" queue item — one program (§2.C).
8. **Span-write parking**: rig row 8 (G7 pose-half) = D2-R5-arc-A's parked R7 span writes (the G4 fence). One family.
9. **The bloom/cadence calibration**: rig row 13 = P5 parked boundary #4. One item.

---

### 4. What was resolved and dropped (the accounting)

| Audit | Resolved | How |
|---|---|---|
| Project review | 38/38 | 27 packages + the bc1–bc7 bonus wave; AUDIT-1..11 all ACCEPT-class |
| nov29audit | 109/109 | 108 landed (2 seat PRs + na1–na24 waves) + SHELL-05 superseded; 10 qualified remainders extracted to §2.B |
| dec2 | 61/82 rows | PRs #141–#188 (+#166/#183/#187/#188 verified via merge history); C0–C3+C5; W1–W10/W12; D0/D1/D2; R4-1a; R0/R1; 10 CD decisions |
| Frozen pre-handover | retired by owner handover | ~100 rows frozen short of closure, superseded-as-record; T13/T14 closed via PERSIST-05; live descendants in §2.E |
| The ratification queue (NEXT-STEPS §4) | **complete** | All seven DECISION docs OWNER-RATIFIED 2026-11-30 — dropped from remaining |
| Dependency elimination | 4 of 5 targets + the ZERO | E-0–E-3 + E-5.2-L1 + **E-4** landed (#189–#195, #199, **#202**); local-only registry crates = 0 since E-2; census 15/7/0/51/70 → **7/7/0/45/55 pinned at main**; **`ash` is the sole remaining registry dependency** |

---

### 5. Epistemic notes

- This is a **records consolidation, not a fresh audit** — dispositions are
  taken from the maintained registers, cross-checked against `origin/main`
  where the registers lag (the four dec2 register-lag closures were verified
  via merge history; the nov29audit 109/109 is the register's own closing
  reconciliation, which dec2 expressly declined to re-certify locally).
- The foundation F01–F27 states were re-verified against current main
  (2026-12-07): zero production landings since the audit trees; FA-09's W5
  half and the branch's census/pin companions are in E-4's committed tree.
- The ID collision is real: foundation `F24–F27` and dec2 `F-24/F-25/F-26`
  are **different items** — hence the FA-/D2- prefixes throughout.
- Sources: `docs/dec2consolidated.md` + `dec2campaign.md` + `dec2rulings.md`
  + `GLMForwardPlanDec2.md` (on main); the nov29audit trio (branch
  `docs/nov29audit` — **deleted 2026-12-07 after the item-by-item
  cross-reference verification**; its remaining-item content is captured
  herein, and the main-referenced CA-14 design record that rode the branch is
  restored to the repo at `crates/engine-renderer/src/scene_contract_design.rs`);
  `docs/engineering-excellence/{FINDINGS.md,
  REVIEW-REGISTER.md, IDEA-BOARD.md, NEXT-STEPS.md, FOUNDATION-AUDIT-*.md,
  FUTURE-DEPS-AT-SCALE.md}` (on main); `docs/depelim-{campaign,rulings}.md`
  (on main).

## Implementation and acceptance

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DEVELOPMENT-PLAN.md)

| Where to start | Work product |
|---|---|
| [1. Dispatch and integration](#1-dispatch-and-integration) | Critical paths, file ownership, test commands and handoff |
| [2. Editor data](#2-editor-data) | Scene admission, asset publication, history, backup, binding and an integrated recovery test |
| [3. Import and simulation correctness](#3-import-and-simulation-correctness) | Input ordering, numerical portability, animation, retention and bounded work |
| [4. Measurement and CI](#4-measurement-and-ci) | Trustworthy run evidence, workload portfolio, CI triggers and contention |
| [5. Dependencies and gameplay](#5-dependencies-and-gameplay) | Vulkan, shader compiler, interpreter, reference interaction and replay |
| [6. Qualification and distribution](#6-qualification-and-distribution) | Device matrix, release decision, first run and platform-specific packages |
| [7. Structural and deferred engineering](#7-structural-and-deferred-engineering) | File splits, persistence policies, renderer migration and deferred ideas |
| [8. Product expansion](#8-product-expansion) | Authoring tools, determinism features, content and platform investments |
| [9. Coverage and evidence](#9-coverage-and-evidence) | Source reconciliation, closed items, acceptance and resumption |

### 1. Dispatch and integration

**Critical paths.** Dispatch Wave-1a and Wave-1b on the owner's word. They share a project format and acceptance corpus, so agree the inputs, asset identity and saved-revision contract before either writer changes code. They can proceed in disjoint files. E-5 already has an active implementation lane. When the safety lanes are in flight, Wave-2a can build the standalone interpreter. Wave-2b owns the deliberate replay pin change. Wave-2c takes the import path once its shared files are released. Wave-2d qualifies the measurement machinery before M5 uses its results. File overlap determines concurrency within these groups. The owner-rig session for DE-4 precedes all E-6 work. Gameplay integration of WASM and first-run sample creation have post-alpha gates. No calendar date is assumed. [Register](PROGRAM-REGISTER.md) · [Dependency sequencing](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings)

| Handoff | Producer → consumer | What the consumer needs |
|---|---|---|
| Scene/backup contract | Document writer → backup writer | Canonical enumeration of referenced asset identities for the agreed recoverable scope, a v1 fixture, a v2 fixture with shared art, and expected hashes. Agree whether a retained undo revision can reach art beyond the head. Record that scope before calling a backup complete. |
| Publication/import | Asset writer → importer | Final-name publication and retry semantics, a typed missing/corrupt distinction, and a bounded verify/read interface. Both lanes touch `app/scene/assets.rs`. Assign it to one writer at a time. |
| Structural edits/UI | Project service → hub | Table of operations, IDs and outcomes including delete-to-empty, undo, stale parent, unknown save and restart. Release `service.rs` and `hub.rs` before consumer rewiring. |
| Performance evidence | Harness writer → feature teams and rig operator | Negative and positive verifier fixtures, exact build identity, comparable baseline manifest and route commands. Keep both variants and raw rows. |
| Renderer | E-5 → physical operator → E-6 | Frozen shader inputs, old/new captures, device timestamps and allocation counts, a DE-4 decision, then exclusive ownership of shader pins. Schedule renderer optimization outside the same files. |
| Shared infrastructure | Each lane → integration lead | Intended edits to Cargo manifests/lock, CI workflow, count-gate script, public re-exports, pins and records. Serialize these files even when implementations build independently. |
| Release | Integration lead → owner | Exact candidate, exercised and missing legs, clean-machine report, physical device evidence and recoverable-project corpus. Valuable-data approval and binary distribution are separate decisions. |

**At dispatch.** Verify the current base against `origin/main`, read the live register, applicable owner brief and later rulings. Relay-spawned sessions also check their lease and file ownership in the campaign state. Allocate a dedicated worktree. Write down the invariant, affected public entry points, proposed files, dependent writer, predecessor, and first command that exposes the gap. For unassigned findings below, propose the assignment in the existing register. If a later tree already satisfies the invariant, cite its merge, test and fresh result, and retire the duplicate.

**At implementation.** Run the failing case at the base, retain its output, and compare the candidate with a slower or previously accepted oracle. Take the smallest reviewable slice that works through the public caller. For a disk change include previous-format reads, interrupted writes, retry, concurrent or stale writers where supported, and the on-disk state after refusal. For a hot-path change count actual operations and allocations over the named workload. For a hardware change carry a software correctness test and book the hardware witness where required. An unexplained byte difference blocks the landing. An intentional migration gets old/new fixtures, scope and owner authority.

**At review.** Run the targeted commands below from the repository root with the pinned toolchain. Select the applicable targets and feature combinations. Inspect result counts and test names so that a successful empty filter cannot stand in for a witness. The workflow is authoritative for platform and shard commands. Report passed, ignored and result-line counts in the same units. Fold the latest main before landing, rerun gates on the actual candidate, and hand the lead the exact revision and evidence for the register's 20-check review. An interrupted implementation resumes from its worktree, failed fixture and last recorded command. [CI workflow](../../.github/workflows/engine-ci.yml) · [Engineering requirements](../../AGENTS.md)

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p engine-core -p engine-animation -p engine-shell
cargo test --locked -p engine-persist --features composite-test-fixture
cargo test --locked -p engine-renderer
cargo test --locked -p engine-slice --lib app::
cargo test --locked -p engine-slice --test sample_alpha --test replay_fixture
cargo test --locked -p engine-slice --no-default-features --features sqlite --test cli_corpus app_creates_and_reopens_a_project_in_separate_processes -- --exact
cargo run --locked -q -p engine-slice -- --fingerprint-selftest
cargo run --locked -q -p engine-slice -- --save-selftest
bash scripts/ci-count-gate-selftest.sh
bash scripts/ci-docs-gate.sh
```

Repeat the self-tests and compare output, then compare against the pins on that revision. Run the relevant local-only, SQLite-only, presentation-only and default configurations. Run the dependency census on its prescribed Linux configuration. Run GPU/SQLite crash tests with the workflow's actual features and environment. Reproduce a timing failure under the recorded load before attributing it to the change. Revert or revise an unlanded candidate by returning to its last verified state. Preserve valuable source data, format fixtures, golden outputs and raw measurements throughout review.

### 2. Editor data

#### Wave-1a — one document accepted by editing, saving and reopening

**Owner surface.** `engine-slice/src/app/scene/{document,assets}.rs`, `app/scene.rs`, `app/service.rs`, and the edit-operation consumers by file agreement. Start with the public constructor, replacement, create and save paths and the production decode limits. A scene can currently be persisted with a legal identity and an unreadable payload. The audit's 4,097-reference case exposes that gap without a graphics device. [Document implementation](../../crates/engine-slice/src/app/scene/document.rs) · [Service](../../crates/engine-slice/src/app/service.rs) · [D0 contract §§2–8](DECISIONS.md#r2-scene-document)

1. **FA-05.** Build fixtures for zero objects, the born crate, v1 upgrade, duplicate or out-of-order identities, exhausted ID watermark, empty/oversize name, nonfinite translation, repeated/unsorted references, and max/max+1 for object count, per-object references and derived asset union. Exercise 4,096 and 4,097 references on the same ID. Include 65,536 and 65,537 objects at the value boundary without repeatedly copying a growing scene. Use the fixed decode reserve as a separate budget. Feed accepted values through encode, bounded decode, save, close and normal reopen. On rejection assert old head, object and asset references remain readable.
2. Reuse one admission rule per invariant from construction through mutation and save. Preserve canonical byte ordering, the stored watermark and exact v1 embedded bytes. A forged candidate through a public caller still has to pass the service's successor checks. Compare the old fixture hashes. Oversize and truncated reads must refuse before reserving resources proportional to an invalid count.
3. **FA-24.** Save one meaningful edit, then save the identical v2 document 129 times. Observe head identity, revision count, byte content, dirty state, undo depth and undo-after-reopen. Implement the ruled unchanged-save no-op at the writable service boundary. Preserve the distinction between an already-stored value and the required first v1→v2 upgrade. Run no-op after stale or uncertain append to prove the write refusal still wins. Test repeated explicit Save, ordinary undo/redo, edit-away-and-back and a real content change after a no-op.
4. **FA-13.** Inventory the call sites for the translation variants, edit type aliases and equivalent apply methods. Select the canonical command, change CLI, UI and tests to it, and document compatibility for any externally committed spelling. Remove redundant internal aliases after their callers move. Compare error precedence, accepted bytes, dirty state and history for numeric editing and drag.
5. **FA-06.** Construct a valid mesh identity, fail writes at temporary creation, partial payload, flush, publication and before scene append. Stage on the same filesystem, verify canonical length/domain/hash, sync through the existing platform protocol and publish a complete file before acknowledging a reference. For an existing final file verify identity before reuse. Cover two registrations of matching bytes, interrupted retry, a pre-existing corrupt final file and cleanup that cannot remove a concurrent writer's valid file. Record exactly which durability tier was achieved. A recovered document must always resolve its acknowledged reference.
6. **D2-D3.** Land structural service operations before expanding panels. Create two objects, delete either, delete to empty, then create again. Persist strictly ordered IDs and a monotonic allocation watermark. Select by ID across reorder/delete/reopen. Exercise undo of a removal after a later allocation and refusal of a stale edit. Add asset definitions shared by instances, transforms/inspector operations, then richer component fields one schema step at a time. For each step carry v1/v2 migration, failed migration that leaves old bytes intact, save/reopen equality, and undo/recovery witnesses. Hand the resulting stable operations to the outliner, viewport and scripting consumers. First-run sample bootstrap and behavior attachment keep their later gates.

**Integration exit.** Save through both hub and CLI paths. Close and reopen in separate processes. Compare IDs, translation bits, hashes, and history with an uninterrupted twin. Kill a disposable writer around the acknowledgment boundary, reopen, and account for each outcome, including an uncertain outcome requiring reconciliation. Archive the project fixtures needed by the backup lane.

#### Wave-1b — a verified backup can recover a project and its art

**Owner surface.** `engine-slice/src/backup.rs`, root binding and session recovery, `engine-persist/src/local*`, `rotation.rs`, and provider tests. Use the existing offline capture lock, chain validation and manifest commit point. Exercise the public project and backup APIs with actual files in scratch project roots. [Backup](../../crates/engine-slice/src/backup.rs) · [Rotation](../../crates/engine-persist/src/rotation.rs) · [Backup and restore witnesses](../../crates/engine-slice/tests/pp_b1_backup.rs)

1. **FA-20 and FA-21.** Drive creation, capture and original-root restore with Windows ordinary and verbatim spellings that resolve to the same location. Include distinct directories, moved copies, and the stored root with an unrepresentable native spelling. Use one comparison/encoding policy at all creation/open/backup/restore readers and writers. Preserve the existing bound-root rule. The register calls for typed refusal of unrepresentable bindings. Test rejection before mutation, Unix non-UTF-8 paths where supported, and decoding existing representable roots. Avoid blanket case folding that equates distinct paths on a case-sensitive volume.
2. **FA-22 and FA-15.** Align the backup manifest campaign-ID limit with the canonical 65,536-byte contract. Test byte lengths 1,024, 1,025, 65,536 and 65,537 through both encode and read. Check non-ASCII lengths in bytes. Derive separate maximum legal lengths for local HEAD and each manifest version. Bound the actual opened stream including one-byte oversize detection. Test short, exact, trailing, oversize and growing files. Instrument the maximum read/reservation on a very large sparse fixture. An invalid backup must leave the source and existing destinations intact.
3. **FA-11.** Bind an ordered, deduplicated inventory of required assets to the captured revision under the existing offline consistency discipline. Stream-copy and verify length and content identity. Publish the manifest last. Give new and legacy backups explicit completeness semantics and test the historical database/journal pair. Verify each payload from the backup alone. Missing, truncated, substituted or unexpected references must yield an actionable refusal before the caller trusts the recovered project.
4. Restore to exclusively claimed destinations. Stage asset files and validate them before declaring success. Fail after each claim, each copy, manifest read and directory sync. On refusal preserve pre-existing files and account for every file created by this attempt. Include aliased destinations, case-equivalent names, bare filenames, second-claim failure, read-only source validation and failure to sync the backup directory's parent on Unix. Recheck the documented power-loss tier separately from ordinary successful process restart.
5. **FA-25.** Validate the *post-addition* ownership list against both 65,536 names and 1 MiB encoded, before publishing it or flipping the active generation. Generate compact boundary fixtures so the test does not perform thousands of real rotations. Exercise one bound at a time and both together. Verify the old manifest bytes, active generation, next ordinary rotation and backup after refusal. Test both retry after interrupted publication and readback after the final legal successful update.

**Joint acceptance.** Keep a source fingerprint, acknowledged head, IDs, object translations, hashes and asset bytes as an oracle. Capture and verify a closed disposable project with two references to shared content and another distinct payload. Move the original out of reach. Restore to its authorized location in a new process, resolve each asset, compare bytes, replay and undo a retained edit, then make a new edit. Repeat with interrupted publication, stale/corrupt input, and a deliberately different destination. Supply Windows and Unix evidence for their respective guarantees. The owner can then decide valuable-data use and product restore exposure. A new identity for project exchange is separate work in §8.

### 3. Import and simulation correctness

#### Wave-2c and the viewport

Start with the static mesh that the current editor accepts. Keep the original GLB, admitted mesh bytes, scene references and previous working mesh as four separate observations. The importer owns parsing and mapping. The asset store owns integrity and publication. Coordinate changes to shared files with Wave-1a. The import row's CD-11 reference concerns persistence semantics already landed in PR #179. FA-23 is the duplicate-name finding in the foundation audit. These two uses of “23” refer to different work. [Importer](../../crates/engine-slice/src/app/gltf.rs) · [Asset store](../../crates/engine-slice/src/app/scene/assets.rs) · [Audit continuation](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md)

| Item | Implementation and regression | Exit evidence |
|---|---|---|
| FA-14, source length | Apply the 64 MiB admission limit to the opened handle before whole-file allocation. Bound the actual read even if the file grows after metadata inspection. Test limit−1, limit, limit+1, empty, truncation and a large sparse input. | Peak allocated/read bytes and typed UI refusal. On failure the form stays usable, the old mesh renders, and the next valid import succeeds. Measure UI latency separately before considering asynchronous import. |
| FA-23, duplicate names | Replace repeated scans over preceding keys with per-object membership that preserves the parser's key equality, duplicate rejection and error ordering. Keep depth, member and byte budgets. Test escaped equivalent keys, duplicates early and late, repeated names in distinct objects, and valid unique names. | At 8/16/32 and larger key counts, compare membership work with the original 28/120/496 comparison series. Record growth and memory, and compare accepted output bytes and refusals to the old implementation. |
| FA-16, asset verification | Feed the existing hash domain incrementally using a bounded buffer. Separate verify-only, reimport and decode callers so only callers that need bytes retain them. Exercise the actual domain prefix, chunk boundary, empty/truncated input and existing corrupt payload handling. | Same identities for sample and corpus across buffer sizes. Report peak verification memory at increasing asset sizes. A failed verify or reimport preserves the working revision. |
| FA-18, input grouping | Feed identical ordered positioned press/move/release events in one poll, many polls, and with focus/capture changes. Preserve edge order through SDL snapshot and editor dispatch. Make one completed gesture one edit, with immediate release clearing a drag even in the first snapshot. | Compare selected ID, translation bits, drag-in-flight, dirty state and undo count across partitions. Cancel, focus loss, motion outside the viewport and inspector focus must match the specified semantics. Run the physical sequence in §6. |

#### Replay and finite output

**Wave-2b / FA-04 / dec2 F-27 residual.** Inventory the five host-trig sites in player look/movement and adversary patrol, their units, angle wrapping, constants, and their authoritative consumers. Compare candidate implementations against the existing deterministic turn math and the numerical requirements for those callers. Keep any common function in a crate both callers can legally consume. Establish fixed evaluation order and behavior on signed zero, quadrant boundaries, large permitted angles and near-vertical pitch. Exercise turned movement, camera direction and patrol, including equivalent runs at different presentation cadences. Compare checkpoint bytes across Linux, Windows and macOS ARM64 in debug and release. Retain the first differing tick and field against the old route. Record old and new engine/state pins and each legitimately affected fixture in the migration rationale. Recheck save bytes and unrelated pins independently. The owner has authorized the named trig change, with measured pin movement. [Player](../../crates/engine-core/src/player.rs) · [Patrol](../../crates/engine-core/src/adversary.rs) · [Register](PROGRAM-REGISTER.md)

**FA-17.** Verify a one-joint clip with opposite-sign `f32::MAX` translations at the first key, exact next key, midpoint and adjacent representable times. Repeat for same-sign extremes, wrapping, ordinary clips and every affected component. Select a finite interpolation fallback for risky intervals or table a narrowed admission contract if existing assets would be refused. Preserve ordinary arithmetic and bits on previously successful samples. Drive results through pose packing and the CPU skinning oracle. Failing this case holds finite-output and skinning claims even if the replay fixture passes. [Clip sampling](../../crates/engine-animation/src/asset.rs)

#### Scaling and representation integrity

These findings sit outside the two first-wave PRs. The lead assigns them independently when their file owners are free. Measure counters at fixed useful work, then time the same cases only where the question is latency. Retain a slow oracle for outputs and refusal behavior. [Foundation audit](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FOUNDATION-AUDIT-2026-12-06.md) · [Continuation](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md)

| Item and source | Development sequence | Acceptance |
|---|---|---|
| FA-07, `app/scene.rs` | Count record reads by the latest-document lookup alone for 0/16/256 unrelated revisions, a runtime-only legacy root, and a migrated document. Design a validated latest-scene locator tied to a proven head or checkpoint. Specify stale, missing, invalid and interrupted locator handling and a compatible historical lookup. Keep undo history recovery independent. | Recover the same authored bytes at every K. Record first legacy open, subsequent opens, repair, publication cost, and actual reads separately. Compare with the measured 1/17/257 sequence. A locator cannot authorize an unverified revision. |
| FA-08, `engine-animation/src/asset.rs` | Hold one live asset and churn unrelated admissions/releases, then release everything. Count slots, occupancy, high-water memory and operations. Design reclamation or slot reuse with generation-safe handles. Define generation exhaustion, double release and arena ownership. | Every stale handle refuses even after reuse. Re-admitted assets produce identical poses. Measure increasing N at fixed live set and record retained capacity and lookup work after churn. |
| FA-19, renderer frame visibility | Generate sparse, dense, overlapping and disjoint span/range cases. Count range×span comparisons and actual draws. Trace range ordering before choosing a sweep or indexed lookup. Restore the old draw/material order and force the clipping cases at boundaries. | Differential equality for visible spans, draw order and material ranges, including zero draws and complete overlap. Re-run 64/256/1,024 groups against the audited comparison counts. Report memory and all-visible worst case separately. |
| FA-26, `npc_memory.rs` | Capture a dormant witness while it still has a live score, with distinct new records. Compare ordinary deactivation with recovery-only construction. Make active/dormant/live representations agree in a single transition, or refuse a disallowed transition before mutation. | Read state and scores through every public view. Activate again, repeat capture, save/reopen, and compare with an uninterrupted twin. Preserve the single retention order. |
| FA-27, `npc_memory.rs` | Measure shared-reputation fold visits at 0/64/1,024/4,096 unrelated records and a fixed number of candidates. Use ordered candidate/classification data where it can prove equivalent inclusion and checked-add order. Test mixed pending/confirmed state and overflow. | Candidate results, refusal and overflow match a linear oracle. Measure update, rebuild and memory cost as well as reads. Combine source ownership with FA-26 while keeping the two regressions independent. |

### 4. Measurement and CI

#### Wave-2d — repair the evidence chain before using it to qualify M5

1. **FA-02.** In a scratch manifest feed the summarizer a header-only double-run TSV, a missing output, one run, duplicate run labels, nonzero exit, missing comparison verdict and a genuine mismatch. Require a nonzero verification result per invalid case. Supply a positive pair and known deterministic outputs. Prove normalization still preserves real differences. Check route coverage and trial counts in the final manifest so missing data cannot become a zero measurement. [Summarizer](../../scripts/perf-baseline-summary.py)
2. **FA-03.** Reproduce a second incremental build after editing a contributing path dependency without moving HEAD. Preserve the linked-worktree, packed-ref, detached HEAD and archive cases. Make recorded provenance follow inputs used to build the artifact. A clean, dirty and unverifiable tree must remain distinguishable. Test a subsequent clean build, and measure rebuild scope so stamping does not force every unrelated artifact to recompile. [Build stamp](../../crates/engine-slice/build_provenance.rs) · [Regression target](../../crates/engine-slice/tests/build_provenance.rs)
3. **FA-09.** Both harness locks were repaired in E-4. Run `cargo build --locked --manifest-path scripts/perf-w2-10k-cell/Cargo.toml` and the equivalent W5 command in fresh directories or CI caches. Check the locks remain byte-identical. Keep this as regression evidence for future dependency changes. [Resolved accounting](#audit-inventory)
4. **FA-12.** Enumerate `pp_b4_worker` with the exact W5 features, then with both `crash-test-seams` and `test-support`. Record the names omitted by the old invocation. Enable the necessary feature on the measured test leg, require the intended cases to run and fail a negative fixture with them filtered away. Keep the production build free of fault controls. Pair local and SQLite 60 Hz runs and expose fault results alongside timings. [Runner](../../scripts/perf-baseline.sh)
5. **FA-10.** Under the CI writer's lease, add the consumed sample paths to both relevant push and pull-request filters. Exercise a fixture-only change through the trigger and heavy g1 `sample_alpha` job. Include the generator and first-run guide wherever they are actual inputs. Keep workflow event, selected job, fixture digest and result. Coordinate with any simultaneous count changes.
6. **FA-01.** Audit the current-facing headline and feature graph against the manifests and the census in each build shape. Label historical snapshots by tree. Record E-4 as landed, ash as present until E-5 closes, naga until E-6 closes and SDL3 as the carve. Check duplicate-version families on each removal (`cargo tree -d`, including build graph), and publish only remeasured values. This documentation change can be made independently of the eventual eliminations. [Dependency census](../../scripts/dep-census.sh)
7. **CI health.** Separate the macOS T09 spine flatness witness, broader macOS contention, Windows config-battery filesystem state, and the audio load flake. Collect runner identity, concurrent load, raw timing samples, working-directory/file ownership and isolated versus loaded outcomes. For audio, exercise deterministic bursts at controlled load and report callback distribution, dropped triggers and write refusals. For T09, report deterministic operation counts beside isolated release timing at identical K. A rerun may diagnose contention under the existing rerun-once rule. Keep the original failure and all assertions. For NOV29-DOCS-09, arrange the authorized pair of superseding pushes to a disposable branch plus a manual run, archive IDs/timestamps, verify the older push cancels and the distinct manual run survives. Never use active release work as that fixture.

#### Running W1–W12

**Targeted commands for the lane reports.** These are existing test targets.
Add the new failing case to the target that owns the invariant, run it by name
on the base and candidate, then run its entire target. A baseline reproduction
and a passing suite answer different questions.

| Surface | Command to run from the workspace root |
|---|---|
| Backup and public recovery | `cargo test --locked -p engine-slice --features crash-test-seams --test pp_b1_backup --test pp_b1_sqlite_lifecycle --test b4_process` |
| Reclamation and rotation | `cargo test --locked -p engine-slice --features crash-test-seams --test pp_b3_reclaim --test pp_b3_rotation` |
| Worker faults included in W5 | `cargo test --locked -p engine-slice --features crash-test-seams,test-support --test pp_b4_worker -- --list`, then rerun without `-- --list` and check the named cases actually execute |
| Asset and input contracts | `cargo test --locked -p engine-slice --test sample_alpha --test skeletal_assets --test frame_grouping` plus the app library battery that owns the viewport regression |
| Headless SQLite graph and behavior | `cargo tree --locked -p engine-slice --no-default-features --features sqlite -e normal,build` and `cargo test --locked -p engine-slice --no-default-features --features sqlite --test replay_fixture --test sample_alpha` |
| Front-door feature variants | `cargo test --locked -p engine-slice --no-default-features --test presentation_feature --test headless_surface`. Repeat the workflow's SQLite-only and presentation-without-SQLite fixtures with their documented filters. |
| GPU release lifecycle on owner rig | `cargo test --locked -p engine-slice --release --test render_lifecycle_faults -- --ignored --nocapture --test-threads=1` with the real Windows driver and validation. Use §6 to establish branch reachability. |
| Dependency ledger | `bash scripts/dep-census.sh` on the workflow's target. Inspect `cargo tree --locked -p engine-slice --no-default-features -e normal,build` and the default/build/lock inventories when a dependency changes. |

The canonical workload numbering is in [the December register §4](#december-campaign-and-workloads). Some historical CD-18 text uses “W9” for a GPU route in the earlier portfolio. Record both the route command and portfolio identity so the frame budget applies to the actual display workload. Store raw runs outside source control following the program's evidence policy. Include code and tree SHAs, dirty status, build profile/features, workload, seed, actual work, environment, hardware, present mode, warmup and tool versions. Keep all trials and classify skipped or unavailable legs. CD-18 requires correctness, latency and guardrail evidence together. [Rulings](RULINGS.md)

| Workload | Run and inspect |
|---|---|
| W1 typical spine, W2 10k active | Sweep unrelated population at fixed live work in W1. In W2 show 10,000 genuinely active chains from executed counters, include LOD and locomotion variants. Run instrumentation off/on with identical traces. |
| W3 overload, W4 spatial scaling | For W3 run below, at and beyond budget, then stall and drain. Report backlog slope, late work and progress with behavior activation. For W4 sweep density, updates, queries and the small-set/index crossover against the linear oracle. |
| W5 persistence at 60 Hz | Run local and SQLite separately with the same world and capture schedule. Record frame and synchronous commit tails, frontier capture vs publication count, recovery, and the worker fault tests. Pair instrumentation for W1–W5. |
| W6 populated corner, W7 render scaling | On physical hardware pair baseline and candidate captures, clocks, present settings and work. Vary population and enabled pass families, isolate CPU preparation from GPU completion, measure residency across attach/replace/reap, and retain timestamp coverage. |
| W8 allocation, W9 retention | Count events and bytes for cold/warm and structural vs avoidable allocation. Sweep live set and history independently. Hold authority constant, compare retained and compacted traces, report peak and ending residency and every omitted element. |
| W10 audio, W11 editor | Record callback bursts, locks, saturation, drops and actual output. For W11 use fresh processes for cold opens and repeated open/play/stop/close cycles for steady state. Measure process start to usable frame, event to present, project open/save and VRAM directly. |
| W12 integrated soak | Run maximal composition, deterministic save/reopen, overload/backpressure and recovery. Compare final traces, fingerprints and conserved counts. Record every partial run and exercise a deliberately differing input. |

For a performance landing use ten independent measured CPU processes or five GPU runs under the cited trial protocol. Report median and p99, baseline noise, worst-case where specified, peak/end memory, and logical/byte equality. The 60 Hz interactive gate has CPU and GPU p99 ≤16.667 ms with complete timestamps and cadence reported separately. A 5% change is a screen. Low demand must avoid backlog growth, near-saturation must remain bounded, and overload must be reported. Zero-allocation contracts stay zero. Audio must preserve all triggers without write rejection on the maximal route. Tag 144/240 Hz as qualification tiers. Missing raw evidence or different actual work leaves the comparison inconclusive.

### 5. Dependencies and gameplay

#### E-5 — finish the Vulkan binding migration

The implementation order and FFI shapes are ratified. Keep PR #199's SDL raw-handle change. Use the inventory to determine the outstanding modules on the dispatch head and reserve the renderer writers. Preserve Vulkan 1.1 behavior and the existing SPIR-V pins for the whole arc. [Design §§2–10](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration) · [Call inventory](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-inventory) · [DE-3 and DE-4](RULINGS.md)

1. **L2 bootstrap.** Transcribe only used ABI definitions from the pinned Khronos registry, recording spec provenance, C layout and width assumptions. Load the platform library and derive global, instance, device and extension tables from the appropriate proc-address function. Distinguish a missing required entry from an unavailable optional capability. Use the existing loader stack and context creation routes. Check calling convention, pointer/handle representations, null, creation failure and partial initialization. Include the required written comparison of wrapper Drop/destroy ownership with ash, with failure paths proving one destruction by the correct owner.
2. **Consumer migration.** Move one whole module per landing. Begin with scene recording, sky, corner and proxy passes. Next take capture, swapchain, resource/context residue, staging, descriptors, textures, frame and pipelines. Migrate the shadow, skinned, reflection and post-draw passes in the final band. Attach config and scene-description type residue to its owning consumer. At an ash/house seam use the ratified raw handle, document its lifetime, and keep exactly one owner of destruction. Retain validation-enabled frame submission, error/teardown paths, layout/ABI tests, capture bytes, allocation counts and shader pins at every step.
3. **Final removal.** Search manifest, feature, source, build and lock surfaces for ash/libloading. Recompute the graphs and external names. Run paired physical GPU tests on the same driver and scene as the reference. Compare capture-publication bytes and CPU/GPU timestamp validity, the Vulkan allocation census, and CD-05 corner routes. Record equal/different bytes with the exact hashes and measured counts. Lead receives the physical sign-off before merging final removal. A loader that boots and renders one frame has completed only the bootstrap check.

#### E-6 — owner gate after E-5 and DE-4

At dispatch the lead writes the implementation brief against the then-current shader inventory. The dependency ruling already defines the required sequence. First port the four legacy GLSL scene/overlay shaders to WGSL, preserving authored inputs and expected images. Keep the existing `@core` composition order. Make a corpus map of shaders, variants, resource bindings, layouts and coordinate adjustments. Then implement and test the used WGSL syntax and type rules, the alignment/layout calculator and a deterministic SPIR-V emitter. Include arrays/matrices, storage buffers, texture/sampler descriptor aliasing, loop control, capabilities, entry points and the coordinate-space epilogue. Compile the corpus twice and compare output bytes by module. For refused programs, report source location and rule.

Compare reflection/layout against existing binding and layout pins, validate build outputs and replace each former spv-in round-trip assertion with a witness of equivalent strength. Record every changed shader digest and the reason. Compare physical GPU pixels for the same corner routes and settings as the reference before final merge, then remove naga from build, dev and lock graphs and rerun the census. Future renderer features introducing new WGSL syntax need compiler tests first. [Compiler charter](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings)

#### Wave-2a — standalone interpreter, then the post-alpha host

Use the ratified new `engine-wasm` crate under safe Rust with the admitted MVP dialect. First deliver an explicit feature and limits table, module decoding, validation of types/control stack/indices, then instantiate and execute deterministic arithmetic, calls, memory and control flow. Keep decode, validation, instantiation and execution failures distinct. Exercise invalid modules, bounds, recursion/call depth, memory growth, resource exhaustion and trap atomicity as supported by the dialect. Make unsupported proposals produce typed refusals. Choose deterministic float/NaN and resource accounting behavior at observable host boundaries. Record the choices against the specification and existing finite-input policy.

Vendor the relevant official spec fixtures with version and provenance. Account for every fixture as passed, deliberately unsupported, or unresolved. Compare results, memory and traps against the temporary dev-only `wasmi` oracle on seeded generated cases. Retain replayable regression inputs and seeds. Remove the temporary oracle and its lock additions before landing. Verify the production graphs and local-only zero, then run the retained corpus in CI. Later, after alpha, bind the interpreter to the same Rust-native behavior operations, ordered inputs and effect sequence as the reference behavior. Drive the same scenario with a native and guest implementation. Pin state/effects/save/reopen parity. Restrict the guest to the behavior interface, and qualify process isolation before supporting externally distributed guests. The gentle-language choice (house dialect, visual blocks, or neither) remains a product decision. [Interpreter ruling](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) · [Native behavior boundary](../../crates/engine-core/src/behavior.rs)

#### R4 — push the crate, imported animation and owned physics

**Start from the existing behavior seam.** The gatehouse replay is the first consumer. Write down the initial room, player pose, crate ID, fixed inputs, first contact tick, allowed effects and expected final state for the second consumer. Drive engagement, movement, obstruction, release, pause/step and restart through the normal play loop. Keep world changes in the play instance. Pin tick and effect order with a headless fixture and show that stopping restores the authored room. The owner has selected the interaction. Keep the gameplay requirement small enough to establish exactly which physics, art and behavior interfaces it uses. [Behavior replay](../../crates/engine-slice/src/behavior_replay.rs) · [Play](../../crates/engine-slice/src/app/play.rs)

- **R4-1b / D2-F-29 / NOV29-CORE-06.** Admit one bounded glTF skin and animation clip through the public typed mesh/animation boundary. Specify allowed joints, weights, transforms, tracks and interpolation in the fixture. Reject invalid indices, shape mismatches, nonfinite values, and unrepresentable palette sizes before GPU upload. Feed the same admitted asset to the CPU pose oracle and renderer, compare pose digests across crates and color/shadow output on device. Make it a real scene instance referencing a stable definition. Complete FA-17 before claiming finite poses. Extend variable-stride GPU palettes only under the separate renderer contract in §7.
- **R4-1c.** Begin with one dynamic rigid prism against static geometry and the existing character controller. Define stable body/contact IDs, contact ordering, impulse accumulation and sleeping/waking criteria. Step at the authoritative tick. Use fixed-order, integer-first arithmetic and the ruled sqrt-only allowance with rationale. Cover resting contact, opposing pushes, ties, stacked bodies, sleeping islands waking on impulse, save mid-contact and restart. Compare state/contacts at each checkpoint across platforms. Follow with constraints/joints, continuous collision detection and eventually ragdolls only when a real scene exercises each. For a fast body, compare swept contact against a reference trace. For joints/ragdolls, measure error and stability at fixed steps and include their state in replay/save compatibility. [Dynamics ladder](FUTURE-SCRIPTING-AND-DEPS.md)
- **D2-R4-debug.** Turn the existing scripted fixture into a transferable bug report. Bind the engine build, project revision and asset hashes, starting snapshot, ordered inputs, ticks, expected fingerprints and replay metadata. Replay offline in a fresh process with copied authorized inputs. Report first divergent tick/domain for a deliberately changed input, wrong asset, incompatible schema and mismatched build. A second operator must reproduce with the package alone. Timeline UX, rollback and a replay service consume that contract later. [Replay fixture](../../crates/engine-slice/tests/replay_fixture.rs)

### 6. Qualification and distribution

**Before the owner session.** Freeze candidate and comparison trees, record artifacts/hashes and exact commands, assemble the portable directory per platform recipe, prepare only disposable projects, and run default and headless SQLite replay/sample checks. Take pre-session device/driver, validation layer, display, present mode, power, renderer settings and clock samples. On the Windows rig use real SDL windows. Retain raw logs per run. Historical CD-05 and December 1 runs give reference settings and closed rows. Record fresh evidence for changed surfaces; a successful new run closes only the paths observed. [Rig preparation](ALPHA-PORTABLE.md#windows-and-gpu-checklist) · [Device inventory](#deferred-engineering) · [CD-05 reference](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-04-CD05.md)

| Session | Operator actions | Required evidence |
|---|---|---|
| R3 / CD-06 / D2-F-35 | On clean Windows 10/11 with Vulkan driver and no dev tools, launch the portable build, create, import, place, edit with pointer and numeric fields, save, play/pause/step/stop, quit, reopen and undo. Repeat missing asset and failed reimport. Check binding and recovery instructions for original, moved and copied roots. Run focus loss/outside drag and resize/minimize/restore. | Copy list and hashes, new-process ID and transform, displayed refusals and recovery steps, old art preserved, successful next edit. Run both out-of-date demo callers. Retain failed steps verbatim. |
| R3 semaphore branches | Run the prescribed serial release `render_lifecycle_faults` battery with validation. Exercise rejected direct release (acquire semaphore) and rejected transition release (present semaphore). Observe successful replacement and failed replacement/teardown paths. | For **each** arm record how it was reached, release/retry, ownership of old handle, allocation result, safe teardown and validation counters. An unexercised branch remains open even if the battery exits zero. |
| Rows 1–2, G2/R6 and G1 | Prefill capture slots, change visible frame, inject submit fault and retry. Exercise color-only, shadow-only and submit-success/present-deferred. Compare exposed vs occluded surface under clipped/unclipped policies and record actual composite-alpha capabilities. | Dispositions and byte comparisons by slot, no premature publication, validation output. Record unavailable driver configurations and apply the D-G1-2 fallback only under its recorded condition. |
| Rows 3–4 residuals | Capture a receding checkerboard under subpixel motion. When world material/mips and sRGB-attachment support exist, compare decode, filter and exactly one display transfer across those paths. | Swatches and raw captures with reference math, format and sampler settings. The previously confirmed visual mid-tone delta remains historical evidence. |
| Rows 6–9, G4/G6/G7/G8 | Replace a scene with two generations in flight. Compare real peak with the ledger. Compare CPU/GPU skinned color/shadow and run `census_composition`. For span writes wait for the descriptor-family migration. Exercise three arenas, a slow slot, >64 MiB stream and retry after error between chunks. | Palette/census rows, per-slot retirement and peak/end bytes, bytes per upload, p99/worst, GPU idle and validation. Revisit 16 MiB growth budget only against measured results. |
| Rows 10–11 and 13 | Exercise real Windows MediumSource I/O failure, bound backup/restore through public APIs, and bloom/segment/cadence scaling. | Typed failure, original and recovered bytes, costs across measured cardinalities and effectiveness of membership filtering. Keep pod-only assumptions labeled until measured. |
| Rows 15–16 and 18 residuals | Preserve the recorded perceptual E9 result. Instrument formal input-to-photon only with a suitable end-to-end setup. Collect GPU percentiles for retained vs regenerated geometry at the same fixed camera. Capture X4 poll-to-present, post-present, whole iteration and paced intervals including injected delay. | Raw timestamps and annotated bias. Distinguish input-to-present from measured display latency. Preserve the already-proven static-range pixel identity. |
| W6/W7/W11 and DE-4 | Pair maximal corner runs, render scaling and cold editor sessions. Record physical first usable frame, input-to-present, steady state and VRAM. Run 144/240 Hz qualification separately. The offered maximal audio/free-look session stays on the owner's schedule. | Complete timestamp coverage, CPU/GPU tails, work counts and frame intervals. DE-4 requires the additional E-5 paired comparison in §5. E-6 later requires its own physical pixel comparison. |

For **NOV29-RENDER-10, -11, -12, -13, -16 and -18**, use the [six per-finding device checks](#running-the-remaining-named-device-checks) and the source fixes at `9e025d3`. Record a log offset or capture for each ID. Reuse the sessions above when they actually drive that case. Leave any unmatched ID in the findings tracker. Rows 5, 12, 14, 17 and 19 already have closure evidence and row 16 has a partial closure. [November and December rig disposition](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)

**After qualification.** The owner receives separate outcomes for valuable data, viewport testing, portable Windows alpha, platform-specific qualification and performance claims. For a failed release leg preserve the bundle, inputs and tree, assign the failing invariant, and rerun the affected and dependent legs on a single repaired candidate. After the distribution decision, implement first-run sample authoring under the actual installed location with the existing generator logic. Test first launch, repeat launch, interrupted creation, an existing user project and a read-only destination. Open and edit the generated project in a fresh process. Preserve existing user work on every retry. [Packaging and bootstrap policy](ALPHA-PORTABLE.md)

**Platform follow-through.** Run the Linux portable copy-list/driver/backend check on a clean graphical machine and qualify the first-tester walkthrough. On a clean Mac verify the bundled loader/ICD/MoltenVK files, loader precedence, missing-file diagnostics, Gatekeeper launch and reopen on the target architecture. Keep clean-machine evidence distinct from a developer host. At the later installer decision compare Windows packaging/signing options on artifact size, installation, upgrade, uninstall and project preservation. Exercise the Linux AppImage and macOS signing/distribution paths against their own platform criteria. Tag-based artifact publication and signing credentials need owner release authorization. The current alpha recipe uses the portable directory.

### 7. Structural and deferred engineering

#### C4 — structural work after the safety cluster

For each split, map callers, public exports, private ownership, feature gates, test-only seams and wire literals first. Record actual files/lines and compile/test counts on the base. Move one responsibility at a time. Keep encoders, thresholds and ordering rules single-sourced. Separate moves from behavior changes in reviewable commits. Run featureless and default consumers, byte-differential fixtures, and the full affected count gate. A file's size supplies a reason to inspect it; a responsibility with its own change history earns the split. [Hotspot census](#december-campaign-and-workloads) · [Sequencing](PROGRAM-REGISTER.md)

- **D2-C4-glTF.** After importer fixes, separate GLB/container traversal, JSON/base64 parsing, structural validation, mesh conversion, renderer mapping and fixtures. Keep one public import entry and one typed error vocabulary. Compare the entire positive and refusal corpus, including refusal precedence, across every move.
- **D2-C4-carriage.** Review `player.rs`, `pipeline.rs`, `ancestry_accounting.rs`, `persist_demo.rs`, `encounter_demo.rs`, `main.rs` and `vulkan/frame.rs` with the next owning feature. Carry the S-01 census for `scene_description.rs`, `submission.rs`, `npc_memory.rs`, `journal.rs`, `recovery_classification.rs`, `ancestry_witness.rs` and `local/exclusion_tests.rs`. Preserve one memory-retention ordering, one wire-invisible rebuild per index and one definition of cell constants. Use crate-local responsibilities, not an extra facade per file.
- **D2-C4-spine.** Split last. Inventory all constructors, clock/schedule/run paths, causal queues, watermarks, housekeeping/compaction, codecs and their colocated batteries. First relocate a module with stable inputs/outputs. Compare fingerprint, save bytes, scheduling traces, count/ignore/result-line totals and allocation/slope witnesses at each move. Keep old paths accessible wherever public API relies on them. An unexplained delta bisects to the last pure move.

#### Remaining persistence and cross-cutting decisions

| ID | Trigger and decision | Implementation or closure evidence |
|---|---|---|
| D2-F-24 / CD-14 | D1 v2 editor documents have bounded decode. Inventory every session/crossing restore and its actual format anchor. Table the remaining unruled mandatory-limit policy with the owner. | Once ruled, pass explicit production limits through each crossing entry, exercise legacy and new snapshots plus over-budget input, and prove allocation refuses before trusting counts. Document any remaining trusted-only convenience API. |
| D2-F-25 / CD-15 | Watch the 2²⁰ walk ceiling for the first real long-campaign refusal. | Capture the head, count, workload and typed result. Evaluate bounded continuation/checkpoint vs changed limit. Measure memory, reads and recovery across the boundary. Keep today's bound until evidence warrants a change. |
| D2-F-26 | Inventory four public-path pipeline expectations on the current tree, deliberate spine panics and `try_*` mirrors, and public animation assertions. Classify reachable input errors vs internal invariant failures. | For a reachable case drive the public API, return its typed failure and verify unchanged state. For contractual assertions document the precondition and test the fallible alternative. Preserve deliberate diagnostic contracts. |
| D2-F-32 | Three persistence modules recognize the same family prefix. Verify their dialects and version support before consolidating. | Generate accepted/near-miss/truncated family tags and compare all three calls. Share the canonical predicate where semantics agree, retain fail-closed handling and run composite/session/dark-reachability tests. |
| NOV29-PERSIST-17 / -14 | Owner decides unlocked `read_record` and eliminating the rotation classification copy. Price each independently. | For reads prove coherence when head/rotation changes and under concurrent readers. For rotation preserve the journal as live handle through the flip, compare classification/retention and inject failures on both sides. Retain existing mechanisms if evidence is insufficient. |
| NOV29-PERSIST-08 / -12 | Index-map optimization needs a production caller. One fixture helper was accepted as total by construction. | Identify the second access pattern, then compare ordered results and update cost before introducing a map. Retain the total helper while its construction enforces the invariant. Revisit if the fixture accepts fallible inputs. |
| P5 boundaries 1–3 / NOV29-PERSIST-02 | Owner dispatches changes to the generic-append family gate, ledger tiering past segment/sketch budgets, or literal chain-read streaming restage. | Prove authorized vs generic append behavior, saturation reporting and exact membership under tier change. For streaming compare every installed revision/coverage result against the old path for both providers, short reads and interrupted restage. Count peak bytes and reads. |
| P5 boundaries 4–5 / idea 3.11 | Rig row 13 calibrates bloom/segment/cadence. A generational bound on decoded journal history needs a proved retention frontier. Optimize the per-segment row clone only with a priced workload. | Measure membership outcomes, false positives, cadence and recovery cost. Verify every retained identity and unresolved obligation before eviction. Stream rows to canonical serialization and bit-compare the stream/SHA, idempotent twins and provider convergence. |
| D2-CD-12 / D2-OD-7 | Scratch-key entropy reopens at a new trust boundary. Asset GC requires an owner retention policy covering saved heads, undo, backups and in-flight publication. | For entropy identify the new caller and verify uniqueness/refusal behavior with dependency-free sources. For GC specify protected roots, candidate enumeration, bounded sweep cursor, concurrent publish and crash-resume. Exercise shared art, old undo and incomplete backup before approving any deletion. |
| NOV29-SLICE-11 | `DemoWorld` counters/log intentionally retain history. A bounded ring changes the replay domain. | Measure the long-running producer and reader first. If approved, version the domain, define eviction and replay meaning, and test old-reader/new-reader migration and pins. |
| NOV29-SHELL-10 / -20 | The preference spelling unification was rejected for now. Transitive version-family review rides dependency changes. | Reopen spelling only with an E10 D-6 cleanup, inventory persisted/CLI forms and test compatibility. Compare actual duplicate package names/versions on both sides of E-5/E-6 and report the remaining parent for each. |
| D2-CD-08 / -16 | Confirm optimization posture and the broad phase ordering when a proposed change needs adjudication. | Present the measured alternative and affected gates. Determinism/correctness precedence already applies. A co-development partner is a reason to table a networking pull-forward with evidence. |

For **D2-S-03…S-07**, give the owner five distinct decisions. S-03 compares a product-only front door and workbench binary using measured build/size/UX friction, with an external CLI compatibility corpus. S-04 inventories persistence exports into consumer-facing, integration and test support tiers, then compile-tests minimal downstream callers before narrowing visibility. S-05 inventories protocol literals in docs and wire code, checks agreed canonical names and includes a deliberately stale fixture. S-06 inventories legacy overlay builders still used as differential oracles, moves them to a test surface only when all production callers are accounted for, and compares draw bytes. S-07 specifies where raw logs live, immutable identification, custody/retention period and how a fresh reviewer retrieves them. Demonstrate recovery of one report from its SHA after cleanup. For the historical `lane-t19-animation` question, retrieve the preserved diff, compare with the current extracted crate and ask the owner to integrate a specific surviving change or retire it. A stale RUNNING label does not authorize either action. [Qualified remainders](#audit-inventory)

#### Renderer arc A and the idea board

Select R5 optimizations from measured W1–W12 bottlenecks in this order: establish the oracle, fix measurement, eliminate demonstrated redundant work, then change algorithms or resource topology. Price startup/tail tuning on the actual editor. Re-run CD-18 guardrails for each isolated mechanism. Coordinate every change to renderer family files with E-5 and every shader/pin change with E-6. [Scene-contract design](DECISIONS.md#ca-14-scene-contract) · [G8 decision](DECISIONS.md#g8-resource-growth) · [Idea board](#deferred-engineering)

1. **Dynamic material count.** At attach, size shadow/skinned descriptor tables and uniform tail from the admitted count. Show a four-material fixture refusing before and admitting after, with pixel-identical existing three-material scenes.
2. **Negotiate per-pass needs.** Derive material count, reflected roles and extent from declared pass needs. Validate before allocating. Exercise zero/invalid role, overflow, failed allocation, retry and preservation of the previous scene.
3. **Second topology.** Attach, release and switch between fixtures with different material counts, reflected masses and texture dimensions. Test invalid indices/ranges. Compare with the CPU oracle and device captures, proving lifetime and accounting through replacement.
4. **Per-material extents.** Carry typed extents through admission, staging and upload, keeping one checked sizing path. Capture unchanged legacy textures and a mixed-size topology. Revisit G8's scene-swap family boundary one family at a time. Only then reopen G7/R7 pose span writes behind the G4 descriptor fence. For R4's whole-object clamp require a real caller whose authored unit must remain whole at overflow. Compare unit-level refusals/admissions and preserve triangle behavior for the flat caller.

| Idea or residual | Earliest useful implementation and test |
|---|---|
| 3.2 pooled mip copies | With an admitted multi-level texture consumer, add per-level offsets and level identity to the staging copy record. Compare every device level byte with the retained upload, and measure submissions, waits and bounded staging on retry. |
| 3.3 sRGB post / 3.4 direct encode | Select no software encode for sRGB attachments, one transfer for plain attachments. Cover direct, composed and overlay paths, reference swatches and receding-checkerboard captures. Explicitly review intended direct-path golden changes against the G5 decision. |
| 3.5 palette strides | Carry per-skeleton joint count/stride through shader, allocation, pack and admission together. Check invalid indices, two mixed skeletons, color/shadow outputs and exact old 11-matrix compatibility. |
| 3.6 versioned pose sets | Pair each pose backing with its descriptor generation including shadow binding 5. Hold a slow frame slot, replace repeatedly, verify each descriptor points at the matching live buffer through fence retirement. Run the R10 peak/pressure rig cases. |
| 3.7 archival provenance | At release-workflow dispatch, stamp archival builds with `S7_BUILD_REVISION` and `S7_BUILD_TREE_STATUS`. Check explicit clean/dirty/unknown and `s6-soak-summary/2` in the hardware runbook, retaining the `s6-evidence/2` artifact layout. Coordinate with FA-03. |
| 3.8 oversized-grid tuning | Re-run authored census before changing `GRID_OVERSIZED_CELL_STRATA`. Sweep size distributions, compare bit-for-bit against linear collision results and pin only actuals. Reopen BVH or hierarchical grid when measured cell-walk waste or multi-scale fanout dominates. Partition-local frames require a real large-world workload and an owner scope decision. [T10 design](DECISIONS.md#t10-oversized-objects) |
| 3.9 receiver material | Trace material resolution from admitted receiver through pass bindings to shader. Document precedence, include a representative mesh with distinct roles and test the documented value against captures. |
| 3.12 combat-grid scratch | Wait for a production candidate query. Preserve candidate sequence, replace the fallback arm's allocation discriminator with a demand-equivalent non-allocation signal in the same change, and measure hot/cold allocation counts. |
| m5a/m5c follow-ups | Keep PNG/JPEG outside the admitted subset until an actual asset and owner decoder/dependency decision exist. Qualify texture role, color space, size caps and refusal on failed reimport through WorldMaterial. For per-frame lit meshes, compare actual dragged mesh against its final saved pose, price uploads and check lighting; the current gizmo remains the reference interaction. |
| G8 D-G8-1 and D-G8-4 | Revisit the growth chunk budget after physical >64 MiB pressure evidence, including slow-slot and partial retirement. Generalize live scene binding only after the topology and per-family retirement proofs above. |
| Renderer scale after arc A | Price descriptor indexing/bindless on the current device set, then multithreaded command recording, then GPU culling individually. Use the existing CPU draw list as oracle, stable merge/order, explicit fallbacks for unsupported capabilities, matched images, submission counts, CPU/GPU tails and old/new peak memory. |

Ideas 3.1 and 3.10 already landed. The retained/regenerated device timing half of 3.1 is in §6. The input-edge readers intentionally left edge-based remain covered by their tests. Track aesthetic rain/ripple density with the existing decimation comparison when authored surface materials exist. Record the owner's visual choice separately from performance. The out-of-file playable/combat/encounter camera reads named in the idea board get an interpolation comparison if their owning feature changes presentation.

### 8. Product expansion

The feature inventory is a set of authoring needs with different starting conditions. For each owner-selected investment, record the project/user action that needs it, the smallest usable vertical slice, ownership of authored/runtime/local state, and the demonstration that closes it. The existing reference room, imported crate and push behavior provide the first content. Pair a content author with the feature owner when a second asset, animation or level is needed for acceptance. Version new authored bytes through the D0 migration rules. Carry forward deterministic replay and headless functionality. [Editor inventory](#product-direction) · [December roadmap §§5–6](#december-campaign-and-workloads)

| Workstream | Sequence and proof before expanding |
|---|---|
| Project workflow, copy/exchange, save-slot browser | First qualify backup and original-root restore. Specify whether “copy” creates a fresh identity, what history/art is included, and failure recovery. Open source and copy concurrently, make divergent edits, and recover each independently. For save slots, enumerate known revisions with bounded work, preview identity/time, recover the selected slot into the authorized destination and test stale/missing entries. |
| Editor navigation and layout | Add a command palette from real editor commands, keyboard focus and cancellation. Give themes/docking a versioned preference schema and defaults for corrupt prefs. Test reset, multiple display sizes and missing panels while project bytes stay identical. Add viewport orbit/pan/zoom and selectable camera rigs with explicit author-versus-runtime ownership. |
| Gizmos, hierarchy and prefabs | Begin with D3 create/remove and stable selection. Add rotate/scale, axis constraints, grid and snapping behind finite, reproducible transforms. Commit one operation per completed gesture. Add parent/child ordering, cycle refusal and multi-select batch undo, then reusable prefab definitions/instances with per-instance edits. Test missing parent/definition, duplicate/reorder, cancel, restart and undo/redo. |
| Asset browser and hot reload | Build a bounded lookup over known project assets, thumbnails keyed by content and import settings, and explicit missing/stale display. Make replacement atomic with last-working fallback. Separate asset reload from code reload. For each record revision/time-of-application, preserve old in-flight GPU resources and reproduce play across reload or explicitly delimit the replay session. |
| UI toolkit and live inspection | Extract a game-facing component only after a game and the editor actually need the same behavior. Drive layout/focus with deterministic inputs where gameplay consumes it. Add read-only play inspection, collision/AI overlays, particles/rain authoring and a frame-stat HUD using existing telemetry. Verify enabling an overlay leaves the simulation trace intact. Record the overhead, including HUD disabled/enabled. |
| Asset pipeline breadth | Start BCn texture authoring for the named rig, validate mips/roles/sRGB, bytes, visual error and residency. Add ASTC when the target device earns it. Admit audio into the existing S16/48 kHz contract, test malformed inputs, channel conversion, bounded decoding and callback drops. Real fonts require the owner's dependency decision. Verify glyph metrics, missing-glyph fallback and atlas lifetime before replacing the embedded baseline. |
| Animation timeline and cinematics | After bounded skin import, expose clip/key selection, scrub, interpolation preview and undo. Compare every preview sample with the runtime evaluator. Build camera/event tracks on that time model when a real cinematic uses them. Pin seeks backward/forward, loop endpoints and save/reopen. |
| Terrain, vegetation and large scenes | Use a representative authored area and measured streaming pressure. Define chunk ownership, coordinate precision, seeded placement and revision identity. Exercise camera crossings, edits on boundaries, eviction and return. Compare visible sets, deterministic results, useful work and peak bytes across increasing world extents. |
| Renderer arc B and 2D | After dynamic material topology, price clustered/tiled forward lights, larger shadow cascades and scene-graph scale separately. Use a small known-light oracle, captures at cascade boundaries, overflow counts and CD-18 tails. For 2D, admit one sprite then a tilemap through a typed pass, reuse atlas/overlay resources where appropriate, pin blending/order, tile edges, camera motion and bounded culling. |
| Behavior tools and extension API | Use post-alpha native/WASM equivalence first. Select visual scripting, a house gentle dialect or neither from an author task. For a selected tool, compile one push interaction into the same behavior contract, expose typed diagnostics and compare replay. Introduce plugins only for real consumers. Version capability boundaries, test missing/incompatible plugin and migration, and keep replay identity tied to extension code. |
| Input rebinding, localization, export | Build rebinding UI over existing control settings with duplicate/conflict handling, reset and focus-safe capture. Test keyboard layouts, missing translations, long labels and fallback with project bytes unchanged. Derive export presets from a tested target build, inventory included assets/runtime and run the export on a clean machine. Preserve author projects across failed export. |
| Time-travel, lockstep/rollback, replay verification | Start with the transferable §5 repro. For timeline scrubbing use bounded checkpoints and replay to target tick; compare backward-then-forward state to straight-line state. With an owner-approved multiplayer use case, send ordered tick inputs and fingerprints, test delay/loss/duplication, late input rollback, resync and deterministic conflict handling. Verify independent simulations converge at each checkpoint. A headless replay verifier should report first divergence, incompatible versions and resource-limit refusals on a known-good and deliberately altered corpus. |
| Product binary and target breadth | Measure actual product/workbench build time, shipped artifact contents and CLI compatibility before extracting `engine-app` or renaming the composition crate at a quiet boundary. Move only the front door and preserve the one-way engine graph and workbench entry points. Progress from the qualified portable alpha to installer, beta and external onboarding with real tester evidence. Web, console and mobile each need a project, toolchain/device access, distribution rights where applicable, dependency review, CI cost and a minimal deterministic replay/render/input test. The first game's scale and small co-op ambitions are design inputs, not release gates for the editor. |

Keep SDL3 as the current sanctioned platform dependency. If the owner later commissions platform replacement, start with a proven Windows requirement. Compare window, pointer/focus, text, audio, Vulkan surface and lifecycle behavior against SDL on the same machine and isolate the backend behind the shell. Retire one platform only after its own driver/device evidence. Signing, store submission, an external replay service and public distribution are operator actions at their respective gates.

### 9. Coverage and evidence

#### Which source answers which question?

| Sources in the reviewed tree | Where the work is carried |
|---|---|
| [Program register](PROGRAM-REGISTER.md), [engineering index](README.md), [rulings](RULINGS.md), [decisions](DECISIONS.md), [directive](DECISIONS.md#engineering-charter), [repository instructions](../../AGENTS.md) | §1 governs execution, §2–§6 cover every live register row, §7 carries C4. The documents' dates and later owner amendments control discrepancies. An old charter or retired campaign assignment does not restart a completed engagement. |
| [Consolidated findings](#audit-inventory), [foundation audit](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FOUNDATION-AUDIT-2026-12-06.md), [continuation](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md) | FA-05/06/11/13/15/20/21/22/24/25 → §2. FA-04/07/08/14/16/17/18/19/23/26/27 → §3. FA-01/02/03/09/10/12 → §4. The original findings preserve baseline conditions, measured witnesses and severity. NOV29, D2, CI and device remainders are routed in §§3–8. |
| [December register](#december-campaign-and-workloads), [CD-11 guard](DECISIONS.md#cd-11-shape-mapping), [scene document design](DECISIONS.md#r2-scene-document) | §§2, 4 and 5 carry D3, W1–W12 and R4. §§6–8 cover R3, R5/R6, carried risks and decisions. D2-F-24/25/26 are the crossing-limit, traversal-limit and panic items. FA-24/25/26 are editor history, rotation and dormant memory. |
| [Dependency baseline](FUTURE-SCRIPTING-AND-DEPS.md#census-baseline), [E-5 design](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration), [E-5 inventory](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-inventory), [dependency end state](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings), [scripting and physics](FUTURE-SCRIPTING-AND-DEPS.md) | §§4–5 cover census, ordered migrations, fixture/oracle requirements, hardware gates and maintained compiler/interpreter obligations. §8 carries the conditional SDL platform work. |
| [Editor roadmap](../EDITOR-ROADMAP.md), [future app](#product-direction), [player controls](../PLAYER-INPUT.md), [docs index](../README.md), [root README](../../README.md) | §§2, 3, 5 and 6 cover present editor gaps, §8 covers the remaining product inventory. The player guide is the observed control contract for play and later rebinding UI. |
| [Idea board](#deferred-engineering), [CA-14](DECISIONS.md#ca-14-scene-contract), [T10](DECISIONS.md#t10-oversized-objects) | §6 maps device bars and partial closures. §7 maps the numerical and physical reopen conditions for the parked ideas. The source design and relocated historical code-form record describe the same CA-14 migration. |
| [G1 capture](DECISIONS.md#g1-capture-publication), [G5 sampling](DECISIONS.md#g5-color-and-sampling), [G8 growth](DECISIONS.md#g8-resource-growth), [R9 retirement](DECISIONS.md#r9-cascade-retirement), [P5 ledger](DECISIONS.md#p5-rotation-ledger) | §§6–7 carry outstanding device legs and revisitable boundaries. Preserve the retired R9 wrapper's removal, the one-generation pressure rule and the canonical ledger bytes as regression baselines. |
| [E9 presentation](DECISIONS.md#e9-presentation-interpolation), [E10 configurations](DECISIONS.md#e10-headless-builds), [E11 CLI](DECISIONS.md#e11-command-line), [M4 undo](DECISIONS.md#m4-journal-undo), [P2 macOS stack](DECISIONS.md#p2-macos-runtime) | §§1–3 and 6 cover feature shapes, parser refusal, camera cadence, undo and stack qualification. Test the recorded contracts whenever a new caller, package or CLI option touches them. |
| [Portable layout](ALPHA-PORTABLE.md), [R3 prep](ALPHA-PORTABLE.md#windows-and-gpu-checklist), [Nov 30 rig](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-11-30.md), [Dec 1 rig](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md), [Dec 4 rig](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-04-CD05.md) | §6 supplies operator sequence, measurement identity and closure evidence. Carry the row's exact residual when older and newer sessions overlap. |

#### Reconciliation at the planning base

- **F-31** shipped at `98ce99c` (PR #187). The two worker controls are gated behind `test-support`. The live W5 harness omission is FA-12. Run the production and fault-enabled configurations when touching the boundary.
- **CD-11** mapping, two delta rulings and implementation all exist. PR #179 at `87c7328` landed the point-evidence and completion-marker semantics. Preserve SQLite's typed refusal of prefix-shaped external degradation, local per-unit journal evidence for interrupted deletion, and chain-verified prior completion as the prerequisite for premise trust. Keep missing evidence, forged evidence, verified completion and provider differences in the reclaim regression set. The Wave-2c row inherits this constraint; the importer duplicate-name task is FA-23.
- **E-4** landed at `26498ea`. FA-09's two harness lock fixes are recorded there. Keep its verified SQLite backup parity, its vendored-C boundary and the local-only zero invariant. The old end-state phrasing, earlier unmerged snapshots and elapsed calendar dates alone cannot close E-5 or E-6.
- **R2 and R4.** D0/D1/D2 landed, and the Dec 7 register grants D3's Wave-1a fold. The Rust behavior seam landed, push-the-crate was selected, and later host integration stays gated. Retain the old single-object migration and gatehouse fixture as oracles. The M5 product sample uses the static GLB. The post-alpha first-run generator addresses location binding.
- **Release records.** Distinguish process-crash recoverability, OS/platform sync behavior, and a physical power-loss claim. Likewise a software-rendered comparison, physical driver correctness, physical display latency and human visual acceptance answer different questions. Each conclusion cites the observation that establishes it.

#### Running the remaining named device checks

The source fix for the six NOV29 renderer residuals is `9e025d3`, merged at `34aa379`. Bring its commit message and the current symbols to the session. For **RENDER-10**, fill the bounded environment diagnostics queue, verify overflow accounting and the next drain on the validation-enabled route. For **RENDER-11**, record layer extension advertisement, synchronization-validation enablement and the visible gap when unavailable. For **RENDER-12**, exercise the timestamp-query read failure and capture its single bounded diagnostic. For **RENDER-13**, exercise all three present hard-failure sites and verify recreation and surface reprobe before continued use. For **RENDER-16**, confirm validation-layer selection with the compiled C-string name on the real loader. For **RENDER-18**, check requested severities against delivered and consumed diagnostics under actual validation. Record which parts were injected, naturally observed or unavailable. A source invariant such as an interior-NUL compile check has a different witness from successful layer loading.

#### Milestone handoff and reopening a chat

**First integration cycle.** The lead obtains the dispatch decision, leases the document and backup files, and gives both writers a reproducible copy of the same fixture. The document writer lands admission and no-op semantics, then publishes the interrupted-registration witness. In parallel the backup writer can land root spelling and format-limit work against pre-existing fixtures. The backup writer consumes the agreed asset inventory once the publication contract is available. A fresh reviewer then runs the joint recovery demonstration in §2. A solo implementer follows this same dependency order using separate PRs. Structural editing consumes that baseline. Parser and measurement work can progress wherever file ownership permits.

**Second integration cycle.** The lead routes each independent failure to its owner, puts the FA-18 input witness before viewport expansion, FA-17 before broader skinning claims, and FA-07/08/19/27 before corresponding scale claims. Hand the released files to import, gameplay and measurement writers. Rebaseline the W-series only after the verifier and provenance repairs. Freeze the exact portable candidate and its prerequisites with the rig operator. An unavailable device leg leaves that decision pending while disjoint CPU work proceeds. Integration cadence follows the first completed acceptance package, not a guessed delivery date.

**Other carried triggers.** For the future-side-branch push-CI policy (NOV29-DOCS-06), preserve present branch behavior and table the intended event/branch matrix with the owner when a new long-lived branch warrants CI. Keep that decision separate from FA-10's fixture paths and DOCS-09's superseded-push evidence. For future project templates, instantiate one reference template twice at distinct roots and prove fresh identities with shared immutable content. For collaborative or multi-process editing, specify who may write a revision, how conflicts surface and how stale edits recover before changing the single-writer contract. Include a two-process conflict fixture and old-client refusal in that decision.

Use the existing lane report and register. Record the base/candidate commit and tree, feature flags and workload, command and exit, exact result counts, changed bytes/pins, decisions with authority, raw evidence location and the next consumer. For a failure include the first differing tick/file/byte or resource counter, the last verified revision, and the shortest reproduction. For work waiting on a person name the decision or device, the admissible outcomes, and the already-complete work it unblocks. The lead checks the report against the actual candidate and updates the single live register. Reopen a parked item only on its named trigger. Refresh this guide when sequencing or a product boundary changes.

**Baseline evidence.** On tree `cff7385`, `git ls-files docs` listed 38 tracked documents (exit 0). `git merge-base --is-ancestor 98ce99c HEAD` and `git merge-base --is-ancestor 87c7328 HEAD` both exited 0. `git show -s --format=%B 9e025d3` identifies the device fixes (exit 0). The Windows source checkout with the pinned toolchain produced the following current editor evidence. These numbers document a run and do not establish new CI pins.

| Command on the planning base | Exit and observation |
|---|---|
| `cargo test --locked -p engine-slice --lib app:: --quiet` | 0. 151 passed, 1 ignored, 209 filtered. Includes hub, durable edit, undo, play and import witnesses. The ignored case is the opt-in assembly generator that writes a sample project to a supplied destination. |
| `cargo test --locked -p engine-slice --test sample_alpha --test replay_fixture --quiet` | 0. Four sample tests and four replay tests passed. |
| `cargo test --locked -p engine-slice --no-default-features --features sqlite --test cli_corpus app_creates_and_reopens_a_project_in_separate_processes -- --exact` | 0. One passed. Independent processes, two projects, writer exclusion, moved object, backup and original-root restore. |

The detailed failure fixtures, proposed repairs and future qualification runs above are instructions for the implementing lanes. Their results belong to the tree on which those lanes execute.

## Deferred engineering

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/IDEA-BOARD.md)

### 1. Owner-rig device bars — the rig is the authority

Device behavior that cannot be verified on the pod (no physical GPU here; a
software-Vulkan lavapipe stack was installed mid-campaign solely for CI-parity
verification of named batteries). THE BAR for every entry in this section is
the owner's rig (RTX 5070 Ti + Windows) — the campaign landed the source-level halves
and named these bars; nothing below was chased in-campaign. Environment
fact (the 2026-12-01 rig session): the rig's NVIDIA Win32 driver does not
implement `VK_EXT_headless_surface` — the offscreen route is
lavapipe/CI-only; the rig route is `SDL_VIDEODRIVER=windows` (the real
driver, real windows).

| # | Item | WHAT / WHY | THE BAR (owner rig) | POINTERS |
|---|---|---|---|---|
| 1 | G2/R6 FrameSubmit-fault witness | End-to-end transactional-admission witness on a validation-enabled device: prefilled capture destinations, request both on a visibly different frame, exercise the `FrameSubmit` fault knob — both takes pending, then the new frame after retry; color-only / shadow-only / submit-success/present-deferred arms. | Validation-enabled device run, both takes' dispositions observed; the audit's acceptance verbatim. | Register R6; `reports/review-g2-5a385c7.md`; AUDIT-1 notes |
| 2 | G1 FrameSubmit-fault exercise + surface bars | The same fault exercise against the landed capture-publication boundary, plus the exposed-vs-occluded capture comparison (`Clipped` vs `Unclipped`, the D-G1-2 A-vs-B evidence) and composite-alpha capability tables across drivers (incl. any without `OPAQUE`). | The D-G1 owner-rig bars 1–4; if the rig finds a driver misbehaving unclipped reads, decision D-G1-2 flips to option (B) as the named fallback. | Register R1/R3; [DECISION-G1](DECISIONS.md#g1-capture-publication) "Owner-rig bars"; `reports/review-g1-bcfe042.md` |
| 3 | G1 D-G5-3 composed-path visual calibration | The composed path's presentation encode re-baseline was EXECUTED CPU-side (`c205fb8`, six oracle sites + the OETF arithmetic verified by AUDIT-11); the rig remains the calibration authority for the on-device VISUAL delta itself (mid-tones brighten: linear 0.5 → byte 188, 0.18 → 118). | On-device confirmation of the intended delta **OWNER-CONFIRMED 2026-11-30** (the rig session's maximal-composition `--post` free-look run, 16,157 frames validation-clean — [RIG-SESSION-2026-11-30](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-11-30.md)); the receding-checkerboard capture during subpixel motion (G5's bar, next row) remains open. | Register R2/R1; [DECISION-G5](DECISIONS.md#g5-color-and-sampling) D-G5-3; `reports/audit-11.md` |
| 4 | G5 display/sampling device bars | The display delta on a live surface; a device world-material chain (sRGB decode-once at sample, trilinear + offline mips); the sRGB-attachment post generation (§3.3); the receding-checkerboard capture. | Visual confirmation on the rig **OWNER-CONFIRMED 2026-11-30** (the same run — [RIG-SESSION-2026-11-30](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-11-30.md)); the world-material chain and the sRGB-attachment post generation remain asset/future-gated; the receding-checkerboard capture remains open; capture/digest comparisons per the ratified contract. | Register R2; [DECISION-G5](DECISIONS.md#g5-color-and-sampling); `reports/review-g5-b65c133.md` |
| 5 | G3 planar shadow depth + capture byte-identity + `cascade_for` retirement + `Option<SceneBounds>` evolution | The shadow-bounds half's device legs: planar shadow-depth behavior, capture byte-identity of the shadow path, retiring the legacy `cascade_for` wrapper once `try_cascade_for` is device-proven, and the bounds-type evolution. | Device-proven `try_cascade_for` before the legacy wrapper retires; byte-identity captures. **DEVICE-PROVEN 2026-12-01** (render_shadows 4/4 in 2.36 s; captures byte-identical on device — 262,144 B, 0 mismatches per slot, through the typed drop and the post-drop map — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)); the legacy `cascade_for` retirement is thereby AUTHORIZED. | Register R5/R9; `reports/review-g3-7cd230f.md`; AUDIT-5 notes |
| 6 | G4 replacement-peak + palette census | A device scene-replacement peak run against `resident_device_bytes` (the SceneLedger publish/retire/reap cycle under real fence timing), and the variable-stride palette census interactions (§3.5). | Measured peak bytes ≤ the ledger's bound (old + new ≤ 2 generations); the census rows. | Register R4; `reports/review-g4-9034cd9.md`; AUDIT-7 notes |
| 7 | G6 skinned-vertex GPU comparison + census_composition | GPU skinned-vertex color/shadow comparison vs the CPU oracles; the `census_composition` rig run; Windows count confirmation. | GPU/CPU agreement on the rig; the census battery green. | Register R8; `reports/review-g6-3cbddb5.md` |
| 8 | G7 pose-half span writes | The G4 F-2 fence: `skinned_draw.rs`'s compiled `MATERIAL_COUNT` descriptor-family territory. G7 shipped revision-gated whole-region writes (span machinery recorded + measured, never engaged). | Engaging the pose carve's span writes is renderer-side work gated on rig evidence (descriptor-family rebuild). | Register R7; `reports/review-g7-e85ddd4.md` |
| 9 | G8 R10 acceptance battery on device | Three-arena growth, slow slot, >64 MiB stream, error-between-chunks retry; p99 / worst-frame / GPU idle / peak bytes; validation-layers runs; the rig ink gates (incl. the `census_attach` 2→1 re-pin, D-G8-5). | The audit's acceptance battery, run on the rig; the D-G8-1 chunk budget revisitable with rig evidence, never silently. | Register R10; [DECISION-G8](DECISIONS.md#g8-resource-growth); `reports/review-g8-d2c38cf.md` |
| 10 | P1 Windows MediumSource re-run | Real-I/O injection re-run against the integrated tree (the Linux seam is source-level; the Windows arm is the rig's). | The P1 battery green on Windows real I/O. | Register PERSIST-01; `reports/review-p1-ef238bf.md` |
| 11 | P3 Windows public-API re-run | The bound-backup/restore public-API arm on Windows. | The P3 gates green on the Windows rig. | Register PERSIST-02; `reports/review-p3-bf53c7e.md` |
| 12 | P4 matched-workload capture latency | Capture-latency confirmation on the rig at a matched workload (the JournalFrontier O(1)-handle half's device leg). | Latency rows recorded on the rig; no threshold was gated in-campaign. **CLOSED 2026-12-01** (capture median 2.738–2.877 ms / p90 2.808–3.367 ms FLAT across 8/32/128 publications; frontier bytes 608/1888/7008 linear; 0 journal bytes per capture — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | Register PERSIST-03; `reports/review-p4-4fcb6eb.md` |
| 13 | P5 bloom/cadence calibration | The bloom/segment/cadence calibration is pod-measured only — the `[ASSUMPTION: pod-measured, rig calibration pending]` label; part of the five parked boundaries (§2). | Rig data point; may restate or extend the parked boundaries, never silently. | Register PERSIST-05; [DECISION-P5](DECISIONS.md#p5-rotation-ledger) §4; `reports/review-p5-137d0bc.md` |
| 14 | S4 offscreen render smoke + Windows count | SIM-03's device legs: offscreen render smoke of the compacted-history domains; Windows count confirmation. | Smoke green on the rig; counts confirmed. **CLOSED 2026-12-01** (history_retention 9/9 in 3.79 s; Windows count 9/0/0 = the CI pin — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | Register SIM-03; `reports/review-s4-369d42e.md` |
| 15 | S7 input-to-photon latency + smoothness | E9's display-run bar: input-to-photon latency on the target display (mouse-look and movement channels separately — the CPU half proves the look channel adds zero presentation delay by construction) and perceptual smoothness of the chase camera at 144/240 Hz (human check). | Perceptual confirmation **OWNER-CONFIRMED 2026-11-30** (the free-look run at the display's native cadence, uncapped — mouse-look same-frame, smooth — [RIG-SESSION-2026-11-30](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-11-30.md)); formal input-to-photon numbers not instrumented (no end-to-end latency tooling exists; the CPU half carries the by-construction proof). | Register E9; [DECISION-E9](DECISIONS.md#e9-presentation-interpolation) "Owner-rig items"; `reports/review-s7-857e2f9.md` |
| 16 | E8 fixed-camera pixel compare + frame-time percentiles | The static-range reuse is byte-identical by differential pin ⇒ pixel-identical expectation; GPU frame-time percentiles for the retained-vs-regenerated comparison; the resident route's device confirmation (§3.1). | Fixed-camera pixel compare on the rig; GPU-side percentile rows. **CLOSED 2026-12-01** (pixel compare + the encounter phases GREEN; the A/B byte-equality gate WIN32-fixed same-session in PR #123 — 0 differing bytes of 1,920,000, merged 20/20 at `da5b27d`; the GPU frame-time percentile half (retained-vs-regenerated) remains the follow-up rig item — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | Register E8; `reports/review-e8-b2dd08d.md`; AUDIT-10 |
| 17 | X2 Windows git-worktree witness battery | The build-provenance watch set (linked worktrees, per-worktree HEAD, packed-refs) on git-for-windows — path comparisons through the canonicalizing helper, symlink/junction tolerant. | The 10-test battery green on the Windows rig. **CLOSED 2026-12-01** (build_provenance 10/10 in 0.67 s — linked-worktree resolution, branch-tip advance, packed-refs — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | Register E5; `reports/review-x2-7d98fcb.md` §8 |
| 18 | X4 populated-route real-run series | The RouteSeries four-quantity split (poll-to-present / post-present / whole-iteration / paced interval) on a populated real route — no Vulkan on the pod; plus the delay-injection bias size on device. | Real-run series + bias rows from the rig. | Register E3/E12; `reports/review-x4-c0f57e0.md` |
| 19 | instanced_draws syncval under load (pod artifact) | The 23 syncval SYNC-HAZARD events in `instanced_draws` exist ONLY under pod load (P5 + measurements concurrent); the gate PASSED on the dedicated runner (run `46293900492`); present at base `74328f0` on the identical package set — NOT a campaign regression. | Owner-rig confirmation that the dedicated-runner behavior holds on real hardware. **CLOSED 2026-12-01** (render_instanced 8/8 in 18.09 s, real driver, validation ON, zero errors, byte-equal frames, skinning oracle max RGB error 1/255 — the pod's 23 SYNC-HAZARD events confirmed pod-load artifact — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | LOG.md epoch-11 entries (defect D); `reports/audit-11.md` |

### 2. Parked boundaries (decision docs — ratification may extend, never silently)

The campaign rule: decisions proceed on the recorded choice and NEVER block on
ratification; the owner may restate or extend any boundary below. The one-line
what-needs-ratifying list lives in [NEXT-STEPS.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fbf706e6159b6d555faa66875a865a1cf90/docs/engineering-excellence/NEXT-STEPS.md) §4 (the ratification
queue).

- **P5's five parked owner boundaries** (preserved from the t13/t14 design, unchanged,
  still parked — [DECISION-P5](DECISIONS.md#p5-rotation-ledger) §4):
  1. the generic-append family gate for the confirmed-ledger domain;
  2. ledger tiering past the segment/sketch budgets (saturation REPORTED in stats,
     never silently accepted);
  3. the literal chain-reads streaming restage;
  4. the bloom/segment/cadence calibration
     (`[ASSUMPTION: pod-measured, rig calibration pending]` — §1 row 13);
  5. the journal decoded-history generational bound.
- **G8's revisitable parameters** ([DECISION-G8](DECISIONS.md#g8-resource-growth)):
  the 16 MiB chunk budget (D-G8-1, marked **Revisitable** — with rig evidence, never
  silently) and the scene-swap family boundary (D-G8-4, likewise **Revisitable** — the
  dynamic-count rebuild removes blockers one family at a time; §3.6).

### 3. Deferred engine ideas — determinism pins / wire bytes are the bar

Optimizations and contract extensions the record flags as future engine work. Per owner
directive 7: **the bar for any optimization is determinism pins / wire bytes** (device
bars = owner rig, §1). Each entry names its natural landing surface as the record does.

- **3.1 The unlit-material scene-contract kind + the E8 resident upload-once route.**
  LANDED (2026-11-30, the s31 lane, PR #93): `RegionStatics` — the unlit
  vertex-colored kind with the full typed admission (empty/nonfinite/ragged
  refusals) — plus the context-held resident upload-once route (retained
  through swapchain/pipeline replacement, fence-drained replacement, atomic
  install); both consumers switched (the E8 encounter + the M2 room).
  MEASURED: the encounter's statics 13,104 bytes/frame → 0 (once at attach;
  full frame 104,112 → 91,008), the room 3,456 once. The pixel-identity bar's
  CPU half (triangle-set differential) + CI half (the NEW A/B byte-equality
  lavapipe gate in `render_encounter`) landed; the rig half stays §1 row 16.
  The room's look is the facet-shaded concrete stand-in until the
  lit-material integration — DECIDED 2026-11-30 (the owner's evening
  ratification pass): the room's lit material composes on the ADMITTED
  LIT-TEXTURED LitVertex pipeline (RegionStatics stays the unlit/static
  specialist — no second lighting contract; the lit pipeline is the
  teeth-proven route with shadow/skinning composition and is where M5's
  imported glTF meshes ride anyway, so the room integrated through it
  survives asset import unchanged). Provenance:
  OWNER-DIRECTIVE-2026-11-30-evening.md (the campaign logs).
  WHAT (the original entry): an unlit vertex-colored material kind in the
  R4/G4 scene contract (admission
  admits lit textured Blinn-Phong `LitVertex` meshes only; the encounter's statics are
  per-vertex-colored `SceneVertex` through the unlit region pipeline) AND/OR a retained
  region-static range (today `render_layers` copies `world` into a per-frame mapped
  buffer every frame). WHY: the E8 resident route's measured prize — the statics still
  ride the per-frame submitted batch; the CPU-computed resident column shows the
  expected saving (13,104 bytes/frame at the authored scale — the statics drop out of
  the per-frame batch entirely). THE BAR: pixel-identity
  vs the byte-identical batch path (E8's fixed-camera compare, §1 row 16), capture/digest
  pins preserved, admission consumed never bypassed. POINTERS: register E8 + R4;
  `reports/review-e8-b2dd08d.md` (the flagged route + the resident-comparison table);
  `reports/s31-870738e.md` (the landing report, campaign logs).
- **3.2 G5 `staging.rs` pooled per-level mip copies.** WHAT: a per-level
  `StagingRecord::TextureCopy` extension (mip level + per-level offsets) so mip chains
  ride the pooled batched upload; today the chain form uses the retained per-object
  shape (own submit + inline wait — the census records the wait) and nothing reaches it
  (the grandfathered plan is single-level). THE BAR: byte-identical device contents vs
  the retained shape; census counters only from measured actuals. POINTERS: register R2
  follow-ups; `reports/review-g5-b65c133.md` flags; the G4 texture-role integration is
  the natural landing point.
- **3.3 G5 `build.rs`/`post_draw.rs` `_SRGB` post generation.** WHAT: a second,
  no-encode post shader generation selected at pipeline build, so `*_SRGB` swapchain
  attachments can be supported (hardware encodes on write; the shader must stay
  linear). WHY: the surface ladder currently REFUSES sRGB-attachment-only surfaces
  fail-visibly rather than double-encode. THE BAR: the D-G5 contract item 3 (exactly
  one display transfer per pair); swatch/accounting witnesses; no double-encode.
  POINTERS: [DECISION-G5](DECISIONS.md#g5-color-and-sampling) contract item 3;
  `reports/review-g5-b65c133.md` flags.
- **3.4 G5 `scene.frag` direct-path encode.** WHAT: the postless diagnostic path's
  display transfer (shader-side encode, same as post) — defined in the ratified
  contract but not landed (its capture baselines are today's "plain" byte-equality
  surfaces). THE BAR: a deliberate, capture-re-baselined movement (the D-G5-3
  precedent: reference calculation + matched capture before any golden moves).
  POINTERS: [DECISION-G5](DECISIONS.md#g5-color-and-sampling) contract item 3 (direct
  rendering); the composed-path overlay draw is the same item's other flagged half.
- **3.5 Variable-stride palette adoption (G4/G6/G7).** WHAT: the renderer's skinned
  shader computes per-instance offsets at a fixed 11-matrix stride (`* 11u` in
  `skinning.wgsl`); adopting per-skeleton strides (shader stride, carve sizing,
  `SkinnedVertex` palette bound on the GPU path). The animation-side data is in place
  (`joint_count()`, `pose_block_stride()`, `pack_pose_block()`, `MAX_PALETTE_JOINTS`,
  the bounded-palette joint-index refusal). THE BAR: the compatibility shape stays
  byte-identical until the adoption lands as one coordinated change; GPU/CPU
  skinning oracles agree (§1 row 7); G4/G7 census interactions measured. POINTERS:
  register R4/R7/R8 owner-rig fields; `reports/review-g6-3cbddb5.md` (the documented
  palette boundary); `reports/review-g7-e85ddd4.md`.
- **3.6 G8 scene-swap family generalization + the pose tier's versioned descriptor
  sets.** WHAT: the D-G8-4 boundary — `attach_scene` replacement currently keeps a
  typed refusal while any scene-binding pass family is live; the dynamic-count rebuild
  (the CA-14 design record's migration plan step 1,
  `docs/engineering-excellence/designs/CA-14-scene-contract.md`) removes blockers one
  family at a time. And D-G8-3's follow-up — versioned DESCRIPTOR SETS for the pose
  tier (new pools/sets per pose generation, the shadowed family's binding-5 sets
  included; the pure `VersionedBackings` model already carries the contract). THE BAR:
  rig ink gates pin the current set topology; retirement provable per-slot; the
  audit's "version backing buffers AND THEIR DESCRIPTOR SETS". POINTERS: register R10
  flags F-G8-1/F-G8-2; [DECISION-G8](DECISIONS.md#g8-resource-growth) D-G8-3/D-G8-4.
- **3.7 X2 CI archival wiring + the runbook `/2` vocabulary.** WHAT: the archival
  mechanism is available but unwired — a release pipeline can stamp
  `S7_BUILD_REVISION` / `S7_BUILD_TREE_STATUS` for archival artifacts; wiring it into a
  workflow is an owner/orchestrator call (CI files were outside X2's ownership). The
  hardware runbook's summary-field documentation (if ever written) should carry the
  `s6-soak-summary/2` vocabulary (git_dirty trichotomy + git_provenance disclosure).
  THE BAR: additive workflow steps only; the s6-evidence/2 package layouts untouched.
  POINTERS: register E5 follow-ups; `reports/review-x2-7d98fcb.md` §8.
- **3.8 S6 `STRATA=8` re-pinnability.** WHAT: the coarse grid's stratum count is
  re-pinnable as a one-const change (`GRID_OVERSIZED_CELL_STRATA`; the 16 m coarse
  cell = STRATA × the 2 m fine cell, power-of-two exact division). WHY: tuning
  the coarse/residual split against real roster distributions. THE BAR: the lane's
  matrix re-run (authored census FIRST — every shipped world under the base 128 gate,
  no authored result changes), differential results vs the linear path bit-compared,
  pins only from measured actuals. POINTERS: register SIM-08 flags;
  `reports/review-s6-f30c7ea.md`.
- **3.9 G4 F-5 receiver-material coherence doc.** WHAT: the receiver-material
  coherence documentation flag carried from the R4 landing (the material-resolution
  chain's documented contract). POINTERS: register R4 follow-ups;
  `reports/review-g4-9034cd9.md`. (F-1 verified clean, F-3 LANDED by G8, F-2's
  revision-gated half shipped with G7 — §1 row 8 is what remains of F-2.)
- **3.10 X3 remaining edge-as-state readers.** WHAT: the four demo files' readers still
  deriving state from transient edge conditions — **LANDED by this wave's bc2 lane**
  (merged `0684942`: 7 readers migrated to the `window_minimized` carry; 4 documented
  skips — the semantics X3 itself keeps edge-based, pinned by counted tests).
  POINTERS: register E2/E6 + BONUS-WAVE; `reports/review-x3-3223121.md`;
  `reports/bc2-b2f8661.md`.
- **3.11 P5 publication per-segment `rows.clone()` before `canonical_bytes`.** WHAT:
  bc5's F-3 (IMPROVABLE-PRICED, analysis-only): `author_confirmed_ledger` clones the
  per-segment rows before canonical serialization — ~11.5 MB avoidable copy at the
  100k-identity row (≈5-10% of the publication path at that scale). WHY: the copy is
  pure serialization staging; the canonical stream could be emitted by walk. THE BAR:
  the canonical byte stream byte-identical (the record identity is SHA-256 over it —
  any divergence changes every downstream fingerprint); the idempotency twins + the
  both-provider convergence witness green. POINTERS: `reports/bc5-optimality-review.md`
  §3.2; register PERSIST-05.
- **3.12 The F-1 combat twin (the alloc-pin discriminator).** WHAT: bc6 landed F-1's
  static half (the movement tick's entire priced win — merged `8c19f01`); the combat
  twin (`CombatantGrid::candidates`) is blocked BY DESIGN: engine-slice
  `combat_adoption::fire_roster_fallback_arms` pins the combat grid arm's per-query
  alloc count > 0 as its fallback-arm discriminator, and the path has no production
  call site (the Q04 seam). IF a production combat-grid query path ever appears: apply
  the same RefCell scratch discipline AND re-pin the adoption test's discriminator to a
  non-alloc signal in the same change (a deliberate, documented pin movement — never a
  silent weakening). THE BAR: candidate sequences byte-identical + the re-pinned
  discriminator demand-equivalent. POINTERS: `reports/bc6-082b4e7.md` (the blocker
  analysis); register SIM-08 + BONUS-WAVE.

### 4. Recorded limitations the campaign accepted (context, not promises)

- **S6 known costs:** two pre-existing machine-speed flaky tests at base under load
  (`npc_perception` census, spine class-index — green in isolation; the diff touches
  neither), and combat rebuild +2.9 ms/revision at K=1,024 megastructure churn (bounded
  by the coarse cap; no authored roster has oversized hitboxes). Register SIM-08 flags.
- **P4 documented tightenings:** the generation-mismatch refusal is a deliberate
  documented tightening (an untested external-pointer window), and the thread-local
  classification instrument is parallel-test-isolated by design. Register PERSIST-03
  flags; `reports/review-p4-4fcb6eb.md`.
- **E9 out-of-file camera reads:** the playable/combat/encounter demos' own camera
  reads were left authoritative (out-of-file adoption surface; the mode-mismatch snap
  covers their toggles). Register E9 flags; `reports/review-s7-857e2f9.md`.
- **The open `lane-t19-animation` owner question:** the stale pre-handover RUNNING row
  in [AGENTS.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fbf706e6159b6d555faa66875a865a1cf90/docs/engineering-excellence/AGENTS.md) (worktree t19, branch `ee/overnight-t19-animation` —
  integrate the preserved lane work or retire it under the clean-slate plan) — an open
  owner question the orchestrator never acted on without direction. Register
  coordination notes.

## Product direction

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FUTURE-APP.md)

### The product

A **game-development engine editor** distributed as a standard desktop application:
download from the internet, run the installer, open the installed GUI. Not a shipped
game — the app IS the editor (the Unity Hub / Godot Project Manager class of product).

### The front door (the industry-standard hub)

Open to a start menu: **new game development · load saved development progress ·
settings · guides/how-tos · quit to desktop.** This is the exact convention of every
major engine (Godot's Project Manager, Unity's Hub, Unreal's project browser).

**Multiple games simultaneously:** many projects exist; **one project open per editor
instance** (the universal convention — no engine edits two projects in tabs in one
process). The hub lists all projects; opening a second project launches a second
instance. Build hub + one-project-per-instance first; multiple instances comes free.

### Projects map onto existing machinery

| Menu item | Existing engine concept |
|---|---|
| New game development | **A campaign root** — the persist layer's core concept (directory + journal + chain + founding identity) |
| Load saved development progress | `recover_at` — the most crash-tested path in the codebase |
| Multiple projects / instances | Campaign roots are identity-isolated; concurrent-writer safety is audited (head locks, typed stale refusals) |
| Project import/export (share a .zip) | The backup system (PERSIST-02) |
| Settings | A small prefs file — a different durability class than the journal; do NOT route prefs through engine-persist |
| Guides / how-tos | Rendered on the existing overlay/text stack |
| Quit | Clean close — and the journal makes even a crash quit safely |

The hub itself: a directory scan of campaign roots + a recent-projects list.

### Architecture (the staged discipline — the A06/E10 precedents)

1. **Grow the product layer IN PLACE first**: a module (`src/app/`) in the composition
   crate — menu state machine, prefs, save-slot browser, an `app` entry mode on the
   binary. Feature-gate workbench modes vs product mode (the E10 presentation-feature
   pattern).
2. **Extract a thin `engine-app` crate only when the boundary earns itself** (the
   A06/D-EE-10 rule): the trigger is the workbench and the product fighting over the
   crate — build times, feature sprawl, shard weight.
3. **Rename the composition crate at a quiet boundary** (never during in-flight lanes)
   to an honest name (`engine-game` class) once the product layer exists and the
   shapes are visible.
4. **engine-slice is NOT disposable** (recorded correction): it holds the save system
   (crossing), the NPC world (sim/region/npc), the playable content (encounter/player
   worlds), and the composition the app consumes. What does not ship is the workbench
   BINARY (CLI modes, benchmarks, census) and the tests — not the crate.

Dependency shape: `engine-app → engine-slice (default features) → {core, persist,
renderer, shell, animation}` — one direction, no new edges.

### Editor feature inventory (tiered)

**EXISTS / strong base:** windowed shell (SDL, E2-hardened); renderer with overlay +
glyph atlas + text metrics (the menu draws in-engine on this stack); shadows/post/sky;
skeletal animation core + admission (R8); positional audio (bounded, audit-hardened);
scene admission/replacement (R4 SceneDescription — the editor's data path);
WorldConfig/RegionConfig (the inspector's data-model seed); save/journal/backup
(best-in-class); determinism + replay.

**PARTIAL:** particles (rain exists; no editor); benchmarks/frame stats (no live HUD);
WGSL composition (shader hot-reload base).

**NEW — cheap (days–weeks):** project hub; prefs; save-slot browser; guides rendering;
command palette; themes/docking.

**NEW — the editor core (months):** scene hierarchy/outliner; viewport camera rigs;
**gizmos** (move/rotate/scale, snapping, grid — the classic first hard feature);
inspector panel; **undo/redo** (see wedge 2); multi-select/prefabs; asset browser +
thumbnails; play/pause/step in editor (wiring over the existing player/encounter
worlds); live inspection while playing; collision/AI debug overlays.

**NEW — large (quarters+):** asset import (glTF first); hot reload (assets + code);
timeline/animation editor; cinematics; terrain/vegetation; 2D sprite/tilemap stack;
visual scripting UI; plugin API; localization; input-rebinding UI; export presets.

**DEFERRED:** networking (replication/rollback — the determinism wedge makes this
easier than for competitors); console/mobile/web targets.

### The wedges (the reasons users switch — advertise these)

1. **Time-travel debugging + deterministic bug reports** — scrub the game backward;
   a user submits save+journal and the dev replays the exact bug bit-identically. No
   engine ships this first-class.
2. **Crash-proof projects + project-level undo** — the journal cannot corrupt or lose
   work; undo is an operation log the engine already has.
3. **Bounded and instant** — ~15 MB binary, cold-start in a blink, no dep sprawl
   (see the companion doc for the zero-dep end state).

### Build order

Hub → viewport + gizmos → inspector + undo → play mode → asset import. Each stage
enables testing the next. **The content gap is the largest non-engineering item** (the
audit was explicitly pre-asset-production); asset authoring runs alongside editor
construction, not after it.

### Packaging / installer

Windows: Inno Setup or cargo-wix (the code-signing cert is the real-world friction —
unsigned triggers SmartScreen). Linux: AppImage. macOS: deferred (Vulkan = MoltenVK —
the `macos-molvk-research` workflow exists). CI already builds all three platforms —
installer artifacts on tags are one step away. The installer ships the engine-app
binary + assets only, never the workbench.

## December campaign and workloads

The original finding IDs are retained for cross-reference. Jump to the
[cleanup program](#3-consolidated-cleanup-program), [workload portfolio](#4-workload-portfolio-the-w-union)
or [owner decisions](#6-owner-decision-register-merged-rulings-fold-in-as-event-time-row-annotations).

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/dec2consolidated.md)

### 2. Consolidated findings register

Every finding from all three sources, deduplicated where independently corroborated.
Source IDs: `AUD-*` = `dec2audit.md` §5; `GLM §n` = `GLMDec2Audit.md`; `09`/`08` = the
Ergo verification/cleanup subagents (`ergo-archive/reports/`).

#### 2.1 P1 — verification and safety controls

**F-01 — the count-gate selftest's heavy-sum negative control is vacuous.** (BOTH —
found independently by the GLM audit as its P1 and by Ergo 08 as CI-01; the highest-
confidence cleanup item.) `scripts/ci-count-gate-selftest.sh:511-513` correctly checks
the declared heavy aggregate 1,008; the negative control at `:549-565` doctors one group
pin and tests only `dsum == 931` — a literal two re-pins stale (931 → 947 → 1,008). A
normally-doctored sum is 1,009, so the `else` branch reports success; a **no-op
doctoring** that leaves 1,008 also reports success. GLM addition: the doctoring sed
relies on hardcoded indentation, so a failed match silently no-ops. The positive pin is
not wrong; the selftest's proof of rejection is. Fix (both audits converge): derive the
original sum and the accepted predicate from the live values, assert the mutation
changes the sum by exactly one and that the same predicate rejects it, add a
no-op-doctoring fixture that must fail, prefer variables over hardcoded diagnostics,
keep the partition negative control (a distinct property) and the docs gate separate.
Exit evidence: `bash scripts/ci-count-gate-selftest.sh` passes and both mutation and
no-op fixtures bite. [V]

**F-02 — the selftest's maintenance diagnostics are stale.** (ERGO — 08 CI-02.)
Darwin diagnostics at `:352-361` mention old pins 887/860 while checking 919/868;
Windows message 860 vs check 868; aggregate commentary at `:261-274` mixes the
historical 1,937 with the current 2,033/2/48 variables. Fix: interpolate from the same
variables the checks use. Same landing as F-01. [V]

**F-03 — the renderer's SAFETY-comment lint is not enabled.** (BOTH — GLM §13.6,
AUD-SAFE-01; 09 supplied the mechanism.) The workspace enables
`clippy::undocumented_unsafe_blocks` (root `Cargo.toml:44-45`), but
`crates/engine-renderer/Cargo.toml` has no `[lints]` table, so the lint is never
inherited — and `-D warnings` cannot enable an allow-by-default lint that was never
enabled for that crate. The crate holding ~401 unsafe blocks (all in the `vulkan`
subtree; containment itself is real and source-visible) therefore has SAFETY-comment
parity maintained by convention only (≈393 comments; several files below parity — not
proven defects, but unproven coverage). Fix: enable that specific lint crate-locally,
inspect actual diagnostics before remediation, do not blindly inherit every workspace
lint. [V]

#### 2.2 P1 — documentation and contract truth

**F-04 — `engine-persist` understates its actual boundary.** (ERGO — AUD-DOC-01; also
found by the main chat's own 04:09 report.) `crates/engine-persist/src/lib.rs:27-31`
denies housing the commit pipeline, encounter journals, compaction/retention; the same
file exports them (`:63-109`, re-exports from `:132`). Fix: rewrite the header around
the current boundary with explicit non-goals; preserve the historical provenance link. [V]

**F-05 — `consequence-batch/1` prose describes a `/2` implementation.** (ERGO — found
twice: main chat 04:09 report, 09 §2; consolidated as AUD-DOC-02. See the §0 erratum:
the GLM audit did not find this and its §8 repeated the stale name.)
`pipeline.rs:204` defines `CONSEQUENCE_BATCH_DOMAIN` as
`sektor7/engine-persist/consequence-batch/2` (schema value 2); stale `/1` prose at
`:17`, `:30`, `:1613`, `:2614`, `:2885`. `crossing.rs:3321` already names `/2`
correctly. Fix: correct the prose to `/2`, retain genuinely historical `/1` migration
explanation; never change the constant in a comment landing. [V]

**F-06 — CLI front-door documentation is stale.** (ERGO — AUD-DOC-03; also in the main
chat's 04:09 report.) `engine-slice/src/lib.rs:3-7` still calls the stdin prompt the
no-mode fallback; the parser (`main.rs:534-570`) selects the hub for zero arguments in
presentation+SQLite builds and makes `--stdin` explicit; `README.md:114-120` omits the
contract. Fix: state all three branches (hub / typed headless refusal / explicit
`--stdin`) in source and root README together. [V]

**F-07 — footstep-attack doc says 4 ms; the constant implements ~10 ms.** (BOTH — GLM
defect 1, AUD-DOC-04 row 1, 09-verified.) `engine-core/src/audio_synth.rs:94` vs the
divisor 100 at `:74-78` (≈10 ms at 48 kHz; the constant's own comment records the
rig-walk corrective 250→100 the fn doc never caught). Doc-only fix. [V]

**F-08 — public non-finite audio inputs can produce NaN against "never a NaN"
contracts.** (BOTH — GLM defect 2, AUD-AUD-01; 09 sharpened it to a real contained
behavior/documentation mismatch with the propagation paths.) `pan_gains(NaN)`
propagates through `clamp`, the float→index conversion (NaN as usize = 0), both
interpolation guards (compare false on NaN), and the lerp (`audio_mix.rs:140-157`);
`attenuation` with NaN distance reaches a NaN result (`:172-184`);
`pan_from_listener` can form `inf − inf` / `inf/inf` (`:201-222`). Contained:
presentation-only, never fingerprinted; `to_i16` saturates NaN to 0 at the device
boundary — but the mix can transiently poison. Severity: P1 contract truth, P2
behavioral remedy. Fix: an explicit deterministic non-finite policy per public function
plus direct NaN/±inf and listener-path tests, or a tested caller-side finiteness
boundary — decision CD-03. [V]

**F-09 — the SceneLedger "wiring boundary" paragraph predates the landed retirement
gate.** (BOTH — GLM defect 3, AUD-DOC-04 row 2, 09.) `scene_description.rs:2260-2270`
describes retirement as awaiting a follow-up; it landed (`renderer.rs:1131-1226`,
`:1321-1406`; `resource_growth.rs:49-52` says so). 09's boundary note: scene
**replacement** is still refused while resource families bind the live scene — the
corrected prose should state both the landed lifetime protocol and the remaining
family-specific replacement refusals. [V]

**F-10 — dangling `corner_content.rs` pointers.** (BOTH — GLM defect 4, AUD-DOC-04
row 3, 09.) `proc_texture.rs:116-119` (GLM anchor `:118`), `scene_description.rs:11-22`,
and `engine-slice/src/corner_scene.rs:11` present the deleted migration shim as a
current path. GLM refinement: the `scene_description.rs:22` mention is past-tense
historical narration and defensible. Fix: point each statement at its surviving module;
preserve the migration history. [V]

**F-11 — scratch-key entropy overclaim.** (BOTH — GLM defect 5, AUD-DOC-04 row 4, 09.)
`ancestry_accounting.rs:809-829` claims "two independent OS-seeded hasher states";
current std derives both `RandomState` finishes from one thread-local OS-seeded key
plus per-state counter variation. Contained: a transport MAC over spill/merge scratch
bytes; never a classification input, never serialized. Fix: correct the doc (a
transport guard, not cryptographic); any strengthening is CD-12 under the zero-dep
pillar. [V]

**F-12 — glyph-atlas scaffold language describes live machinery as future work.**
(ERGO — AUD-DOC-04 row 5.) `glyph_atlas.rs:14-23`, `:124-134`. Fix: replace
scaffold/future-tense language with the current CPU-atlas/Vulkan-ownership and
equivalence invariants. [V]

**F-13 — post-extraction animation prose still describes the deleted compatibility
shim.** (ERGO — AUD-DOC-04 row 6, 08 SC-01.) `engine-animation/src/lib.rs:6-12`,
`:378-387`; `engine-renderer/src/animation.rs:271-275`; `engine-renderer/Cargo.toml:21-25`.
Truth: `engine-animation` is canonical; the renderer owns GPU packing and internal
aliases; selected stable paths are root re-exports. [V]
**dec2-s2repairs event-time annotation (2026-12-04, this PR):** the
`engine-renderer/Cargo.toml` dependency comment is repaired to the E-S3 truth —
`engine-animation` canonical, the renderer's `animation` module the GPU packing
layer with crate-internal aliases, the stable public paths the
`engine_renderer::` root re-exports. The other F-13 sites were already healed on
the settled head `39a22c2` (sweep2 W8, file:line: `engine-animation/src/lib.rs:1-20`;
`engine-renderer/src/animation.rs:1-11`, `:271-277`).

**F-14 — the editor roadmap keeps a closed safety gate and a drifted anchor; the
backup/restore status needs three-state wording.** (ERGO — AUD-DOC-05 + AUD-SAFE-02;
09.) `docs/EDITOR-ROADMAP.md:91` keeps the valuable-data gate open on the
missing-source/journal-lock alias, but `backup.rs:857-874` validates the read-only
source before the lock and `pp_b1_backup.rs:423-480` carries the regression
(WORKLOG-SOL 17/17); the restore link targets `backup.rs#L1355` while `restore_backup`
is at `:1407` (bound-root authorization `:1420-1434`). Fix: "source/test-closed; exact-
HEAD execution and the owner's valuable-data decision still required" — not "unfixed",
not "unconditionally safe"; power-loss durability remains a separate evidence class. [V]

**F-15 — additional confirmed stale integration prose.** (ERGO — AUD-DOC-06.)
`composite_final.rs:10-13` (claims no fixture activation; calls it repeatedly);
`populated_meshes.rs:202-210` (nonexistent compatibility export);
`encounter_demo.rs:5-41` (implemented mechanisms as future integration);
`app/scene/assets.rs:153-158` (import flow as future consumer);
`combat_demo.rs:1980-1998` (blurs single-adversary vs wave-capable paths). [V]

**F-16 — the control plane contradicts landed history.** (ERGO — AUD-DOC-07 +
AUD-CTRL-01.) `engineering-excellence/README.md:36-44` still shows the campaign "at the
na15 landing" while `3f76940` (PR #112) and `0bb0780` (PR #121) merged;
`engineering-excellence/AGENTS.md:74` says E-S3/E-S4 are future work while `fcecedd`/
`915e09c` landed them; the README's M5 pin snapshot (`:47-83`) predates later landings;
the session registry retains historical `RUNNING` rows and a deleted checkout name; the
census at `:120-121` is explicitly pre-campaign (`1d4ecc9`). Fix: one dated
current-status snapshot; historical rows marked event-time with closure annotations;
A06 corrected by erratum with the two landing SHAs; pin reconciliation only from
measured actuals. [V]

**F-17 — deep links can pass the docs gate while pointing at the wrong symbol.**
(ERGO — AUD-DOC-08 + Appendix B.) `ci-docs-gate.sh` proves link existence and
line-anchor bounds, not semantic identity. Confirmed repair set: `dec2audit.md`
Appendix B (nine drifted targets in `ENGINE-REVIEW-2026-11-29.md` and one in
`EDITOR-ROADMAP.md`, with the verified-correct anchors listed). Fix: symbol name beside
each repaired link; commit-pinned permalinks preserved for provenance. [V]

#### 2.3 P2 — dead, superseded, and suppressed surface

**F-18 — `authenticate_audit_tx_unused`** (ERGO — AUD-DEAD-01): a ~107-line private
`#[allow(dead_code)]` duplicate of security-sensitive authentication logic
(`engine-persist/src/sqlite/reclaim_exec.rs:659-765`); the active path is the wrapper at
`:645-657`. The strongest deletion candidate: private, named unused, drift-prone.
Delete only it and its suppression, after reference confirmation. [V]
**C2 event-time annotation (`4572362`, PR #147):** deleted exactly; the forced
`dead_code` diagnostic is gone while the active wrapper and `authenticate_audit_on`
remain.

**F-19 — `ArchiveSeal.path` is written but never read** (ERGO — AUD-DEAD-02):
`migrate.rs:706-710` (rationale), `:746-753` (populate); only `head` participates in
the report. Remove the field or add a tested diagnostic consumer; do not touch seal
validation. [V]
**C2 event-time annotation (`4572362`, PR #147):** the private in-memory field was
confirmed unserialized and removed with its initializer/suppression; the seal's
`entry.path()` validation reads and bounded `MIGRATED` decoding remain.

**F-20 — suppression candidates** (ERGO — AUD-DEAD-03): `reclaim/discovery.rs:1294-1305`
`discover_keyed_set` under `cfg_attr(not(test), allow(dead_code))` (production uses
`_via`); `app/scene/assets.rs:158` blankets the now-consumed asset impl. Narrow across
all three feature configurations; compiler output, not textual search. [V]
**C2 event-time annotation (`4572362`, PR #147):** after F-18/F-19 removal,
`discover_keyed_set` is the sole remaining engine-persist default-row forced
diagnostic. It remains F-20/C3's live narrowing lane, not C2-deleted surface.

**F-21 — a design record is compiled as a private production module** (ERGO —
AUD-DEAD-04, 08): `engine-renderer/src/scene_contract_design.rs` (145 lines) is
included via `lib.rs:67` though it is a design record, and live comments navigate
through it. Relocate verbatim to the design/archive area with source-SHA provenance;
remove the module declaration; repair links (compiler check proves no executable
consumers). [V]
**C2 event-time annotation (`4572362`, PR #147):** relocation COMPLETE on that lane
to `docs/engineering-excellence/designs/CA-14-scene-contract.md` — the original
8,014 bytes are byte-identical, followed by a marked provenance section; the private
module declaration is removed and the renderer compiles. Historical old-path
mentions in this register are preserved as event-time citations, not live navigation.

**Retain list (explicit non-candidates — both audits):** wire/domain strings and legacy
compatibility readers; crash-test seams and composite activation barriers; test-common
and platform-gated allowances; loader-lifetime fields whose ownership matters when
unread (Vulkan `entry`, audio `stream`); reserved lifecycle/resource variants; frozen
audits, recovery notes, measured-count provenance, supersession records. [V]

#### 2.4 P2 — integration hotspots (merged census)

**Re-measured at `5c9d9d9` by this consolidation (2026-12-03; pwsh line enumeration of
the clean working tree — physical and nonblank per file, nonblank = at least one
non-whitespace character).** This is the census of record and resolves the variance
between the source censuses: the delivered doc's §5.5 numbers are physical **except
`vulkan/frame.rs`** (its 4,557 is the nonblank count); the GLM audit mixed conventions
(`crossing.rs` 7,336 physical quoted beside `player.rs` 5,945 and `vulkan/frame.rs`
4,557 nonblank); the main chat's 04:09 report and subagent 08 used nonblank counts
(spine 16,015, crossing 7,176). Comparisons must still name their convention.

| File | Physical | Nonblank | Assessment (merged) |
|---|---:|---:|---|
| `engine-core/src/spine.rs` | 16,539 | 16,015 | Scheduler/admission/dependency core + ~90 batteries; split last, behind pure-move and byte-identity proof (BOTH) |
| `engine-slice/src/crossing.rs` | 7,336 | 7,176 | Six concerns in the production half (zero unwraps, lines 1–4677 [V GLM]); high-value boundary candidate (BOTH) |
| `engine-core/src/player.rs` | 6,221 | 5,945 | Five change reasons; **warning: the `cell_grid` grid constants must move with the grid family or the `cell_grid`→`player` import inverts** (GLM §4.3) |
| `engine-slice/src/app/hub.rs` | 4,880 | 4,693 | Editor decomposition candidate (ERGO names it first; GLM lists it second-tier) — CD-02 |
| `engine-persist/src/pipeline.rs` | 5,942 | 5,729 | High-consequence confirmation/retention; split only with differential + recovery evidence (ERGO) |
| `engine-persist/src/ancestry_accounting.rs` | 5,848 | 5,696 | Reclamation accounting; preserve its evidence vocabulary (ERGO) |
| `engine-slice/src/persist_demo.rs` | 4,085 | 3,964 | Separate product-independent lifecycle from demo presentation (ERGO) |
| `engine-slice/src/app/gltf.rs` | 3,790 | 3,676 | Natural seams: container / JSON+base64 / validation / mesh / mapping / fixtures (BOTH) |
| `engine-slice/src/encounter_demo.rs` | 2,880 | 2,760 | Clarify scope before splitting (ERGO) |
| `engine-slice/src/main.rs` | 2,690 | 2,609 | Keep one parse authority (ERGO) |
| `engine-renderer/src/vulkan/frame.rs` | 4,666 | 4,557 | Internally phased; split only if feature work touches it (GLM) |
| `engine-shell/src/audio.rs` | 2,448 | 2,338 | Two surfaces, independent consumers — consumer-justified split under the second-consumer rule (GLM) — CD-02/CD-13 |
| `engine-renderer/src/scene_description.rs` | 4,603 | 4,467 | S-01 union row: source-listed second-tier candidate; census alone assigns no C4 home and implies no split (GLM §15) |
| `engine-renderer/src/submission.rs` | 4,031 | 3,984 | S-01 union row: source-listed second-tier candidate; census alone assigns no C4 home and implies no split (GLM §15) |
| `engine-core/src/npc_memory.rs` | 3,240 | 2,993 | S-01 union row: C4 seam via GLM P0.5; the ONE retention order must stay in exactly one place |
| `engine-persist/src/journal.rs` | 5,759 | 5,477 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/recovery_classification.rs` | 8,072 | 7,847 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/ancestry_witness.rs` | 7,533 | 7,340 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/local/exclusion_tests.rs` | 9,251 | 9,161 | S-01 union row: census carried; no structural home assigned and no split implied |

**D2 hotspot delta (2026-12-05, the R2-D0 §8 D2 gate, recorded without
re-basing the event-time census above).** The hub split (#178) had already
re-shaped the original `app/hub.rs` row into `hub.rs` 1,522 / 1,454 +
`hub/battery.rs` 2,895 / 2,776 + `hub/run.rs` 508 / 499 (physical / nonblank at
`origin/main` `ee93a1b`). D2's service rewire measured **1,503 / 1,435**,
**2,923 / 2,804**, and **508 / 499** respectively at this tree: the composition
root's journal/campaign surface moved behind `ProjectService` (−19 physical /
−19 nonblank in `hub.rs`), the consumer battery followed (+28 / +28), and
`run.rs` stayed byte-identical — **net +9 physical / +9 nonblank across the
hub surface**. The old 4,880-line hotspot remains an event-time row, not a
live count.

**S-01 completeness correction (C5 packet, adjudicated C1).** The original 12
rows above were the AUD §5.5 list plus `vulkan/frame.rs` and `audio.rs` — not
the union of the three source censuses. The final seven rows are the
source-listed omissions, measured at the C0 tree and already recorded in
`dec2baseline.md` B.5; this register now carries the same complete 19-row union.
Only `npc_memory` gains a structural-home pointer (the existing GLM P0.5 seam);
the other rows are census carriage, not new split commitments.

Invariant warnings that travel with any split (GLM §13.1): the ONE retention order in
`npc_memory` must stay in exactly one place; each wire-invisible rebuild rule stays
single; the `cell_grid` constants above.

#### 2.5 P2/R — policy, evidence, and contained-risk register (GLM §13 unless noted)

| ID | Risk | Source / disposition |
|---|---|---|
| F-22 | No current-HEAD performance denominator; historical numbers name older trees (`263532f`, `df508da`), some raw artifacts absent, 5k/20k entity-scale rows withdrawn, lavapipe is correctness-not-speed | ALL3 (GLM, 07, 10; AUD-EVID-01) → §4 baseline program |
| F-23 | Two unratified policy behaviors already operating on destructive persistence paths: deletion-prefix resume (Option A/B/C pending) and prior-batch premise trust | GLM §13.2 → CD-11 |
| F-24 | `WIRE_MAXIMUM = u64::MAX` (`npc_world_save.rs:531-534`): documented-but-unenforced; composition boundaries must remember `restore_with_limits` | GLM §13.3 → CD-14 |
| F-25 | 2²⁰ traversal ceilings on walks/discovery/descents: fail-closed and typed; long-campaign watch item | GLM §13.4 → CD-15 |
| F-26 | Panic surfaces on public paths: four pipeline `expect`s (`pipeline.rs:2311, 2377, 2517, 2863` [V]); spine's deliberate loud panics (with `try_*` mirrors); animation pub-path asserts (by design, unreachable in-tree) | GLM §13.5 |
| F-27 | Two libm sin/cos sites without the player's documented carve-out (`collision.rs:126-127`, `adversary.rs:872-879`): construction-time, reset-reconstructs; a 1-ulp cross-platform difference would move fingerprints | GLM §13.7 → wording fix in C3 |
| F-28 | Hand-synced `CUES` table held shut by one test (SHELL-09); dual audio surface in one file | GLM §13.9 → CD-13, CD-02 |
| F-29 | R8 admission tier with zero in-tree consumers (staged for glTF skinning; the m5a importer is static-only) | GLM §13.10 → R4/skinning consumes it |
| F-30 | Cycle-check asymmetry: `probe_confirmed`/`pipeline::walk_chain` descents have no seen-set (termination emergent; destructive path protected by the cycle-checked survivor walk) | GLM §13.11 → cheap seen-set in C3 |
| F-31 | `WorkerFaultControl`/`ParkLatch` ship `#[doc(hidden)]` but un-gated in production binaries | GLM §13.13 → `test-support` feature in C3 |
| F-32 | Family-prefix triplication in persist (`composite_manifest.rs:66`, `session_anchor.rs:60`, `dark_reachability.rs:88`): pinned, fail-closed, drift test-caught only | GLM §13.14 |
| F-33 | Windows directory-sync no-op (ratified limitation; mitigated by `ProcessCrashOnly` tier honesty and the OC-P2 reclamation refusal) | GLM §13.15 |
| F-34 | Dark modules `pub` in production builds (documented inert; dangerous halves feature-gated) | GLM §13.16 |
| F-35 | Location-bound projects as a UX cliff (owner-ruled design consequence; recovery-path wording not surveyed end-to-end) + alpha prepared-not-released | BOTH (GLM §13.12, AUD-PROD-01) → CD-06 |
| F-36 | Record-vs-tree minor discrepancies (m2c "three passthroughs" vs four; shader 21/9 note vs 23/11/91; pipeline expects 3→4). Census variance resolved by the §2.4 re-measure: spine 16,015 and player.rs 5,945 were nonblank counts against physical 16,539/6,221; `vulkan/frame.rs` recorded as 4,557 in both source docs is the nonblank count — physical is 4,666 | GLM §15 + §2.4 re-measure → C5 reconciliation (PR #146); C1 integration: the seven S-01 rows are now carried above, GLM's variance records remain historical evidence, and C5's whole-tree snapshot at `90e5026` is 349 tracked Rust files / 413,654 physical lines (earlier 348 / 412,786 retained as event-time) |

#### 2.6 P3 — hygiene

- F-37: CI carries valuable executable gates mixed with very long historical
  measurement narratives; externalize prose to a dated archive only after proving the
  executable projection unchanged (comment envelopes workflow lines 1306–2235,
  3070–4194, 4202–4533 are **not deletion ranges**). (ERGO §5.7/C5.)
- F-38: product-facing `Sektor7` branding cleanable without touching any `sektor7/...`
  wire domain or the CLI negative regression. (ERGO §5.7.)
- F-39: do not spend early effort on cosmetic test-window titles, line-count reduction
  for its own sake, or historical file deletion. (ERGO §5.7; GLM plan §P0.5 discipline.)

---

### 3. Consolidated cleanup program

The phase skeleton is `dec2audit.md` §6 C0–C5 (the more detailed of the two plans; the
GLM plan's P0.1–P0.6 items slot inside it). Program risk table of record: `dec2audit.md`
§10. Cleanup law (both plans, unchanged): one concern per landing; one writer per file
per lane; no test weakening — count movement is a stop condition; no wire/domain/
fingerprint/save-byte/journal/migration changes by cleanup; pure moves proved
(token/structural multiset evidence, stable re-exports); history preserved, never
erased; `cargo fmt --check` and `clippy -D warnings` as separate chained gates; every
landing records command + exit status + tree SHA + count/pin effects.

- **C0 — baseline.** Record base SHA/toolchain/features/OS; **repair F-01/F-02 first**
  (both audits independently made the selftest repair item #1 — the negative control
  must bite before it is cited as a witness); run and archive the standard gates;
  per-binary counts; fingerprint/save double-runs; file/line census with convention
  named; compiler-confirmed dead code (not textual search); register unrelated defects
  rather than drive-by fixing. Exit: a reproducible baseline manifest; mutation and
  no-op fixtures prove both controls bite.
- **C1 — current-truth documentation.** F-04 through F-17, in `dec2audit.md` §6.3's
  order (persist boundary and batch-domain prose first, then front door, roadmap,
  renderer prose, audio/asset headers, control plane, anchors). The GLM plan's P0.2
  adversarial doc-vs-code sweep of destructive paths continues after C1 as a standing
  lane type (each sweep lands a fix or an "explicitly checked and found sound" row).
- **C2 — confirmed dead surface.** F-18, F-19, F-21, plus compiler-confirmed items from
  C0. Never combined with behavior changes.
- **C3 — lint and suppression narrowing.** F-03 (renderer SAFETY lint: enable, capture
  diagnostics, then remediate); F-20; plus the GLM P0.6 small hardenings: seen-sets for
  F-30, `test-support` feature for F-31, libm carve-out wording for F-27, v1 near-mask
  gate ordering (mask check before the 1,000-element column walks — wasted-work-on-
  corrupt-input only).
- **C4 — structural splits by change reason, after ownership maps.** First split is
  **CD-02** (the one genuine ordering conflict: Ergo names `app/hub.rs` — editor
  decomposition value, `app.rs` stays the composition point; GLM names
  `engine-shell/src/audio.rs` — consumer-justified dual surface — then `crossing.rs`).
  Both plans agree: `crossing.rs` qualifies now; `spine.rs` last; splits otherwise ride
  along with feature work (GLM P0.5 discipline). Carry §2.4's invariant warnings.
  Candidate seams per file: `dec2audit.md` §6.6 (hub, crossing, gltf) and GLM plan
  P0.5 (audio cue/device; crossing seven-way; player five-way; npc_memory three-way).
- **C5 — control-plane and presentation hygiene.** F-16 reconciliation; F-36 register
  corrections; F-37 CI prose externalization; F-38 branding; pin/census reconciliation
  only from measured actuals.

Acceptance matrix per class: `dec2audit.md` §6.8. Per-class verification gate commands
(the G1–G6 sets with exact cargo invocations): `ergo-archive/reports/
06-inventory-cleanup-debt.md` §4 — restored by this register after the delivered doc
compressed them. No cleanup landing may claim a performance improvement because code
became smaller.

---

### 4. Workload portfolio (the W-union)

`dec2audit.md` §8.5's W1–W12 is the canonical numbering (the delivered doc adopted
subagent 10's portfolio). Subagent 07 independently designed W1–W11 around existing
routes and GPU-tail closure; the two never saw each other. This section restores 07's
material as required modes/variants rather than renumbering — **ratify the folds as
CD-17** (RULED 2026-12-04, the night set: CONFIRMED as tabled — no new rows; the
table above is the settled portfolio shape).

| ID | Named workload (primary question) | 07-origin fold |
|---|---|---|
| W1 | `spine-small-typical` — idle/small/active/local-transition cost as unrelated population grows | 07-W1 population/activity folds here (typical mix) |
| W2 | `spine-10k-active` — 10,000 genuinely active NPCs, not admitted identities | 07-W2 entity-lod-scale and 07-W5 locomotion-batch fold here as variants |
| W3 | `overload-stall-recovery` — below/at/beyond budget through burst, stall, drain | 07-W3 = this; 07-W4 behavior-witness-activation folds as a variant |
| W4 | `spatial-scaling` — build/update/query scaling, small-set vs indexed crossover | — |
| W5 | `persistence-roundtrip-60hz` — save/load/publication latency under a 60 Hz workload | 07-W6 persistence-lifecycle = this |
| W6 | `populated-corner-frame` — physical-rig end-to-end frame latency, maximal composition | 07-W11 maximal-composition folds here and into W12 |
| W7 | `render-scaling-residency` — scaling and lifetime costs across population/effects kinds | 07-W8 render-cpu-derived-path folds as the CPU-side sub-case |
| W8 | `allocation-census` — hot-path allocation/reallocation and structural churn | 07-W10 = this |
| W9 | `history-retention-boundedness` — bounded resident memory without deleting authority | — |
| W10 | `audio-callback-input` — real callback timing, locks, bursts, saturation | new harness required |
| W11 | `editor-cold-interactive` — cold start, first usable frame, input-to-present | new harness required |
| W12 | `integrated-soak-determinism` — composed optimizations over time/recovery/backpressure | shares 07-W11 |

**Cross-cutting modes restored from 07 (required on the runs they apply to):**

- **Instrumentation A/B** (07-W7): every W1–W5 run reports disabled/enabled pairs with
  fingerprint equality — the cost of measurement itself is a workload.
- **Paired real-GPU protocol** (07-W9): W6/W7 rig sessions run paired A/B on the
  physical GPU; CI/lavapipe stays correctness-only.
- **Active-work proof** (both): W2 must prove actual active chains/executions, not
  admitted identities; W3 must distinguish sustainable progress from a bounded backlog
  that merely delays failure; W5's local and SQLite providers reported separately.

**Missing harnesses (subagent 10; the delivered doc's §8.2):** a unified baseline
manifest/runner, cold editor startup, editor input-to-present latency, a standalone
audio callback timing benchmark. **Manifest discipline** (what every run records) and the universal acceptance gates:
`dec2audit.md` §8.4 and `ergo-archive/reports/10-design-baseline-program.md` §3; the
trial-count protocol (10 independent measured CPU processes per workload, 5 independent
GPU runs, every run retained): `ergo-archive/reports/07-define-optimization-strategy.md`
§6. **07's proposed budgets** (correctness gate, 60 Hz frame budget, 5% screening
threshold, simulation/backlog, allocation/residency, persistence, audio budgets) were
dropped by the delivered doc's `[P]` markers — **ratify or reject as CD-18** at
`ergo-archive/reports/07-define-optimization-strategy.md` §7 (**RULED 2026-12-04,
the night set: RATIFIED as acceptance gates** — §6 CD-18 carries the full ruled
content; the budgets bind every R5 optimization landing).

**Claim law (both plans, identical):** a result is inconclusive within noise, under
differing actual work, on an unavailable platform route, or with raw evidence missing.
No historical number is a denominator; reuse methodology, not the number. Optimization
order: baseline/oracle layer → measurement corrections → redundant-work elimination →
algorithmic/index improvements → renderer/resource topology → startup/editor tuning →
tail qualification — one mechanism at a time behind a differential oracle, every
landing bit-compared against the slower path.

---

### 5. Consolidated roadmap (R0–R6 spine; GLM phases slotted)

- **R0 — ratify.** This register's §6 is the instrument; the boundaries in
  `dec2audit.md` §1 (no wire changes without ratified migration, no test weakening, no
  optimization without a current-HEAD denominator, no bundled landings) are inherited.
- **R1 — bounded cleanup + baseline.** §3's C0–C5 in small landings, in parallel with
  the §4 manifest and current-HEAD CPU baselines. No production optimization in this
  stage; unavailable routes marked, never fabricated.
- **R2 — editor data-model correction (D0–D3).** The authored-document contract
  (`dec2audit.md` §7.1–7.4): D0 contract-first (owner-ratified schema, identity,
  ordering, migration, bounded decode); D1 versioned deterministic `SceneDocument`
  with old-`postrust/editor-scene/1` decode and golden migrations; D2 one project/
  application service boundary; D3 multi-object/selection/asset-instance features onto
  it. *Reconciliation note:* the GLM plan ordered cleanup → triad directly; the
  consolidated order places R2 before the triad because 1b's glTF skinning authors
  into the document. 1a scripting step 1 may start in parallel (no file overlap).
- **R3 — close the M5 distribution gate.** Clean-Windows walkthrough on the exact
  release tree; headless replay/sample checks; both semaphore-replacement branches on
  the physical GPU; first-run sample authoring only after the gate (CD-06).
- **R4 — gameplay foundation ("can make a real game" triad), driven by one real
  interaction.** 1a Rust-native behavior seam (scripting ladder step 1; replay fixture
  is the first consumer, the sample project the second; scripted logic inside the
  determinism perimeter); 1b glTF skinning subset consuming the R8 admission tier
  (closes its second-consumer requirement and F-29); 1c deterministic physics v0
  seeded from `collision.rs` + the character controller (fixed-order, integer-first,
  sqrt-only with rationale); deterministic debugging fixtures. Scripting hosts and new
  dependencies stay owner-gated (CD-09/CD-10).
- **R5 — measured optimization.** Selection from W1–W12 only; renderer arc A (the
  four-step material-count migration recorded in `scene_contract_design.rs` at the
  audited tree — C2 event-time `4572362`/PR #147 relocated the CA-14 record to
  `docs/engineering-excellence/designs/CA-14-scene-contract.md` — then bindless,
  multithreaded recording, GPU-driven culling) with W6/W7 evidence first.
- **R6 — breadth and differentiators.** Asset pipeline (BCn first — the rig is
  NVIDIA), UI toolkit, renderer arc B, 2D pass family, editor hardening; then the
  determinism cash-ins (lockstep/rollback networking, time-travel debugging UX,
  server-side replay verification) and platform breadth, each owner-gated. Pulled by
  demonstrated project requirements, not incumbent checklists.

Exit criteria per stage: `dec2audit.md` §9.2–9.7 and Appendix D (definition of done).

---

### 6. Owner decision register (merged; rulings fold in as event-time row annotations)

Their = `dec2audit.md` §12 (1–7); GLM = `GLMForwardPlanDec2.md` §11 (D-1..D-10);
NEW = created by this consolidation. Ruled outcomes fold onto their rows as
event-time **RULED** annotations quoting `dec2rulings.md`, the lead-maintained owner
ruling log (the 2026-12-04 morning set + its contact-session supplement + the
CD-11 §4.2/§4.3 delta resolutions + the out-of-channel forensic record + the
night set, relay-delivered 22:05:22Z and folded at the queue flush); unruled
rows keep their tabled recommendations at their natural gates.

| # | Decision | Recommendation | Source |
|---|---|---|---|
| CD-01 | Cleanup authorization: C0–C5 as behavior-preserving, separately reviewed landings | Approve | Their 1 + GLM P0 |
| CD-02 | **First structural split** — the one ordering conflict: `app/hub.rs` (editor decomposition; `app.rs` stays composition point) vs `engine-shell/src/audio.rs` (consumer-justified dual surface) then `crossing.rs` | Either is evidence-supported; audio.rs is the smaller/risk-lighter first landing, hub.rs the higher-product-value one; `crossing.rs` qualifies now under both; `spine.rs` last | Their 2 vs GLM P0.5 (NEW framing) |
| CD-03 | Audio non-finite policy (F-08): deterministic guarded fallback + counted refusal on the three entry points, or tested caller-side finiteness boundary | The hardening (matches the crate's fail-visible pattern). **RULED 2026-12-04 — the hardening:** deterministic guarded fallback + counted refusal at the three entry points (`pan_from_listener`'s `inf/inf`, `attenuation`'s NaN distance, the mixer guards), the crate's fail-visible pattern; the dispatch lane is running | Their 3 = GLM D-7 + dec2rulings 2026-12-04 |
| CD-04 | Scene-document migration: authorize the D0 design + compatibility/migration contract before implementation | Approve D0 as specified. **RULED 2026-12-04 — RATIFIED AS LANDED:** D0 (PR #150, `docs/engineering-excellence/designs/R2-D0-scene-document-contract.md`) with OD-1..OD-10 as recommended; D1 authorized — and LANDED 2026-12-04 as #168 → main `d9ce2be` (the versioned deterministic `SceneDocument`, its 36-witness battery, the g1 684/heavy_sum 1045 re-pins); D2/D3 at their natural staircase gates, **the staircase CONFIRMED 2026-12-04 (the night set):** D2 dispatches now that #168 has landed, sequenced AFTER the hub split (one writer per file on `app/hub.rs`; D2 builds on the decomposed shape), D3 follows D2 at its gate; the ruling stands on its own today — the overnight row's content stands through this ratification alone (corrected 2026-12-04: never "doubly" ratified; its 02:23:52Z provenance was fabricated — no owner ruling existed there, the record-truth finding) | Their 4 + dec2rulings 2026-12-04 (+ the night set) |
| CD-05 | Performance evidence cadence: current-HEAD baseline capture + owner-rig W6/W7/W11 sessions before any optimization claim | Approve; schedule the first rig session after C0. **RULED 2026-12-04 (the morning supplement) — GO, EXECUTED same day:** the CD-05 owner-rig session ran W6 (the populated maximal corner, 11/11 serial legs green) + W7 + the K-slope release curve, every leg green — record `docs/engineering-excellence/RIG-SESSION-2026-12-04-CD05.md` (PR #172; raw artifacts in the ergo archive, 57 files); with the `d81f120` pod session these form the standing denominator set CD-18 names; W11's maximal free-look run stays owner-gated (offered) | Their 5 + GLM 1e + dec2rulings 2026-12-04 |
| CD-06 | Alpha sequence: keep distribution closed until the M5 gates pass; choose first-run sample authoring vs fixed-path tooling post-alpha | Keep closed; first-run authoring at the installed path. **RULED 2026-12-04 (the morning set's contact-session supplement): stays closed until the M5 gates pass — no action**; the post-alpha first-run authoring choice stays at its gate | Their 6 + GLM Phase 2 + dec2rulings 2026-12-04 |
| CD-07 | Control-plane adoption: make this register the maintained entry document (docs-gate/CI coverage) with the three sources as provenance, or keep everything as dated snapshots | Adopt on ratification; then the control-plane pointer + DECISIONS rows land as the first housekeeping commit. **RULED 2026-12-04 — ADOPT:** this register becomes the maintained control-plane entry doc; the `docs/README.md` pointer + these §6 folds are the adoption's first housekeeping step (this commit); the three source audits remain provenance, unchanged | Their 7 (generalized) + NEW + dec2rulings 2026-12-04 |
| CD-08 | Goal posture: "most optimized" pursued within the tie-break law (determinism/correctness outrank speed) — the law is the moat, not the brake | Keep the law | GLM D-1 |
| CD-09 | Scripting ladder timing: Rust-native step 1 now; Rhai/wasmi gate only on measured external need | As stated | GLM D-2 |
| CD-10 | Dependency additions under breadth pressure (fonts, physics sub-features, netcode transport): each against the elimination ladder | Hand-roll-first, case-by-case | GLM D-3 |
| CD-11 | The two unratified policies on destructive persistence paths (F-23): deletion-prefix resume Option A/B/C; prior-batch premise trust. **Evidence note (dec2-sweep1 at `90e5026`, behavior only):** the SQLite provider's pass 1 deletes inside ONE transaction (`sqlite/reclaim_exec.rs:496-498`), so a genuine interruption rolls back to all-present; a deletion-prefix-shaped absence on SQLite is therefore always external degradation, yet the provider accepts it under the same pending Option A/B/C tolerance (`:499-504`). The local provider's genuine-interruption rationale does not transfer to SQLite. This records the accepted current shape and does not ratify or recommend an option | Ratify before Phase R4 grows the write surface; the owner decision must account for the SQLite atomic-rollback nuance. **RULED 2026-12-04 — IN SHAPE, implementation guarded:** the SQLite provider refuses a deletion-prefix-shaped absence, typed as external degradation; the local provider's tolerance is evidence-gated — accepted only where the hash-chained journal proves the interruption at exactly that point; prior-batch premises are trusted only where the journal chain proves them; the implementing lane tables the source audit's verbatim Option A/B/C mapped to this shape BEFORE implementing; any divergence is stop-and-record, never silent reinterpretation | GLM D-4 + dec2-sweep1 §4 + dec2rulings 2026-12-04 |
| CD-12 | Scratch-key (F-11): corrected doc now, or strengthen the entropy source within the zero-dep pillar | Corrected doc; revisit only if scratch transport crosses a trust boundary | GLM D-5 |
| CD-13 | `CUES` table (F-28): keep pinned or generate during the audio.rs split (removing the hazard class) | Generate during the split — if CD-02 picks audio.rs first; otherwise a standalone landing | GLM D-6 (conditioned by CD-02) |
| CD-14 | `WIRE_MAXIMUM` (F-24): leave documented default + convention-enforced `restore_with_limits`, or make limits mandatory at the crossing | Leave open until the v2 anchor lands; then mandatory | GLM D-8 |
| CD-15 | 2²⁰ traversal ceilings (F-25): watch item or raise/configure with measured rationale | Watch item; revisit at first long-campaign symptom | GLM D-9 |
| CD-16 | Phase ordering: cleanup → data model → triad → breadth → differentiators → platforms; networking may pull forward one phase if a co-development partner appears | As ordered (R2 before the triad per §5's reconciliation note) | GLM D-10 + Their R0 |
| CD-17 | The W-union folds (§4): confirm 07's six workload questions enter as modes/variants of W1–W12 rather than separate rows | Confirm the folds as tabled. **RULED 2026-12-04 (the night set) — CONFIRMED as tabled:** 07's six workload questions enter as modes/variants of W1–W12; no new rows (§4's table is the settled portfolio shape) | NEW (Part 4 §4.3) + dec2rulings 2026-12-04 |
| CD-18 | 07's proposed budget numbers (§4 pointer): ratify as acceptance gates or reject | Ratify-or-reject after the first baseline session (they become gates only with measured denominators). **RULED 2026-12-04 (the night set) — RATIFIED as acceptance gates:** subagent 07's budgets (`docs/ergo-archive/reports/07-define-optimization-strategy.md` §7.2–7.8) bind every R5 optimization landing — the correctness gate on every performance landing (zero unexplained fingerprint/trace/canonical-save/packed-byte/approved-pixel differences, zero new validation errors, zero omitted vertices in W9, exact conservation, no test weakening); the 60 Hz interactive frame budget (CPU p99 ≤ 16.667 ms AND GPU p99 ≤ 16.667 ms on the named W9 route; complete GPU timestamps and presented cadence reported separately); 5% a screening threshold never proof, every optimization beating observed run-to-run noise with no guardrail metric regressing materially; the simulation/backlog budget (low demand = zero backlog growth; near-saturation = bounded/oscillating; overload reported as overload, never converted into a favorable throughput claim); the allocation/residency budget (zero-alloc contracts stay exactly zero; no unexplained post-warmup growth; peak AND end-state reported); the persistence budget (frontier capture O(1) in publication count; any sync op whose p99 approaches the frame reference flagged as frame-boundary risk); the audio budget (zero write rejections, zero dropped triggers on the maximal route; the absolute callback threshold only after the distribution is established); 144/240 Hz remain qualification tiers until separately ratified as product requirements. Denominator set: the `d81f120` pod session + the 2026-12-04 CD-05 rig session; no historical number is a denominator | NEW (Part 4 §4.4) + dec2rulings 2026-12-04 |

---
