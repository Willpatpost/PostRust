# PostRust docs

- [Engine review at `d2e8fdc` (2026-11-29)](ENGINE-REVIEW-2026-11-29.md) records eight findings, their evidence, and proposed regression tests.
- [Desktop editor development roadmap](EDITOR-ROADMAP.md) sequences project safety, the first durable scene edit, play mode, and an installable alpha.
- [December 2026 consolidated audit register](dec2consolidated.md) is the maintained control-plane entry doc (owner ruling 2026-12-04, CD-07: ADOPT): the merged findings register, cleanup program, workload portfolio, roadmap, and owner decision register for the December 2026 audit; the three source audits ([docs/GLMDec2Audit.md](GLMDec2Audit.md), [docs/GLMForwardPlanDec2.md](GLMForwardPlanDec2.md), and the `docs/ergo-archive/` material) remain provenance, unchanged.
- [Dependency-elimination campaign register](depelim-campaign.md) (2026-12-06, owner brief `OWNER-BRIEF-2026-12-05-DEPELIM.md`): the lane register for eliminating the five registry dependencies (`ash`, `rusqlite`, `sha2`, `bytemuck`, `font8x8` — D-EE-13, SDL3 excepted), with its owner-ruling log ([depelim-rulings.md](depelim-rulings.md)), the measured baseline manifest ([depelim-baseline.md](depelim-baseline.md)), the E-4 Shape-B design note ([depelim-e4-design.md](depelim-e4-design.md), ruled DE-2) with its pinned vendored SQLite 3.54.1 amalgamation ([vendored/sqlite/](https://github.com/Willpatpost/PostRust/tree/main/vendored/sqlite), provenance + the CVE-2026-50813 opening gate), and the E-5.0 measured ash inventory ([depelim-e5-inventory.md](depelim-e5-inventory.md)) with the E-5.1 design doc tabled over it ([depelim-e5-design.md](depelim-e5-design.md), awaiting the DE-3 ratification).

The engineering program's control plane lives in **`engineering-excellence/`** —
start at its `README.md`. Everything else from the earlier development eras
(the stage/cycle/era/PP records, the old status and decision documents) was
swept on 2026-11-28 at the owner's direction (lightweight priority); the git
history preserves every byte.

The maintained entry documents today (the docs gate's exact
`ENTRY_DOCS` set, `scripts/ci-docs-gate.sh`): this index, the root
`README.md`, `PLAYER-INPUT.md` (the player-controls guide the demo
driver's `--help` prints), `engineering-excellence/README.md` (the
control plane), `EDITOR-ROADMAP.md`, and `ENGINE-REVIEW-2026-11-29.md`.
The swept set keeps its final shape at commit `ba46501` — readable
by SHA per the recoverable-by-SHA rule; the sweep itself is commit
`9012f4a`.
