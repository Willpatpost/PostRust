# Engineering Excellence Program — Control Plane

**Charter:** `DIRECTIVE.md` (verbatim owner directive, 2026-11-26). Read §0 and §4
before any package work. This file is the concise index; details live in the linked
files. One status page, no monolithic log.

**CURRENT STATUS (2026-12-10, at main `053f36d` = PR #227):** the
development plan's FIRST INTEGRATION CYCLE IS COMPLETE — 17 PRs landed
2026-12-08..10 (the full wave-1 pair incl. the FA-11 joint acceptance
test; wave-2b/2d; the DE-4 capture harness; the E-5 L2 bootstrap + its
first THREE consumer modules; the engine-wasm interpreter as the 7th
workspace member; FA-17; the trig residuals; the schema ladder step 1 +
the bit-exact unification; the owner's P1 fixes). The E-5 arc's mid band
(capture → pipelines) is in flight; R4-1b (skin admission) is in review.
Historical: the depelim campaign stood 4 of 5 targets landed (E-4 the
rusqlite elimination at
PR #202, lead-verified first-hand 2026-12-07 with zero discrepancies; census
pinned **7/7/0/45/55**; local-only ZERO since E-2), with **E-5 (the ash arc)
in flight pod-side** and **E-6 (the hand-rolled WGSL shader compiler) queued
behind E-5 + the DE-4 rig gate** per the 2026-12-07 rulings
([FUTURE-DEPS-AT-SCALE.md](FUTURE-DEPS-AT-SCALE.md)). The same day's
**docs consolidation** (owner-ruled) removed the closed record set (pass 1,
62 files readable at `a4ed3fb`; pass 2 = the register/rulings merges —
[PROGRAM-REGISTER.md](PROGRAM-REGISTER.md) is the one lane table,
[RULINGS.md](RULINGS.md) the one rulings log; the source registers readable
at `79d5b04`). Open audit items:
[REMAINING-AUDIT-ITEMS-2026-12-07.md](REMAINING-AUDIT-ITEMS-2026-12-07.md),
the single findings tracker. The next-actions queue: the program waves in
PROGRAM-REGISTER.md (Wave-1 data-safety dispatch-ready).

**PRIOR STATUS (2026-12-04, at main `90e5026` = PR #145 from `ee/pp1m-mac-docs`):**
the **nov29audit engagement is CLOSED — 109/109 at the owner ceiling** (P2 12/12 /
P3 33/33 / P4 64/64; the register closure `600641b`, final content SHA `ae6c6bf`,
the closure run 46553139772 all 20 checks green). The two P3 items the na15 record
below last carried as remaining both landed: SHELL-03 (the na17 citation pass,
PR #112 = `3f76940`) and DOCS-09 (PR #121 = `0bb0780`, the closed-unmerged #120's
records folded through it — the register `fe1e4f4` records P3 COMPLETE 33/33).
**A06 is complete** — E-S3 (the shim deletion + the root re-point) at `fcecedd`
and E-S4 (the minimal-consumer re-measure, "THE A06 MIGRATION COMPLETE" per its
landing record) at `915e09c`. The governing engagement since the close is the
**dec2 consolidation-and-cleanup campaign** (the C0 baseline
(removed at the 2026-12-07 consolidation; readable at `a4ed3fb`), the findings register
[dec2consolidated.md](../dec2consolidated.md), the rulings
[RULINGS.md](RULINGS.md) (the dec2 rulings carried verbatim)), its waves landed through PRs #141–#145 (the
register branch `docs/dec2audit` at #142, the C0 baseline branch
`ee/dec2-c0-baseline` at #144) — this tree is the #145 product. The CI pin snapshot
in the pins bullet below (the 2026-12-03 pp2c refresh, then the 2026-12-04 #166
CD-03 and #169 flake-corrective shard moves composed with the dec2-d1 heavy-g1
re-pin, then the dec2-d2 service-boundary re-pin) is current at this tree — the
shard literals re-verified against `engine-ci.yml` (pp2c at `90e5026`; CD-03
core 713 → 717 and the corrective persist 922 → 923 / g1 647 → 648 through
#169; the dec2-d1 lane's +36 composed via the #169 conflict-resolution
re-measure — g1 648 → 684, heavy sum 1009 → 1045; the dec2-d2 lane's +14
service/recovery witnesses composed over R4-1a's 686 — g1 686 → 700, heavy sum
1047 → 1061, measured with the workflow's own awk at this tree):
core 717 /
persist 923 / renderer 409; heavy g1 700 / g2 104 / g3 257; renderer-release 409;
persist local-only excluded 154 (153 non-Linux) over 12 result lines. Whole-tree
census measured at `90e5026` (2026-12-04): **349 tracked `*.rs` files, 413,654
physical lines** (`git ls-files '*.rs' | wc -l`;
`git ls-files -z '*.rs' | xargs -0 wc -l | tail -1`) — the per-hotspot census of
record is the dec2 register's §2.4 re-measure (physical/nonblank, convention-named).

**GOVERNING ENGAGEMENT SINCE 2026-12-06 (depelim, at main `bb80fe0`):** the
**dependency-elimination campaign** — the owner-ratified D-EE-13 ladder
([FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md)) executed to its
end state: all five registry targets (`ash`, `rusqlite`, `sha2`, `bytemuck`,
`font8x8`) gone from the five engine crates, SDL3 the one owner-carved
exception, and the local-only product build (`--no-default-features`) at ZERO
external registry crates. Owner brief of record:
`OWNER-BRIEF-2026-12-05-DEPELIM.md` (filed above the repo at the workspace
root). The campaign's live lanes now ride in [PROGRAM-REGISTER.md](PROGRAM-REGISTER.md)
(the one-register law, 2026-12-07: E-5/E-6 and the program waves; the
pre-consolidation register readable at `79d5b04`), its owner-ruling log
[RULINGS.md](RULINGS.md)
(the seeded gate set: E-2's pre-ruled bytemuck shape, E-4's owner-shape-gated
rusqlite decision, E-5.1's ratification requirement, the final ash landing's
owner-rig gate, `naga` tabled unruled), and its measured baseline
[depelim-baseline.md](../depelim-baseline.md) (the five-shape dependency
census re-measured at the base of record — default 30 / presentation-no-sqlite
22 / local-only 15 / default+build-deps 62 / Cargo.lock unique externals 81 —
plus the per-target elimination inventories and the pin world). The campaign's
CI teeth include the dependency census gate (`scripts/dep-census.sh`, wired
into `engine-ci.yml` by E-0 — the campaign's first and current pen holder).
The dec2 campaign's owner-gated remainders (R4-1b/1c, D3, CD-06/alpha) stand
unchanged at their gates; the dec2 records above remain the provenance and the
register of that campaign's landed state.

**AUTHORITATIVE STATUS (2026-11-30, the nov29audit DOCS-08 reconciliation —
EVENT-TIME historical block, superseded where it dates itself by the 2026-12-04
snapshot above):** the
governing engagement is the **nov29audit** — the November 29/30 full-project audit
(109 findings across the six crates, the build surface, CI, scripts and the
maintained docs; the findings record `nov29audit.md` and the per-finding register
`nov29audit-register.md` live on branch **`docs/nov29audit`**). The prior
project-review campaign is **CLOSED: 38/38 findings landed and audited** (the
recursive audit chain AUDIT-1..11, all ACCEPT or ACCEPT-WITH-NOTES, through the
campaign-close HEAD `aad7bf3`), its seven decision docs **OWNER-RATIFIED
2026-11-30** (see `NEXT-STEPS.md` §4), and the branch merged to `main` through the
owner's PR #75 — `refactor/engineering-excellence` is deleted, and **`main` is the
integration target**: campaign lanes branch `ee/*` off main and land through PRs
(#95–#108+ at this reconciliation; every landing with the full protocol — red
witness first, seat teeth check, the workflow's own awk measurements, pin
companions from actuals only). The nov29audit P2 wave is landed (the durable-input
bounds, the public-path panics, the exact-arithmetic edges, the soak-flag
strictness, the revision-grouped restage, the DOCS-02/03 control-plane refresh);
the P3 waves landed lane by lane to the engagement close (the closure record
lives in the 2026-12-04 snapshot above). The relay state (the sitting
orchestrator: active tasks, heartbeat log, pending instructions) lives outside
the repo at `~/orchestration/state.md` with its charter
(`~/orchestration/charter.md`; service logs under `~/.local/state/opencode/`)
— the campaign discipline is unchanged: verify-before-merge, pins only from
measured actuals, recursive audits.

- **Baseline:** `main` @ `5b9316742b2f9fe4d0fca2a9743275f91a2ff6aa` = tag
  `pre-excellence-5b93167` (unchanged; the charter's one permitted tag).
- **Integration:** `main` (PRs only; never pushed to directly by lanes). Origin
  carries main plus the campaign's `ee/*` lane branches and the `docs/nov29audit` +
  `docs/dec2audit` register branches; the pre-campaign integration branch
  `refactor/engineering-excellence` was deleted after its PR #75 merge (the CI
  push filter was reconciled to this at the DOCS-06 fix).
- **Campaign state at the na15 landing (PR #111, through main `d419a65` = PR #110) —
  EVENT-TIME (2026-11-30/12-01), retained as history; superseded by the 2026-12-04
  snapshot above:**
  the nov29audit P2s landed (na1–na5: PERSIST-01/SLICE-01, RENDER-01/02,
  CORE-01/02, SHELL-01, PERSIST-02 + DOCS-02/03), the s31/M2 items, and the P3
  waves 1–4: **31 of 33 P3 findings** (the scoreboard was recounted 2026-11-30 —
  the wave-3 register rows had counted +1 per PR instead of per finding; the
  register on `docs/nov29audit` carries the provenance) — every landing with its
  measured pin companions. Remaining: SHELL-03 (the na17 citation pass, in
  flight) and DOCS-09 (owner-confirm-first by directive — never lands
  unconfirmed) — BOTH SINCE LANDED (PR #112 `3f76940`; PR #121 `0bb0780`; the
  closure record in the 2026-12-04 snapshot above). The frozen prior
  records (`FINDINGS.md`, `EVIDENCE.md`, `OVERNIGHT-LOG.md`, `REVIEW-REGISTER.md`,
  `AGENTS.md`, the pre-handover `audits/*`) were removed at the 2026-12-07
  consolidation (owner-ruled) — every byte readable at `a4ed3fb`, the
  pre-consolidation main; the charter's durability law is satisfied by git
  history, and the open items live on in `REMAINING-AUDIT-ITEMS-2026-12-07.md`.
- **CI pins (centralized per-shard expectation variables, moved only from measured
  actuals at each integration — the literals live in `engine-ci.yml` and are the
  verifiable truth at each tree):** at the 2026-12-03 P2-macOS a1 landing (the
  pp2c lane: the bundled Vulkan loader stack — module declared, seam rewired,
  three decision cores filled; the 11-witness battery RED first, then measured
  debug + release; the m5a snapshot's renderer 398 / aggregate 2033 moved to
  409 / 2044) the tests-shard legs are core 713 / persist 922
  / renderer 409 (sum **2049** passed / 2 ignored / 48 result lines — the #166
  CD-03 +4 and the #169 flake corrective +1 composed over the pp2c 2044; the core
  leg's Darwin variant 650/1/18 — engine-shell is excluded on Darwin, the
  engine-core witnesses are platform-uniform; persist's case statement
  923/920/869 — the a12 flow witness is unix-gated, Windows +7); the heavy
  battery (engine-slice,
  crash-test-seams) is
  the heavy-shard matrix's THREE groups — g1 700 / g2 104 / g3 257 (sum
  **1061 / 69 / 93**; g1 +2 + g3 +2 from measured actuals at the lane tree
  5aea367 — the wf1 walkthrough-findings lane: the front-door ruling's parse
  and corpus witnesses [zero args → the hub, --stdin → the prompt, the headless
  typed refusal], red-first at 623f1b7, the deliberate owner-authorized CLI
  contract change; no new binaries, the census stays 81, ignored/result lines
  unmoved; the E10 headless counts move 10→12 bins / 4→5 surface — measured,
  not workflow-pinned; then the dec2 D1 lane [2026-12-04, the R2-D0 §8 D1
  authored scene document, OWNER-RATIFIED under CD-04] moves g1 +36 — the
  engine-slice lib authored-document battery, red-first at the permissive
  draft + teeth x3, no new binaries, the census stays 81, ignored/result
  lines unmoved; the #169 conflict resolution then composes the flake
  corrective's +1 — the crossing lib's concurrent-mint witness — with this
  lane's +36: g1 648 → 684 and the sum 1009 → 1045, re-measured at the
  resolved head with the workflow's own awk; then the dec2 D2 lane
  [2026-12-05, the R2-D0 §8 D2 one project/application service boundary]
  moves g1 +14 — the 12-witness service battery, the service's v2
  asset-byte witness, and the recovery walk's total-record-budget witness,
  measured at this tree with the workflow's own awk: g1 686 → 700 and the
  sum 1047 → 1061, no new binaries, the census stays 81, ignored/result
  lines unmoved);
  the main-matrix job's renderer-release leg carries
  **409 / 0 / 9** (the P2 a1 lane's +11 witness battery, measured at 163e0ee;
  the preceding 398 / 0 / 9 was +5 from measured actuals — the
  mip_chain_pool_oracle battery + the two sRGB-generation witnesses, red-first
  at a546f08; every existing battery unregressed, post.spv byte-identical to
  base in both profiles);
  the persist local-only battery's exclusion map is **154
  (153 non-Linux) over 12 result lines**. The five pin-carrying jobs: the main
  matrix (its renderer-release battery), the tests-shard core/persist/renderer
  legs (the os matrix), and the heavy-shard g1/g2/g3 matrix. Windows values are
  platform-uniform inferences confirmed by exact-head CI runs on every push; the
  macOS legs carry their own pins where the package set differs. The count-gate
  self-test (`scripts/ci-count-gate-selftest.sh`) runs in the main matrix on
  every push; its tree-side enumeration (nov29audit DOCS-04) refuses an
  engine-slice test binary no heavy group lists, and its local-only battery
  census (nov29audit DOCS-10) pins the exclusion-map gate's echo/variable
  agreement. Landing lanes move a pin only with its measured companion commit
  (the seat lands those; a lane's report carries the prediction).
- **Owner items open:** the device/rig bars (the
  IDEA-BOARD §1 rows; G1's exposed-vs-occluded comparison, G5's display delta,
  the E8 fixed-camera compare among them) and the ratification items the landing
  lanes filed on the register (the DOCS-05 entry-document inventory edit and the
  DOCS-06 push-filter reconciliation both landed at `be7250a`, the na15 docs batch;
  the future-side-branch push-CI rule itself stays the filed owner ratification
  item — no policy invented, per its register row).

## The eight rubrics (each ≥ 9/10, independently reviewed — charter §9)

cleanliness · modularity · scalability · maintainability ·
optimality/efficiency/performance · lightweight · speed · documentation

Scoring is a substantiated engineering judgment by independent reviewers with source
evidence; the orchestrator recommends, never self-certifies. The campaign's audits
(AUDIT-1..10, the recursive calibration series) are the current review instrument;
the campaign's own closure review against the rubrics follows the final finding.

## Package DAG (charter §7 — the current campaign's shape)

The project-review plan's 27 packages (P1–P5 persistence, S1–S7 simulation,
G1–G9 rendering, X1–X6 cross-cutting) replaced the prior P0–P7 codes; the
campaign's plan and per-finding register were removed at the 2026-12-07
consolidation (readable at `a4ed3fb`); its closed 38/38 state is recorded in
the status blocks above and its open remainders in
`REMAINING-AUDIT-ITEMS-2026-12-07.md`. The measured crate graph (workspace
members per manifests; unique external normal deps):

```
engine-core          0 external deps (the zero-registry-dep spine)
├─ engine-persist    core + 19 external
├─ engine-renderer   core + 15 external
├─ engine-shell      core + 5 external
└─ engine-slice      all four crates + 35 external
```

Post-split structure: `engine-renderer/src/vulkan.rs` is a root facade over `vulkan/`
(7 module files + `passes/`); `engine-persist/src` carries `local/`, `sqlite/`,
`reclaim/` submodule trees under root facades. `engine-animation` (the A06/T19
extraction) is the sixth workspace crate — pure skeleton/clip/pose evaluation, GPU
packing renderer-side. The line census at `1d4ecc9` (pre-campaign, EVENT-TIME)
recorded production ≈ 126k / test ≈ 205k lines; the dec2 campaign's census of
record is the register's §2.4 re-measure at `5c9d9d9`
([dec2consolidated.md](../dec2consolidated.md) — per-hotspot physical/nonblank,
convention-named), and the whole-tree count at `90e5026` lives in the 2026-12-04
snapshot above.

## File map

| File | Purpose |
|---|---|
| `DIRECTIVE.md` | the charter, verbatim (still governing) |
| *(removed 2026-12-07)* | the closed project-review campaign records (the governing audits, the plan, the per-finding register, the session registry, FINDINGS/EVIDENCE/OVERNIGHT-LOG, INDEPENDENT-AUDIT), the early-dec2 audit set (dec2audit, dec2baseline, the two GLM reports), NEXT-STEPS, WORKLOG-SOL, ENGINE-REVIEW-2026-11-29, depelim-e4-design, the ENGINE-CI-NARRATIVE archive, and the ergo-archive tree — removed at the owner-ruled docs consolidation; every byte readable at `a4ed3fb` (the pre-consolidation main); the open items live on in `REMAINING-AUDIT-ITEMS-2026-12-07.md`, the single findings tracker |
| `DECISIONS.md` | program decisions D-EE-01..D-EE-13 |
| `DECISION-<PKG>-*.md` | current-campaign decision docs (owner-ratification vehicles) |
| [`DECISION-R9-cascade-for-retirement.md`](DECISION-R9-cascade-for-retirement.md) | the legacy `cascade_for` retirement + its forced write set (owner-ratified 2026-12-01 on the rig session's row-5 device proof) — indexed per the dec2 baseline S-02 |
| [`DECISION-M4-journal-as-undo.md`](DECISION-M4-journal-as-undo.md) | the journal-as-undo adapter's recovery semantics (lane m4b's recorded choice, M4M5 chain directive §1b) — indexed per the dec2 baseline S-02 |
| `IDEA-BOARD.md` | the §-numbered future-work board (cited by README owner items; the F-1/F-2 optimization outcomes live in §3.12) |
| `designs/T10-oversized-lane.md` | kept: cited by the live audit's SIM-08 finding (removable when the audit becomes historical) |
| `designs/R2-D0-scene-document-contract.md` | kept: the dec2 R2 D0 scene-document contract (CD-04's approved D0, PROPOSED for owner ratification; the D1–D3 stages cite it — removable when R2 D3 closes) |
| `designs/CA-14-scene-contract.md` | kept: the scene-contract design record relocated byte-identically from the engine-renderer crate by dec2 C2, cited by the renderer's scene-binding-family docs (removable when the G8 family generalization lands) |
| [`R3-RIG-LEG-PREP.md`](R3-RIG-LEG-PREP.md) | kept: the dec2 R3 prep lane's owner-rig checklist for the M5 distribution gate's two physical legs (the clean-Windows walkthrough + both semaphore-replacement branches on the GPU), with the lane's pod-side headless replay/sample evidence at `39a22c2` (removable when the M5 gate closes and the walkthrough record supersedes it) |
| [`CD-11-F-23-RULED-SHAPE-MAPPING.md`](CD-11-F-23-RULED-SHAPE-MAPPING.md) | kept: the dec2 CD-11 tabling lane's guard table - the source audit's VERBATIM Option A/B/C (sourced from the in-code policy-status comments + the P2-R1 git history, per the recorded citation finding) mapped against the owner's 2026-12-04 ruled shape; the verdict is a synthesis with two stop-and-record deltas (the local clause's interruption-point evidence class; the prior-batch premise trust's journal evidence class) the owner must confirm before the implementing lane proceeds (removable when the CD-11 implementation lands and the rulings row supersedes it) |
| [`FOUNDATION-AUDIT-2026-12-06.md`](FOUNDATION-AUDIT-2026-12-06.md) | the owner-commissioned foundation audit (Astra 6.2, an external model; run by the owner 2026-12-06) at main `41bb7d6` / tree `99e92b37`: 21 findings F01-F21 with its own readiness table (editor-data trust gated on F05/F06/F11/F20/F21; import/viewport on F14-F16/F18; portable replay on F04/F17; measurement credibility on F02/F03/F09/F12; scaling on F07/F08/F19). **Owner-side verification 2026-12-06, first-hand at the same tree: all 21 findings source-confirmed (F09 directly reproduced; the six scratch reproductions rest on source-confirmed conditions and re-run as their fix lanes' opening gates); zero discrepancies.** F01 is the hygiene lane's stale-headline item (fold there, not double-filed) and F04 is the documented replay carve-out (dec2consolidated F-27, known-still-open). The report text is landed VERBATIM - a report of record, never edited in place; annotations live here and in the lane registers |
| [`FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md`](FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md) | the foundation audit's continuation (same external model, owner-run 2026-12-06/07) at main `3dab8db` / tree `56bb469`: findings F22-F27 (the backup manifest's 1,024-byte campaign-ID cap vs the canonical 65,536 contract; the import duplicate-name scan's quadratic member comparisons; unchanged saves appending durable history that consumes the undo recovery allowance; rotation publishing an ownership manifest its own reader can refuse; `capture_dormant` leaving a stale live-representation entry; the reputation fold visiting every unrelated record), the completed full-workspace run on the original audit tree, and measured follow-ups for F07/F18. **Owner-side verification 2026-12-07, first-hand at the same tree: all six findings source-confirmed, zero discrepancies (F22's and F24's scratch reproductions rest on source-confirmed conditions and re-run as fix-lane opening gates); its PR #199 claims independently confirmed (merged 20/20, head/merge trees identical, the DE-3 call-form measurement recorded in the PR).** F22 joins the F05/F06/F11/F20/F21 editor-data acceptance suite; F24's unchanged-save semantics is an owner decision the fix lane tables before implementing. Landed VERBATIM - annotations live here |
| `FUTURE-APP.md` | the engine-app product plan (owner-ratified direction, D-EE-13) |
| `FUTURE-SCRIPTING-AND-DEPS.md` | the scripting ladder, dependency elimination, build-own physics (D-EE-13; amended 2026-12-07 per the rulings below) |
| [`FUTURE-DEPS-AT-SCALE.md`](FUTURE-DEPS-AT-SCALE.md) | the dependency end-state rulings of 2026-12-07 (owner-ratified): the hand-rolled WASM interpreter (Wave-2, wasmi a temporary dev-only fuzz oracle), the hand-rolled WGSL shader compiler (DE-6 reopened, after E-5 + DE-4), rhai removed, the SDL3-carve-only ledger, the evidence base and the difficulty taxonomy |
| [`PROGRAM-REGISTER.md`](PROGRAM-REGISTER.md) | the one lane table (the one-register law, 2026-12-07): every live lane — depelim E-5/E-6, the dec2 remainders, the program waves — one row set, plus the standing rules; the pre-consolidation registers readable at `79d5b04` |
| [`RULINGS.md`](RULINGS.md) | the one rulings log (the one-rulings law, 2026-12-07): the dec2 + depelim logs carried verbatim, append-only from here; rulings arrive as commits on main |
| [`REMAINING-AUDIT-ITEMS-2026-12-07.md`](REMAINING-AUDIT-ITEMS-2026-12-07.md) | the consolidated remaining-audit-items register (2026-12-07): every remaining item across the six audits - foundation F01-F27, the nov29audit qualified remainders, the dec2 gated/parked/queued rows, the inherited owner-side queues, the dependency end-state - with the resolved-and-dropped accounting and the cross-audit dedupe map |

## Standing constraints (every lane brief inherits)

**0. The ENGINEERING PRIORITIES ([AGENTS.md at the repo root](../../AGENTS.md),
owner-ratified 2026-11-30) govern everything below and everything a lane touches:
cleanliness · modularity · scalability · maintainability · speed/performance ·
efficiency/optimality · documentation · lightweight source · deterministic ·
dependency-free — with the tie-break law (determinism and correctness outrank speed;
no test weakened for any priority; measurement before claim). Every agent reads it
before developing.**

1. Determinism: fingerprints/digests byte-identical unless a package brief
   explicitly defines a migration; libm-free fixed-order arithmetic on
   byte-packed paths stays libm-free.
2. No test weakening; count pins corrected only from measured actuals, batched
   at integration, never silently.
3. Lane owns its listed files only; anything adjacent found wrong gets a
   register entry, not a drive-by fix.
4. Local gates before push: `cargo fmt --all -- --check`, clippy
   `-D warnings` on touched crates, targeted tests per brief; full workspace
   gates run by the orchestrator at integration points (fmt and clippy as
   separate chained commands — the t13 lesson).
5. Evidence: every claim carries command + exit status + tree SHA. Rig
   (RTX 5070 Ti) numbers are the owner's; lavapipe/CI correctness only. The
   last full rig verification predates the campaign (`df508da`); the campaign's
   renderer landings await the owner's rig pass (see owner items).
6. Commit messages: long, lowercase, evidence-carrying (house style — read
   `git log` before writing).
