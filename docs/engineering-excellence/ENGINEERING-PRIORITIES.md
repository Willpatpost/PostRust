# ENGINEERING PRIORITIES — the standing development law

**Owner-ratified 2026-11-30.** These ten priorities are the foundation of every change
to this engine. **Every agent, subagent, and contributor holds them at the forefront of
development** — every brief inherits them, every review checks against them, every
audit grades by them, and a violation is a finding. They operationalize the charter's
eight scored rubrics (`DIRECTIVE.md` §9) plus the two house pillars that define
PostRust: **determinism** and **dependency freedom**.

## The ten priorities

1. **Cleanliness.** Code reads as if authored in one sitting: no dead code, no stale
   comments (comments tell the CURRENT truth — the bc1 dead-material class), no
   speculative scaffolding, deleted-not-commented. Enforced: `cargo fmt --check` and
   `clippy -D warnings` as separate chained gates on every landing.

2. **Modularity.** The one-directional crate layering is inviolable: engine-core knows
   nothing above it; renderer knows nothing of persistence; composition happens in
   exactly one place. One concern per module; splits by change reason (the L9/A01
   precedent); one writer per file per lane. Enforced: the layering is checked in
   review and by the audit series.

3. **Scalability.** Costs are flat or bounded in population, history, and world size —
   measured, not asserted (the K-slope batteries, the census grids, the residency
   ladders). No O(unrelated) work on any path. The CI itself is scaled by measured
   sharding (bc9–bc11).

4. **Maintainability.** The control plane stays current (README, register, DECISIONS);
   every real trade is recorded with its options; the project resumes from disk with
   zero context loss — any new session, any time. Tests are documentation: a battery
   names the invariant it protects.

5. **Speed / performance.** Measured, never claimed: medians and p99 from named
   workloads, results bit-compared against the slower path. A performance landing
   without its measurement did not happen.

6. **Efficiency / optimality.** The zero-allocation discipline on hot paths (the
   allocation census: allocs-per-operation pinned, like the movement tick's 3.66 → 0.00),
   bounded residency (VmHWM witnesses), no redundant work (an admission that hashes
   3.3 MB to decide "unchanged" is a finding, not a feature).

7. **Documentation.** Docs are load-bearing and current: every claim carries command +
   exit status + tree SHA; the frozen/live split is maintained (historical evidence
   preserved verbatim, working documents reconciled to the tree); a doc that lies is a
   defect (the register-conflict lesson).

8. **Lightweight source.** No speculative generality — a second consumer earns the
   abstraction (the A06 rule). The census discipline: the source stays small enough to
   hold in a head, the binary ~10 MB release, cold builds fast. Dead material is
   removed at cleanup waves with permalinks, never accumulated.

9. **Deterministic.** **The house pillar.** Fingerprints and save bytes byte-identical
   unless a brief explicitly defines a migration; fixed-order, libm-free arithmetic on
   byte-packed paths; identical inputs produce identical execution on every platform.
   Replay is a product feature (time-travel debugging, deterministic bug reports) —
   determinism is not overhead, it is the product.

10. **Dependency-free.** **The second pillar.** engine-core carries zero external
    dependencies; the whole engine carries six direct (ash, sdl3, rusqlite, sha2,
    bytemuck, font8x8); a NEW dependency is an owner decision, never a lane's
    convenience (the A06/F-08 precedents: hand-roll when practical — the engine has
    hand-rolled its own SHA-256 and collision core). The ratified elimination ladder
    (`FUTURE-SCRIPTING-AND-DEPS.md`) retires even these, SDL3 last.

## Conflict resolution — the tie-break law

Priorities collide; when they do:

1. **Determinism and correctness outrank speed.** An optimization that cannot prove
   bit-identity against the slower path does not land (the combat-twin precedent: a
   real win was reverted rather than weaken the discriminating test).
2. **No test is weakened for any priority, ever.** Count pins move only from measured
   actuals with a rationale.
3. **Measurement before claim.** No "faster", "smaller", or "flat" without the battery
   that proves it.
4. **Modularity outranks local speed** when they conflict — the layering is what keeps
   the spine deterministic and testable.
5. **A dependency never buys what hand-rolling can reasonably deliver.**
6. Among the rest: engineering judgment, recorded in a decision doc whenever a real
   trade is taken.

## For every agent and subagent (mandatory)

Read this document before working in this repository. Lane briefs, orchestrator
verification, recursive audits, and cleanup waves all check work against these ten.
If a task seems to require violating one, stop and record the trade as a decision with
an OWNER-RATIFICATION marker instead of proceeding silently.
