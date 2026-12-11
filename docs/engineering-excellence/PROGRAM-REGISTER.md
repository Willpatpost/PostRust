# The program register — one lane table for everything live

**Status:** the **one-register law**, owner-ruled 2026-12-07 (the docs
consolidation, pass 2): every lane in every campaign and program wave is one
row set in THIS file; no campaign opens a new register again — a new campaign
is a new section here. The pre-consolidation registers
(`docs/depelim-campaign.md`, `docs/dec2campaign.md`) are readable verbatim at
`79d5b04`, the pre-pass-2 main; the landed rows' full evidence lives there and
in the PR chain. Rulings of record: [RULINGS.md](RULINGS.md) — the same law,
one rulings log, append-only, dated sections, never rewritten.

**Protocol inherited unchanged:** the lead reviews and merges every PR on
20/20 CI counted own-hand; the owner is veto-holder; lanes never merge, never
`--admin`; one dedicated worktree per lane (the integration checkout never a
write surface); one writer per file per lane; `origin/main` re-checked and
folded before every landing; the `engine-ci.yml` pen order for pin
companions stands; rulings arrive as commits on main — pull before acting on
a gated item.

## Landed to date (one line each; full evidence at the permalinked registers + the PR chain)

- **depelim E-0..E-4** (#189–#195, #202): the census gate + baseline;
  `font8x8`, `bytemuck`, `sha2`, `rusqlite` eliminated — **4 of 5 targets**;
  census pinned **7/7/0/45/55**; local-only ZERO since E-2; E-4 lead-verified
  first-hand 2026-12-07, zero discrepancies
- **dec2 C0–C5, Harnesses, R2-D0/D1/D2, R3 prep, R4-1a, CD-11** (#144–#184):
  the audit-consolidation campaign's landed waves (per-finding state in
  `dec2consolidated.md` until the F04 lane closes it; the six-audit view in
  [REMAINING-AUDIT-ITEMS-2026-12-07.md](REMAINING-AUDIT-ITEMS-2026-12-07.md))
- **The 2026-12-07 dependency end-state rulings** (#201):
  [FUTURE-DEPS-AT-SCALE.md](FUTURE-DEPS-AT-SCALE.md) — the hand-rolled WASM
  interpreter + the hand-rolled WGSL shader compiler, the SDL3-carve-only
  ledger
- **The docs consolidation** (pass 1 = #205, 62 files removed, permalinked at
  `a4ed3fb`; pass 2 = this landing, the register/rulings merges, the four
  source files permalinked at `79d5b04`)

## Live lanes

| Lane | Item | Branch | PR | Status |
|---|---|---|---|---|
| Ten-priority review | [Acceptance criteria, decisions and measured evidence](DECISION-TEN-PRIORITIES.md) | `codex/ten-priority-remediation` | — | Feature branch. Cross-platform and residency verification tracked in engine-ci. |
| E-5 (L2..n) | the ash elimination arc, per the ratified design §8 migration order; the FINAL ash-removal landing carries DE-4 (the owner-rig gate: capture-publication byte-equality, GPU timestamps live, the Vulkan allocation census byte-identical, the CD-05 corner route re-run on the physical GPU) — **no merge before the rig session**; SPIR-V pins untouched throughout | `ee/depelim-e5*` | #199 (L1 landed 2026-12-06, the sdl3 re-point) | **IN FLIGHT** (pod cadence; design + inventory: `depelim-e5-design.md` / `depelim-e5-inventory.md`) |
| E-6 | the naga elimination — the hand-rolled WGSL shader compiler (DE-6 reopened 2026-12-07; charter [FUTURE-DEPS-AT-SCALE.md](FUTURE-DEPS-AT-SCALE.md) §4): WGSL-only (the four legacy GLSL pairs migrate first), the SPIR-V backend + WGSL layouter + coordinate epilogue, byte-identity by construction, every SPIR-V pin moves with measured rationale, closing owner-rig pixel-identity gate | `ee/depelim-e6*` | — | **QUEUED — strictly after E-5 completes + DE-4 closes** (one writer on the SPIR-V pin field); brief written at dispatch time |
| Wave-1a scene-boundary | **LANDED 2026-12-09–10** — PRs #211 (admission/no-op/publication/structural core), #221 (schema ladder step 1: definitions shared by instances), #226 (the bit-exact unification); step 2 adds durable rotation and scale with the inspector (#242, integrated by #249) | `ee/wave-1a-*` (merged) | #211, #221, #226 | **DELIVERED** (the briefs were consolidated into DEVELOPMENT-PLAN §2 — the register's brief citations are historical) |
| Wave-1b backup-binding | **LANDED 2026-12-09–10** — PRs #210 (format limits/binding/restore staging; the FA-20 equivalence owner-ruled and delivered), #217 (FA-11 asset-inclusive backup + the JOINT ACCEPTANCE TEST — the first integration cycle complete), #225 (the owner's P1 staged-asset ownership fix + the Blender loading-ramp example) | `ee/wave-1b-*` (merged) | #210, #217, #225 | **DELIVERED** (the empty-assets-dir created-bool note tracked as follow-up) |
| Wave-2a interpreter | **LANDED 2026-12-09** — PR #215 (engine-wasm: zero-dep, hostile-input hardened through 4 review rounds, corpus in CI via the Linux-leg step, the workspace's 7th member through the inventory guard's explicit review) | `ee/wave-2a-interpreter` (merged) | #215 | **DELIVERED** (the post-alpha host binding is the next consumer) |
| Wave-2b trig (F04) | **LANDED 2026-12-09–10** — PR #214 (the hand-rolled sin/cos at the five sites, ZERO pin movement on exercised paths) + PR #223 (the residual engine-slice sites; sky.rs rides E-5's arc); FA-17's finite-interpolation fallback landed as PR #220 | `ee/wave-2b-*`, `ee/trig-*`, `ee/fa17-*` (merged) | #214, #223, #220 | **DELIVERED** (the residual host tan/atan2/hypot documented at the sites) |
| Wave-2c import/M5-prep | **IN REVIEW** — PR #218 (FA-14/23/16 verified sound by review; FA-18's partition-independence in its third remediation round — the over-correction class) | `ee/wave-2c-import` | #218 | **IN FLIGHT** (the C4-glTF split queues behind its merge) |
| Wave-2d measurement-credibility | **LANDED 2026-12-09** — PR #212 (the summarizer's route-spec verification, the build-stamp provenance, the harness locks, the worker enumeration, the census current-truth; FA-10's CI paths landed with it) | `ee/wave-2d-measurement` (merged) | #212 | **DELIVERED** (the FA-10 post-merge witness + the NOV29-DOCS-09 pair remain as orchestrator actions) |
| R4-1b/1c | the reference interaction: **push-the-crate** (owner-ruled 2026-12-07) on the R4-1a behavior seam — **R4-1b's FA-17 precondition SATISFIED** (PR #220 approved; the skin/animation admission dispatches on its merge); R4-1c (physics) queues behind R4-1b | dispatch on #220's merge | — | **READY (R4-1b; precondition met)** |
| R3/M5 | the M5 distribution gate: the Windows clean-machine walkthrough + the physical-GPU legs ([R3-RIG-LEG-PREP.md](R3-RIG-LEG-PREP.md) checklist) | — | — | OWNER-RIG (the batched rig session) |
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
