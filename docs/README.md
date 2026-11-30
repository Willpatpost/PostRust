# PostRust docs

- [Engine review at `d2e8fdc` (2026-11-29)](ENGINE-REVIEW-2026-11-29.md) records eight findings, their evidence, and proposed regression tests.
- [Desktop editor development roadmap](EDITOR-ROADMAP.md) sequences project safety, the first durable scene edit, play mode, and an installable alpha.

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
