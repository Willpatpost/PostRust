# RIG SESSION 2026-11-30 — the phase A/B record

**What this is:** the owner-rig device session (NEXT-STEPS §5's top candidate), run on
the rig (RTX 5070 Ti + Windows, Vulkan 1.4.351) at `main` `318b7a9`→`d4c9806`. Raw logs
were archived at `~/postrust-logs/rig-session-2026-11-30/` (the E-8 discipline;
a dead previous-pod path — this pod's scratch lives under `/tmp/opencode`).

## Phase A — the serial battery sweep (17 batteries)

The canonical invocation per battery (`--release -- --ignored --nocapture
--test-threads=1`, one process each): **15 green on the first run**; `render_lifecycle_faults`
1/10 and `census_vram` 0/3 red. Per-test isolation (the r2 discipline) separated **four
real failures** from the sdl-lock poison cascades; the pre-astra differential at `d2e8fdc`
proved all four **stale fixtures** (rig-`#[ignore]`d legs CI never runs, drifted by later
lanes' deliberate design changes — the r2-corrective class), not astra regressions and not
production defects. The corrective (four re-bases, zero production changes, no test-count
movement) landed as PR #80 (`7d0c6e2`, CI 20/20 green, merged `d4c9806`); both batteries
fully green after it (lifecycle 10/0, census_vram 3/0). Bars advanced: P1/P3 Windows
real-I/O re-runs (rows 10–11) green; X2's git-worktree witness (row 17) green; G3 capture
byte-identity + E8's pixel-compare half (rows 5/16) green; G6's census_composition (row 7)
green; the G4/G8 census rows green; the G1/G2 fault exercises (rows 1–2's automated half)
green — including the astra semaphore-ownership tests' first rig validation.

## Phase B — the owner's maximal-composition free-look run

`--corner --free-look --populated --shadows --sky --post --wet --weather rain --day-night
240 --audio --fps uncapped` — 16,157 presented frames, **validation warnings/errors 0/0**,
0 swapchain recreations, audio clean (5,774 callbacks, 0 write rejections, 0 dropped
triggers, worst callback 184.9 µs), the allocation census fully settled (no target frees,
staging pool at one growth event, the 5-object corner group live with 0 frees). Log:
`corner-freelook-maximal.log` (the archive).

**The owner's verdicts (the calibration authority's word):**
- **D-G5-3's intended visual delta: OWNER-CONFIRMED** (rows 3–4) — the composed path
  (`--post`) accepted as looking correct; mid-tones properly brighter, not washed out.
  The receding-checkerboard capture remains open; the world-material chain and the
  sRGB-attachment post generation remain asset/future-gated.
- **E9's perceptual bar: OWNER-CONFIRMED** (row 15) — mouse-look same-frame at the
  display's native cadence (uncapped), smooth. Formal input-to-photon numbers were not
  instrumented (no end-to-end latency tooling exists; the CPU half carries the
  by-construction zero-delay proof for the look channel).
- **Owner aesthetic note (not a defect):** the rain and ground ripples are disliked as
  secondary visual issues — expected to improve with authored assets (the G4
  texture-role integration the natural landing point). The `--ripple-decimation`
  diagnostic flag remains the owner's live decision tool for the density
  re-pin-vs-puddles question.

## Still open from the session's plan

The exposed-vs-occluded comparison (D-G1-2's fork-settler — needs a small harness, the
capture-surface preference has no CLI exposure); P4's matched-workload capture latency;
X4's populated real-run series; P5's bloom/cadence calibration; G8's full R10 acceptance
battery; G7's pose-half span writes; the syncval-under-load confirmation (row 19);
S4's offscreen smoke (row 14 — the render batteries green beside it).
