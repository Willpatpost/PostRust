# Audit register snapshot · 2026-12-07

**Status as of 2026-12-11.** The rows below preserve the original dispositions
at the stated base. Use [PROGRAM-REGISTER.md](PROGRAM-REGISTER.md) for later
landings, including FA-11 asset-inclusive backups and FA-24 unchanged saves.
The [current review](DECISION-TEN-PRIORITIES.md) covers FA-02, FA-07, FA-08,
FA-19, FA-26 and FA-27. Other historical rows require individual verification
before being reported as open or closed.

**Prepared 2026-12-07 08:25Z by the owner-contact seat, on the owner's order:**
*"reconcile the audits — remove finished items, consolidate repeated items, one
single file for what remains."* This file is the consolidation. Read-only
extraction throughout — nothing in any repo, register, or campaign file was
modified or deleted; every deletion decision remains the owner's.

**Base of record:** drafted 08:25Z against `a61422b`; **updated 15:55Z
after the E-4 landing** — main is now `26498ea` (PR #202, the rusqlite
elimination). The FA-states were verified against the pre-E-4 tree; the
E-4-driven updates are marked inline.

**Provenance note (2026-12-07 consolidation):** the owner ruled the docs
consolidation the same day — the closed-campaign source files this register's
rows cite (FINDINGS, dec2audit, dec2baseline, the GLM reports, the `audits/`
tree, NEXT-STEPS, and the rest of the removed set) are no longer in the
working tree; every byte is readable at `a4ed3fb`, the pre-consolidation
main. This register records the December 7 inventory; the citations
are historical pointers into that tree. Pass 2 (the same day) merged the
campaign registers: the live rows now live in `PROGRAM-REGISTER.md` and the
rulings in `RULINGS.md` (the campaign logs carried verbatim); the four
source registers are readable at `79d5b04`, the pre-pass-2 main.

**Resolution rule:** an item counts as resolved only with (a) a landed,
CI-green PR, (b) an explicit owner ruling, or (c) a recorded
accepted/informational disposition. Everything else — open, owner-gated,
parked, queued, unruled, or a recorded qualified remainder — is listed in §2.

