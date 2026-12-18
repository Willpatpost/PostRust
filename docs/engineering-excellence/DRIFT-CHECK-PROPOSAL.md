# The register-drift-check proposal (M01, 2026-12-19)

**Status: RATIFIED 2026-12-19 (the owner's brief item 6) and
IMPLEMENTED 2026-12-20 — the enforcement lane landed as
[DRIFT-CHECK](DECISIONS.md#drift-check--the-register-drift-enforcement--the-agentsmd-priority-10-correction-2026-12-20-lane-recorded-on-eedrift-check-the-owners-2026-12-19-brief-items-68)
(`scripts/register-drift-check.sh` riding the docs gate's tail, the
worst-seek witness riding the replay battery). ONE AMENDMENT over
this design, the owner's own closing rule: the Tier-2 TRS
figure row is NOT implemented (unapproved numbers are never
tests); the TRS residual LABELS were corrected instead. The
original proposal text follows unchanged, as the ratified design
of record.**

**Original status (2026-12-19, superseded above): PROPOSAL — design
only, presented for the owner's ratification. Nothing here was
implemented, enforced, or wired at that tree; no CI, workflow, or
automation change landed with that document (all three are
explicitly owner decisions, out of that lane's scope). On
ratification the enforcement is its own lane, RED-first, per the
D2-F-24 precedent (proposal → owner ratification with amendments →
a separate staged enforcement lane).**

## 1. The defect class this answers

M01's own corrections are the evidence. While every code gate stayed
green, the control plane drifted from the tree across four surfaces at
once:

- The dependency census moved `4/4/0/43/52 → 4/4/0/12/50` at e6-4
  (the dep-census gate itself re-pinned, exit-gated in CI) — while the
  root README, the engineering index, and the register's
  determinism-pins row still carried the pre-e6-4 figures and the
  retired `ash` entry.
- The worst-seek claim ("29 ticks, a cadence span minus one") was true
  only above the retained window — the below-window worst is 89
  (measured: seek 89 → `from-checkpoint 0, replayed-ticks 89`).
- Two TRS measurement figures were labeled by what they were meant to
  measure, not by what the grid measures (a translation-column residual
  and an unsheared control).

In every case a producing command exists and is cheap; what does not
exist is the comparison. The docs gate proves links resolve and the
crate inventory matches `cargo metadata` — no gate compares a
current-truth numeric claim against the measurement that produced it.
The count gates already solved this exact problem for test counts (the
forced-touchpoint discipline: a count moves, the pin fails, the landing
re-pins it from a measured actual). This proposal extends that law to
the control plane's own claims.

## 2. The design (a reproducible register-vs-tree check)

A `scripts/register-drift-check.sh` (PROPOSED) that derives the tree's
current truth from surfaces that already exist and compares it against
MARKED claims in the entry documents. Bash + the existing tools only
(the dep-census/docs-gate discipline: no bash-4 constructs, macOS 3.2
compatible).

**The marker convention.** Every current-truth claim carries a
machine-findable marker — an HTML comment on the line before the
claim, e.g. `<!-- drift-check: census -->`. Only CURRENT-truth claims
are marked; dated historical records are never marked (the dated
`4/4/0/43/52 at 57fc375f` rows stay untouched by the check forever —
that is the dated-history law, not a blind spot). The script enumerates
the expected marked sites explicitly (the ENTRY_DOCS discipline: losing
a marked claim is a failure, not a silent pass).

**Tier 1 — metadata-derived (no build, seconds):**

| Claim (marked site) | Derivation (existing command) |
| --- | --- |
| The five-scope census figures in the root README, the index, and the register's determinism-pins row | `bash scripts/dep-census.sh` (its five counts, already exit-gated in CI — the docs' copies become verified, not duplicate) |
| The root README crate graph's production/build/dev classification per crate | `cargo metadata --no-deps` + the `[dependencies]` / `[build-dependencies]` / `[dev-dependencies]` sections of each member manifest |
| The index README crate table's direct-normal-registry column | the same manifests, normal edges only |
| The register's E-6 / dependency-scoreboard current census claims | `dep-census.sh` at `HEAD` (main) — branch-side claims are excluded by the marker law (a branch's figures are dated to its candidate head, recorded as such) |

**Tier 2 — measured (the claims that need the product):**

| Claim (marked site) | Derivation (existing executable surface) |
| --- | --- |
| The worst-seek spans (29 above the window / 89 below it, canonical 210-tick fixture) | `--replay-record` a canonical package, then `--replay-seek <pkg> 89` and `--replay-seek <pkg> 119`; compare the printed `replayed-ticks` against the marked claims. This builds on the #293 G law: the seek verifier already validates continuation state on EVERY honest seek — the check rides the same executable and adds only the claim comparison. |
| The TRS control figures (1.91e-6 translation-column residual; 2.31e-7 unsheared control) | the existing measurement battery, bounded comparison only (the battery's own `< 1.0` / `is_finite` discipline — no unratified tolerance is enforced by the check; the figures are compared as ORDER OF MAGNITUDE bands, exactly as the DOCS-RECON annotations name them) |

**The failure shape** (the dep-census gate's): one report, every claim
checked, `DRIFT MISMATCH: <doc>:<line> claim <x> != derived <y>`,
exit 1; a missing marker on an enumerated site fails; a cargo/report
failure aborts before any comparison (an unmeasurable claim can never
parse as a pass).

## 3. Where it runs (PROPOSED — the owner's wiring decision)

- Tier 1: appended to `scripts/ci-docs-gate.sh` — the docs gate already
  runs on every PR that touches an entry document (its own check 3
  guarantees exactly that), so a docs claim moves in the same PR as the
  landing that moved the measurement. No new workflow leg, no new
  trigger, no scheduler: everything rides a surface that already runs
  on every qualifying PR.
- Tier 2: the comparison lives INSIDE the existing batteries (a
  witness asserting the printed spans equal the documented figures) —
  the count-gate forced-touchpoint shape; the claims table the witness
  reads is the marked docs themselves.

## 4. The trades (recorded)

- **Why not "keep the docs current by discipline":** the M01 evidence
  above — four surfaces drifted across at least three landings while
  discipline was the only mechanism. A claim without a gate is a pin
  nobody fails.
- **Why per-site markers, not one central claims table:** a central
  table verifies the table, and the prose copies stay unverified
  duplicates — the exact drift class. Per-site markers put the
  comparison at every reading site.
- **Why every-PR, never periodic:** periodic scheduling (explicitly
  out of scope here, and the owner's call anyway) detects drift after
  N landings of ambiguity; the every-PR shape names the landing that
  moved the claim. It is also the #293 G shape — validation on every
  honest use, not on a calendar.
- **Cost:** Tier 1 is metadata-only (the docs gate's own cost class);
  Tier 2 reuses batteries CI already runs; no new service, no new
  dependency, no retained state.

## 5. Disclosed blind spots

Unmarked prose (semantic drift the way the docs gate cannot see
heading anchors); dated historical records (excluded by law, not
oversight); AGENTS.md (owner-owned, excluded); branch-side candidate
figures (dated to their heads by the marker law); the marker grammar
itself (a claim rewritten around the marker — numbers moved out of the
marked line — passes vacuously until the enumeration is re-checked;
the review discipline covers this class, same as the docs gate's
disclosed parser blind spots).

## 6. The ratification gate

On the owner's word: the enforcement lane implements Tier 1 + the
marker set RED-first (the markers land on the CURRENT true claims, the
check fails against a doctored claim, then passes); Tier 2's witnesses
ride the existing batteries; the wiring (the docs-gate append + the
battery witnesses) is the owner's explicitly-ruled change, never this
proposal's own. Amendments welcome — the D2-F-24 arc is the precedent
this follows.
