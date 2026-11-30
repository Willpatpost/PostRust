# PostRust full-project audit — November 29/30, 2026

Reviewed branch `docs/nov29audit` at `8572b3d` (tree identical to `main` at the PR #75
merge), November 30, 2026. This report records 109 findings across the whole project —
six crates, the build surface, CI, scripts and maintained docs. Source line references
use this commit. Historical measurements belong to the commits and workloads on which
they were taken.

Method: six parallel read-only sweeps (engine-persist, engine-slice, engine-core +
engine-animation, engine-renderer, engine-shell + build surface, docs/CI/scripts), each
tracing the load-bearing paths end-to-end and grepping the smell classes (unwrap/expect
on fallible paths, panics on persisted input, unchecked arithmetic, per-frame
allocation, stale comments, dead config). The coordinating auditor independently
re-verified **every P2 finding against the tree** (cited lines read; mechanics confirmed)
before it entered this report; one sweep claim was corrected in the process (SHELL-01,
see its note). No builds or tests were run during the audit (deliberate: the local
`target/` is empty and the tree is CI-green at this exact SHA — run 46329396869).

**Post-delivery re-verification (2026-11-30).** The owner's changes
`8572b3d..318b7a9` — PR #76 (the spine flaky-test determinism fixes, spine.rs only)
and PRs #77-79 (the seven decision-doc ratifications, the t19 disposition, NEXT-STEPS
§4) — were reviewed against every audit item. **No item was deleted.** Dispositions:
the only territory overlap is PERSIST-02, which sits inside the P5 §4 parked boundary
"the literal chain-reads streaming restage" (ratified **as parked**) — noted in the
item, owner-dispatched; CORE-03/CORE-08 line references were updated to the post-#76
tree (this branch now carries main @ 318b7a9, so all refs are on-tree verifiable);
SHELL-01 now cites the OWNER-RATIFIED E11 (D-1 "strictness unified everywhere" makes
the residual a gap in a ratified contract); DOCS-07's stale closure-gate list was
verified still present in NEXT-STEPS.md at 318b7a9 (the ratification edits touched
§4, not §1.2); RENDER-15 is an implementation-precision note inside the ratified
D-G8-2 pressure policy, not a challenge to it. No other item touches a ratified
surface (G1/E9/E10/G5 parked follow-ups and the P5 remaining parked boundaries were
enumerated against the finding list).

Scope exclusions (deliberate, recorded so the next pass knows what was *not* looked at):
- **Device/GPU owner-rig items** — real-device capture/retry, cross-driver color,
  variable-stride palette adoption, planar shadow depth, Windows real-I/O injection.
  Deferred to the hardware owner per standing program decisions.
- **The load-flaky tests** (npc_perception census, spine class-index) — the owner is
  fixing those himself, in his own branch, as this audit ran.
- **Ratified choices** in `docs/engineering-excellence/DECISION-*.md`, and the
  load-bearing evidence records under `docs/engineering-excellence/` (audits, FINDINGS,
  DECISIONS, EVIDENCE, OVERNIGHT-LOG, REVIEW-REGISTER, AGENTS) — preserved history, not
  audit targets.
- **Standing CI offers already on file** — the config-batteries split / (b)-nightly for
  the 299s local-only persist battery, macOS heavy-shard grouping, ubuntu
  lavapipe-gate sharding. Not re-proposed; everything CI-related below is beyond those.

