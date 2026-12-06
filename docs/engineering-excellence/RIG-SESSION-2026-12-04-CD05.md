# RIG SESSION 2026-12-04 (CD-05) — the W6/W7 first physical capture + the K-slope release curve

**What this is:** the owner-rig dec2 CD-05 session (RTX 5070 Ti + Windows, Vulkan,
release builds, serial GPU discipline — `--test-threads=1`, one GPU process at a
time) at main `d2b0019` (tree `14a4e779`; the working tree stayed clean through
every measurement leg — the freeze held). Lead-seat-executed under the owner's
standing GO ("ready whenever"). The `d81f120` pod session is the denominator set:
**counts, digests, and pins are comparable across pod and rig; timings are not**
(the pod has no physical GPU) — this session is the FIRST PHYSICAL CAPTURE for
W6/W7. Raw artifacts retained in the owner's local evidence store
`~/postrust-local-evidence/cd05-rig-2026-12-04/` (moved 2026-12-06 from the
ergo archive folder at machine cleanup — identical bytes; 57 files: the §8.4
environment manifest, every trial and battery log, the soak campaign +
evidence packages, the K-slope output).

**Environment facts (§8.4):** `SDL_VIDEODRIVER=windows` — the rig driver lacks
`VK_EXT_headless_surface`, so the offscreen route stays lavapipe/CI-only (the
11-30/12-01 precedent); Vulkan 1.4.351 on the 5070 Ti, 1280x720, fifo present
mode; release confirmed in the build output (`debug_assertions=false`). The
machine-quiet witnesses were captured before the legs (13% util / P0 desktop
ambient at session start — the 11-30/12-01 bar) and mid-run device bars for the
cold entry; the K-slope leg's own pre-check read 42% CPU ambient, recorded as
caveat note 2 below.

## The legs

### W6 — populated-corner-frame (the maximal current composition)

- **Build chain** (all release, exit 0): the product `engine-slice.exe`
  (11.1 MB), the census_repack seams build, the 20 plain batteries, core-lib.
