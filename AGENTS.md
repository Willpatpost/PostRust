# AGENTS.md — required reading for every agent working in PostRust

**If you are an agent, subagent, or AI session working in this repository: read and
understand this file COMPLETELY before writing any code.** This is the owner-ratified
development law (2026-11-30). Every brief you receive inherits it; every review of
your work checks against it; a violation is a finding. If a task seems to require
violating one of these priorities, STOP and record the trade as a decision doc with an
OWNER-RATIFICATION marker - never proceed silently.

## The ten engineering priorities

1. **Cleanliness.** Code reads as if authored in one sitting: no dead code, no stale
   comments (comments tell the CURRENT truth), no speculative scaffolding,
   deleted-not-commented. Gates: `cargo fmt --check` and `clippy -D warnings` as
   separate chained commands on every landing.

2. **Modularity.** The one-directional crate layering is inviolable: engine-core knows
   nothing above it; renderer knows nothing of persistence; composition happens in
   exactly one place. One concern per module; splits by change reason; one writer per
   file per lane.

3. **Scalability.** Costs are flat or bounded in population, history, and world size —
   measured, not asserted (the K-slope batteries, the census grids, the residency
   ladders). No O(unrelated) work on any path.

4. **Maintainability.** The control plane stays current (`docs/engineering-excellence/README.md`,
   the register, DECISIONS); every real trade is recorded with its options; the
   project resumes from disk with zero context loss. Tests are documentation: a
   battery names the invariant it protects.

5. **Speed / performance.** Measured, never claimed: medians and p99 from named
   workloads, results bit-compared against the slower path. A performance landing
   without its measurement did not happen.

6. **Efficiency / optimality.** The zero-allocation discipline on hot paths (the
   allocation census), bounded residency (VmHWM witnesses), no redundant work.

7. **Documentation.** Docs are load-bearing and current: every claim carries command +
   exit status + tree SHA; a doc that lies is a defect.

8. **Lightweight source.** No speculative generality — a second real consumer earns
   the abstraction. The census discipline: small enough to hold in a head; dead
   material removed with permalinks, never accumulated.

9. **Deterministic.** **The house pillar.** Fingerprints and save bytes byte-identical
   unless a brief explicitly defines a migration; fixed-order, libm-free arithmetic on
   byte-packed paths; identical inputs produce identical execution on every platform.
   Replay is a product feature (time-travel debugging, deterministic bug reports) —
   determinism is not overhead, it is the product.

10. **Dependency-free.** **The second pillar.** engine-core carries zero external
    dependencies; the whole engine's production graph carries two direct
    registry names (`sdl3`, `sdl3-sys` — four declarations across
    engine-renderer and engine-shell, the SDL3 owner carve) resolving to
    four crates transitive (`bitflags` and `libc` ride the SDL chain);
    `naga` is fully removed at E-6 completion (#291, merged 2026-12-18
    at `40c77918`; the E6-5 removal and owner-signed pixel-identity
    verdict retired its last graph role, the dev-side oracle) and the
    vendored-SDL C toolchain rides the build transitively. The checked
    source is `scripts/dep-census.sh` (five scopes, exit-gated in CI —
    currently 4/4/0/12/18 at `40c77918`, re-measured 2026-12-28 at
    current main `5e58d811`). The earlier 4/4/0/12/50 at `7bc43b19`
    predates #291's merge and remains only as dated history: direct
    names, declarations and transitive scope are different counts and
    the census distinguishes them; a NEW dependency is an owner
    decision, never a lane's convenience (the hand-roll precedents: the
    engine has hand-rolled its own SHA-256 and collision core). The
    ratified elimination ladder lives in
    `docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md`.

## The tie-break law (when priorities collide)

1. **Determinism and correctness outrank speed.** An optimization that cannot prove
   bit-identity against the slower path does not land.
2. **No test is weakened for any priority, ever.** Count pins move only from measured
   actuals with a rationale.
3. **Measurement before claim.** No "faster", "smaller", or "flat" without the
   battery that proves it.
4. **Modularity outranks local speed** when they conflict — the layering is what
   keeps the spine deterministic and testable.
5. **A dependency never buys what hand-rolling can reasonably deliver.**
6. Among the rest: engineering judgment, recorded in a decision doc whenever a real
   trade is taken.

## Where everything else lives

- **Program control plane** (status, pins, file map): `docs/engineering-excellence/README.md`
- **Current work + roadmap**: `docs/EDITOR-ROADMAP.md` and the priorities it inherits
  from this file
- **Campaign records** (frozen evidence): `docs/engineering-excellence/` (the
  decision docs, the designs, the live registers — `PROGRAM-REGISTER.md` the
  lane table, `RULINGS.md` the rulings log; the closed-campaign record set
  removed at the 2026-12-07 consolidation is readable at `a4ed3fb`, the
  pre-pass-2 registers at `79d5b04`)
- **Relay-orchestrator sessions**: the workspace orchestration state at
  `~/orchestration/state.md` with the standing-orchestrator charter at
  `~/orchestration/charter.md` (active tasks, heartbeat log, pending instructions —
  all orchestrator-spawned agents register there and are directed here first; the
  supervisor/hygiene/heartbeat service logs live under `~/.local/state/opencode/`)