Context: this tree is the direct product of the just-closed 38-finding review campaign
(plus the owner's astra changeset). Every landed fix the sweeps re-read held up. What
follows is what that campaign missed — concentrated in durable-input edge cases, seams
between crates, per-frame/per-commit cost residuals, and post-sharding documentation
drift. **No P1 findings.**

## Findings by area

| Area | P2 | P3 | P4 | Total |
|---|---|---|---|---|
| engine-persist | 2 | 7 | 8 | 17 |
| engine-slice | 1 | 5 | 12 | 18 |
| engine-core + engine-animation | 2 | 5 | 6 | 13 |
| engine-renderer | 2 | 7 | 10 | 19 |
| engine-shell + build surface | 1 | 3 | 21 | 25 |
| docs + CI + scripts | 4 | 6 | 7 | 17 |
| **Total** | **12** | **33** | **64** | **109** |

(109 = 112 sweep findings minus three cross-sweep duplicates merged: SHELL-18 into
DOCS-13, SHELL-21 into DOCS-02, SHELL-22 into SHELL-03.)

Severity scale: **P2** = correctness/robustness bug or load-bearing misconfiguration
worth fixing before building further on the surface; **P3** = real defect or measurable
cost, bounded impact; **P4** = polish/hygiene/defensive depth. Effort: S (< an hour), M
(half a day-ish), L.

## Cross-cutting classes

1. **Unvalidated persisted/decoded identifiers indexing fixed arrays.** PERSIST-01
   (`boundary[region as usize]`) and SLICE-01 (`restored[npc]`) are the same defect in
   two crates: a raw u32 from journal decode reaches an array index with no
   application-level bound, where every sibling decision fails closed typed. One
   coordinated fix pass (bound at decode, bound at use, typed refusal, regression test
   with a hand-crafted envelope) closes both.
2. **Panic on fallible input at public/library boundaries.** RENDER-02
   (`assert_eq!` in `generate_mip_chain` on the attach path), CORE-06/CORE-11/CORE-12
   (animation byte-boundary types), PERSIST-12 (pub fixture helpers), SLICE-17/SLICE-18.
   The codebase's discipline is typed refusal; these are the residuals.
3. **Nonfinite/overflow edges in exact-arithmetic code.** CORE-01 (trace endpoint
   overflow → phantom hits), CORE-02 (NaN pose via degenerate timeline), CORE-04/CORE-07
   (player input/bounds fail-open edges), RENDER-06 (sky `disc_dir` NaN). All small
   guards at admission/consumption points.
4. **Per-frame / per-commit cost residuals.** RENDER-07 (full-population FNV per reuse
   frame), CORE-03 (blocked-map scan behind the per-frame watermark), CORE-05 (3 allocs
   per character per tick), PERSIST-02 (per-identity restage I/O per commit),
   SLICE-02 (per-occurrence coverage awards). Each has an already-landed in-repo
   counter-pattern to mirror.
5. **Maintenance-path I/O multipliers.** PERSIST-03/04/05 (reclaim linear finds,
   triple reads, quadratic manifest closure), PERSIST-06/07 (double chain walks, one
   fsync per retained transaction).
6. **Post-sharding documentation drift.** DOCS-02/03/07/08/12: the maintained docs and
   workflow comments still describe the pre-bc9/bc11 topology and pre-astra pins.
7. **Dangling citations of the swept 2026-11-28 docs.** SHELL-03 (≈15 source files +
   experiment harnesses cite removed briefs with no recoverability pointer).

## Implementation order

| Order | Work | Evidence to close it |
|---|---|---|
| 1. Durable-input bounds | PERSIST-01 + SLICE-01: bound `region`/`npc` at envelope decode and at the two use sites; typed refusals. | Hand-crafted corrupt-journal tests: out-of-range region and npc each surface the typed error (rotation, recovery), no panic in debug or release. |
| 2. Public-path panics | RENDER-02 (admission cross-check vs planned format), RENDER-01 (pose-index predicate in `retain`), CORE-06/11/12 (typed refusals in animation). | Malformed-asset tests: wrong `bytes_per_texel`, out-of-range `pose_index`, oversized joint ids each refuse typed; existing digests/pins unmoved. |
| 3. Exact-arithmetic edges | CORE-01 (finiteness guard on `to`; player twin), CORE-02 (alpha clamp + degenerate-timeline routing), CORE-04, CORE-07, RENDER-06. | Adversarial-value tests (huge range, equal key times, NaN look, NaN bounds, inf `disc_dir`); valid-input digests byte-identical. |
| 4. CI truth and coverage | DOCS-01 (rust-cache workspaces fix, confirm from a run log first), DOCS-04 (tree-side 79-target enumeration in the selftest), DOCS-09/10/16/18 (concurrency, census, redundancy, permissions). | Next runs: heavy-shard/macos jobs restore warm caches (step logs show the default workspace mapping + lockfile in the key); selftest fails on an unlisted tree target; superseded pushes cancel. |
| 5. CLI strictness residual | SHELL-01 (flag-shaped-value refusal for the five soak flags + `--app`). | The witness argvs (`--evidence-dir --no-overlay`, `--evidence-dir --headless`) become corpus refusals with nonzero exit. |
| 6. Cost residuals | PERSIST-02 (revision-grouped restage), RENDER-07, CORE-03/05, SLICE-02, PERSIST-03/04/05/06/07. | Differential batteries + measured before/after (the house pattern: prediction, then measurement, pins only from actuals). |
| 7. Docs truthfulness | DOCS-02/03 (README + control-plane pins/topology), DOCS-07/08, SHELL-03 (recoverability pointers at `ba46501`), the P4 doc rows. | Docs gate + a re-read against the workflow; every maintained claim matches the tree. |
| 8. Polish wave | The P4 rows, in whatever order the owner values. | Per-row; most are one-liners. |

The most useful existing infrastructure remains: the deterministic oracles, byte-level
save tests, process-death recovery twins, CPU reference render paths, allocation
counters, and the count-gate selftest. Extend those at the transitions above.

---

# P2 findings (all re-verified against the tree by the coordinator)

## PERSIST-01 | P2 | rotation.rs:508 — unvalidated persisted region panics the rotation classification

`boundary[envelope.id.region as usize]` indexes the `[u64; REGION_COUNT=8]` anchor
boundary with a raw u32 from `ConsequenceEnvelope::decode` — decode/`validate`
(envelope.rs:451-535) bound nothing (the only region bound in the crate is the 10-bit
`pack_stage4` check the decode path never calls). A journal whose envelope identity is
carried by a corrupt/foreign canonical batch with `region >= 8` panics the maintenance
path where every neighboring decision fails closed typed (`CorruptCommitted`,
`ConfirmedProvenanceMismatch`).

**Fix (S).** Bounds-check before indexing: out-of-range region → not-subsumed (retain,
conservative) or a typed `SessionRotationError`/`SaveError::Integrity`; optionally add
a `region < REGION_COUNT` gate to `ConsequenceEnvelope::validate` so the whole decode
surface rejects out-of-layout identities once (this also feeds SLICE-01's region arm).

## PERSIST-02 | P2 | residency.rs:1500-1537 — commit-path pre-restage re-reads the confirming revision per identity

`restage_generation` calls `restage_verified` **per row** (residency.rs:1523-1527):
each call re-reads the row's confirming revision record and all its content objects
and re-decodes every batch (1393-1427). Identities confirmed by the same revision —
the normal shape, one revision batches many keys — pay the full read/decode cost once
per identity. `restage_from_cold` runs on **every `commit_canonical`**
(`pre_restage_window`, pipeline.rs:3024-3030): a window referencing K keys confirmed by
R revisions costs K× instead of R× (SQLite: K× DB round-trips). The recovery path
already solved this — `restore_covered_for_recovery` (pipeline.rs:1843-1944) groups
"by confirming revision — the per-revision verification reads each record and batch
exactly once". The commit path never got the same treatment.

**Fix (M).** Mirror the recovery shape: group `wanted` rows by `row.revision` during
the segment walk, one read/decode pass per distinct revision, matching the recovery's
verification order and error surfaces. `residency_cold_differential` already exists to
pin equivalence.

**Owner-ratification note (2026-11-30).** P5's §4 parked boundaries were ratified AS
PARKED, including "the literal chain-reads streaming restage" — the broader
restage-I/O redesign territory this finding sits in is owner-dispatched future work.
The narrow revision-grouping fix above (mirroring the already-landed recovery path)
is this finding's scope and should land only on the owner's dispatch.

## SLICE-01 | P2 | crossing.rs:3699/3812 — recovery panics on an out-of-domain envelope npc

`recover_with_root_policy` projects journal envelopes as
`(envelope.id.npc as usize, milestones)` (3700-3704) and later indexes
`restored[npc]`, `scratch_at_snapshot[npc]` (both `NPC_COUNT == 1000`, 3813-3816) and
`apply_recovered_crossings(npc, …)` (itself indexing `milestones[npc]`). The npc field
is a raw u32 from engine-persist decode with **no application-level bound**
(engine-persist cannot know NPC_COUNT). Contrast: the plan half of the same
transaction IS bounds-checked (`DeactivationPlan::restore`, crossing.rs:306-307,
`npc >= NPC_COUNT → Integrity`), and the function's stated posture is "fail closed,
never a silent partial restore" (3691-3696). A journal carrying an envelope npc ≥ 1000
(corruption, foreign campaign, decodable bit-flip) panics the crash-recovery path —
the one place the input is durable bytes the process did not just write.

**Fix (S).** Validate `envelope.id.npc < NPC_COUNT as u32` (and `region <
REGION_COUNT` for symmetry) when building `envelope_milestones`; violate → typed
`TransitionError::InstallIncompatible { detail: "recovery/envelope-npc-bound" }`,
mirroring the plan's own check. Regression test with a hand-crafted envelope.

## CORE-01 | P2 | combat.rs:388 (+296, player.rs:1364) — overflowing trace endpoint invents hits and occlusion

`resolve_attack_over` computes `to = point_at(origin, look, range)` — plain
`origin + unit·distance`. A contract-VALID huge range (finite ≥ 0, e.g. `f32::MAX`)
with a large same-sign origin component overflows `to` to ±inf. The slab primitives
never validate endpoint finiteness on their linear path: with `direction = inf`,
`t = (bound − origin)/inf` collapses to ±0, the swap never fires, and the final gate
passes → **`Some(0.0)`** — a target box entirely BEHIND the origin resolves as a Hit
at distance 0; a wall anywhere in the world resolves as `Occluded { distance: 0 }`
(the broad phase falls off for non-finite extents per its documented fail-closed
fallback, then the linear path gives the wrong answer). `combat_query_spans`
(combat.rs:580-595) even anticipates "a `to` that overflowed at huge range" — but only
to route the GRID off; the linear fallback it trusts is wrong. Deterministic (same
wrong answer everywhere), so no replay divergence — a correctness bug in the published
geometric contract.

**Fix (S).** Fail closed at the source: after computing `to`, guard
`to.iter().all(is_finite)` — saturate each axis toward its sign's `f32::MAX` (near-
infinite ray, correct tiny t) or return `Miss::Clear` (no finite geometry excludable).
The same one-line non-finite-`d` guard in `segment_aabb_t`/`segment_box_hit` (treat
like the `d == 0.0` out-of-slab branch) closes the player-side twin. Target the ±inf
class; the NaN class is separately documented (player.rs:1093-1099).

## CORE-02 | P2 | engine-animation lib.rs:911-916 — `sample_pose` totality gap poisons poses via NaN

The R8 repair guards duration/t but not the keyframe timeline. The bracket scan
defaults to `t0_idx=0, t1_idx=1` when no pair matches, then computes
`alpha = (t−t0)/(t1−t0)` unprotected: **equal key times → 0/0 = NaN** (the "11 of 11
joints nonfinite" class R8 was built to prevent — `delta_pos` NaN propagates into
every skin matrix); **first key > 0** (hand-buildable `Clip` with pub fields) →
negative-alpha extrapolation backwards. The admitted path refuses both at creation
(`ClipAdmissionError::NonIncreasingTime`/`FirstTimeNotZero`, asset.rs:271-283) and
`ClipAsset::sample_into` carries a defensive `alpha.clamp(0.0, 1.0)` (asset.rs:390) —
the compat twin does not. The doc claims TOTALity "for every f32 a caller can pass";
true in `t`, false in clip content.

**Fix (S).** Mirror `sample_into`: clamp alpha to [0,1]; route a non-finite or
non-positive denominator (`t1 <= t0`, wrap-branch `duration <= t0`) to `zero_pose()`.
Valid clips bit-unaffected (their alpha is already in range) — every digest pin holds.

## RENDER-01 | P2 | population_snapshot.rs:920 — `retain` skips the pose-index admission predicate

The borrowed path refuses typed when an npc's `pose_index` falls outside the supplied
pose blocks (submission.rs:631-648), and `update` re-runs the same predicate over
post-state (1156-1168). `retain` — whose doc claims "every element validates" — checks
only count capacities; `repack_populations_bounded` (proxy_instances.rs:478) contains
zero pose validation (verified by grep). A retained population with
`pose_index >= npc_poses.len()` admits at retain and, per the R7 design ("a snapshot
frame validates NOTHING per frame"), submits every frame: the skinned shader indexes
`poses[base + joint]` with `base = pose_index·11` — reads past the slot's pose region
(garbage skinning, no error anywhere; strict drivers: undefined behavior).

**Fix (S).** Run the identical predicate in `retain` before anything mints (or factor
one shared pure fn for all three sites — the crate's "one implementation" discipline):
out-of-range → the borrowed path's typed refusal text.

## RENDER-02 | P2 | textures.rs:375 — authored texel size never checked against the ROLE's format; chain path panics

Admission validates `asset.extent.matches(&asset.bytes)` — bytes against the extent's
OWN claimed `bytes_per_texel` — but the upload plan's format is derived purely from
the ROLE (always RGBA8, 4 B/texel). An authored
`TextureExtent { 128×128, bytes_per_texel: 2 }` with 32,768 bytes **admits**. On a
single-level role the pooled upload catches it late-but-typed; on a chain-bearing role
(`WorldMaterial`, mips > 1) it reaches `generate_mip_chain`'s
`assert_eq!(len, w·h·4)` — **panic inside `Renderer::attach_program`**, a public safe
API, where the crate's contract says refusals happen "device-free, whole, before
anything is built."

**Fix (S).** In `SceneProgram::admit`'s per-asset step, require
`bytes_per_texel == texel_bytes(plan.format)` for the asset's role; optionally make
`generate_mip_chain` return `Result` (the only assert-panicking pure function on the
attach path).

## DOCS-01 | P2 | engine-ci.yml:2264/2618 — rust-cache `workspaces: "engine -> target"` maps a directory that does not exist

The macos-arm64 job and all six heavy-shard legs configure Swatinem/rust-cache@v2.9.3
with `workspaces: "engine -> target"` — there is no `engine/` directory (the workspace
lives at the repo root; the other three jobs correctly carry NO `workspaces` input,
and the CI-C1 comment documents the Sektor7-era mapping "was dropped in the
extraction"). Verified against the pinned action's source (config.ts:142-152,
workspace.ts:14-44): the action resolves `root = $GITHUB_WORKSPACE/engine` and caches
`engine/target` — a path cargo never writes — so **compiled artifacts are never cached
or restored on 7 of ~20 runners** (full dependency rebuild incl. vendored SDL3 cmake
each run); `cargo metadata` fails silently, and **Cargo.lock/Cargo.toml drop out of
those jobs' cache keys**. This partially explains the heavy steps' 9-11 minute band
and directly contradicts the workflow's own cache-design comments. Nothing fails —
which is why it has gone unnoticed since Mac 1 (2026-10-20).

**Fix (S).** Delete the `with: workspaces:` line in both jobs (default `.` → `target`
applies). Confirm first from any recent run log — the rust-cache step prints its
workspace config and key; expect `engine -> target` and a lockfile-hash-free key on
macos-arm64/heavy-shard vs the correct form on the matrix jobs.

## DOCS-04 | P2 | engine-ci.yml:3775/3809/3840 + selftest:386-390 — new engine-slice test binaries silently skip Linux/Windows

bc11 sharded the heavy battery into three explicit `--test` lists (g1: 47, g2: 14,
g3: 18 = 79). A NEW `tests/<name>.rs` binary matches no selector: the Linux/Windows
heavy-shard commands run only listed targets, so it **never runs there**; the
macos-arm64 job runs the whole battery (engine-ci.yml:2378) so it DOES run on macOS —
and since macOS carries no absolute pins (E4 relative accounting) and the Linux/
Windows group pins are unchanged (the binary never ran there), **every gate stays
green**. The selftest cannot catch the omission: its partition control hardcodes `79`
counted from the workflow's own lists — enforcement is one-way (adding-without-
updating fails; omitting passes). The inventory-guard comment asserts the opposite
("new test targets … run automatically", 2622-2625) — true for the five tests-shard
crates, false for engine-slice since bc11. Silent cross-platform coverage divergence,
the exact class the E4 discovery loop closed for engine-shell.

**Fix (M).** Extend the selftest with a tree-side enumeration (the E4 precedent:
`ls crates/engine-slice/tests/*.rs` or cargo metadata basenames) diffed against the
union of the three groups' lists — every tree target in exactly one group, and vice
versa. Correct the "run automatically" comment to name the bc11 obligation.

## DOCS-03 | P2 | docs/engineering-excellence/README.md:38-43 — the CI-pin snapshot is stale and describes the superseded topology

The control-plane README (declared "maintained, always-current" and watched by the CI
path filter precisely because it carries pins) states: "main shard 1901 / 2 / 47;
heavy shard 852 / 68 / 89; renderer-release 356 / 0 / 8" — the G9-era pins. Current
tree actuals (centralized, selftest-verified): main = the three per-crate shards
679+887+371 = **1937/2/48**; heavy = 510+104+246 = **860/68/91** (post-astra);
renderer-release **371/0/9**. The singular "main shard"/"heavy shard" shape also no
longer matches the bc9/bc11 three-shard sets. Ten integrations of drift on the human
cross-check for the CI gates.

**Fix (S).** Refresh the paragraph: the three per-crate main pins (sum 1937/2/48),
the three heavy-group pins (sum 860/68/91), renderer-release 371/0/9, naming the five
jobs.

## DOCS-02 | P2 | README.md:99-104 — "sharded exactly as CI runs it" shows commands no CI step runs

The contributor-facing local-run recipe presents the pre-bc9/bc11 aggregates
(`--workspace --exclude engine-slice` + the single heavy-battery command). Since bc9
the main battery is three per-crate shards (engine-ci.yml:2079/2163/2215); since bc11
the Linux/Windows heavy battery is three explicit `--test` group lists (the whole-
battery command survives only as the macOS step). A developer cannot reproduce a
shard count-gate failure locally from these instructions. (The engine-shell sweep
filed the same rows as SHELL-21 — merged here.)

**Fix (S).** Update to the three per-crate shard commands; note that CI additionally
splits engine-slice's battery into three `--test` groups (macOS runs it whole).

## SHELL-01 | P2 | engine-slice/src/main.rs:811-817 + soak_scenario.rs:1474-1480 — soak-flag values accept flag-shaped tokens (E11 residual)

The five namespaced integrated-soak flags (`--soak-wall-seconds`,
`--stabilization-deadline-secs`, `--scenario`, `--scenario-seed`, `--evidence-dir`)
are skipped by the demo-persist parser with a blind one-token consume, then re-parsed
strictly by `SoakOptions::parse` — which validates **missing** values (end-of-args
`.ok_or` — verified; the coordinator's correction to the sweep's phrasing) but takes
the next token **verbatim** as a value with no flag-shape check (unlike the campaign
directory itself, main.rs:742-744, `if dir.starts_with("--")`). Witness:
`--evidence-dir --no-overlay` parses clean, creates a directory literally named
`--no-overlay`, silently drops the overlay-off request, and reports `overlay=true`;
`--evidence-dir --headless` silently converts a requested headless run into a
graphical one. Exactly the defect class DECISION-E11 documents as eliminated
("`--demo-persist --headless` treating the flag as a directory name") — the campaign
fixed the campaign-dir case and missed the five soak flags. E11 is now
**OWNER-RATIFIED** (2026-11-30; D-1 "strictness unified everywhere") — this residual is
a gap in a ratified contract, not an open design question. Automation-facing silent
misconfiguration, exit 0.

**Fix (S).** Refuse flag-shaped values the way the campaign-dir check does — in both
parsers (peek; error `"{flag} requires a value"` if absent or `--`-prefixed; a shared
`value_after(flag, args, i)` helper is cleaner). Add the two witness argvs to
`demo_persist_directory_and_soak_contract`.

---

# P3 findings

## engine-persist

- **PERSIST-03** | reclaim/execution.rs:77 | `verify_newest_first_order` does a linear
  `index.iter().find` per unit — O(2^16 × 2^16) worst case inside every provider's
  authenticated reclaim admission, while discovery.rs:462 already binary-searches the
  same sorted index. **Fix (S):** `binary_search_by` (sortedness already load-bearing).
- **PERSIST-04** | reclaim/execution.rs:203-243 | the survivor walk reads each content
  object up to 3× per record (ledger-expansion pass + survivor loop + first-ref
  re-read) — triples the most expensive maintenance walk; each read is hash-verifying
  (SQLite: a round-trip). **Fix (M):** read once per record, reuse the buffer for all
  three checks.
- **PERSIST-05** | composite_append.rs:150-165 | manifest entry lookup is a linear
  `find` per chunk (up to ~16.7M comparisons per closure at 4096²) plus a full-chunk
  `to_vec` (8 MiB class) made only to hash it; same shape in
  composite_manifest.rs:594-616. **Fix (S/M):** a `HashMap<Hash, &ManifestEntry>` per
  manifest; hash the borrowed slice.
- **PERSIST-06** | rotation.rs:427-459 | the journal-root binding probe (two full
  chain descents) runs twice per rotation, the second obtained via `.expect` over a
  re-derived read a concurrent writer could change. **Fix (S):** reuse the first
  probe's result; drop the second walk and the expect.
- **PERSIST-07** | rotation.rs:756-766 | rotation re-appends each retained transaction
  through `append_transaction` = **one fsync per transaction** (journal.rs:3277); at
  the 4096-tx rotation cadence that's thousands of fsyncs where correctness needs one
  pre-flip fsync (the walk-verify + flip already provide the ordering; a death
  mid-batch leaves a truncated tail the scan refuses). **Fix (M):** a batched
  re-anchor mode; coordinate with the journal fault seam + rotation crash-matrix
  tests.
- **PERSIST-08** | journal.rs:3516-3535 | `identity_status` scans every transaction ×
  envelope per identity — O(n×m) while `transaction_position` uses the campaign's
  `committed_index`; no production caller today (pub-API time bomb; the doc calls it
  "the pipeline's per-key view"). **Fix (S):** an `identity → TransactionId` map at
  the admission sites, or `#[doc(hidden)]` + cost note.
- **PERSIST-09** | worker_stats.rs:393,415 | `.expect` on the stats mutex ("single
  writer, rare readers") — a reader panic poisons it and every subsequent worker
  `record()` panics: diagnostics amplifying failure. **Fix (S):**
  `unwrap_or_else(|p| p.into_inner())` (plain counters, always readable).

## engine-slice

- **SLICE-02** | crossing.rs:4494/4507/4534 | `build_anchor` awards coverage
  per-occurrence (`1..=amount` × `award_durable`, each a fresh Vec alloc + sort inside
  `Coverage::insert_span`); the aggregate `apply_durable_span((0, amount])` is
  bit-identical with one insert — soak-scale recovery cost (deltas in the
  thousands-to-tens-of-thousands per identity). **Fix (S):** replace the three loops
  with one span insert; coverage identical, no fingerprint/pin moves.
- **SLICE-03** | crossing.rs:4562 | unchecked `+=` on u64 inside the anchor's
  conservation input (siblings at 4540/4565 use `saturating_add`) — an overflow
  presents as a debug panic or a misleading conservation halt. **Fix (S):**
  `saturating_add` or a checked map to `InstallIncompatible { "applied-amounts-overflow" }`.
- **SLICE-04** | encounter_demo.rs:1328 | hit-target clamp: `target −
  ADVERSARY_ID_BASE` u32 underflow panics in debug, wraps in release → bypasses the
  `usize::MAX` arm and clamps to the LAST adversary — silent wrong-body damage in the
  fingerprinted accounting. Unreachable today (resolver returns roster ids) — which is
  why it should refuse, not improvise. **Fix (S):** `checked_sub` → the refused shape
  one arm below (counter, `impact = None`), never a clamp.
- **SLICE-05** | encounter_demo.rs:566 | the encounter event log `Vec<(u64,String)>`
  grows unboundedly within a round (only a full-round `reset()` clears it); the
  presentation stream beside it already models the bounded+drop-counter fix
  (EVENT_CAPACITY 32). **Fix (M):** cap with a `dropped_events` counter folded into
  the fingerprint (a conscious repin), or bound only the interactive loop.
- **SLICE-06** | corner_demo.rs:187 | dead `step_accumulator` field
  (`#[allow(dead_code)]`) whose doc claims it drives the crowd while the free-look
  loop uses its own local — a stale doc that will mislead the next timing change.
  **Fix (S):** delete the field + initializations; move the doc's substance onto the
  local.

## engine-core + engine-animation

- **CORE-03** | spine.rs:2948-2956 (post-#76 refs) | `min_pending_due`'s blocked arm
  scans the whole `blocked` map per call (re-verified present at 318b7a9, shifted from
  :2928 by the determinism fixes) while `held` got an O(log n) index — and this feeds
  `processed_through`, the documented per-frame overlay query (the exact cost argument
  `max_executed_due` was made O(1) for). **Fix (M):** a `blocked_index` BTreeSet/
  lazy-deletion heap at the park + release/requeue sites, the `held_index` precedent.
- **CORE-04** | player.rs:2311 | `pending_look` accumulates raw non-finite deltas —
  one NaN look zeroes every subsequently buffered look until a tick consumes it (the
  consumers sanitize; the buffer doesn't). **Fix (S):** sanitize at accumulation,
  exactly as the two consumers already do.
- **CORE-05** | engine-animation asset.rs:663-702 | the admitted crowd path allocates
  3 Vecs per character per tick (`compose_joint_worlds`/`skin_matrices_admitted`/
  `pack_pose_block`); the reusable-buffer discipline landed on `sample_into` only —
  the asset path is the allocator-bound one. **Fix (M):** `*_into` twins taking
  caller-owned buffers, the `sample_into` precedent; keep allocating wrappers.
- **CORE-06** | engine-animation lib.rs:648 | `skin_vertex` indexes the palette with
  raw Pod-cast joint ids — `joints[i] = u32::MAX` with weight > 0 panics; the admitted
  wrapper checks but responds with an `assert!` of its own. A byte-boundary type
  (`#[repr(C)] bytemuck::Pod`) is exactly the input class that carries arbitrary u32s.
  **Fix (S/M):** typed refusal from the public wrappers (mesh admission refuses at
  load), or extend the same informative check to the compat form and document the
  contract.
- **CORE-07** | player.rs:917-920 (+1326-1352) | `with_bounds` is the one player input
  surface with no R4 validation — NaN bounds fail OPEN (clamping silently disabled,
  player walks out of the world), inverted bounds double-clamp into a phantom wall.
  **Fix (S):** refuse/clamp at admission matching `RotatedCollider::new`'s shape, or a
  `bounds_invalid` outcome flag.

## engine-renderer

- **RENDER-03** | vulkan/context.rs:1790-1800 | `pick_depth_format`'s final arm
  returns `D16_UNORM` without checking D16 support — no refusal arm, contradicting the
  function's own "never creates an invalid device state" doc. **Fix (S):** refuse
  typed naming the three formats probed.
- **RENDER-04** | vulkan/context.rs:1615-1657 | physical-device selection swallows
  enumeration/query errors (`.ok()?`, `.unwrap_or(false)`, `.unwrap_or_default()`) —
  a driver-level failure masquerades as generic `NoDevice`, indistinguishable from a
  headless machine; an ICD crashing one query silently drops an otherwise-fine GPU.
  **Fix (S):** thread the first non-success result out or queue an environment
  diagnostic.
- **RENDER-05** | vulkan.rs:63-77 | the load-bearing invariants manifest still
  documents the indirect command block as 32 bytes / npc+vehicle; the code packs 48
  bytes / three kinds (rain; proxy_indirect.rs:49-59, proxy_draw.rs:308-310). A
  byte-layout claim wrong by 50% in the first thing a maintainer reads about the
  unsafe core. **Fix (S):** update to 48/three/`indirect_kind_offset` or point at the
  constants as the single source.
- **RENDER-06** | vulkan/passes/sky_draw.rs:58-69 | `SkyFrameParams::new` normalizes
  `disc_dir` guarding only `length == 0` — inf/NaN input propagates into the GPU
  uniform (garbage sky, no diagnostic), inconsistent with the R9 shadow preflight and
  the overlay's nonfinite refusals. **Fix (S):** mirror the overlay's refusal or the
  zero-vector fallback, documented.
- **RENDER-07** | submission.rs:584-617 | for generation-opted callers the
  missed-bump detector FNV-hashes the ENTIRE population (instance + pose bytes) on
  EVERY reuse frame — O(n) host work per frame for a perfectly static crowd, invisible
  to the census (counted, never timed). **Fix (M):** sampled/cohort-gated digests
  (cheap prefix per frame, full digest every Nth/token change) or a trusted-source
  opt-out with debug verification; keep the fail-safe direction (re-admit, never stale
  skip).
- **RENDER-08** | vulkan/pipelines.rs:382, resources.rs:524 | scoped owners hold raw
  `*const VulkanContext` dereferenced in `Drop` — the ctx-outlives-self invariant is
  real but enforced only by convention, and neither Drop block carries a SAFETY note
  naming it. **Fix (S):** SAFETY comments on each field/Drop; optionally a debug-only
  teardown nonce.
- **RENDER-09** | src/vulkan (327 blocks) | unsafe SAFETY-comment coverage is 142/327
  (43%), patchy by file (staging.rs well covered; the context creation ladder, frame
  record cascade, swapchain build, pipeline assembly are not) — several uncovered
  blocks carry local invariants the module manifest does not name. **Fix (M):**
  mechanical one-line SAFETY pass, highest value first.

## engine-shell + build surface

- **SHELL-02** | platform.rs:46-47 | both `sdl3::hint::set` returns ignored (it
  returns `bool`) — a rejected dummy-driver hint silently proceeds to real-driver
  evidence; the dummy path is the CI-evidence foundation. **Fix (S):** check both,
  fail `Platform::init` typed or `debug_assert!`.
- **SHELL-03** | audio.rs:45 + ~15 files repo-wide | in-code citations of docs removed
  by the 2026-11-28 sweep (AUDIO-SUBSYSTEM-MAP, TECH-ARCHITECTURE, CYCLE6 briefs) now
  dangle with no recoverability pointer — load-bearing design-contract citations
  ("follows … exactly") hitting missing files. Affected: engine-shell (audio.rs,
  lib.rs), engine-core (spine.rs, diag.rs, audio_*.rs), engine-renderer (sky.rs,
  post.rs, planar.rs, lit_scene.rs, glyph_atlas.rs, proc_texture.rs, proxy_*.rs,
  build.rs), plus the experiment harness headers (the sweep's SHELL-22, merged here).
  **Fix (M):** a one-line note per affected module ("swept 2026-11-28; recoverable at
  `ba46501`") or bulk-rewrite to the SHA-pinned URL form README already uses.
- **SHELL-04** | app.rs:481/484 | `ShellApp::run` answers `quit_reason: Callback`
  (frames=0) when quit was already requested before the loop — contradicting the
  loop's own finding-3 corrective comment; reachable by callers that poll once before
  running (soak harnesses do). **Fix (S):** initialize from
  `input.quit_requested()`; add the witness test.

## docs + CI + scripts

- **DOCS-05** | ci-docs-gate.sh:42 + engine-ci.yml:52-55 | EDITOR-ROADMAP.md and
  ENGINE-REVIEW-2026-11-29.md — maintained, the most link-heavy docs in the tree (20+
  deep `#L` anchors) — are covered by neither the docs gate nor the PR path filter;
  all their links verified resolving today, nothing enforces it. **Fix (S):** add both
  to ENTRY_DOCS and the paths list (owner ratifies the inventory edit).
- **DOCS-06** | engine-ci.yml:5-13 | the push-filter comment's branch inventory is
  wrong, and the filter now carries a dead entry: `refactor/engineering-excellence`
  was deleted post-merge (origin now carries **only main** — verified during this
  audit), and while the astra work was in flight `scaffolding-astra-unix-fixes`
  pushed with no CI at all. Any future side branch silently bypasses CI by default.
  **Fix (S):** update the comment to the real policy; either prune the filter to
  `[main]` or state the rule for new branches (owner call).
- **DOCS-07** | NEXT-STEPS.md:28-29 | the closure-gate runbook names the deleted
  `heavy-tests` job and 3 of the current 5 jobs — anyone executing the closure gate
  from it waits on a check that can never report. **Fix (S):** rewrite to the five
  current job ids + leg counts.
- **DOCS-08** | engineering-excellence/README.md:7-37 | the AUTHORITATIVE STATUS
  block is ~10 integrations behind (37/38, "G1 and P5 in flight", sync SHA 8760724 —
  all landed; campaign closed; PRs #73/#75 merged; tree at 8572b3d) in the file the
  root README calls "the maintained, always-current index". **Fix (S):** one
  reconciliation pass, or reduce to stable facts + a pointer to live state.
- **DOCS-09** | engine-ci.yml (top-level) | no `concurrency:` group — superseded
  pushes to a busy branch each run the full ~20-runner matrix; queueing pressure can
  delay exact-head verification runs. Cancelling a superseded push never loses
  evidence (the newer head's run supersedes it) if the group is scoped to ref+event
  (dispatch runs keep a distinct group). **Fix (S, owner confirm first).**
- **DOCS-10** | engine-ci.yml:1017-1021 + selftest | the local-only battery's gate
  pins `expected_excluded=149` (148 non-Linux) and hardcodes `12` twice — the exact
  duplicate-literal T01 drift class, and the most frequently edited count gate in the
  workflow (132→146→149 across three lands) with **no selftest case**. **Fix (S):**
  census section: echo/variable agreement, both `12`s agree, platform branch shape.

---

# P4 findings (polish/defensive depth)

## engine-persist

| ID | Location | Problem → Fix |
|---|---|---|
| PERSIST-10 | pipeline.rs:1198 + journal.rs:3288 | capture deep-clones the staged envelope batch twice → `append_transaction` takes `&mut`/drain, `capture` moves `mem::take`. |
| PERSIST-11 | migrate.rs:396-406 | tombstone TOCTOU: a racing seal maps to `Io` not `AlreadySealed` → drop the pre-check, map `AlreadyExists`. |
| PERSIST-12 | ancestry_history.rs:584, composite_manifest.rs:652 | pub test-fixture helpers `expect` on fallible constructors → return Result or cfg-gate. |
| PERSIST-13 | local.rs:373-424 | `reclaim_pending` calls `_locked` helpers without the lock — the naming contract lies → rename/doc the advisory exception. |
| PERSIST-14 | rotation.rs:500-531, 756-764 | the retained journal history is deep-copied twice per rotation → take `retained` by value. |
| PERSIST-15 | recovery.rs:665-680 | tier-4 semantic gate O(units×spans) in same-identity re-claims → span-indexed structure if it ever matters. |
| PERSIST-16 | engine-slice/tests (27 binaries) | TestDir/temp-path harness duplicated ~30× while `tests/common` serves 3 → migrate incrementally, never churn green pins. |
| PERSIST-17 | local.rs:294-299 | `read_object` takes/releases HEAD.lock per object (2 syscalls/read in every cold walk) → lock-free `read_object_unlocked` for walk cores. |

## engine-slice

| ID | Location | Problem → Fix |
|---|---|---|
| SLICE-07 | crossing.rs:4430 | `latest_snapshot_at` clones the whole snapshot to hash it → hash the `StoredObject` and reuse its bytes (the 1869 pattern). |
| SLICE-08 | corner_timing.rs:150,168 | f64 drop accounting + inline duplicate of `demo_clock_dt()` → integer nanos + the shared fn. |
| SLICE-09 | encounter_frame.rs:84 | center-ray exact-float `==` relies on an uncited engine-core pin → comment the contract + a `missed_center_ray` counter. |
| SLICE-10 | encounter_hud.rs:107,182 | health fractions divide by `maximum` unguarded → NaN bar widths on a zero-max config → guard/`.max(MIN_POSITIVE)`. |
| SLICE-11 | world.rs:15 | `DemoWorld::log`/`counters` unbounded in the stdin REPL → ring + versioned domain bump, or document. |
| SLICE-12 | region.rs:443 | legacy `consequence_key` wraps (not rejects) past episode 2^44 → `debug_assert!` + bound comment. |
| SLICE-13 | persist_demo.rs:1434 | per-tick `presence.clone()` for the rare excursion branch → branch the tick call / `Cow`. |
| SLICE-14 | tests/composite_*.rs:13-32, audit_f07 | `temp_root` ×4 + the sqlite-sidecar triplet ×10 → hoist into `tests/common`. |
| SLICE-15 | audit_f07_persistence.rs:513 | dead `let _ = validate_micros;` after the value was consumed → delete. |
| SLICE-16 | soak_evidence.rs:251 | evidence JSON rejects `\u` surrogate pairs → decode pairs or name the form in the error. |
| SLICE-17 | census/composition.rs:197 | bare `poses.peek().unwrap()` among checked siblings → `expect` with message or `ok_or`. |
| SLICE-18 | corner_behavior.rs:592 | `expect` on the re-arm payload inside the sim execution path → the module's counter/refusal pattern. |

## engine-core + engine-animation

| ID | Location | Problem → Fix |
|---|---|---|
| CORE-08 | spine.rs:3053 vs 3168 (post-#76 refs) | `schedule`/`schedule_held` duplicate the admission-validation block verbatim (re-verified present at 318b7a9) → extract `validate_admission`. |
| CORE-09 | combat.rs:500 vs player.rs:479 | duplicated FNV CellHasher + two-level oversized-grid machinery (the documented lane deferral, still open) → promote to a shared private module; bit-identity tests unchanged. |
| CORE-10 | adversary.rs:716 | needless `.unwrap()` right after the `Some` assignment (the file's only src unwrap) → bind directly. |
| CORE-11 | asset.rs:643,671 | pub composition fns assert-panic on pose-length mismatch → typed `PoseLengthMismatch` or `*_into` resize. |
| CORE-12 | lib.rs:729 | `posed_box_bounds` indexes the box tables unchecked past 10 → `Option` or documented `debug_assert`. |
| CORE-13 | npc_locomotion.rs:516 vs player.rs:1765 | two public `StepOutcome` types in one crate → rename the locomotion one. |

## engine-renderer

| ID | Location | Problem → Fix |
|---|---|---|
| RENDER-10 | vulkan/capture.rs:52-59 | environment messages silently dropped at the 256 bound / poisoned mutex AND the pending hint unset → set the hint or an overflow marker. |
| RENDER-11 | vulkan/context.rs:396-401 | `sync_validation = true` whenever instance creation succeeded — layer acceptance of the pNext features never verified → enumerate or soften the field doc to "requested". |
| RENDER-12 | vulkan/frame.rs:2959 | `read_timestamps` swallows query-pool errors (`is_err → None`) → one counter/queue record. |
| RENDER-13 | vulkan/frame.rs:1530 | release-present hard failure (e.g. SURFACE_LOST) latches neither `needs_recreate` nor `surface_probe_pending` → latch the probe hint like the out-of-date arm. |
| RENDER-14 | shadow_draw.rs:943 + 4 more | un-documented `#[allow(dead_code)]` keeps (the documented-reserved staging/vulkan ones are fine) → delete or give each the one-line rationale. |
| RENDER-15 | pipelines.rs:709,760; proxy_draw.rs:713,761 | unreachable `.expect("a waited slot adopts")` + `drain_region_pressure` force-adopting already-adopted sibling slots (an implementation-precision note inside the owner-ratified D-G8-2 pressure policy, not a challenge to it) → propagate the Result / adopt per-carve. |
| RENDER-16 | vulkan/context.rs:335 | `CString::new(VALIDATION_LAYER_NAME).unwrap()` — safe today, un-pinned → const assert or messaged expect. |
| RENDER-17 | vulkan/frame.rs:2861 vs 2905 | `image_ever_presented` written at submit AND present — the second is dead → drop or comment. |
| RENDER-18 | context.rs:360 vs renderer.rs:1812 | INFO validation severity requested, queued, discarded by the drain → drop from the mask or surface a bounded count. |
| RENDER-19 | overlay.rs:117 vs :45 | duplicated overlay-vertex builders that nothing keeps in sync → delegate one to the other. |

## engine-shell + build surface

| ID | Location | Problem → Fix |
|---|---|---|
| SHELL-05 | main.rs:635 | bare `--app` prints help, exit 0 — the one non-refusing missing-argument shape → usage error. |
| SHELL-06 | input.rs:208, app.rs:348 | `resized` carries SDL points while consumers use pixels; `PixelSizeChanged` unhandled; high-DPI never opted in → document the points contract / add the pixel event when high-DPI ever lands. |
| SHELL-07 | app.rs:356 | `target_fps = 0` silently paces 1 FPS in the library API (CLI guards it) → `ShellApp::new` Err or document. |
| SHELL-08 | app.rs:496-505 | the loop paces (sleeps up to a frame) after the quit decision — wall time and the final interval include a sleep for a frame never presented → skip the pace on exit. |
| SHELL-09 | audio.rs:146-170 | `CUES` order and `Cue::index()` hand-synced, no pin → one-line `CUES[i].index() == i` test. |
| SHELL-10 | presentation_options.rs:49 | `parse("fifo")` → `Auto` — the Fifo variant unreachable from the CLI; resolved-settings prints the wrong word for an explicit choice → map to `Fifo` (check the renderer's mirror) or print `as_str()`. |
| SHELL-11 | main.rs:1357 | `cell.unwrap_or_default()` dead default contradicting the parser's own doc → `let Some … else unreachable` or restructure. |
| SHELL-12 | main.rs:1465 | HELP block stray `\|` line renders a dangling pipe row → join/drop. |
| SHELL-13 | engine-shell/Cargo.toml:5 | crate description omits audio (first-class since Cycle 3, ~half the crate) → add it. |
| SHELL-14 | engine-shell/lib.rs:39 | doc claims `--window` "manual instructions in the repository README" — none exist → add the two lines or repoint at `--help`. |
| SHELL-15 | Cargo.tomls + engine-ci.yml:89 vs 1024 | lint parity: engine-animation lacks `[lints] workspace = true` (renderer documents its exception); no `[workspace.lints.clippy]` baseline; clippy never runs on the headless `--no-default-features` composition (check-only) → add the lints line, a clippy headless step. |
| SHELL-16 | Cargo.toml:2 | `resolver = "2"` with all-edition-2024 crates (default 3) → bump (verify with `cargo tree -e features`) or drop the key. |
| SHELL-17 | Cargo.toml:12-16 | no `rust-version` MSRV in `[workspace.package]` though crates are advertised consumable → add it. |
| SHELL-19 | .gitignore | local-run artifacts (campaign dirs, `--evidence-dir` outputs, `--app` projects) untracked-not-ignored — one `git add -A` from committing → add the documented defaults or a README note. |
| SHELL-20 | Cargo.lock | three transitive version families built twice (syn 2/3, hashbrown ×3, foldhash ×2) — no project-controlled duplication → informational; re-check at the next dep touch. |
| SHELL-23 | engine-slice/src/lib.rs:3 | "The binary is a thin stdin loop" — stale since E11 (full typed CLI dispatcher) → update. |
| SHELL-24 | audio.rs:1445 | audio-subsystem init failure folded into `NoDevice`, SDL's reason string discarded → carry it (`StreamOpen` exists). |
| SHELL-25 | engine-shell/lib.rs:45 | "zero project-owned unsafe code" — overstated (the test-only counting allocator) → qualify to `src/`. |
| SHELL-26 | tests/common/host_alloc.rs:33 | `HostAllocScope` not nesting-safe (an inner Drop disables an outer scope's counting; the audio tests already overlap three) → document the single-scope contract or a depth counter. |
| SHELL-27 | main.rs:1973 | `--window` has no `--frames` bound for real-driver runs (only the `--dummy` 180 smoke) → accept `--frames`, refuse with `--dummy`. |

## docs + CI + scripts

| ID | Location | Problem → Fix |
|---|---|---|
| DOCS-11 | macos-molvk-research.yml:14-22 | push trigger on the gone `macos-port` branch; header rationale describes a mechanism that can't execute → drop the trigger or refresh (dispatch suffices). |
| DOCS-12 | engine-ci.yml:1146, 2566, 1127 | three maintained scaffold comments referencing the pre-bc8/9/11 topology (deleted heavy-tests id, the main job's deleted Tests step, a phantom activation-isolation reference) → one-line supersession notes each. |
| DOCS-13 | .cargo/config.toml + build/msvc-sdl3-crt.cmake | Sektor7-era `engine/` paths in maintained comments ("Run cargo from engine/") → reword to repo-root reality. (Merged with the shell sweep's SHELL-18.) |
| DOCS-14 | docs/README.md:12-13 | "maintained entry documents" sentence undercounts (omits EDITOR-ROADMAP, ENGINE-REVIEW, engineering-excellence/README) → complete it or point at ENTRY_DOCS. |
| DOCS-15 | engineering-excellence/README.md:83-98 | file map omits NEXT-STEPS + IDEA-BOARD; D-EE range says ..12 (D-EE-13 exists); decision-doc examples predate DECISION-G1/P5; INDEPENDENT-AUDIT placement → fix the four rows. |
| DOCS-16 | engine-ci.yml:99-115, 2279 | OS-independent gates (docs gate, selftest) run on both ubuntu AND windows; fmt runs 3× per run → `if: runner.os == 'Linux'` on the gate steps; macOS fmt is owner call. |
| DOCS-17 | ci-docs-gate.sh:54-76 | link-parser blind spots: fenced code, link titles, reference-style links, `#Lnnn` anchors not verified against line counts → optional hardening; cheap win = anchor verification. |
| DOCS-18 | both workflows | no `permissions:` block (default write token; every job only reads) → `permissions: { contents: read }`. |

---

# Explicitly checked and found sound (negative results worth recording)

- **engine-persist:** the journal streaming reader's ceiling arithmetic; the confirm
  merge's ordered zip (expect unreachable behind equal-length + sorted-unique checks);
  `recovery_discovery`'s kind-parent expects (unreachable behind decode coherence);
  migrate end-to-end (layout/symlink canonicalization, idempotent resume,
  seal-before-activate); sqlite/backup.rs native-API handling; sampled pp_* batteries
  (no assertions that cannot fail).
- **engine-slice:** no determinism hazard (all ordered output feeds BTreeMap/BTreeSet/
  sorted Vecs; SystemTime uses are test-only or fingerprint-excluded; the two HashMap
  uses are membership-only); build.rs/build_provenance watch + stamping; census
  arithmetic pins; encounter_events capacity accounting; store/math/frame_timing/
  worker bounded queues; the E11 CLI parser itself.
- **engine-core/animation:** timing.rs bucket math, `apply_heal` no-overshoot,
  `run_tick` budget arithmetic, wire decode gates, census counting-sort, locomotion
  finite-arithmetic — all re-derived and sound.
- **engine-renderer:** the frame submit ladder end-to-end (slot fences, deferred
  commits, dispose arms, heal/drain proofs); the staging pool invariants; the attach
  transaction (quarantine reconcile → replacement gate → ledger generations);
  shader/binding agreement (build.rs binding_map vs every WGSL `@binding`); upload
  admission math; nonfinite guards on overlay/glyph/ripple/shadow paths (sky is the
  one omission, RENDER-06).
- **engine-shell/build:** the audio device layer's CA-21/E6/allocation-law discipline
  (verified against the vendored sdl3 0.20.0 API); `IntervalCollector` exactness; the
  measurement-route minimized-edge guards (correct — the pump drains every
  iteration); rust-toolchain 1.99.1 current; SDL/native version pins unified; the
  renderer's documented `[lints]` exception is sound.
- **CI/scripts:** all 29 `expected*` definitions enumerated and selftest-green on this
  exact tree (the dead `expected=549/548` cleanup candidate from AUDIT-7 is **absent**
  — only preserved provenance comments carry those numbers); every local link in the
  maintained docs resolves today (incl. all 20+ EDITOR-ROADMAP/ENGINE-REVIEW deep
  anchors, hand-verified); README crate inventory/dep graph matches cargo metadata;
  the workspace inventory guard matches the tree; both gate scripts run green.

# Verification and limits

| Evidence | Result on this checkout |
|---|---|
| Tree | Audited at `8572b3d`; post-delivery, the branch merged main @ `318b7a9` (the ratification/determinism changes) for the overlap review — all updated refs verified on that tree. |
| CI at this SHA | Run 46329396869 (pull_request) all 21 jobs green; main run 46336928023 all 21 jobs green ~13m. The audit added no Rust changes, so those runs remain the tree's verification. |
| P2 verification | All 12 re-verified against the tree by the coordinating auditor (cited lines read; mechanics confirmed; SHELL-01's phrasing corrected — end-of-args missing values ARE refused, the flag-shaped-value case is the defect). |
| Sweep method | Read-only; no builds/tests run during the audit (target/ deliberately empty; the docs/CI sweep did execute the two cargo-free gate scripts, both green). |
| Remaining evidence | The performance findings (PERSIST-02/03/04/05/07, RENDER-07, CORE-03/05, SLICE-02) are structural reads, not measurements — each fix should land with the house pattern: prediction, differential battery, measured before/after, pins only from actuals. DOCS-01's cache no-op should be confirmed from a run log before the one-line fix. |

Full per-sweep reports with extended reasoning are filed outside the tree (the
coordinating auditor's campaign log); this document is the complete findings record
for the repo.
