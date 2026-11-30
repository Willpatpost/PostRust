# Engineering Excellence Program — Control Plane

**Charter:** `DIRECTIVE.md` (verbatim owner directive, 2026-11-26). Read §0 and §4
before any package work. This file is the concise index; details live in the linked
files. One status page, no monolithic log.

**AUTHORITATIVE STATUS (2026-11-29, the clean-slate handover reconciliation):** the
governing campaign mandate is the **project-review audit** — the owner-delivered
"astra ultra audit" (`audits/project-review.md` plus its three subsystem reports,
committed `0d0bef8`) — executed through
**`PROJECT-REVIEW-IMPLEMENTATION-PLAN.md`** (38 findings, 27 packages, P/S/G/X
dispatch codes). The prior strict-audit-IV/overnight campaign is **CLOSED**: its
records are frozen (`FINDINGS.md`, `EVIDENCE.md`, `OVERNIGHT-LOG.md`, the
pre-handover `audits/*`), and its executed working designs were removed at this
reconciliation (recoverable via commit permalinks — the E1 discipline). The live
per-finding register is **`REVIEW-REGISTER.md`**; the lane/session registry is
**`AGENTS.md`**. The campaign runs as a **relay of orchestrator sessions**
(lease-based rotation, all state on disk in the campaign logs, verify-before-merge,
pins only from measured actuals, recursive independent audits) — the current holder
is recorded in `AGENTS.md`.

- **Baseline:** `main` @ `5b9316742b2f9fe4d0fca2a9743275f91a2ff6aa` = tag
  `pre-excellence-5b93167` (unchanged; the charter's one permitted tag).
- **Integration branch:** `refactor/engineering-excellence`, pushed, synced with
  origin at `8760724`. Lane branches `ee/review-*` merge under the sitting
  orchestrator's review; **main is never touched, no merges into main until the
  owner's explicit final GO**.
- **Campaign state at `8760724`: 37 of 38 findings landed** — every landing with the
  full protocol (red witness committed first, orchestrator teeth check on the merged
  content, full-shard measurement with per-binary movement proofs, pin companions,
  register rows) and verified by the recursive audit series (AUDIT-1..10: all ACCEPT
  or ACCEPT-WITH-NOTES, every material finding corrected in-tree, zero open
  correctives). **In flight: G1 (R1/R3 — capture publication + surface negotiation)
  and P5 (PERSIST-05 — the historical-eviction redo; Step 0 reproduces the t13/t14
  death-retry/clean-twin convergence divergence that blocked the original merge).**
  After P5 closes: the owner-directed bonus cleanup wave (code cleanliness, algorithm
  review, stale-doc removal, idea board, scaffolding — evidence records preserved).
- **CI pins (centralized per-shard expectation variables, moved only from measured
  actuals at each integration):** the main battery is THREE per-crate tests-shard
  legs — core 694 / persist 891 / renderer 378 (sum **1963** passed / 2 ignored /
  48 result lines); the heavy battery (engine-slice, crash-test-seams) is the
  heavy-shard matrix's THREE groups — g1 541 / g2 104 / g3 250 (sum **895 / 68 /
  91**); the main-matrix job's renderer-release leg carries **378 / 0 / 9**. The
  five pin-carrying jobs: the main matrix (its renderer-release battery), the
  tests-shard core/persist/renderer legs (the os matrix), and the heavy-shard g1/g2/g3
  matrix. Windows values are platform-uniform inferences confirmed by exact-head CI
  runs on every push; the macOS legs carry their own pins where the package set
  differs (core 633, persist 887 — engine-shell joins only on the macos-arm64 job's
  serial step). The count-gate self-test
  (`scripts/ci-count-gate-selftest.sh`) runs in the main matrix on every push; its
  tree-side enumeration (nov29audit DOCS-04) refuses an engine-slice test binary no
  heavy group lists. (Refreshed 2026-11-30, the nov29audit DOCS-03 fix; the pins
  move only from measured actuals — see each landing's companion commit.)
- **Owner items open:** the rig bars (G2's validation-device admission witness, P1's
  Windows MediumSource re-run, G4's pose span-write, the census_attach 2→1 re-pin)
  and the OWNER-RATIFICATION decision vehicles (`DECISION-E9-*`, `DECISION-E10-*`,
  `DECISION-E11-*`, `DECISION-G5-*`, `DECISION-G8-*` — each documents its options
  and the implemented choice).

## The eight rubrics (each ≥ 9/10, independently reviewed — charter §9)

cleanliness · modularity · scalability · maintainability ·
optimality/efficiency/performance · lightweight · speed · documentation

Scoring is a substantiated engineering judgment by independent reviewers with source
evidence; the orchestrator recommends, never self-certifies. The campaign's audits
(AUDIT-1..10, the recursive calibration series) are the current review instrument;
the campaign's own closure review against the rubrics follows the final finding.

## Package DAG (charter §7 — the current campaign's shape)

The project-review plan's 27 packages (P1–P5 persistence, S1–S7 simulation,
G1–G9 rendering, X1–X6 cross-cutting) replaced the prior P0–P7 codes; see
`PROJECT-REVIEW-IMPLEMENTATION-PLAN.md` for the dispatch table and
`REVIEW-REGISTER.md` for per-finding status. The measured crate graph (workspace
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
packing renderer-side. The line census at `1d4ecc9` (pre-campaign) recorded
production ≈ 126k / test ≈ 205k lines; the bonus cleanup wave re-measures.

## File map

| File | Purpose |
|---|---|
| `DIRECTIVE.md` | the charter, verbatim (still governing) |
| `audits/project-review*.md` | **the governing audit** (index + persistence/rendering/simulation reports) |
| `PROJECT-REVIEW-IMPLEMENTATION-PLAN.md` | the campaign plan (27 packages, worker-brief template) |
| `REVIEW-REGISTER.md` | the live per-finding register (38 findings) |
| `AGENTS.md` | session/lane registry (orchestrator relay holders, lanes, audits) |
| `DECISIONS.md` | program decisions D-EE-01..D-EE-12 |
| `DECISION-<PKG>-*.md` | current-campaign decision docs (owner-ratification vehicles) |
| `FINDINGS.md`, `EVIDENCE.md`, `OVERNIGHT-LOG.md` | **frozen** pre-handover records (the overnight log stays readable: the live audit cites its T13/T14 revert record) |
| `audits/*` (pre-handover set) | **frozen** audit evidence: strict-audit-IV, core/persist/renderer/shell/slice, full-95408c9, INDEPENDENT-AUDIT-be910bf |
| `designs/T10-oversized-lane.md` | kept: cited by the live audit's SIM-08 finding (removable when the audit becomes historical) |
| `FUTURE-APP.md` | the engine-app product plan (owner-ratified direction, D-EE-13) |
| `FUTURE-SCRIPTING-AND-DEPS.md` | the scripting ladder, dependency elimination, build-own physics (D-EE-13) |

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