**ID convention (two audits collide on "F-numbers"):** `FA-##` = the
2026-12-06 foundation audit's F01–F27; `D2-*` = the December dec2 program's
rows (F-##, CD-##, C#, W##, R#); `NOV29-*` = the November 29/30 audit's
finding IDs.

---

## 1. The audit inventory — what each audit was, and what happened to it

| Audit | When / tree | Items | Final state |
|---|---|---|---|
| Pre-handover programs (strict-audit-IV `096f8d9`, INDEPENDENT-AUDIT `be910bf`, the per-crate sweeps) | Nov 27–28 | ~172 register rows (A/B/Q/CA/T/NEW) | **Retired by the owner's clean-slate handover 2026-11-28/29** — closed by owner decision, not by completion. ~100 rows were frozen short of closure ("dispositioned" ≠ closed) and were never re-adjudicated; the two later full-project audits (Nov 29/30, Dec 6) re-covered the same surfaces at later trees, so the frozen rows are superseded-as-record. Only T13/T14 were subsequently closed (via project-review PERSIST-05). **Live descendants carried in §2.E** (rig bars, parked boundaries, deferred ideas, the lane-t19 question). |
| Project review (`audits/project-review.md` + REVIEW-REGISTER.md) | Nov 28, `a21f625` | 38 findings | **38/38 LANDED (VERIFIED), zero open.** AUDIT-1..11 all ACCEPT/ACCEPT-WITH-NOTES, every material audit note corrected in-tree. Open tail is not findings: the rig bars and parked boundaries (→ §2.E). |
| nov29audit (`docs/nov29audit.md`, branch-only) | Nov 29–30, `8572b3d` | 109 findings (12 P2 / 33 P3 / 64 P4) | **109/109 closed at the owner ceiling** (108 landed + SHELL-05 superseded-by-CLI-evolution). Closed by: 2 seat-executed CI/docs PRs, na1–na5 (10), P3 waves na6–na17 (32), na25 (1), P4 waves na18–na24 (64). **12 qualified remainders → §2.B** (counted closed, recorded residual work). **Branch deleted 2026-12-07** after the item-by-item cross-reference verification — every remaining item captured; the CA-14 design record that rode the branch restored to the repo at `crates/engine-renderer/src/scene_contract_design.rs` |
| dec2 trio → `dec2consolidated.md` (CD-07 ADOPT) | Dec 2, `5c9d9d9` → executed to Dec 5 | 82 canonical rows (39 F / 18 CD / 6 C / 12 W / 7 R) | **61 resolved** (33 findings via PRs #141–#188 or ratified record; 10 CD decisions; C0–C3+C5; W1–W10+W12; D0/D1/D2; R4-1a; R0/R1). Register-lag closures verified via merge history: #166 (CD-03), #183 (F-38), #187 (F-31), #188 (F-37). **Not resolved: 21 rows → §2.B/§2.C.** |
| Foundation audit + continuation (F01–F21 + F22–F27) | Dec 6, `41bb7d6` / `3dab8db` | 27 findings | **27 open at the December 7 snapshot** — the historical code-side list → §2.A. (E-4, in flight, absorbs parts of FA-01/FA-09/FA-12.) |
| `FUTURE-DEPS-AT-SCALE.md` (#201) | Dec 7, `d91d06a` | rulings, not findings | Governs §2.D (the dependency end-state). Also **closes dec2's CD-09 scripting-ladder gate by ruling** (rhai removed from the ladder; `wasmi` never a dependency). |
| Review-campaign AUDIT-1..10 (process audits of landings) | Nov 28–29 | verdict registers | All ACCEPT-class; pin-recompute/per-binary audits of the landing chain — no remaining items. |

---

## 2. THE REMAINING ITEMS

### 2.A The foundation audit — FA-01…FA-27 at the December 7 baseline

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

### 2.B Qualified remainders from closed audits (counted closed; recorded residual work)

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

### 2.C dec2 program leftovers — owner-gated / parked / queued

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

### 2.D The dependency end-state — ruled 2026-12-07, in flight (FUTURE-DEPS-AT-SCALE)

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

### 2.E The inherited owner-side queues (from the frozen/review eras — still live)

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

### 2.F CI health / watch items

| Item | Status |
|---|---|
| The audio-flake load-sensitivity battery | Candidate audit item (2 recorded occurrences, rerun-green both) — "a load-sensitivity battery on the CI runners; never a test weakening" |
| Known flake classes (rerun-once, never weaken) | macOS contention (6 occurrences — most recently #193); macOS spine-flatness timing; the Windows config-batteries filesystem-state gate |
| NOV29-DOCS-09's forced-pair evidence | The superseded-push-cancels half of the concurrency ruling — the collection plan (forced-pair run logs) never executed |

---

## 3. The dedupe map — repeats consolidated (the same item across audits)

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

## 4. What was resolved and dropped (the accounting)

| Audit | Resolved | How |
|---|---|---|
| Project review | 38/38 | 27 packages + the bc1–bc7 bonus wave; AUDIT-1..11 all ACCEPT-class |
| nov29audit | 109/109 | 108 landed (2 seat PRs + na1–na24 waves) + SHELL-05 superseded; 10 qualified remainders extracted to §2.B |
| dec2 | 61/82 rows | PRs #141–#188 (+#166/#183/#187/#188 verified via merge history); C0–C3+C5; W1–W10/W12; D0/D1/D2; R4-1a; R0/R1; 10 CD decisions |
| Frozen pre-handover | retired by owner handover | ~100 rows frozen short of closure, superseded-as-record; T13/T14 closed via PERSIST-05; live descendants in §2.E |
| The ratification queue (NEXT-STEPS §4) | **complete** | All seven DECISION docs OWNER-RATIFIED 2026-11-30 — dropped from remaining |
| Dependency elimination | 4 of 5 targets + the ZERO | E-0–E-3 + E-5.2-L1 + **E-4** landed (#189–#195, #199, **#202**); local-only registry crates = 0 since E-2; census 15/7/0/51/70 → **7/7/0/45/55 pinned at main**; **`ash` is the sole remaining registry dependency** |

---

## 5. Epistemic notes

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
