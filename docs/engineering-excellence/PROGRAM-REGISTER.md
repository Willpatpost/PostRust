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
| E-5 (L2..n) | the ash elimination arc, per the ratified design §8 migration order; the FINAL ash-removal landing carries DE-4 (the owner-rig gate: capture-publication byte-equality, GPU timestamps live, the Vulkan allocation census byte-identical, the CD-05 corner route re-run on the physical GPU) — **no merge before the rig session**; SPIR-V pins untouched throughout | `ee/depelim-e5*` | #199 (L1 landed 2026-12-06, the sdl3 re-point) | **IN FLIGHT** (pod cadence; design + inventory: `depelim-e5-design.md` / `depelim-e5-inventory.md`) |
| E-6 | the naga elimination — the hand-rolled WGSL shader compiler (DE-6 reopened 2026-12-07; charter [FUTURE-DEPS-AT-SCALE.md](FUTURE-DEPS-AT-SCALE.md) §4): WGSL-only (the four legacy GLSL pairs migrate first), the SPIR-V backend + WGSL layouter + coordinate epilogue, byte-identity by construction, every SPIR-V pin moves with measured rationale, closing owner-rig pixel-identity gate | `ee/depelim-e6*` | — | **QUEUED — strictly after E-5 completes + DE-4 closes** (one writer on the SPIR-V pin field); brief written at dispatch time |
| Wave-1a scene-boundary | F05+F06+F24+F13 + the D3 fold (R2's third stage, GO 2026-12-07): one admission rule set, unchanged-save no-op, the synonym retirement, staged asset publication, the structural edit ops born inside the rule set | dispatch on the owner's word | — | **READY** (brief `OWNER-BRIEF-2026-12-07-SCENE-BOUNDARY.md`; file-disjoint from everything in flight) |
| Wave-1b backup-binding | F11+F20+F22+F21+F15+F25: the editor backup captures referenced assets, Windows destination-spelling equivalence, refuse-unrepresentable binding, the manifest cap alignment, bounded reads, the rotation publish bounds | dispatch on the owner's word | — | **READY** (brief `OWNER-BRIEF-2026-12-07-BACKUP-BINDING.md`; the persist single-writer constraint RELEASED — E-4 closed) |
| Wave-2a interpreter | the hand-rolled WASM engine (new `engine-wasm`, pure safe Rust under `unsafe_code = "deny"`, MVP dialect, the spec suite in CI + differential fuzz vs the temporary wasmi oracle, the sanctioned census law) | dispatch on the owner's word | — | **READY** (brief `OWNER-BRIEF-2026-12-07-WASM-INTERPRETER.md`) |
| Wave-2b trig (F04) | the hand-rolled sin/cos at the five trig sites; the engine/state determinism pins MOVE with measured rationale; the F-27 carve-out closes | dispatch on the owner's word | — | **READY** (the pin move confirmed by the owner 2026-12-07) |
| Wave-2c import/M5-prep | F14+F23+F16 (the mesh import ceiling-after-read, the CD-11 ruled shape, the whole-file asset reads) | dispatch on the owner's word | — | **READY** (framed as M5 prep; CD-11-F-23-RULED-SHAPE-MAPPING.md is the ruled shape of record) |
| Wave-2d measurement-credibility | F02/F03/F09/F12 + the t09 macOS slope-witness flake (observed twice: the root-caused run `46366469854`; PR #201's macOS leg, passed on rerun) | dispatch on the owner's word | — | **READY** (must land before M5's qualification measurements ride the W-series harnesses) |
| R4-1b/1c | the reference interaction: **push-the-crate** (owner-ruled 2026-12-07) on the R4-1a behavior seam; derives the behavior contract the later scripting rungs inherit | dispatch on the owner's word | — | **READY** |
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