- **The scripted maximal corner route** — argv
  `--corner --populated --shadows --sky --post --wet --weather rain --day-night 240`
  at the default 60 fps pacing (`--audio`/`--frames` stay free-look-only per the
  route's own law) — run in the `perf-baseline.sh` trial shape: **1 cold
  (uncounted) + 10 measured, serial. 11/11 exit 0**, each run 60 warm-up + 601
  route frames + 2 timestamp drain:
  - frame interval p50 16.67 ms (the 60 fps pace held), p99 ≤ 17.18 ms;
  - CPU frame work p50 ≈ 0.21–0.23 ms; GPU render pass p50 ≈ 0.06–0.07 ms;
  - peak RSS 164,308–164,604 KiB across the 11 processes;
  - **rain digest `12064708168540010966` and ripple digest
    `17398483115975794813` identical across all 11 processes**; validation
    warnings/errors 0/0 in every run;
  - the Vulkan allocation census byte-identical ×11 (zero frees, one staging
    growth, the 5 corner pipelines).
- **The soak legs (4/4 exit 0):** `--soak 5 --real` (301 frames over 5.0 s,
  interval p50/p95/p99 16.67 ms, max 16.68); `--soak 60 --real` (3601 frames
  over 60.0 s, p50/p95/p99 16.67, max 16.79 — the full minute at pace); the 40 s
  demo-persist real soak (`--demo-persist … --soak-wall-seconds 40 --scenario
  stage6-v1-short --validation on`: registered 9920 · rejected 0 · verdict PASS,
  cohorts 200/60/40/9600/20 all full-ledger, terminal scripted ticks 399/300,
  validation 0/0, evidence package verified complete from disk, workload gate
  PASS); the recovery relaunch (`--headless --ticks 30`: recovered at tick 399,
  restored fingerprint `e13e05f4e4dedddf`, cfg `a39c2af8634b6ada`, closed at 429
  with conservation true and final revision `5712b904d498e4fb…`).

### W7 — render-scaling-residency (the ignored rig batteries)

21 serial batteries, release, `--test-threads=1`, real driver — **all green**:
census_attach 2, census_composition 1, census_ripple 1, census_vram 3,
census_repack (seams) 2, encounter_static_range 1, render_corner 1,
render_encounter 1, render_garage 1, render_glyph_atlas 1, render_instanced 8,
render_lifecycle_faults 10 (R3's semaphore branch included), render_orientation
1, render_overflow 1, render_post 7, render_reflection 7,
render_scene_separation 1, render_shadows 4, render_sky 1, render_weather 11,
s6_evidence 1 — the `--ignored` measurement legs, per-run logs retained.

### The K-slope release curve (engine-core `witness_query_cost_is_flat_in_ledger_size`)

Run ALONE in release (no concurrent shell work, per the timing discipline):
**PASSED — every ratio assert held.** scan 7,700 → 30,300 → 221,100 ns across
ledger 1k/10k/100k (28.7× growth; the ≥20× assert); indexed 6,500 → 6,600 →
6,900 ns (1.06×, +400 ns; the ≤5× + 50 µs assert); classifications indexed
200 → 400 ns (the ≤3× + 20 µs assert); the indexed advantage at 100k records
**32×** (24 witnesses) / 28.9× (1,000 witnesses) — the ≥5× assert. **The ~100 µs
release floor the pod's release runs hit did not appear here** — indexed queries
sit at 6.5–7.7 µs at 100k records on this rig. Query cost is flat in ledger
size, measured.

## Comparability vs the d81f120 denominators (counts/digests/pins only)

- **census_repack matrix**: carve context 8,320,000 B, the walk/stand mixes,
  the skip counts (1992/1195/1195), and every digest (672/704/3520/4224 B)
  **identical pod ↔ rig**; timings faster on the rig (e.g. repack 0.10 vs
  0.49 µs, admission 0.90 vs 1.90 µs at the 0% row) — hardware difference only.
- **the real-soak + recovery chain: byte-identical logical outcomes** —
  registered 9920 / verdict PASS, terminal 399/300, recovered at tick 399 with
  `e13e05f4e4dedddf` / cfg `a39c2af8634b6ada`, closed at 429 with the identical
  final revision `5712b904…`. A Linux lavapipe pod and this Windows rig agree on
  the whole recovery chain — the strongest cross-platform determinism witness
  the campaign machinery has.
- the 5 s soak-loop logical line identical (301 frames, p50/p95/p99 16.67 ms):
  the Stage-1 pacing holds on the real driver exactly as on the software one.
- the C0 oracle pins (cross-checked through the `79509b5` current-head session
  against `d81f120`): engine `6504123a47cab66f`, state `937bd3b6f56f07e0`,
  save-len 1209, save-fnv `c6c1b46c7d21843b` — identical across pods.

## Honest notes (recorded, not papered over)

1. The K-slope battery's printed line label still reads "pod-observational,
   test profile" — the cargo witness directly above it in the same log says
   `release [optimized]`. The label is the battery's own text, recorded
   verbatim; this session's release curve is the rig evidence.
2. The K-slope pre-leg quiet check read 42% CPU ambient (desktop activity), not
   the 13% session-start bar. The asserts clear it by 6.4× at the binding row
   (32× measured vs the ≥5× floor), so the ratios are robust to it — recorded
   as the caveat, not a re-run trigger.
3. The W6 summary CSV's RSS column was mis-captured by the harvesting regex;
   the true values (164,308–164,604 KiB) are in the raw run logs, which are the
   retained evidence.
4. W6/W7 timings are the first physical capture — there is no prior rig
   denominator to ratio against. These numbers are this cycle's denominator set
   for every future rig session.

## The session's interleaved review work (the lead seat's other lane)

- **#168 (D1)**: verdict posted — content PASS at `01b44a4`, NOT-MERGEABLE
  until the freshness fold + re-measured pins (composed g1 684 / heavy_sum 1045)
  + the featureless clippy seat (`issuecomment-7423660386`).
- **#170 (W2/W5 wrappers + the 79509b5 baselines)**: verdict posted — content
  PASS at `66c4b48`, NOT-MERGEABLE until the freshness fold + the wrapper-lock
  alignment (nine drifted patch versions, zero new package names) + CI on the
  folded head (`issuecomment-7423868903`). This session's rig runs double as
  independent corroboration of #170's campaign machinery — the recovery-chain
  identity above is the same machinery the w5 wrapper drives.

## What remains owner-gated

The phase-B free-look maximal run (the `--audio`/`--frames` argv) stays
owner-gated per the route's own law — offered to the owner, not executed.
