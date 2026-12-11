# PostRust docs

- [Desktop editor development roadmap](EDITOR-ROADMAP.md) sequences project safety, the first durable scene edit, play mode, and an installable alpha.
- [December 2026 consolidated audit register](dec2consolidated.md) is the maintained control-plane entry doc (owner ruling 2026-12-04, CD-07: ADOPT): the merged findings register, cleanup program, workload portfolio, roadmap, and owner decision register for the December 2026 audit. (Its three source audits - GLMDec2Audit, GLMForwardPlanDec2, the ergo-archive material - were removed at the 2026-12-07 consolidation; readable at `a4ed3fb`.)
- [The program register](engineering-excellence/PROGRAM-REGISTER.md) (2026-12-07, the one-register law): the single lane table for everything live — the depelim campaign's E-5/E-6 arcs, the dec2 owner-gated remainders, and the 2026-12-07 program waves (the data-safety lanes, the interpreter, the trig arc, import/M5-prep). Its owner-ruling log is [engineering-excellence/RULINGS.md](engineering-excellence/RULINGS.md) (the one-rulings law; the two campaign logs carried verbatim inside). The depelim baseline manifest ([depelim-baseline.md](depelim-baseline.md)) and the E-5 design/inventory ([depelim-e5-design.md](depelim-e5-design.md) / [depelim-e5-inventory.md](depelim-e5-inventory.md)) stay live for the in-flight arc, with the pinned vendored SQLite 3.54.1 amalgamation ([vendored/sqlite/](https://github.com/Willpatpost/PostRust/tree/main/vendored/sqlite), provenance + the CVE-2026-50813 opening gate; E-4 landed at PR #202).

The engineering program's control plane lives in **`engineering-excellence/`** -
start at its `README.md`. Everything else from the earlier development eras
(the stage/cycle/era/PP records, the old status and decision documents) was
swept on 2026-11-28 at the owner's direction (lightweight priority); the git
history preserves every byte.

**The 2026-12-07 consolidation (owner-ruled):** the closed project-review
campaign records (FINDINGS, EVIDENCE, OVERNIGHT-LOG, REVIEW-REGISTER, the
campaign plan, the session registry, INDEPENDENT-AUDIT, the audits/ tree),
the early-dec2 audit set (dec2audit, dec2baseline, GLMDec2Audit,
GLMForwardPlanDec2), the superseded NEXT-STEPS, WORKLOG-SOL and
ENGINE-REVIEW-2026-11-29, depelim-e4-design, the ENGINE-CI-NARRATIVE
archive, and the ergo-archive tree were removed (pass 1; every byte readable
at `a4ed3fb`, the pre-consolidation main). Pass 2 merged the campaign
registers: the live rows now live in
[engineering-excellence/PROGRAM-REGISTER.md](engineering-excellence/PROGRAM-REGISTER.md)
and the rulings in [engineering-excellence/RULINGS.md](engineering-excellence/RULINGS.md)
(carried verbatim); the four source registers are readable at `79d5b04`, the
pre-pass-2 main. Open audit items live on in
[engineering-excellence/REMAINING-AUDIT-ITEMS-2026-12-07.md](engineering-excellence/REMAINING-AUDIT-ITEMS-2026-12-07.md),
the single findings tracker. The E-5 rulings' original relative links can be
followed from this directory using the current [design](depelim-e5-design.md)
and [inventory](depelim-e5-inventory.md) locations.

The maintained entry documents today (the docs gate's exact
`ENTRY_DOCS` set, `scripts/ci-docs-gate.sh`): this index, the root
`README.md`, `PLAYER-INPUT.md` (the player-controls guide the demo
driver's `--help` prints), `engineering-excellence/README.md` (the
control plane), and `EDITOR-ROADMAP.md`.

[Editor preview geometry budget](engineering-excellence/DECISION-EDITOR-PREVIEW-BUDGET.md)
records the import limit, compatibility behavior, and Windows regression results.

## Example assets

- [Your first Blender prop in PostRust](BLENDER-AUTHORING-WALKTHROUGH.md) walks through editing, exporting, and reopening a quarter-turn stair assembly.
- [Editor visual verification](EDITOR-VISUAL-REVIEW.md) covers the responsive layout and transform controls.
- [Blender loading ramp](../examples/blender-loading-ramp/) — the original export→prepare→import walkthrough (the provenance-hash precedent).
- [Modular stair kit](../examples/blender-modular-stairs/) — three- and five-step stair GLBs through the same workflow.
- [Quarter-turn stair landings](../examples/blender-stair-landings/) — the quarter-turn landing GLBs through the same workflow (stacks on the stair kit).
- [Raised loading platform](../examples/blender-loading-platform/) provides an editable six-piece assembly, a ready-to-import GLB, and its rebuild recipe.
