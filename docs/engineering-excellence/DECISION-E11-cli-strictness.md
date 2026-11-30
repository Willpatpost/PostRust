# DECISION-E11 — CLI strictness and the typed command line

Status: **IMPLEMENTED** (lane-review-x5, E11 — "Parse each command once and
make the selected workload observable") — **OWNER-RATIFIED 2026-11-30**:
all four sub-decisions accepted on the owner's rig-session review — D-1
strictness unified everywhere (the compatibility argument accepted in
full: the lenient contract never existed uniformly, the typo-silently-
benchmarks-a-different-workload failure concentrates in the measurement
spells, and the corpus shows no valid historical invocation relied on
lenience; the one adapted test contract is the change working as
intended); D-2 the house clamps stay clamps (strictness for unparseable
text/missing values/unknown options/ambiguous modes only — never the
pinned clamp contracts); D-3 the minimal resolved-settings print scope;
D-4 the corpus-verified refusals on previously-silent shapes (the
exit-code subtleties and the positional-prompt shape preserved
deliberately). No device legs — fully source-level, corpus-pinned in
CI. The overrule clause stays available: each is a one-line revert
with the corpus as the safety net.

The project-review audit (E11) prescribes a typed command enum parsed
once, shared FPS/validation/present-mode/finite-duration parsers, loud
refusal of ambiguous modes and bad values before any store or window,
and printed resolved settings. It also notes the old FPS parser
"explicitly tests lenient text handling" and asks for strictness "with a
documented compatibility decision for interactive callers." That is the
genuine choice this note records.

## D-1 — FPS strictness applies to interactive callers too

The old `parse_fps` returned `Ok(None)` for unparseable text
(`--fps banana`), which every lenient mode treated as "keep the 60
default" — while `--corner` (and `--scene`) already refused the same
input with `--fps requires 1-1000 or uncapped`. The choice: keep the
lenient contract for interactive modes, or unify on corner's strict
form everywhere.

**Decision: strict everywhere.** Rationale: (a) the two graphical
modes an interactive user most likely types (`--corner`, `--scene`)
already refused — the "lenient interactive contract" never existed
uniformly; (b) the failure mode the audit names ("a typo can silently
benchmark a different workload") is worst exactly in the measurement
spells (`--fps uncapped` typos pacing at 60); (c) the corpus shows no
valid historical invocation passing non-numeric FPS text. The adapted
unit test is flagged in the lane report (`fps_non_numeric_values_
stay_lenient` → `fps_non_numeric_values_are_refused` — the only
existing test whose pinned contract changed; the corner-mode
equivalent form was already strict).

## D-2 — The house clamps stay clamps

Out-of-range but parseable values keep their documented clamps
(`--ticks`/`--frames` 1..=1_000_000, `--fps` 1..=1000, `--rate`/
`--cadence` 1..=1000, `--budget`/`--sim-budget`/`--sim-near-reserve`
1..=100_000, `--soak` 1..=3600). These are pinned pre-existing
contracts (the unit battery asserts `0.clamp(1, 1_000_000) == 1`).
Strictness applies to unparseable text, missing values, unknown
options, and ambiguous mode selection — never to the clamps.

## D-3 — Resolved-settings printing scope

`--sim` prints `sim: ticks=… cadence=… presence=…` and `--demo-persist`
prints one resolved line before any store/window work (the two
automation modes whose selected workload was not otherwise visible up
front). The other automation/benchmark commands already carry their
resolved workload in their own output (`--player-headless` prints
`script=… ticks=…`, the perf sweep prints `=== cell <name> ===`, the
benchmark suites print their own identities) and the fingerprint/save
selftests take no options and stay byte-exact two-line outputs (CI
pins them). No settings line was added where output is pinned or
already self-describing.

## D-4 — Documented behavior changes on previously-silent shapes

All of these were silently accepted before and are loud refusals now
(none appears in the compatibility corpus — CI, README,
docs/PLAYER-INPUT.md, and the test suites' real invocations):

- Two different mode flags in one argv (the cascade resolved by
  precedence order; `--fingerprint-selftest --sim --ticks 1` printed
  only the selftest).
- Unknown options in the lenient modes (`--sim`, `--render`,
  `--player`, `--playable`, `--encounter`, `--combat`, `--window`,
  `--soak`, `--demo-persist`, the benchmarks/selftests, and the
  scripted headless scenarios).
- Missing values everywhere the lenient parser silently skipped them
  (e.g. `--sim --ticks` at end-of-argv, bare `--soak`,
  `--demo-persist --headless` treating the flag as a directory name).
- `--benchmark-perf-sweep` is honored anywhere in argv (it was
  position-1-only, silently ignored later); a missing cell name is
  refused at parse time with exit 1 (the unknown-cell refusal keeps
  its historical exit 2 verbatim).
- Flag-shaped tokens with no mode selected are refused (`--rendr`
  fell through to the stdin prompt before); positional junk still
  falls through to the prompt (the historical shape).

Preserved verbatim: help precedence from any position, the C3-F5B
integrated-soak guard (before mode dispatch), corner and scene's
refusal messages and relational-rule order, the `--hud-scale` bounds
refusal, the F-09 `--fps 0` refusal, the demo-persist soak-flag
semantics (the lib's own strict parser, unchanged), and every CI-pinned
output listed in the corpus.
