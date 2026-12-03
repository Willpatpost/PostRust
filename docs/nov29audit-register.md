# nov29audit engagement register (maintained by the overnight seat)

The per-finding state for the nov29audit engagement (the owner-authorized
work-the-branch directive, OVERNIGHT-DIRECTIVE-2026-11-30.md item 6). The
audit text (`docs/nov29audit.md` on this branch) remains the authority for
finding detail; the P2 dispatch directions are pre-ratified in
`docs/nov29audit-pre-ratifications.md` (landed on this branch by the
2026-12-03 cleanup merge 4433a44 — the former `nov29audit-pre-rat` branch is
deleted, its tip `05d98e7` reachable here; overridable at the owner's morning
review). Every fix lands under the full
standard protocol: red witness first, the repo-root AGENTS.md law, measured
pins, verify-before-merge, 20/20 green.

## Reconciliation against the current tree (2026-11-30 ~07:35Z, main @ 0fdf9a7)

The evening session's landings (#85 reference assets, #86 the AGENTS.md
law, #87 the scratch-nonce fix, #88 the PR-2 source validation, #89 the M2
editor-room viewport, #90 the s6 store-open race, #91 the M2 shell input)
were reconciled against the twelve P2s: **none is settled** — the P2
territories (rotation/envelope bounds, crossing recovery bounds, combat
trace endpoints, animation sample_pose, population_snapshot retain,
textures texel admission, the CI rust-cache/workspace truth, the README
pin snapshot, the soak-flag strictness) are untouched by those landings.
Two notes: DOCS-03's pin drift GREW (tonight's companions moved g1
517→527, tests-shard core 679→687, persist 887→889, selftest aggregate
1937→1947 — the refresh must use the CURRENT actuals, not the
pre-ratification's recorded 1937-era numbers); the s6 store-open race
(#90) was a NEW defect class outside the 109, now closed at the source.

## P2 state (order per the audit's implementation order)

| # | Finding | Direction (pre-ratified) | State |
|---|---|---|---|
| 1a | PERSIST-01 (rotation region panic) | typed refusal + the `region < REGION_COUNT` validate gate (feeds SLICE-01's region arm) | **LANDED** — PR #95 MERGED 09:18:29Z on 20/20 (`1db6609`; lane `ddc17ec`, seat-verified: teeth x3 at the exact audit panic shapes, persist 890/g1 541 composed measured; the b3_matrix fixture regions moved in-layout — not a weakening) |
| 1b | SLICE-01 (recovery npc panic) | typed `InstallIncompatible { detail: "recovery/envelope-npc-bound" }` mirroring the plan's own check | **LANDED** — with PERSIST-01 via PR #95 |
| 2a | RENDER-02 (texel size vs role format) | both halves: admission cross-check + `generate_mip_chain` → `Result` | **LANDED** — PR #96 MERGED 09:31:28Z on 20/20 (`f0ef3de`; lane `2adcbc4`, seat-verified: teeth x3, renderer 378 both shards composed measured) |
| 2b | RENDER-01 (retain skips pose predicate) | the shared pure predicate factored across all three sites | **LANDED** — with RENDER-02 via PR #96 |
| 2c | CORE-06/11/12 (typed refusals in animation) | per the audit rows | QUEUED (order 2/3 cluster) |
| 3a | CORE-01 (overflowing trace endpoint) | the saturation option + the non-finite-`d` guard (player twin) | **LANDED** — PR #97 MERGED 09:46:04Z on 20/20 (`184c321`; lane `9395b8f`, seat-verified: teeth x7 at the exact defect shapes, core 694 composed measured, digest pins byte-identical) |
| 3b | CORE-02 (sample_pose NaN) | mirror `sample_into`: alpha clamp + degenerate-timeline routing to `zero_pose()` | **LANDED** — with CORE-01 via PR #97 |
| 4a | DOCS-01 (rust-cache phantom workspace) | delete the `workspaces:` input in both jobs, CONFIRM FROM A RUN LOG FIRST, record wall-clock before/after | **LANDED** — PR #92 MERGED 07:38:54Z on 20/20 green (`bb89a5a`; seat-executed @ `a3fa14c`, base `d578750`): CONFIRMED from run `46371512093`'s log (macos step printed `engine -> target`, threw the cleanup error, restored a 778-byte cache vs 203–447 MB healthy); before-band recorded (heavy 2m35s–5m18s, macos whole-battery 9m10s @ `46371595829`); **LANDED + MEASURED**: the after-numbers are IN — run `46381166541` (#93's PR run, the first WARM restore after #92's own run saved the real caches: 217–415 MB hits on every previously-no-op job): macos whole-battery **9m10s → 5m04s (−45%)**, windows heavy 5m18s→3m59s / 4m45s→2m35s / 3m59s→2m58s, ubuntu g2 2m35s→1m40s / g3 2m55s→2m11s (g1 ubuntu 3m48s→4m37s — an honest runner-variance outlier; the trend holds on 6 of 7 jobs). Before-band: run `46371595829` (all-cold, the 778-byte no-op era). The morning report carries the table. |
| 4b | DOCS-04 (test binaries silently skip) | the selftest tree-side enumeration per the E4 precedent | **LANDED** — PR #98 MERGED 10:00:41Z on 20/20 (`857befa`; seat-executed: the cargo-free ls-glob enumeration diffed against the groups' union BOTH ways, 79=79, the omission + phantom controls negative-tested; the inventory-guard comment corrected) |
| 5 | SHELL-01 (soak-flag strictness, E11 residual) | the shared `value_after` helper in both parsers + the two witness argvs; rides ratified E11 (no delegation needed) | QUEUED (order 5) |
| 6 | PERSIST-02 (restage re-reads per identity) | NARROW ONLY: the revision-grouping fix mirroring the landed recovery path, equivalence-pinned; the broader redesign stays PARKED per P5 §4 | QUEUED (order 6) |
| 7a | DOCS-03 (stale CI-pin snapshot) | refresh to the CURRENT per-crate main/heavy/renderer-release actuals at the fix's tree | QUEUED (order 7; compose with that era's pins) |
| 7b | DOCS-02 (README non-CI commands) | update to the three per-crate shard commands | QUEUED (order 7; batch with DOCS-03) |

P3 (33) and P4 (64) rows follow the P2s per the audit's own order; worked
under the same protocol; genuine design choices get decision docs with
OWNER-RATIFICATION markers — never silent, never blocking.

## Lane log (append per dispatch/landing)

- **07:21Z** — lanes dispatched from main @ `d578750`: `ee/m2c-interactive-edit`
  (M2 stage C — the overnight queue's item 3 continuation, not an audit lane) and
  **`ee/na1-durable-input-bounds`** (order 1: PERSIST-01 + SLICE-01, session
  `ses_dd4ac3d6affea1POwIzJ7eejow`, brief `na1-brief-staged.md` in the campaign
  logs). The register's reconciliation pass (above) recorded at `30aa7c3`.
- **07:35Z** — **DOCS-01 IN FLIGHT via PR #92** (seat-executed — workflow files are
  seat ownership): the phantom `workspaces: "engine -> target"` deleted in both
  affected jobs, the run-log confirmation and before-band recorded in the PR body +
  WORKLOG-SOL; count-gate selftest green at the changed tree; merge on 20/20 green
  under the seat's watcher. The renderer P2s (RENDER-01/02) remain queued behind the
  s31 lane (renderer files serialize).
- **07:38:54Z** — **DOCS-01 LANDED**: PR #92 merged on 20/20 green (`bb89a5a`). The
  wall-clock after-numbers are owed from subsequent main runs (the morning report's
  comparison; the fix's own PR run was cold as before — the SECOND run restores
  warm).
- **07:51Z** — **lane na2 dispatched** (order 3: CORE-01 + CORE-02, the exact-
  arithmetic edges; `ee/na2-exact-arithmetic-edges` @ `d578750`) into the slot freed
  by the s31 lane's return (§3.1 verified + landing via PR #93 — not an audit item;
  the renderer serialization it held clears on its merge, when RENDER-01/02
  dispatch). Lanes now: m2c (M2 stage C) + na1 (order 1) + na2 (order 3).

- **09:18–09:46Z** — **orders 1–3 LANDED**: PR #95 (na1, `1db6609`), PR #96 (na3,
  `f0ef3de`), PR #97 (na2, `184c321`) — every one 20/20 green, seat-verified
  (teeth at the exact audit defect shapes; every shard count composed-MEASURED on
  each freshness-merged tree, never arithmetic). The current pin state at `184c321`:
  tests-shard sum **1962/2/48** (core 694 / persist 890 / renderer 378), heavy
  **894/68/91** (g1 541 / g2 104 / g3 249), renderer-release **378/0/9** — the
  DOCS-03 refresh will compose on these (or the era's final actuals if na4/na5
  add counts). Lanes na4 (SHELL-01) + na5 (PERSIST-02 narrow) DISPATCHED 09:33Z.

- **09:48Z** — **DOCS-04 IN FLIGHT via PR #98** (seat-executed — workflow + selftest
  are seat ownership, the DOCS-01 precedent): the tree-side enumeration both ways
  with negative controls; all selftest cases green at the changed tree.

## P2 PHASE COMPLETE (2026-11-30 10:45Z)

**ALL TWELVE P2s LANDED** through PRs #92, #95, #96, #97, #98, #99, #100 (plus
the campaign-era overlap reviews) — every one 20/20 green, every one
seat-verified against the tree (teeth at the exact defect shapes; every shard
count composed-MEASURED on each freshness-merged tree, never arithmetic). The
pre-ratifications were exercised as recorded and are ALL listed for the owner's
morning confirm-or-overrule (the WORKLOG overnight section + the campaign
STATE.md carry the full list). The residuals discovered tonight and recorded
(NOT fixed — each beyond its pre-ratified scope, each a candidate followup):
the `build_anchor` npc arm (na1's flag), the `--app` flag-shaped-value residual
(na4's flag, verified seat-side), the instance-specific store-create bytes
(m2c's flag, ~651 bytes at ~8101). Three load-flaky main/PR-run failures
tonight (t09 spine slope, the macOS audio bed-voice, the Windows
exclusion-tests parent-epoch linkage — the last's rerun verdict pending), each
same-tree-green-elsewhere and rerun-green or rerun-dispatched; a recurrence
makes any of them a new audit item.

**The next runway: the P3 wave (33 findings), severity order per the audit's
own sections, the same protocol; then the P4s; the IDEA-BOARD §3.2+ entries
follow the engagement per the overnight directive's queue order.**

## P3 WAVE (opened 2026-11-30 ~10:53Z, epoch-17 seat, board @ main 9cece6d)

The wave follows the audit's own implementation order (the ordering the P2
phase followed): orders 2-3 first (the animation typed-refusal residual +
the exact-arithmetic input edges), then order 6 (the cost residuals), then
orders 4/7 (CI truth + docs truthfulness), then the untabled robustness rows
in the audit's section order. Genuine design choices get decision docs with
OWNER-RATIFICATION markers — never silent, never blocking. **DOCS-09 (the
CI concurrency group) is audit-marked owner-confirm-first: recorded on the
owner decision list, NOT landed unconfirmed.**

### P3 state

| Lane | Findings | State |
|---|---|---|
| na6 | CORE-06 + CORE-04 + CORE-07 + RENDER-06 (orders 2/3, input-edge guards) | DISPATCHED ~10:53Z (`ee/na6-input-edge-guards` @ `9cece6d`, brief `na6-brief-staged.md`) |
| na7 | PERSIST-03 + PERSIST-04 + PERSIST-05 (order 6, maintenance-walk I/O) | DISPATCHED ~10:53Z (`ee/na7-reclaim-composite-cost` @ `9cece6d`, brief `na7-brief-staged.md`) |
| na8 | SLICE-02 + SLICE-03 + SLICE-04 (orders 3/6, anchor coverage + slice edges) | DISPATCHED ~10:53Z (`ee/na8-anchor-coverage-cost` @ `9cece6d`, brief `na8-brief-staged.md`) |

Remaining P3s (wave 2+, severity order): PERSIST-06/07 (the rotation batch),
PERSIST-08/09, SLICE-05/06, CORE-03/05, RENDER-03/04/05/07/08/09,
SHELL-02/03/04, DOCS-05/06/07/08/10 (+ DOCS-09 owner-confirm-first).
File-overlap notes for wave 2: SLICE-05/06 own encounter_demo/corner_demo
(na8's SLICE-04 territory — serialize after na8); CORE-03 spine.rs +
CORE-05 asset.rs; RENDER-03/04 context.rs; SHELL-03 touches ~15 files across
crates (dispatch only when code lanes are quiet or scope around them).

### Lane log (P3 wave)

- **11:26–11:39Z** — **na6 LANDED (P3 wave's first landing)**: PR #101 merged on
  20/20 green (`08eb459`). Lane `ee/na6-input-edge-guards` @ `2801225` (witness
  `efc854b` RED 5/1 → fix → the seat's companion `494ef03`), seat-verified against
  the tree (teeth x2 at the exact defect shapes; measurements seat-run with the
  workflow's own awk — core 699/2/25, renderer 379/0/9, renderer-release 379/0/9,
  all three exact; Darwin 633→638 platform-uniform held on CI). Arms: CORE-06 the
  documented-contract arm (mesh admission is renderer-side — recorded follow-up
  material); CORE-04 sanitize-at-accumulation (defense in depth preserved); CORE-07
  the composed admission refusal + fail-closed `bounds_invalid`; RENDER-06 the
  zero-vector fallback extended to non-finite length. The WORKLOG morning-summary
  block refreshed in the same PR (the #92-era block replaced). **P3 scoreboard:
  4 of 33** (CORE-06, CORE-04, CORE-07, RENDER-06).
- **11:43–11:57Z** — **na8 LANDED**: PR #102 merged on 20/20 green (`048d38d`). Lane `ee/na8-anchor-coverage-cost` @ `badf82e` (witness/fix pairs; freshness-merged `f79ba97` through post-#101 main), seat-verified (teeth x3 incl. the span-sabotage oracle bite; g1 544/47/57 + g3 251/7/20 composed-MEASURED; heavy sum 899). Arms: SLICE-02 `awarded_through` (the aggregate span, identity-pinned by the W1 oracle GREEN through the swap); SLICE-03 the CHECKED arm (`InstallIncompatible`, the forged-coherent saturation hazard closed); SLICE-04 `checked_sub` → the refused shape. The prize recorded: `build_anchor` 116.6 ms → 38.5 µs (8×50k soak-scale). **P3 scoreboard: 7 of 33** (+ SLICE-02/03/04).

### P3 wave 2 (dispatched 12:20Z from main `048d38d`)

| Lane | Findings | State |
|---|---|---|
| na9 | PERSIST-06 + PERSIST-07 (the rotation batch) | DISPATCHED (`ee/na9-rotation-batch` @ `048d38d`, ses_dd3a8dc75ffewdbzpRn74iwauy) |
| na10 | SLICE-05 + SLICE-06 (the demo-battery residuals) | DISPATCHED (`ee/na10-demo-battery-residuals` @ `048d38d`, ses_dd3a8b8f5ffebLrDWRSDSNkNvh) |
| na11 | CORE-03 + CORE-05 (the per-frame cost residuals) | DISPATCHED (`ee/na11-perframe-cost` @ `048d38d`, ses_dd3a8a218ffe04IHfLWzTaTGEK) |

Wave-3 runway: PERSIST-08/09 (AFTER na9 — the journal.rs seam), RENDER-03/04
(the context.rs typed-refusal pair), RENDER-05/08 (the manifest + SAFETY
comments), SHELL-02/04; then RENDER-07 (M) + RENDER-09 (the SAFETY pass) +
SHELL-03 (the ~15-file citation pass — quiet-lanes only) + the docs batch
(DOCS-05/06/07/08/10); DOCS-09 stays owner-confirm-first.
- **12:12–12:14Z** — **na7 LANDED (the P3 wave's third landing)**: PR #103 merged on
  20/20 green (`4f25dd7`). Lane `ee/na7-reclaim-composite-cost` @ `1229258` (RED
  `eb55bb7` → fix) + the seat's PERSIST-03 amendment `78c10c1`, freshness-merged
  through post-#102 main; seat-verified (teeth x2 + the comparator teeth; persist
  895/0/14 composed-MEASURED; the read-count witness 38→18, the alloc census
  12,194,137→0/2,640, PERSIST-03 77×). **OWNER-RATIFICATION ITEM (the witness-form
  waiver, PERSIST-03)**: the lane's brief required a RED cost witness; a pure
  function has no honest countable observable (the lane's STOP was correct — no
  seam exists without restructuring production for the test). The seat landed the
  fix under AGENTS.md priority 5's own bar instead: the identity differential
  (test-side verbatim linear reference — which caught its own corpus bug: the
  index must be hash-sorted, the decode invariant) + the recorded wall-clock
  (135.076 ms → 1.753 ms at 4096×4096). Confirm-or-overrule at the morning
  review. Also in this PR: the #102 stray-log cleanup (the seat's `git add -A`
  had caught the workflow's tee outputs — removed + .gitignore coverage).
  **P3 scoreboard: 10 of 33.**
- **12:53–13:06Z** — **na11 LANDED (the P3 wave's fourth landing)**: PR #104 merged on
  20/20 green (`deeacc6`). Lane `ee/na11-perframe-cost` @ `dc0de33` (witness `3c92b2f`
  → fix `dd46b51` → the post-#103 freshness merge), seat-verified (scan-revert teeth;
  core 703/2/25 composed-MEASURED; CORE-03 102.9 µs→189 ns/query flat at 10k; CORE-05
  the crowd tick (192,135,168)→(0,0)). The `spine_allocations` cold-pin repin
  (18,6880)→(19,7072) is a measured actual with the rationale in the pin file (the
  first-park root node; warm unchanged — the standing property holds). **P3
  scoreboard: 12 of 33.**

### SLICE-05 — the event-log bound + the folded fingerprint length (OWNER-RATIFICATION, filed from the na10 lane report verbatim)

> The audit's primary arm (cap + drop counter folded into the fingerprint) is
> implemented at `f0b3d68` with one design decision the owner should ratify: the
> counter folds INTO the fingerprinted length (`write_usize(events.len() +
> dropped_events)` in `encounter_fingerprint_hex`), not as a separate digest field.
> The fold is byte-identity-preserving whenever the cap never bites (all four
> pinned D5 scenario digests UNMOVED at the fix — measured green at their original
> literals, pinned permanently by the legacy-oracle battery); it is
> information-complete (the digest stream writes exactly `events.len()` event pairs
> after the length, so the drop count stays recoverable; a capped round can never
> collide with the round that merely emitted the retained window). The alternative
> arm (a separate `write_u64` field) was rejected: it moves every pinned digest
> though no valid input drops. The capacity is 128 (`EVENT_LOG_CAPACITY`): the
> measured corpus maximum of a complete scripted round is 61 events; 128 is the
> next power of two — every deterministic scenario's full evidence survives with
> ~2× headroom, and a future scenario that trips the cap moves the pinned digests
> LOUDLY (the D5 pins are the cap's tripwire). 32 would truncate the wave
> scenario's pinned evidence; ≥4096 would tailor a production bound to a test
> fixture. The one corpus battery above the capacity (stalled-consumer, ~4,098
> presentation-stress emissions) reads no event content and composes green. If the
> owner prefers the separate-field digest shape (accepting the four-pin repin) or a
> different capacity, the change is one write + four literals + the companion.
- **13:15–13:25Z** — **na10 LANDED (the P3 wave's fifth landing)**: PR #105 merged on
  20/20 green (`ae3a5cb`). Lane `ee/na10-demo-battery-residuals` @ `f0b3d68` (witness
  `b2004a1` RED → fixes `41b8fd9`/`bbfd3c6` → the post-#103 + post-#104 freshness
  merges), seat-verified (cap-neutralized teeth x2; g3 253/7/20 composed-MEASURED; NO
  fingerprint repin — the fold is the identity when the cap never bites, all four D5
  digests at their original literals, the legacy-oracle battery pins it). **P3
  scoreboard: 14 of 33.**
- **13:35–13:44Z** — **na9 LANDED — P3 WAVE 2 COMPLETE**: PR #106 merged on 20/20
  green (`3cbcde6`). Lane `ee/na9-rotation-batch` @ `cac4385` (witness `cda8d5f` RED
  x2 → fix `66dce5e` → the post-#103 + post-#105 freshness merges), seat-verified
  (batched-skip-revert teeth; persist 905/0/14 composed-MEASURED at both merges; the
  crash matrix's three kill/resume twins; the byte-identity differential — no format
  change). The prize: the 4096-tx rotation **18.05 s → 0.996 s on the real disk
  (18.1×)**. **P3 WAVE 2 COMPLETE: 16 of 33** (na6 4 + na8 3 + na7 3 + na11 2 +
  na10 2 + na9 2, PRs #101/#102/#103/#104/#105/#106 — every one 20/20 green,
  seat-verified w/ teeth, composed-MEASURED pins). The wave-3 runway is recorded
  above.

### P3 wave 3 (dispatched by orchestrator-review-18 ~13:55Z from main `3cbcde6`; landed by orchestrator-review-19)

| Lane | Findings | State |
|---|---|---|
| na12 | PERSIST-08 + PERSIST-09 (the persist API residuals) | LANDED (PR #107, `298cdd6`) |
| na13 | RENDER-03 + RENDER-04 + RENDER-05 + RENDER-08 (the renderer truth pass) | LANDED (PR #108, `3d87840`, 20/20) |
| na14 | SHELL-02 + SHELL-04 (the shell edge pair) | LANDED (PR #109, `c51bc04`, 20/20) |
| na16 | RENDER-09 (the src/vulkan SAFETY pass, comments-only) | LANDED (PR #110, `d419a65`, 20/20) |
| na15 | RENDER-07 + DOCS-05/06/07/08/10 (the reuse digest + the docs batch) | LANDED (PR #111, `0ef3403`, 20/20) |
| na17 | SHELL-03 (the citation-recoverability pass, comments-only) | LANDED (PR #112, `3f76940`, 20/20) |

- **14:40–15:10Z (orchestrator-review-19, the watchdog relief after the epoch-18 seat
  went silent post-dispatch)** — **na12 LANDED (the P3 wave's seventh landing — wave 3
  opens)**: PR #107 merged on 20/20 green (`298cdd6`). Lane
  `ee/na12-persist-api-residuals` @ `3ed8bc5` (witness `0558dda` RED → fixes
  `4b3cf63`/`3ed8bc5`; base `3cbcde6`, origin/main unmoved — no freshness merge),
  seat-verified (fix-reverted teeth — the poison witness RED at the same
  `worker_stats.rs:393` shape; persist **906/0/14** MEASURED, the workflow's own awk;
  local-only 813/662, both gated literals HOLD; the PERSIST-08 no-production-caller
  claim grep-verified). **PERSIST-09**: the stats lock recovers poison via
  `into_inner` — diagnostics never amplifies a reader's failure into the worker's
  recording path. **PERSIST-08 arm (b)** (the AGENTS.md lightweight-source lean — the
  map buys K×M-entry residency + admission-site writes for a caller that does not
  exist today): `#[doc(hidden)]` + the measured O(committed × envelopes) cost note
  (~46 µs median for ONE query at 256 committed × 16 envelopes, ~139× the indexed
  lookup — the A/B recorded in the lane report) naming the indexed `TransactionId`
  family + the earning rule for a future map. **P3 scoreboard: 18 of 33 (recounted).**
- **15:10–15:23Z** — **na13 LANDED (the P3 wave's eighth landing)**: PR #108 merged on
  20/20 green (`3d87840`). Lane `ee/na13-renderer-truth` @ `99dc5c7` (witnesses
  `e122bc3`/`bbe4fc6` RED → fixes `79f3cf0`/`e43db92`/`e50365a`/`99dc5c7` → the
  post-#107 freshness merge `0c8c0c3`), seat-verified (teeth x2: the refusal
  neutralized to the pre-fix unchecked D16 → the matrix battery RED; the
  DeviceSelection Display flattened to the NoDevice masquerade → the witness RED;
  renderer **382/0/9** composed-MEASURED on BOTH the tests-shard and
  renderer-release legs — the prediction exact through the merge). **The landed
  fixes**: RENDER-03 the none-supported depth refusal typed
  (`RendererError::NoDepthFormat`, healthy path byte-identical); RENDER-04 selection
  fail-closed — a failed query surfaces as `RendererError::DeviceSelection { step,
  error }`, never masquerading as no-qualifying-device; RENDER-05 the indirect
  manifest tells the 48-byte/three-kinds truth; RENDER-08 the scoped owners' SAFETY
  comments name the invariant + the destruction-order guarantor (nonce skipped w/
  rationale). **P3 scoreboard: 22 of 33 (recounted).**
- **15:23–15:40Z** — **na14 LANDED — P3 WAVE 3 COMPLETE**: PR #109 merged on 20/20
  green (`c51bc04`). Lane `ee/na14-shell-edge` @ `0c62467` (witnesses
  `d5416ab`/`0f23c76` RED → fixes `0a8bbc4`/`0c62467` → the post-#107 + post-#108
  freshness merge `5584ad2`), seat-verified (teeth x2: the init reverted to
  `Callback` → the witness RED; the seam consult inverted to swallow the rejection →
  the witness RED "returned Ok"; core **705/2/25** composed-MEASURED — Darwin 642
  UNMOVED per bc10, the +2 riding the macos-arm64 shell-lib step whose stale
  SDL-free comment the companion corrects). **The landed fixes**: SHELL-02 a
  rejected dummy-driver hint fails `Platform::init` typed naming key+value (the
  CI-evidence foundation's dummy path can no longer silently collect real-driver
  evidence; fail-closed, NOT debug_assert — no SDL-rejects-but-honors behavior
  exists); SHELL-04 a quit requested before the loop answers `Requested`/frames 0.
  **P3 WAVE 3 COMPLETE: 24 of 33 (recounted)** (waves 1-3: PRs #101-#109, every one 20/20 green,
  seat-verified w/ teeth, composed-MEASURED pins). Wave 4 dispatched 15:24Z and
  running: na15 (RENDER-07 + the DOCS-05/06/07/08/10 batch) + na16 (RENDER-09);
  na17 (SHELL-03) staged for the quiet-lane window.
- **17:28Z** — **na16 LANDED**: PR #110 merged on 20/20 green (`d419a65`). Lane
  `ee/na16-vulkan-safety` @ `16e266f` (five SAFETY-comment batches,
  161/335 → **335/335** coverage — the audit's 327 count had drifted; the
  post-#109 freshness merge `cd0f1ec`; the seat corrective `0694a51` — the
  destruction-order manifest reordered to the code's actual teardown sequence,
  a false attribution na16's own new frame.rs destroy citation surfaced; landing
  records `16e266f`). Seat-verified by epoch-20 AND independently re-verified by
  the epoch-21 relief before merge: the whole-branch non-comment diff census =
  EXACTLY the two disclosed indentation-only line pairs (zero behavior); gates
  fmt/clippy/check 0; BOTH legs **382/0/9 + 382/9 pins UNCHANGED** (workflow
  cmd+awk, seat-run); fingerprint x2 byte-identical — **NO pin companion**: no
  count, no fingerprint, no literal moved. Comments-only landing (AGENTS law 7,
  doc truth). **P3 scoreboard: 25 of 33 (RECOUNTED by the epoch-21 relief — the
  wave-3/4 rows counted +1 per PR instead of per finding: na12 PERSIST-08/09
  +2 → 18, na13 RENDER-03/04/05/08 +4 → 22, na14 SHELL-02/04 +2 → 24, na16
  RENDER-09 +1 → 25; the wave-2 row's own per-finding sum of 16 confirms the
  basis; the numbers above are corrected in place, this note is the
  provenance).** Wave 4 continues: na15 (RENDER-07 +
  the DOCS batch) seat-verified green (387/0/9 + 387/9, fingerprint
  byte-identical, teeth x2 by epoch-20) through the post-#110 freshness merge,
  PR next; na17 (SHELL-03) dispatching into the quiet window.
- **17:36–17:52Z** — **na15 LANDED**: PR #111 merged on 20/20 green (`0ef3403`;
  the PR's own run `46475070165` success 11m19s). Lane `ee/na15-reuse-digest`
  @ `b067f88` (RED witness `44936f1` — the per-reuse-frame digest cost census,
  MEASURED RED at base `3d87840`: frame-1 instance digest work 9216 B vs the
  3072 B bound → fix `453ea18` (submission.rs only, +811/-35) → the docs batch
  `be7250a` → freshness merges `72c70e2` (post-#109) + `8b1c791` (post-#110) →
  companion `b067f88`), seat-verified (teeth x2 by epoch-20: the cohort gating
  + the cadence neutralized → the cost-census + missed-bump witnesses RED,
  restored clean; fmt/clippy/check 0) and re-measured by the epoch-21 relief
  at BOTH trees: renderer shard **387/0/9** + renderer-release **387/9** (the
  workflow's own cmd+awk, exit 0) — prediction exact; fingerprint
  byte-identical (engine=6504123a47cab66f, state=937bd3b6f56f07e0; raw logs
  `logs/na15-*-8b1c791.log`). **The landed fixes**: RENDER-07 the missed-bump
  detector digests its fixed packing-order prefix cohort (32 instances /
  4 pose blocks, ~3 KB) every reuse frame + the full population every 64th
  (the admission-tick cadence in PopulationGenerations — deterministic, no
  wall-clock; fail-safe unchanged: divergence always re-admits, never a stale
  skip; populations at-or-under the cohort keep exact pre-fix semantics);
  DOCS-05/06/07/08/10 the docs batch (ENTRY_DOCS inventory, push-filter
  truth, closure-gate runbook, AUTHORITATIVE STATUS block, the selftest's
  local-only census case); DOCS-09 NOT touched (owner-confirm-first).
  **Pin companion**: renderer 382→387 BOTH legs + selftest aggregate
  1993→1998 (all cases green) + the README pin block refreshed. **TWO
  OWNER-RATIFICATION items filed (the owner decision list)**: (1) DOCS-05's
  ENTRY_DOCS inventory edit — EDITOR-ROADMAP.md + ENGINE-REVIEW-2026-11-29.md
  join the docs gate's checked set; (2) DOCS-06's future-side-branch push-CI
  rule — either the push filter gains named branches per campaign or the rule
  stays PR-only (today such a push silently bypasses CI). **P3 scoreboard:
  31 of 33** (the recount above); remaining SHELL-03 (na17 returned verified,
  PR next) + DOCS-09 (owner-gated).
- **18:12Z** — **na17 LANDED — P3 WAVE 4 COMPLETE**: PR #112 merged on 20/20
  green (`3f76940`; one flaked leg rerun-green — the audio
  allocation-under-contention test on a busy ubuntu runner, prior-green on
  identical content, the s6race flake pattern, watch list). Lane
  `ee/na17-citation-pass` @ `667382a` (the pass `7004738` + the post-#111
  freshness merge `1b1d766` + landing records `667382a`), seat-verified
  against the tree by the epoch-21 relief: **comment-only proof** (the
  whole 58-file diff's non-comment lines = ZERO, the relief's own `-U0`
  filter); **the census: 76 dangling citation sites / 58 files BEFORE → 0
  dangling comment sites AFTER** (the audit's ~15-file list a measured
  undercount) — 69× `(swept 2026-11-28; recoverable at ba46501)` + 5×
  `(swept 2026-11-29; recoverable at 8760724)` for the later reconciliation
  docs, every cited path `git cat-file`-verified (lane + seat spot-re-checks);
  gates fmt/clippy ×5 crates/check 0 (lane + relief re-run at the merged
  tip); **core shard 705/2/25 UNCHANGED** (workflow cmd+awk at the lane tip
  AND the merged tip) — NO pin companion. **Named remainder (owner-visible)**:
  `benchmark.rs:798/1119` — citations inside println! string literals
  (runtime output, out of the comment-only bar; both docs verified at
  `ba46501`) — a micro-lane or owner call; the 8 DECISION-A06 name-form
  sites excluded (recoverability already carried by the live AGENTS.md
  historical-artifact note). **P3 WAVE 4 COMPLETE: 32 of 33 — the P3
  engagement closes at its owner-gated ceiling** (DOCS-09, owner-confirm-first
  by directive, never lands unconfirmed). The P4 wave (64 findings, batch by
  crate) is OPEN: na18 (engine-persist PERSIST-10..15,17) dispatched 18:00Z;
  PERSIST-16 scoped to its own incremental lane (the audit's
  never-churn-green-pins constraint).

- **18:19Z** — **P4 WAVE at cap 3** (the epoch-22 seat): na19 (engine-core +
  engine-animation, CORE-08..13) and na20 (engine-renderer, RENDER-10..19)
  dispatched from main @ `3f76940` (worktrees na19/na20, branches
  ee/na19-core-p4 / ee/na20-renderer-p4; briefs staged at
  na19-brief-staged.md / na20-brief-staged.md in the campaign logs, both
  AGENTS.md-first). The slice batch (SLICE-07..18) is HELD until na18 lands
  (its PERSIST-10 ripple touches engine-slice test files — one writer per
  file). Lane PRs to serialize by pin overlap: core shard / renderer shard
  (both legs) / persist shard + the selftest aggregate. Board verified
  through `3f76940`: the post-#112 main run 46481716673 all 21 jobs green
  (both flake-watch legs clean, rerun-green held).

- **19:22Z** — **na20 LANDED (PR #113, 20/20, main `34aa379`)**: RENDER-10..19,
  all ten. Seat-verified: 10-file diff read; teeth ×2 (RENDER-13 latch +
  RENDER-10 census neutralized → RED, restored); gates 0; MEASURED 394/0/9
  debug + 394/9 release (lib 307→314, +7 witnesses). D-G8-2 boundary held
  (adopt_drained per-carve + proof-carrying; the four expects propagate
  typed). RENDER-14: 3 vestigial allows deleted, 2 keeps documented.
  Companion: shard+release 387→394, aggregate 1998→2005. Owner-rig rows:
  RENDER-10/11/12/13/16/18 device legs. Report
  reports/na20-9e025d3.md.
- **19:30Z** — **na19 LANDED (PR #114, 20/20, main `74467b2`)**: CORE-08..13,
  all six. Seat-verified: teeth ×2 (CORE-09 cell_grid sort/dedup → both
  canonical-order batteries RED; CORE-11 Pose refusal → RED at the old
  panic); gates 0; MEASURED core 708/2/25 (anim lib 45→48, +3); byte-frozen
  ripple batteries 22/7+1i/33 green. CORE-09: the shared private cell_grid
  module (bit-identity at 3 levels). CORE-11: PoseLengthMismatch typed
  refusals (fail-closed arm taken, resize arm refused as fail-open — priced
  on the enum). CORE-12: posed_box_bounds → Option (debug_assert arm
  refused: release panic). CORE-13: NpcStepOutcome rename (zero consumers
  by census; deletion flagged as a separate owner decision). Companion:
  core 705→708 / Darwin 642→645, aggregate 2005→2008 + the selftest Darwin
  mirror in step. Report reports/na19-c1618af.md.

- **19:55Z** — **na18 LANDED (PR #115, 20/20, main `35a296a`)**: PERSIST-10..15,17
  (PERSIST-16 scoped to its own incremental lane). Seat-verified: hunks read
  (mem::take + intact-restore on every error path; the drain-on-success; the
  two disclosed medium.rs deviations sound); the two adapted tests confirmed
  NOT weakenings; teeth ×2 (PERSIST-11 Io masquerade, PERSIST-17 re-lock);
  MEASURED persist 913/0/14 + local-only 820/667/12/153 at tip AND the
  post-#114 merge; E10 composition + fingerprint parity green; five touched
  heavy binaries 32/15/35/34/18; fingerprint pins byte-identical. Companion:
  persist 906→913 / Darwin 903→910 / Windows 853→860, local-only excluded
  151→153/150→152, aggregate 2008→2015 + selftest mirrors in step. FLAGS for
  the owner: PERSIST-14's remaining classification copy (live-handle
  semantics); PERSIST-12's totality third arm (disclosed rationale);
  PERSIST-17's mechanical follow-up set (wrapper media, out-of-set cores,
  read_record twin). Report reports/na18-a011b69.md.

- **20:12Z** — **na21 LANDED (PR #116, 20/20, main post-#116)**: the benchmark.rs
  println-citation remainder (na17's named item) — the two runtime-output
  citations gain the swept-2026-11-28/recoverable-at-ba46501 form.
  Count-neutral by construction; seat-run micro-lane. P4 scoreboard:
  25 of 64 (na20 10 + na19 6 + na18 7 + na21 1 + SHELL-23 pending in na22).
  In flight: na22 (slice SLICE-07..18 + SHELL-23), na23 (shell + build/CI
  surface + the DOCS-11..18 riders). PERSIST-16 held for its own incremental
  lane after na22 (SLICE-14 owns tests/common).

- **20:48Z** — **na22 LANDED (PR #117, 20/20, main `843a0a9`)**: SLICE-07..18 +
  SHELL-23, all 13 — the P4 wave 1 complete. Seat-verified: diff read COMPLETE
  (17 files, all engine-slice; the SLICE-14 hoist path-string-identical per
  site, audit_f07's file-path temp_db deliberately not hoisted); teeth ×3
  seat-executed (SLICE-08's f64 form restored → the measured k=251,662,741
  1ns divergence RED; SLICE-10's guards dropped → the NaN fraction RED;
  SLICE-12's assert dropped → the should_panic RED; restored 3× GREEN, diff
  empty); gates fmt/clippy/check 0 at the merged tip; MEASURED heavy g1
  552/47/57 + g2 104/14/14 + g3 253/7/20 (sum 909) at `08b5a03`, the
  workflow's own awk, zero failures — prediction exact (+8 lib witnesses).
  Dispositions: SLICE-07/13 behavior-identical allocation removals (the
  pinned batteries are the differential); SLICE-08 integer-nanos drop
  accounting (exhaustive ≤2^21 equivalence MEASURED, first divergence
  k=251,662,741); SLICE-11 the DOCUMENT arm (the bound trade priced in
  world.rs — the ring arm would move the pinned cli_corpus state literal
  without bounding the REPL); SLICE-18 counted refusal + the reachability
  proof (teeth-impossible, recorded honestly); SLICE-15/17 dead-code and
  bare-unwrap cleanups (PERSIST-12 precedent); SHELL-23 the lib.rs doc truth.
  Companion `f8f56c4`: heavy g1 544→552 + sum 901→909 + the selftest mirrors
  in step (incl. the doctored-sum negative control); the README pin block
  refreshed to the landing state (it had lagged at the na15 era through the
  na18-21 companions — core 708 / persist 913 / renderer 394 / aggregate
  2015 / release 394/9 / local-only 153/152 restated). P4 scoreboard: **38 of
  64**. In flight: na23-r2 (SHELL-05..14, 24..27 + build/CI + the
  DOCS-11..18 riders; SHELL-05 found SUPERSEDED at the merged tip). Next:
  PERSIST-16 (its own incremental lane — tests/common freed by na22's
  landing). Report reports/na22-08b5a03.md; raw logs
  logs/na22-seat-g*-08b5a03.log.

- **21:33Z** — **na23 LANDED (PR #118, 20/20, main `fbcd1f8`)**: the shell + build/CI
  P4 batch, 27 findings — SHELL-06..12, 24..27 actioned + the build items
  SHELL-13/15/16/17/19/20 + DOCS-11..18, with **SHELL-05 SUPERSEDED** (bare
  `--app` → the AppHub window since `97d8f5e`, pre-base — recorded with
  commit evidence, no action). The r2 REDISPATCH lane (the original session
  died silently at birth; deleted 404-verified, nothing to recover).
  Seat-verified: diff read COMPLETE (28 files; no pin literal touched; the
  one modified corpus test STRENGTHENED; Cargo.lock untouched by the
  SHELL-16 resolver 2→3 bump — proven resolution-identical, `cargo tree`
  zero diff); teeth ×2 seat-executed (the SHELL-07 refusal neutralized →
  the witness RED at the silent Ok; the SHELL-12 HELP row re-split → the
  corpus RED on the dangling-pipe assertion; restored 2× GREEN, diff
  empty); gates fmt 0 / clippy --workspace 0 / check 0 / selftest 82
  cases / docs gate green; MEASURED core 711/2/25 (engine-shell lib
  38→40 + input_dispatch 17→18; Darwin 645 UNMOVED — engine-shell is
  excluded on macOS) + heavy g1 556/47/57 (lib +2 SHELL-10a pins, bins +2
  SHELL-27 pair) + g2 104/14/14 + g3 254/7/20 (cli_corpus 23→24,
  SHELL-10b) at `e4e3389`, the workflow's awk, zero failures —
  predictions exact. SHELL-17: the MEASURED MSRV `rust-version = "1.91"`
  (probes 1.85-1.90 RED / 1.91-1.93 GREEN, inherited by all six crates).
  SHELL-15: the animation lints-parity line + the clippy-headless CI
  step (check count UNCHANGED at 20 — step surface only). DOCS-16: the
  OS-independent gates conditioned to Linux (fmt 3×→2× per run).
  Companion `851e884`: core 708→711 / aggregate 2015→2018 / g1 552→556 /
  g3 253→254 / sum 909→914 + the selftest mirrors + the README pin block
  + the **P4 SCOREBOARD RECOUNT** (per-finding from the audit's tables:
  the roster is 64 = persist 8 + slice 12 + core 6 + renderer 10 +
  shell/build 20 + docs 8; closed through #117 = 36 — the prior chain's
  "38" carried +2: the na21 SHELL-03 remainder is P3 material and the
  wave-2 opening arithmetic pre-counted one; **63 of 64** through this
  PR). FLAGS for the owner: SHELL-10's map-to-Fifo arm (a renderer
  acceptance-map change both enums must take together per DECISION-E10
  D-6 — the lane pinned the current historical pair as the documented
  choice instead); the `[workspace.lints.clippy]` baseline measured
  green but DEFERRED (its last ripple site was na22's active
  tests/common/mod.rs — landable as a one-comment sweep after na24; the
  five-site inventory is in the workspace Cargo.toml note). Report
  reports/na23-e4e3389.md; raw logs logs/na23-seat-*-e4e3389.log.

- **23:56Z** — **na24 LANDED (PR #119, 20/20 after two root-caused incident
  correctives, main `3509d95`) — THE P4 ROSTER COMPLETE: 64 of 64**:
  PERSIST-16, the temp-path harness migration — lane `ee/na24-persist16`
  from `843a0a9`, one commit `491e22a` (33 files: tests/common/mod.rs + 32
  test binaries, +126/−317; `temp_path` non-creating form with `temp_root`
  delegating — one stamp, two forms; prefixes composed at call sites; the
  counter statics deleted; npc_memory_lane's provably-dead pre-clean
  dropped; FORCED_SCRATCH_NAME untouched) → freshness `c7d05eb` (post-#118,
  clean, both lanes' content verified in the overlap files) → landing
  records `fd3eca1` → **two incident correctives**: `b27cb48` (run
  46524009949, persist shard: the PERSIST-11 racing-seam seam was
  PROCESS-GLOBAL — the witness's arm sabotaged any PARALLEL cutover test's
  write_tombstone; the seam is now THREAD-LOCAL + the isolation witness
  `the_racing_seal_seam_stays_on_the_arming_thread`; teeth: the
  transitional global-form witness RED at the exact incident shape, the
  fix GREEN ×3; companion: persist 913→914 / Darwin 910→911 / Windows
  860→861, local-only excluded 153→154 / 152→153, aggregate 2018→2019 —
  MEASURED 914/0/14 + 821/667/154 at `b27cb48`) and `62882b6` (run
  46533783158, heavy g1: 56≠57 result lines with passed/ignored green —
  two CHILD-PROCESS result summaries merged onto one physical line, byte
  evidence in the run log; ALL 8 result-line gates hardened to OCCURRENCE
  counting `grep -o | wc -l`, merge-robust like the awk; the selftest's
  parse_counts mirrors + Case 5 pins the merged-line shape, old parse RED
  at 1 / new GREEN at 2; NO pin moves). Seat verification: diff read at
  both trees; count-neutral MEASURED at `491e22a` (552/104/253 vs the
  #117 base) AND at `c7d05eb` (556/104/254 — exactly the #118 pins); gates
  fmt/clippy/check 0 at both; no honest red (PERSIST-12 — the batteries
  are the differential). **THE ENGAGEMENT'S FINDING WORK IS COMPLETE:
  P2 12/12, P3 32/33 (DOCS-09 owner-approved this evening — dispatched),
  P4 64/64.** Report reports/na24-491e22a.md; raw logs
  logs/na24-seat-*.log.

- **23:58Z** — **THE OWNER'S EVENING RATIFICATION PASS** (provenance:
  `OWNER-DIRECTIVE-2026-11-30-evening.md` in the campaign logs — the owner
  reviewed the evening owner-items report + the Category-A decision brief
  on the rig machine and ruled "I agree with all 8"; this row is the
  durable record of the rulings; RECORD ONLY, no code):
  **(a)** the twelve P2 pre-ratifications **CONFIRMED as executed**
  (PERSIST-01/02, SLICE-01, CORE-01/02, RENDER-01/02, DOCS-01/02/03/04,
  SHELL-01) — the landing records match the ledger; the delegated
  directions stand owner-ratified, including CORE-01's saturation arm
  (saturation preserves the geometric contract where Miss::Clear would
  discard legitimate excludable geometry) and PERSIST-02's narrow scope
  (the P5 §4 parked boundaries stay parked in full). **(b)** SHELL-10's
  documented-pair choice **CONFIRMED** (CLI lowercase / renderer
  PascalCase, pinned with teeth, the as_str print); the fifo→Fifo
  unification **REJECTED for now** — if ever wanted it folds into an
  M3-era presentation-options cleanup, never a standalone lane. **(c)**
  PERSIST-03's witness-form waiver **CONFIRMED** (rationale: a test seam
  that restructures production for the test is the tail wagging the dog;
  the substitute evidence — the verbatim linear-reference identity
  differential + the recorded 77× wall-clock — exceeds the requested
  form; precedent: briefs specify evidence GOALS, not evidence FORMS).
  **(d)** SLICE-05's fold **CONFIRMED** (the counter folds into the
  fingerprinted length; capacity 128 stands; the D5 pins are the
  tripwire). **(e)** the M2 design rulings: the gizmo KEEPS the
  anchor-derived ground-plane drag through M3 (a 3-axis gizmo earns
  itself only when vertical placement editing demands it, and it must
  remain presentation-layer over the same edit machine); close behavior
  DISCARDS unsaved edits (the confirm dialog is deferred to the
  valuable-data release gate, not MVP); the room's lit material composes
  on the ADMITTED LIT-TEXTURED LitVertex pipeline (RegionStatics stays
  the unlit/static specialist — no second lighting contract; the lit
  pipeline is the teeth-proven route with shadow/skinning composition
  and is where M5's imported glTF meshes ride, so the room integrated
  through it survives asset import unchanged). The m2c/s31 landing
  records + IDEA-BOARD §3.1's lit-material sentence carry the decided
  notes (the docs records commit).

- **00:52Z** — **na25 LANDED (PR #121, 20/20, main `0bb0780`) — DOCS-09 + the
  DOCS-16 remainder closed: P3 COMPLETE 33/33**: owner-approved by the evening
  directive §2/§3 (for DOCS-09 the directive IS the "owner confirm first" the
  finding required). Lane `ee/na25-docs09-concurrency` from `3509d95`:
  `f7a3188` (top-level concurrency — group `workflow-ref-event_name`,
  cancel-in-progress `event_name != workflow_dispatch`; the non-negotiable
  carve-out holds by construction on both clauses: a dispatch run's group is
  event-distinct from any push/PR run's, and cancel evaluates FALSE for
  dispatch so manual runs queue rather than cancel each other; the
  macos-arm64 `Format check` step dropped — step-surface only, job/check
  count unchanged at 20; selftest censuses + 3 embedded negative-control
  teeth, 84 → 89 ok) + the seat's records fold `d47f7f7` (WORKLOG-SOL +
  IDEA-BOARD deltas, byte-identical checkout from `cd7f05c` — the PR #120
  docs-only-block workaround; #120 closed with a pointer). Seat verification:
  gates selftest/docs-gate/fmt/YAML all 0; teeth x2 in-place (cancel made
  unconditional → the DOCS-09 census RED; an fmt step re-added to
  macos-arm64 → the fmt census RED; restored byte-identical, final selftest
  green); NO pin movement (no Rust changes, every pin census green before
  and after). DOCS-09 run-log evidence: the dispatch-carve-out clause
  collected live at the closure dispatch (run `46553139772`, workflow_dispatch,
  ran alongside the push run `46553074776` without cancellation); the
  superseded-push-cancels half had no natural window in the closing sequence
  (the #122 staleness block cost the overlap) — mechanism proven by
  construction + census teeth; the forced-pair collection plan stays on the
  owner's morning list. Report reports/na25-f7a3188.md.

- **01:24Z** — **na26 LANDED (PR #122, 20/20 on the freshness head, main
  `ae6c6bf`) — the owner-approved clippy baseline (evening directive §4)**:
  `[workspace.lints.clippy] undocumented_unsafe_blocks = "warn"` — a
  warn-level lint still fatal under the standing `-D warnings` gates; the
  five lints-inheriting crates under it; engine-renderer keeps its
  pre-existing crate-root regime (the Stage-2 containment, disclosed in the
  manifest note); the last ripple site engine-slice tests/common/mod.rs (12
  comment lines, zero behavior, the landed sibling shapes); the Cargo.toml
  deferred-baseline note truthed-up (the further-lints clause verbatim).
  Witness: workspace clippy RED at exit 101 naming exactly the 5 predicted
  sites (`mod.rs:72/79/83/100/109`) before the comments. Count-neutral
  MEASURED: the heavy g1 group, workflow-verbatim command + awk, 556/47/57
  EXACT — no pin companion. History: returned `0ed1af4`; the first merge
  attempt hit the staleness block after #121 landed → freshness `f79a0b5`
  (merge of `0bb0780` clean, zero Rust-file overlap, gates re-verified 0 at
  the merged tip) → 20/20 → merged. Seat verification: gates
  fmt/clippy-workspace/clippy-headless/check/selftest/docs-gate all 0 at
  both trees; teeth: the impl-header SAFETY comment removed in place →
  clippy RED 101 (`unsafe impl missing a safety comment`) → restored GREEN,
  tree byte-identical; g1 re-measured by the seat 556/47/57 EXACT. Report
  reports/na26-0ed1af4.md; raw logs logs/na26-*.log.

- **01:58Z** — **THE nov29audit ENGAGEMENT CLOSED: 109/109 at the owner
  ceiling (P2 12/12 · P3 33/33 · P4 64/64), final content SHA `ae6c6bf`**.
  Every finding landed through PRs 20/20-green, seat-verified with teeth +
  measured pins from actuals only. The evening directive (2026-11-30)
  fully executed: §§1-5 (the ratifications recorded; DOCS-09 + the DOCS-16
  remainder + the clippy baseline landed; the §5 not-authorized items
  untouched at the owner's door) + §6 closure accounting: the CLOSURE RUN
  `46553139772` (workflow_dispatch at `ae6c6bf`) — **ALL 20 CHECKS GREEN**
  = the campaign closure gate (the directive's "all five jobs" is the
  inherited phrasing; the operative bar = the full run green), completed
  01:34:25Z **while the #122 post-merge push run `46553074776` was still
  live on the same ref** (it finished 01:38:19Z, also 20/20 green) —
  simultaneously the DOCS-09 dispatch-carve-out run-log evidence: a manual
  dispatch run ran to completion UNCANCELLED alongside a live push run
  (the directive's non-negotiable clause, collected); the
  superseded-push-cancels half is proven by construction + the census
  teeth, with the forced-pair collection plan on the owner's morning list.
  PR #120 closed-as-folded with a pointer to #121 (the records are in main
  byte-identical). OWNER'S MORNING LIST (the seat's support-mode handoff):
  the t09 macos timing flake (2nd occurrence, rerun-green, candidate audit
  item — the battery's assertions are the measurement, never weakened);
  the DOCS-09 supersession force-pair (two trivial main pushes per the
  recorded plan, owner word); SHELL-10's rejected-for-now fifo
  unification; the §5 not-authorized items (M3 kickoff, PERSIST-17
  mechanical follow-ups, the combat-twin scratch arm, IDEA-BOARD §3.2+);
  the owner-rig device rows on this register. Post-closure: SUPPORT MODE
  (the relay seat keeps the heartbeat + run monitoring; the owner's word
  governs anything further).

- **02:02Z** — **closure addendum (the owner's morning list grows one
  item)**: the main-side WORKLOG-SOL dated entries for the #121/#122
  landings + this closure are an OWNER DIRECT-PUSH item — docs-only
  changes sit outside the pull_request paths filter so their PRs never
  run the 20 required checks (the #120 lesson; his established path for
  docs-only, as with #77-81). The register rows here + the campaign LOG
  carry the full record meanwhile; the eight-ruling entry (the §1 record)
  IS on main already via the #121 fold.

- **04:50Z** — **PR #123 MERGED (20/20, run 46575792270 all-success, main `da5b27d`) + THE 2026-12-01 RIG SESSION RECORDED + THE RELAY RETURNS TO ACTIVE MODE (the M3→M4→M5 chain)**: the rig-e8 WIN32 A/B-gate fix (drop-then-create, the render_scene_separation precedent; seat-verified — diff read + tree check = main + exactly the 1-file) — §1 row 16 CLOSED: E8's fixed-camera pixel compare GREEN + the §3.1 A/B byte-equality GREEN on real hardware ([resident-statics] 0 differing bytes of 1,920,000 — the resident upload-once route byte-equal to the batch path ON DEVICE); the row's GPU frame-time percentile half (retained-vs-regenerated) becomes a FOLLOW-UP RIG ITEM, not a lane. THE SESSION (owner-run, agent-assisted; tree ae6c6bf, Windows rig RTX 5070 Ti, release, serial GPU discipline; provenance OWNER-DIRECTIVE-2026-12-01-evening.md, "I agree with all of your recommendations"): rows 12/14/17/19 CLOSED — row 12 (P4): pp_b4_frontiers 10/10 + capture median 2.738–2.877 ms / p90 2.808–3.367 ms FLAT across 8/32/128 publications, frontier bytes 608/1888/7008 linear, 0 journal bytes classified per capture (the O(1)-handle claim on-device); row 14 (S4): history_retention 9/9 in 3.79s, Windows count 9/0/0 = the CI pin; row 17 (X2): build_provenance 10/10 in 0.67s (linked-worktree resolution, branch-tip advance, packed-refs); row 19: render_instanced 8/8 in 18.09s, real driver, validation ON, ZERO validation errors, byte-equal frames, skinning oracle max RGB error 1/255, zero per-frame allocs — the pod's 23 SYNC-HAZARD events confirmed pod-load artifact. Row 5 (G3) DEVICE-PROVEN: render_shadows 4/4 in 2.36s, captures byte-identical on device (262,144 B, 0 mismatches per slot, through the typed drop and the post-drop map) → the legacy cascade_for retirement AUTHORIZED (§2e; red witness = removing the wrapper). E8's CPU table: at 128 adversaries × +240 boxes, prep p50 0.0745→0.0257 ms / p95 0.0831→0.0295 ms; submitted bytes identical before=after at every row; the real authored frame 91,008 B, 3 draw calls. ENVIRONMENT FACT (§1 preamble): the rig's NVIDIA Win32 driver does not implement VK_EXT_headless_surface — the offscreen route is lavapipe/CI-only; the rig route is SDL_VIDEODRIVER=windows (the real driver, real windows). ACTIVE MODE (the evening directive §2): M3 KICKOFF dispatched — m3e (the pitch-limit fix first + the undo op-stack w/ the owner rulings verbatim + outliner + inspector), res (the --app flag-shaped refusal main.rs:644 + the build_anchor npc bound crossing.rs:4528), p17 (PERSIST-17's mechanical follow-ups: the SessionStore/WorkerMedium read_object_unlocked overrides + the out-of-set cores + the read_record twin); QUEUED: m3r (the lit-material integration, the FIRST renderer task, after m3e lands), the combat-twin pin move (fire_roster_fallback_arms ADJUDICATED — approved to move from measured actuals with rationale; the prize: the combat path joins the 0.00-warm-alloc class), the cascade_for retirement. THE CHAIN (the second directive, OWNER-DIRECTIVE-2026-12-01-M4M5.md, ratified): M3's exit demonstration green+merged → M4 (play = the PLAYER scenario; journal-as-undo = inverse transactions through the existing commit pipeline — the M3 op-log is the adapter input, M4's replay fixture the second consumer; the first shareable deterministic bug-report fixture) → M5 (the glTF SUBSET importer, JSON+binary hand-rolled, fail-closed typed refusals, ZERO new deps; assets = files under the project root, identity = the content Hash, dedup by hash; the alpha = a self-contained portable directory); the §4 hard stops verbatim. The RIG-SESSION-2026-12-01.md record + the IDEA-BOARD §1 updates (rows 12/14/16/17/19 + row 5's proof + the preamble fact) + the WORKLOG row fold into the FIRST code-lane PR (the #120 lesson); the post-#123 main run 46577705741 in flight at dispatch.

- **05:41Z** — **res LANDED (PR #124, 20/20, run 46583005245, main `0048da1`)**: the §2d residuals — the --app flag-shaped-root refusal (all three root arms through the ONE shared `value_after` take; RED at base: `--app new --no-overlay` created a project literally named `--no-overlay`) + the build_anchor identity bound (na1's recorded mirror: the typed `InstallIncompatible` at both indexing sites; RED at base at the exact panic `crossing.rs:4578:39` len-1000/index-1000). Seat-verified w/ teeth x3 (the committed-RED re-run at `49c3290` + the live npc-guard neutralization → RED → restore bit-identical); MEASURED g3 255/7/20 (cli_corpus 24→25 the only mover) + g1 557/47/57 (lib 231→232 the only mover) + g2 104/14/14 unmoved — predictions exact, zero failures; the companion `09115f9` (g1 556→557, g3 254→255, heavy sum 914→916, selftest mirrors + README snapshot). **THE RECORDS FOLD `fd24615` LANDED WITH IT** (the #120 pattern): RIG-SESSION-2026-12-01.md (the owner's rig session record) + IDEA-BOARD §1 (the NVIDIA-Win32 preamble fact + rows 12/14/16/17/19 CLOSED + row 5 DEVICE-PROVEN) + the WORKLOG dated entry incl. the M3→M4→M5 chain summary — the main-side rig-session record is now IN MAIN. Report reports/res-08e0a53.md. WAVE 1 STATUS: m3e RETURNED+SEAT-VERIFIED (the M3 editor core — the pitch fix + the undo op-stack w/ the owner rulings verbatim + outliner + inspector; teeth x2 by the seat, gates fmt/clippy 0, g1 568/47/57 + core 713/2/25 EXACT) + p17 RETURNED (PERSIST-17's 44 one-line lock-free conversions + the SessionStore/WorkerMedium overrides; persist 922 + g1 558 predicted exact) — both awaiting freshness merges + companions, PRs serialized by pin overlap; combat-twin (§2c, the ADJUDICATED pin move) dispatches in the freed slot.

- **06:02Z** — **m3e LANDED (PR #125, 20/20, main `5671be6`)**: THE M3 EDITOR CORE — the pitch-limit fix FIRST (the config seam's `PITCH_LIMIT_VERTICAL` upper bound, strict `<`, the nearest-f32 subtlety documented; RED at base — 1.5707964 passed validation; landed before any inspector exposes player configuration, the roadmap's own line) + the undo op-stack (`app/ops.rs`, the owner's rulings VERBATIM: the in-memory `{object id, field, before, after}` record shaped for the M4 journal adapter — THE WEDGE STAYS OPEN — one entry per COMPLETED drag, cancelled none, numeric edits + gizmo drags through the SAME op, redo cleared on new edit, NO restart survival at M3, depth bounded 128 w/ witnessed oldest-eviction) + the outliner (the shared selection slot, synced both ways) + the inspector (numeric X/Y/Z under the FocusOwner never-fight arbitration; invalid input refuses + names the field + leaves the correction path; player config NOT exposed at M3) + the hub wiring (`key_route` pure/headless-proof; the dirty flag DERIVED working-vs-saved — every m2c witness green unmodified). THE M3 EXIT DEMONSTRATION LANDS HEADLESSLY: drag → numeric → undo ×2 (dirty honestly clears at the saved pose) → redo ×2 → save BYTE-IDENTICAL to the scaffold twin → reopen exact, no surviving undo. Seat-verified: diff read, teeth ×2 by the seat (pitch bound + redo-clear, both RED → restore bit-identical → GREEN) + ×3 by the lane; gates fmt/clippy-workspace/docs-gate/selftest 0; MEASURED core 713/2/25 + g1 568 at the lane tree / 569 composed through #124 (predictions exact, zero failures). Companion `8bc770d`: core 711→713 (Darwin 645→647 inference, the macos leg confirms), g1 557→569, heavy sum 916→928, shard sum 2019→2021, the selftest's Darwin census mirror. Report reports/m3e-494ee31.md. p17 SEAT-VERIFIED (persist 922/0/14 + g1 558/47/57 re-measured exact, teeth: the call-site revert) — its freshness + companion follow; ct (the combat-twin, §2c) RUNNING; m3r (the lit-material integration, the FIRST renderer task) dispatches on this landing's worktree removal.

- **06:40Z** — **p17 LANDED (PR #126, 20/20, main `29a1963`) + the m3r return + the audio-flake recurrence**: PERSIST-17's mechanical follow-ups — the 44 one-line lock-free-read conversions (every site with its safety argument) + the two engine-slice wrapper overrides (SessionStore dispatch + WorkerMedium's queue op; the production commit-path walks reach the lock-free form ONLY through them) + the walk_lock_census battery (7 witnesses) + the a12 flow witness. Seat-verified (the call-site revert -> census RED at 4 -> restore 7/7); MEASURED persist 922/0/14 (lib 793->801; Windows +7 — the a12 witness unix-gated) + g1 571/47/57 composed through #125; companion `01c2bde` (persist 922/919/868, g1 571, sum 930, shard-sum 2029). HONEST FLAGS: the read_record twin NOT converted (the site is the coordinated method itself — the unlocked record-read surface is an owner decision; measured record 7 coordinated reads / 0 objects on the founding descent) + the ObjectSource bridge note. Report reports/p17-1051e68.md. THE FLAKE: the post-#125 main run 46587230284 failed 1/21 on macos-15 (audio the_callback_body_allocates_nothing_under_contention, 'the bed voice drained and started during the measured runs') — the watch-list test's SECOND occurrence (first: core-ubuntu, #112 run 46478344886, rerun-green); RERUN-GREEN — recorded as a CANDIDATE AUDIT ITEM for the owner's morning list (a load-sensitivity battery on the CI runners; never a test weakening). m3r (the lit-material integration, the FIRST renderer task) RETURNED b082ac0 — SEAT-VERIFIED (teeth: scene->None -> witnesses 3+4 RED -> restore 13/13; renderer 394/0/9 count-neutral CONFIRMED; g1 570/47/57 EXACT; the frame.rs latent-defect closure grep-proven command-level-no-op) — its freshness + companion (g1 -> 572) + PR follow; ct (the combat-twin) RUNNING; cascade_for (§2e) dispatches at the p17 worktree removal.

- **07:00Z** — **m3r LANDED (PR #127, 20/20, main `443a4fe`) + the ct/cfr returns**: THE LIT-MATERIAL INTEGRATION (the FIRST renderer task, the owner's §3.1 DECIDED ruling) — the reference room composes as its SceneDescription on the ADMITTED lit-textured LitVertex pipeline (144 LitVertex full boxes + the one-material lit-concrete table + the renderer's own procedural swatch under the D-G5-1 role + the day-preset editor light), attached ONCE through attach_scene — the EXISTING resident form for lit statics (nothing invented; the §3.1 per-frame prize HOLDS: the frame's batch carries the crate alone, 864 B; the room's 4,608 + 262,144 + 48 B one-time vs the +112 B/frame light uniform, every census row measured) + the ONE renderer change closing the stage-A latent defect (the dynamic region layers now draw on scene-backed frames — command-level no-op for every other consumer, grep-proven; the editor's crate visible over the lit room). Seat-verified: teeth scene→None → witnesses 3+4 RED → restore 13/13; renderer 394/0/9 + 394/9 release UNMOVED both legs; g1 570/572 composed EXACT; the E10 headless gate VERBATIM green; fingerprint/save byte-identical. Companion `46dc03a` (g1 571→572, sum 930→931). Rig-confirmation item: the on-device look (the s31 split). Report reports/m3r-b082ac0.md. ct RETURNED 38769e2 (the combat twin: the CombatantGrid scratch, the ADJUDICATED pin moved to the measured 0-warm actual w/ the growth-total assert preserving arm discrimination — seat-verified teeth: the base engine restored under the landed pin → RED at 15 vs 0 → restore GREEN; count-neutral; the resolve medians −28..−33% bit-compared; the identity probe element-exact; ONE load-flake note: the 2 wall-clock scaling guards tripped under the cfr lane's concurrent builds, isolated rerun 3/3 green) + cfr RETURNED cdb68d4 (the cascade_for retirement: the wrapper + refused_cascade + the form's own contract test deleted, the consumers migrated to the typed try_cascade_for refusals, renderer 394→393 BOTH legs measured, DECISION-R9 recorded) — both freshness + land next.

- **07:20Z** — **ct LANDED (PR #128, 20/20, main `4688991`) + cfr PR #129 OPEN**: THE COMBAT TWIN (§2c, the ADJUDICATED pin) — the CombatantGrid reusable candidate scratch (the landed StaticGrid form mirrored; the fill walk + re-sort + dedup VERBATIM in the shared candidates_into; the allocating TwoLevelGrid::candidates deleted as dead code) + the fire_roster_fallback_arms discriminator moved to the MEASURED warm actual (0 events/query — the base measured 15 events/786,408 B per query; the owner's adjudication verbatim in the rationale; a growth-total assert ADDED preserving the arm-discrimination function — seat-reviewed, an addition restoring coverage). The prize: the combat path joins the 0.00-warm-alloc class (resolve medians −28..−33% release bit-compared; the warm-window probe exactly 0/0; the identity probe element-exact over 6 shapes × 2 seeds × ≤96 extents; every fingerprint/save/sim pin HELD). Seat-verified teeth: the base engine restored under the landed pin → RED at left:15/right:0 → restore GREEN (the pin still bites). COUNT-NEUTRAL measured (core 711/713 composed, g1 557/572 composed — the current pins hold, no companion). Honest framing: no production call site today (the FireContext/Q04 seam) — the first adoption inherits the 0.00 class. Report reports/ct-38769e2.md. cfr (§2e, the cascade_for retirement) SEAT-VERIFIED + PR #129 OPEN w/ companion afe120c: the wrapper + refused_cascade + the form's own contract test deleted (−1 renderer BOTH legs measured 393/393, every invariant retaining a dedicated battery); the consumers migrated to the typed try_cascade_for refusals; DECISION-R9 records the forced write set (the 3 engine-slice test consumers + the comment truth-ups); teeth: a nonfinite light at a migrated site surfaces the typed refusal verbatim (the silent-placeholder defect class removed); fingerprint/save byte-identical; MERGE CHECK: render_shadows 4/4 on the PR's CI (the Linux Vulkan step). Report reports/cfr-cdb68d4.md. THE M3 WAVE COMPLETES AT #129's MERGE -> M4 OPENS per the chain directive.

- **07:36Z** — **cfr LANDED (PR #129, 20/20, main `8590e1d`) — THE M3 WAVE + ALL §2 DISPATCHES COMPLETE; M4 OPENS**: the legacy cascade_for retirement (§2e, row 5's device proof) — the wrapper + refused_cascade + the form's own contract test deleted (91 pure-deletion lines), every consumer migrated to the typed try_cascade_for refusals, DECISION-R9 recording the forced write set per the stop-and-record law. Seat-verified: the 8-file diff read, teeth (a nonfinite light at a migrated site → the typed refusal RED verbatim → restore 7/7 — the silent-placeholder defect class removed), MEASURED renderer 393/0/9 + 393/9 BOTH legs; companion `afe120c` (renderer 394→393 both legs, shard sum 2029→2028); MERGE-CHECK VERIFIED: render_shadows 4/4 on #129's own CI run (the lavapipe Directional-shadow step). Report reports/cfr-cdb68d4.md. **THE SEAT'S WAVE RECORD (epoch 25, ~04:00-07:36Z)**: SIX PRs landed, every one 20/20 + seat-verified w/ teeth + measured companions — #123 (rig-e8, row 16 closed), #124 (res §2d + THE RECORDS FOLD: RIG-SESSION-2026-12-01.md + the IDEA-BOARD §1 closures + WORKLOG), #125 (m3e THE M3 EDITOR CORE — the pitch fix + the undo op-stack w/ the rulings verbatim + outliner + inspector, the exit demonstration green), #126 (p17 §2b), #127 (m3r the lit-material FIRST renderer task + the stage-A latent-defect closure), #128 (ct §2c the ADJUDICATED pin — count-neutral), #129 (cfr §2e). The audio-flake SECOND occurrence rerun-green + recorded as a candidate audit item. **M4 OPENED per the chain directive**: m4a (the play mode core — the PLAYER scenario §1a, the interpolation fix first, the isolation contract) + r2s (§3.2 the pooled mip copies + §3.3 the sRGB post generation, the seat's sequencing) DISPATCHED; the successor queue: m4b (the journal-as-undo adapter §1b) + m4c (the replay fixture — the first shareable deterministic bug-report) at m4a's landing → the M4 exit demonstration → M5.

- **08:46Z** — **r2s LANDED (PR #130, 20/20 on the corrective SHA, main `40b9e1a`) — §3.2 + §3.3 + THE WAVE'S FIRST CI-CAUGHT CORRECTIVE**: the renderer-surface follow-ons to m3r (the evening directive §2a riding list, the seat's sequencing). **§3.2 the pooled per-level mip copies** (IDEA-BOARD): the whole mip chain stages as ONE bump reservation + ONE `StagingRecord::TextureCopyMips` replay record (per-level facts DERIVED at execution through the shared pure `plan_mip_levels` planner — the mock-free seam discipline; the floor rule against the BASE extent, 4-aligned tight packing per VUID-VkBufferImageCopy-bufferOffset-00195), so a chain-bearing attach rides the attach's ONE submission instead of its own submit + throwaway staging pair; the executed command sequence is the retained form's own verbatim; the differential oracle (the 300×256 hand-table + the real 256² procedural chain + the R8 3×3 alignment shape) proves the plans' equality; the census counts ONE record per chain (the per-level alternative mints 3+9); the chunked arm keeps the retained form (the R10 tiler is single-level) with the chains' totals honestly counted in the joint demand. **§3.3 the sRGB post generation** (DECISION-G5 contract item 3, D-G5-3's flagged follow-up): the second NO-ENCODE post generation through the existing S5 composition mechanism (variants/post.wgsl + post_srgb.wgsl over core/post_prelude + post_stage), selected at pipeline build via `display_transfer_for` (HardwareSrgbWrite → post_srgb.spv; outside the contract → a typed refusal, never a silent double-encode); the surface ladder's SECOND tier (`SUPPORTED_SURFACE_SRGB_FORMATS`, the UNORM tier's preference order, admitted only after plain-UNORM misses — every existing consumer's pick unchanged); the PostParams layout pin extended to the pair (`agreed(…, 2)` at build time + the host `offset_of!` mirror). Seat-verified: diff read COMPLETE (11 files +1201/−211 all engine-renderer); teeth ×3 (the ladder tier removed → both sRGB witnesses RED; the planner's level lens full-size → both oracles RED; the corner routing reverted → the census wiring pin RED); MEASURED renderer 398/0/9 + release 398/9 (the workflow's awk, exit 0, zero failures); **the byte-identity proof seat-run: `post.spv` sha256-identical to base in BOTH profiles (debug e358c209…, release 29b341…, a fresh base build compared) + the composed source round-trips the base monolith byte-for-byte (cmp clean)**; the ladder witness's sRGB pin MOVED to the narrowed composition with the in-test rationale (every still-unsupported refusal preserved + a NEW out-of-both-tiers R5G6B5 case — a narrowing, never a weakening). **THE CI CORRECTIVE `958f1be`** (the first run 46605756221 FAILED 1 job — root-caused from the run log, never a guess): the lavapipe step's `corner_pixels_match_oracle_and_warmed_route_reuses_allocations` panicked at corner.rs:784 'len 0 index 0' — **the absent-chains zip truncation**: when no plan is chain-bearing (every shipped scene, the D-G5-1 grandfather) `chains` is `None` → `chain_slots` was an EMPTY slice → the three `.zip(chain_slots)` texture sites TRUNCATED to zero iterations (no textures uploaded, no demand counted, the descriptor write indexed the empty Vec). The pod-side batteries + the seat's verification share the blind spot (no Vulkan ICD — the device attach path runs ONLY in CI's lavapipe step). The fix: `chain_at(index)` indexed access (`Option<&[MipLevel]>`), the lane's zero-alloc design preserved; the corrective tree re-verified (fmt/clippy 0, renderer 398/9); the re-run 46607478838 **20/20 GREEN — the device witness**. **STANDING LESSON**: renderer lanes touching the ATTACH path get their first device exercise in CI's lavapipe step — treat it as the load-bearing gate; a CPU-only census cannot witness device-attach loop semantics. Companion `706593a` (renderer 393→398 BOTH legs, shard sum 2028→2033). Owner-rig: the §3.2 device-local compare + the on-device sRGB composition; the m3r post-arm dynamic-region follow-on stays flagged (no speculative wiring). Report reports/r2s-38d8d0e.md.

- **09:21Z** — **m4a LANDED (PR #131, 20/20 on the corrective SHA, main `3bc8858`) — THE M4 PLAY MODE CORE + THE WAVE'S SECOND CI-CAUGHT CORRECTIVE**: the M4M5 chain's first lane, the owner-ratified §1a PLAYER scenario. **The translation-interpolation fix FIRST** (the roadmap's own line, before movement-feel): S7's flag #4 residual closed — `PlayableDemo::camera_pose` + `CombatDemo::camera_pose` derived the live camera from the RAW tick pose (the E9 sample-repetition defect class on displays faster than the 60 Hz movement tick); RED-first at `ce06022` (the between-ness pair sat EXACTLY at the current tick pose 7.9333334/5.9333334; the 240 Hz probes recorded the audit's own 7-distinct-in-25 on BOTH seams); the fix = both seams adopt `presentation_state()` (the eye→camera boom composes on the ONE presented instant; GREEN 25-distinct-in-25; playable/encounter/combat/player_movement unregressed; the SDL render gates' settled view pinned pose-identical headlessly — E9 present-and-hold). **The play core**: `app/play.rs` NEW (643 lines) — `PlaySession::start(crate_translation)` takes the authored translation BY VALUE (the isolation contract is STRUCTURAL: no authored reference held; the room colliders + the authored crate at the WORKING translation + the §1a spawn feet [0,0,2.5]); pause = the deliberate clock freeze (input discarded, the freeze edge clears pending — no look burst); step = EXACTLY one tick while paused (a silent no-op while running — the live clock owns advancement); stop = dropping the session (the authored room returns byte-identical — the battery proves the store's revision bytes + the whole editor state hold MID-SESSION while the runtime diverges); the hub wiring under the never-fight contract (play REFUSES mid-drag/entry; Save/Close/undo/redo SUSPEND while playing; panel presses consumed; Quit stays); the readout (phase/tick/outstanding/player state); the scripting hooks for m4c (`run_scripted` + `fingerprint_hex`, the replay-identity witness pinned). **The M4 exit demonstration's play legs LAND HEADLESSLY** (edit → play → the mid-session isolation → pause → step EXACTLY one → stop returns the authored room byte-identical; a second play derives + stops clean). Seat-verified: diff read COMPLETE (7 files +2033/−168); teeth ×2 (the playable seam reverted → the 240 Hz probe RED; the step doubled → BOTH exactly-one-tick witnesses RED); MEASURED heavy g1 588/47/57 EXACT + core 713/2/25 UNMOVED + the E10 headless battery 125/10/4/2 per-binary green; the m3e exit-demo + M2/M3 batteries green unmodified; fingerprint/save pins byte-identical. **THE CI CORRECTIVE `80732d1`** (the first run 46610261074 failed 1 job, root-caused from the run log): the readout witness's `assert_ne` failed 1248==1248 — the editor surface renders the project path (clipped 77) + name (clipped 51) and the SHORT name kept the path under the clip, leaking the scratch root's run-to-run length (pid digits + the scheduling-dependent seq) into the compared vertex counts (pod: editor 1260 vs playing 1248, a 3-glyph margin; CI's shorter pid/seq landed exactly ON 1248) — a determinism defect in the witness's INPUTS, not a load flake; the fix = a long FIXED project name past both clip windows so the compared surfaces are CONSTANTS (the assertion unchanged — never weakened); verified green under BOTH path regimes + lib 258 unmoved. Companion `09f2463` (g1 572→588, heavy sum 931→947, the selftest comment chain truthed through p17/m3r, README snapshot). Owner-rig: movement-feel + E9's 144/240 Hz perceptual legs; the POSTRUST_BINDINGS play-input config = a recorded follow-up. Report reports/m4a-69da1eb.md. **THE M4 CHAIN CONTINUES**: m4b (the journal-as-undo adapter §1b) + m4c (the replay fixture — the first shareable deterministic bug-report) DISPATCHED at this landing.

- **10:14Z** — **m4c LANDED (PR #132, 20/20, run 46621938671, main `0d09a8d`) — THE FIRST SHAREABLE DETERMINISTIC BUG-REPORT FIXTURE (the M4M5 chain §2's replay leg)**: `tests/replay_fixture.rs` NEW (450 lines), tests-only, ZERO production change, zero overlap with m4b — the SECOND CONSUMER that earns m4a's scripting hooks (`PlaySession::run_scripted` + `fingerprint_hex`, AGENTS.md priority 8: no new abstraction needed, none added). Four witnesses over ONE canonical record (the reference room with the crate at the layout default [0,0,0] — in the §1a spawn's walking path, so the trace exercises the collision core — plus a 9-gesture 210-tick movement-only script, every look delta exactly zero, the libm-free platform-uniform class): the double-run identity w/ 9 PINNED tick-fingerprint digests (the FNV-1a trace digests at every segment boundary — the bug report's expected result, printed under `--nocapture`); bite control 1 (one mutated tick 63: post-divergence digests differ, prefix byte-identical — the bisection property time-travel debugging rides); bite control 2 (the supported camera toggle at the tick-70 boundary — the mutated-intermediate-tick shape); the restart leg (cfg sqlite: project create/close/open, the reopened authored scene reproduces the pinned record, twice). The module doc IS the canonical recipe (revision + inputs + tick fingerprints + the reproduce/compare commands incl. the headless form) — the example later deterministic bug reports copy. No RED commit (nothing at base broken — the hooks landed with m4a); the red-first discipline = the two bite controls + the teeth. Seat-verified: diff read COMPLETE (1 file, the pinned table + the anti-drift asserts — the script table vs the stated total, every boundary pinned); teeth ×2 (engine-core `record_trace` off → ALL FOUR RED at the vacuous constant `8970719d3b401135`; the toggle's mode-flip dropped → W3 ALONE RED — scoped exactly); gates fmt 0 + clippy 0 separate; the E10 headless gate VERBATIM green (125/10/4/2, parity OK, engine=6504123a47cab66f state=937bd3b6f56f07e0); the ci-count-gate selftest RED at the lane tip on EXACTLY its two tree-side census checks (the designed DOCS-04 catch — the companion closes it), all cases green after. Companion `a848254` (seat-measured 592/47/58 at the lane tree, the workflow's own awk incl. the --doc leg, exit 0, zero failures — g1 588→592, result lines 57→58 [the AUDIT-4 three-literals lesson — the lane's companion sketch had omitted the result-line move], heavy sum 947→951 / 91→92, census 79→80 + the selftest mirrors + README; the macOS whole-battery leg verified to carry NO count literals — the fixture rides automatically, 0 ignored). **STANDING LESSON (new)**: never write `--test <word>` in workflow comment text inside the selftest's sed windows — the census grep harvests it as a phantom target (the seat's first history-comment draft said "joins this group's --test list" → the selftest caught 81-listed-vs-80-tree w/ phantom "list" → reworded; the selftest bit exactly as designed). RECORDS CORRECTION (m4a's report): the report listed playable_world 22 / combat_world 22 transposed — the measured actuals at this tree: playable_world 10 / combat_world 22 (both under crash-test-seams, the heavy commands' own feature set); zero code impact. Raw logs logs/m4c-heavy-g1-e1e7ab9.log (the lane's as-is 588) + logs/m4c-heavy-g1-companion-e1e7ab9.log (the seat's 592) in the campaign logs. Report reports/m4c-e1e7ab9.md. **The M4 exit demonstration's replay leg is GREEN on main; the undo-across-restart legs ride m4b (#133 in flight).**

- **10:5xZ** — **m4b LANDED (PR #133, 20/20 on the corrective SHA, run 46627838173, main `1e9e721`) — THE JOURNAL-AS-UNDO ADAPTER (§1b OWNER-RATIFIED) + THE M4 EXIT DEMONSTRATION GREEN + M5 OPENS**: the M4M5 chain's second lane. **The design (§1b verbatim)**: undo/redo are INVERSE/FORWARD TRANSACTIONS through `Project::move_object` — the ONE append path every save drives (peek-then-pop-on-success; a refused append retains the op, the typed refusal surfaces in the hub's error line) — NO new durability surface, NO second journal, NO rebuild-by-replay. **The recovery walk** (journal → ops, at open): the scene-family chain read head→parent through the read-only medium (the same `SqliteMedium::open_read_only` `scene::load`'s audit walk uses), decoded through the ONE `SceneObject::decode` (the `pub(super)` companions on scene.rs — flagged, minimal, never a re-derived decoder), consecutive contents diffed into `SceneOp` pairs, bounded at `OP_HISTORY_DEPTH` (the walk reads at most cap+1 scene revisions — priority 3, witnessed: 130 journaled transitions recover as exactly 128 pairs). **The recorded trade** (DECISION-M4-journal-as-undo.md, w/ the alternatives rejected: recovery-into-the-stack [breaks the m3e reopen assertions], lazy walk [re-entrancy misread], position derivation [transient state from durable bytes], decoder duplication [the determinism pillar's enemy]): the recovered tail lives BESIDE the op-stack — the m3e exit demonstration's `ops.depth()==0`-after-reopen assertions stay green UNMODIFIED; a served pair joins the ONE redo branch (a new edit clears it under the owner's ruling); once-at-open snapshot semantics; the combined offer bounded at 2× cap. **The honest boundary**: the inverse of a never-journaled edit appends NOTHING (the no-op rule; witnessed GREEN-at-base by design — the no-second-journal clause made positive). RED first at `f69c1c4` (the restart-survival witnesses at base: the reopened undo refused, the durable object left at the born pose). Seat-verified: diff read ALL 7 files — NO weakening (the m3e witness hunks comment-only, the 3 new hub witnesses additive); teeth ×2 at the lane's exact recorded shapes (T1 the walk admission cleared → BOTH survival witnesses RED; T2 the journaled inverse skipped → the survival witness RED at the base defect digit-for-digit `left [0,0,0] right [1.2499995,0,-1.5]`); gates fmt 0 + clippy 0 separate + the full lib 265/0 (258+7); the E10 headless gate VERBATIM green at the composed tree (125/10/4/2, parity OK, every pinned digest byte-identical); freshness merged through #132 (zero file overlap). **THE CI CORRECTIVE `b0dd3cc`** (the first run 46625293184 FAILED 1 job — heavy-shard g1 WINDOWS — root-caused from the run log): both `app::journal` unit witnesses panicked at the `fs::remove_dir_all` unwraps — the tests left the REOPENED projects unclosed and an open Project holds store.db for its whole life (the crossing lock); Linux unlinks open files so the pod stayed green, Windows refuses the delete (sharing violation). The fix = the hub batteries' close-then-cleanup discipline applied to the unit tests (assertions untouched, counts unmoved). **STANDING LESSON** (the r2s lavapipe blind-spot class): a test that opens a Project must close it before remove_dir_all — the pod cannot witness Windows file-locking semantics; CI's Windows leg is the only place it exercises. Re-run 46627838173 20/20 GREEN — the Windows witness. Companion `d831f99` (g1 592→599 MEASURED at the freshness-composed tree 0f9120e — the lane's own-tree 595 + the composed re-measurement, never composed arithmetic; ignored 47 + result lines 58 + census 80 UNMOVED; heavy sum 951→958; selftest mirrors + README; raw log logs/m4b-heavy-g1-composed-0f9120e.log). Owner-rig: the movement-feel + E9 perceptual legs (m4a's), the m3r on-device look. Report reports/m4b-a3e1848.md. **THE M4 EXIT DEMONSTRATION — GREEN AND MERGED ON MAIN (`1e9e721`), every leg a landed headless witness**: edit → play → pause → step EXACTLY one tick → stop returns the authored room byte-identical (m4a's `the_m4_play_legs_...`, green in every g1 run incl. the seat's composed measurement); undo ×2 → redo ×2 → save → quit → reopen with the undo history SURVIVING the restart (m4b's `the_m4_exit_demonstration_undo_redo_save_quit_and_reopen`); the same supported scripted input replayed twice, fingerprints compared — the first shareable deterministic bug-report fixture (m4c's `the_same_scripted_input_replays_byte_identically_at_every_checkpoint`, the 9 pinned digests); plus the one-undo survival shape + the honest unjournaled boundary. **M5 OPENS per the chain directive §0**: m5a (the glTF SUBSET importer §1c — hand-rolled JSON + GLB reading, fail-closed typed refusals, ZERO deps) + m5b (assets-as-files §1d — the project-root store + the versioned scene references) DISPATCHED at this landing; then m5c (the import/place flow + the crate-mesh replacement + the M2-session repeat), m5d (§1e the portable alpha); the M5 exit demonstration's clean-Windows walkthrough is the OWNER's (the relay prepares it).

- **11:39Z** — **m5b LANDED (PR #134, 20/20, run 46636591949, main `1c9fb13`) — ASSETS-AS-FILES (§1d OWNER-RATIFIED): the project-root asset store + the versioned scene asset references — the M5 chain's first landing**: two files, ZERO overlap with the parallel m5a (app.rs untouched — the impl-Project seam rides scene.rs's own `pub(in crate::app) mod assets` declaration). **The format extension** (scene.rs): the asset-reference section `postrust/editor-scene/assets/1` rides INSIDE the scene content after the translation — ABSENT for assetless scenes (hard bar 1: byte-identity witnessed against bytes MEASURED at the base tree, the born content hash pinned, no assets dir on disk — lazy creation); strictly ascending by hash (one comparison enforcing order + no-duplicates) with the five typed refusals (Domain on a `/2` tag, Enum on an unknown kind, Duplicate, Order, Integrity on an empty section — assetless is ABSENT, never empty); `MAX_SCENE_ASSETS` 4096; `content_refs` stays ONE hash per revision so the m4b recovery walk is structurally unaffected; old-form projects decode + reopen clean (hard bar 2, hand-built wire form independent of the code under witness). **The store** (scene/assets.rs NEW): admission-before-write REUSING `StoredObject::new` (the existing content-hash form — never re-derived), `assets/<hex>` one-file-per-identity, dedup with verify-on-collision (Corrupt, never repaired), `attach_asset` through the ONE durability surface (`save_object`, the same append path every edit takes; no-op on a recorded reference, typed refusal on a kind change), read-time hash verification, typed Missing/Corrupt/Inadmissible with the project usable; the journal-flatness twin K-slope (a MiB registration = ZERO growth on journal+store, the marker absent from both — hard bar 3's flatness law). RED first at `421d99e` (the base's own fail-closed `Trailing` refusal witnessed — the m4b f69c1c4 precedent). Seat-verified: diff read COMPLETE (2 files +1152); teeth ×2 digit-for-digit at the lane's recorded shapes (the empty-section encoding → the born-bytes pin RED w/ the 30-byte section visible; the too-broad rollback wiping the assets dir → the preservation witness RED at `Missing {hash 6862e19cbb…}` — the lane's exact hash); restored byte-identical, full lib 274/0; MEASURED heavy g1 **608/47/58** exit 0 zero failures workflow-verbatim (the prediction 599+9 EXACT; replay_fixture 4/4 + the m4b witnesses green unmodified inside the run; raw logs logs/m5b-heavy-g1-c9fee7f.log + -seat.log); the E10 headless gate VERBATIM green (headless lib **134** — the module is UNGATED, the +9 rides headless; graph clean; parity byte-identical engine=6504123a47cab66f state=937bd3b6f56f07e0); fmt 0 + clippy -D warnings 0 separate. Companion `a12093f` (g1 599→608, heavy sum 958→967; ignored 47 + result lines 58 + census 80 UNMOVED — the AUDIT-4 three-literals lesson; selftest mirrors + the docs-ee README pins/annotation; selftest all green post-companion). FLAGS carried for m5c: (1) the m4b recovery walk diffs TRANSLATIONS ONLY — an asset-only append yields a translation-no-op undo pair (a small journal.rs fix owned by m5c/the seat, recorded in the lane report); (2) the impl-Project `#[allow(dead_code)]` (m5c's import flow is the production consumer). Report reports/m5b-c9fee7f.md. **The M5 chain continues**: m5a (the glTF SUBSET importer §1c) RETURNED COMPLETE and seat-verified at its own tree — its PR serializes behind this landing w/ the freshness merge + the composed re-measurement (never composed arithmetic).

- **11:58Z** — **m5a LANDED (PR #135, 20/20, run 46639393549, main `273a1b9`) — THE glTF SUBSET IMPORTER (§1c LAW: the dependency pillar) — the M5 chain's second landing, hand-rolled, ZERO new dependencies**: **The seam** (the m5c contract): `pub fn import(bytes) -> Result<SceneProgram, ImportRefusal>` — PURE (no clock/fs/network; the buffer rides the GLB BIN chunk or an embedded base64 data URI, external URIs refuse), headless-callable, ADMIT-VERIFIED at import (the renderer's own admission runs inside, so a nonfinite vertex refuses at import time as `Admission` w/ the renderer's message verbatim); presentation-gated like its consumer tier (the headless composition compiles without it; `app.rs` +11 = the `pub mod gltf` declaration + gating comment ONLY — zero overlap with m5b by construction; PUBLIC like `play` because the seam names a public fn and m5c lands later — the honest alternative to an `#[allow(dead_code)]`). **The subset** (fail-closed, typed, the module doc IS the contract): ONE mesh/primitive/material, TRIANGLES, FLOAT attributes, 5123/5125 indices, tightly-packed non-interleaved views, both container forms parsing to the SAME program; scene graphs/skins/animations/morphs/cameras/extensions-by-name/images/textures/samplers, byteStride, sparse, normalized, misalignment, mismatched targets, a second buffer, truncated buffers, unreferenced views/accessors, out-of-bounds indices, ragged counts, factor domains, alphaMode/doubleSided/emissive, GLB uri, wrong MIME/malformed/length-mismatched data URIs, and the unknown-member discipline at EVERY object level — each refuses with the boundary named (the battery asserts the full message). **The hand-roll** (the law, delivered — no STOP): the JSON reader (depth-capped at 64 — adversarial nesting can never overflow the stack; exact-domain numbers: checked i64 integers, ≤19-digit mantissa × a 45-entry correctly-rounded power-of-ten table, ONE IEEE multiply — no strtod, no locale, no libm, platform-uniform), the GLB container reader (magic/version/declared-length/chunk discipline, all bounds-checked), the base64 decoder (strict RFC 4648 padding). **The mapping**: the glTF F0 reflectance (dielectric 0.04 lerped to base by metallic, f64 fixed-order, narrowed ONCE to f32 — PINNED BITS 0x3E6B851F/0x3E051EB8/0x3DA3D70A), the power-of-two roughness→shininess ladder (the R5 domain), the 1×1 quantized flat albedo through the D-G5-1 linear-data grandfather (the landed room's own route — the sRGB encode is a transcendental, the libm-free law; the WorldMaterial route is the image-decode lane's, DEFERRED by recorded choice), the walked bounds (never the file's advisory min/max). RED first at `ff59112` (the 19-witness battery vs the absent surface — 97 errors E0425/E0433, the m3r absent-surface form; log logs/m5a-red-witness.log). Seat-verified: diff read COMPLETE (`app.rs` +11 + `gltf.rs` 3717 line-by-line — no weakening, no unsafe, no deps); teeth ×3 digit-for-digit at the lane's recorded shapes (the skins refusal dropped → witness-8 RED end-to-end w/ the full program printed; the F0 lerp → raw base → BOTH mapping witnesses RED at the pinned bits `[1061997773, 1053609165, 1045220557]` + the triangle `[0.25,0.5,0.75]` vs `[0.04;3]`; the GLB version check dropped → witness-17 RED at the version-1 container admitting); MEASURED heavy g1 **618/47/58** at the lane tree 41f9cd3 + **COMPOSED 627/47/58** at the freshness-merged `ecb3820` through #134 (never composed arithmetic; lib **293** inside — BOTH lanes' batteries green together; raw logs logs/m5a-heavy-g1-41f9cd3.log + logs/m5a-heavy-g1-ecb3820-seat.log); gates fmt 0 + clippy workspace 0 + headless clippy [SHELL-15] 0 SEPARATE; the E10 headless gate VERBATIM green (headless lib **125** unmoved — the module is presentation-gated, unlike m5b's ungated 134; graph clean; parity byte-identical engine=6504123a47cab66f state=937bd3b6f56f07e0); the seat touch-up `08ef9f7` (the read_chunk_header doc dedup, comment-only — the seat's diff-read find). Companion `45517e6` (g1 608→627, heavy sum 967→**986**; ignored 47 + result lines 58 + census 80 UNMOVED — the AUDIT-4 three-literals lesson; **THE SELFTEST CAUGHT A SEAT SUM-DRAFT SLIP** — the first draft wrote 976 vs the true 986 = 627+104+255, the designed catch firing on the seat itself, corrected pre-commit, recorded). FLAGS: image decode OUT of the subset by recorded choice (PNG/JPEG refuse typed — the dependency question correctly routed to a future lane/owner decision if authored images are ever wanted); scene graphs refuse WHOLESALE (§1c verbatim — most exporter files will refuse; the campaign's sample asset authors to the subset, a node-flattening lane is post-M5); the reader half splits cleanly at the SceneProgram boundary if a headless CLI validator ever wants it (recorded seam, not taken — no second consumer, the lightweight-source law). Report reports/m5a-41f9cd3.md. **The M5 chain continues**: m5c next (the hub import/place flow + the crate-mesh replacement + the M2-authoring-session repeat against the imported asset — consumes this lane's parser + m5b's store, defines the real admitted-mesh byte envelope, and carries the m4b journal-walk asset-only-pair fix both lanes flagged), then m5d (§1e the portable alpha); the exit demonstration's clean-Windows walkthrough is the OWNER's.
- **13:05Z** — **m5c LANDED (PR #136, 20/20, run 46649990651, main `a027061`) — THE IMPORT/PLACE FLOW + THE CRATE-MESH REPLACEMENT (the M5 chain's composition lane — consumes m5a's importer + m5b's store; the roadmap's own bar: "replace the crate mesh with an imported asset and repeat the same authoring session")**: three commits over exactly the staged ownership (hub.rs, hub/view.rs, journal.rs; +1845/−34; no app.rs/gltf/scene/assets/play/ops/renderer/workflow edits, zero deps, zero unsafe). **The journal pair-diff fix** (`7096ee3` RED → `5329ac2`): both M5 lanes flagged the m4b recovery walk's translation-only pair-diff — an asset-only append (m5b's `attach_asset`: same translation, new reference) minted a PHANTOM undo step (depth 1 vs 0 minimal, beside the real moves interleaved); the fix skips a translation-unchanged pair AT THE PAIRING STEP (through the landed append paths such a pair is exactly the asset-only transition — `move_object` refuses translation no-ops and `attach_asset` saves only on a reference change; the choice + the rejected accept-the-no-op alternative + the cap nuance recorded in `recover()`'s doc); the m4b walk/cap witnesses GREEN UNMODIFIED (assetless chains pair identically). **The admitted-mesh envelope**: `postrust/admitted-mesh/1` = the length-prefixed domain tag + the glTF SOURCE bytes verbatim (mint/strip owned by hub.rs — the store stays domain-agnostic; alternatives recorded: raw glTF refuses at the store's own admission, a decoded program would break §1d's source-hash reimport detection); `MAX_MESH_BYTES` 64 MiB checked BEFORE any write. **The flow** (`bafbd55`): the modal PathField import form on the project screen (the m4a play-surface pattern — keyboard+pointer owned, typed refusals w/ the named correction path, the never-fight routing incl. the drag/entry open-refusals and no route while playing), the FAIL-EARLY order read → `gltf::import` → register → attach → placed (a deliberate tooth-proven deviation from the brief's sentence order: the parse runs BEFORE the store is touched — T4/my teeth B proved the store receives corrupt bytes otherwise), then place: the composition goes stale and the next hub frame attaches the room ∪ meshes program through `attach_program` (event-frequency ONLY — open/import/committed edit/undo-redo restore, never per frame; the loop's dedup preserves m3r's once-per-renderer room reuse; the de-indexing merge RECORDED w/ the rejected index-stream alternative; the crate box stays the pick target + the live drag gizmo + the refused-compose fallback). **The battery** (6 witnesses, lib 293→299): the flow witness w/ the hand-computed merge ORACLE independent of `merge_program`'s code path + dedup/reimport + the twin identity; the M2-authoring-session repeat (select/move/numeric/undo-redo ×2/save/quit/reopen/undo-through-the-m4b-adapter, every program hand-computed, the byte-identity across the restart) + the UN-REPLACED twin control (the crate-mesh session unregressed); the failed-reimport leg (the store untouched, the form stays live); the missing/corrupt/heal legs (typed at use, once per staleness, the crate fallback renders, content-addressed healing); the never-fight routing witness. Seat-verified: diff read COMPLETE; teeth ×3 digit-for-digit at the lane's recorded shapes (the pairing skip neutralized → the pair-diff witness RED at depth 1 vs 0; the fail-early order swapped → the failed-reimport witness RED at store 2 vs 1 — the corrupt bytes registered; the box never clearing → the replacement witness RED; each restored byte-identical + the full lib 299/0 green); MEASURED heavy g1 **633/47/58** exit 0 zero failures workflow-verbatim at the lane tip `bafbd55` = the composed tree (main had not advanced; the prediction 627+6 EXACT; replay_fixture 4/4 + the m4b witnesses green inside the run; raw logs logs/m5c-heavy-g1-bafbd55.log + -seat.log); gates fmt 0 + clippy workspace 0 + headless clippy 0 SEPARATE; the E10 headless gate VERBATIM green (headless lib **134** UNMOVED — the battery is presentation-gated; graph clean; parity byte-identical engine=6504123a47cab66f state=937bd3b6f56f07e0). Companion `f84347c` (g1 627→**633**, heavy sum 986→**992**; ignored 47 + result lines 58 + census 80 UNMOVED — the AUDIT-4 three-literals lesson; selftest mirrors + the docs-ee README pins/annotation; selftest all green run BEFORE the push — the epoch-28 lesson). FLAGS: (1) the flow-order deviation recorded + tooth-proven; (2) the per-frame lit-mesh route = an engine-renderer follow-up for the owner's list (the box gizmo covers the live drag — NOT M5-blocking); (3) the multi-reference corner renders all (recorded in the merge doc). Report reports/m5c-bafbd55.md. **The M5 chain continues**: m5d (§1e the portable alpha — the self-contained directory: exe + runtime pieces + the sample project as the first-run guide, NO installer tooling/packaging deps/CI packaging surface) then the M5 EXIT DEMONSTRATION prep (the owner's clean-Windows walkthrough — the relay prepares the sample project + the headless deterministic legs; DISTRIBUTING the alpha is a §4 hard stop); the semaphore-replacement validation (both branches) is owner-rig before the alpha is distributable.
- **14:3xZ** — **m5d LANDED (PR #137, 20/20, run 46658330257, main `77a2761`) — THE PORTABLE ALPHA'S SAMPLE CONTENT + THE §1e RECORD (the M5 chain's packaging lane — the self-contained directory's content, the verified runtime enumeration, and the owner's clean-machine walkthrough checklist)**: six NEW files +947/−0, ZERO production source touched (`203f1e1` RED → `7afa875` impl → `9b1e701` companion). **The sample**: `sample/crate-mesh.glb` — the crate-replacement mesh (the 1×1×1 box at the reference room's crate local bounds, bottom-centre pivot — the placed replacement is dimension-honest, the pick target and the rendered mesh agree; the m5a subset: one static mesh, one dielectric material — F0 exactly `[0.04;3]` hand-provable, the default-roughness rung, the quantized timber albedo `[153,102,51,255]`; 2056 bytes, every value exactly representable) + `generate_crate_mesh.py` (regenerate + `--check`, the reference-room precedent). **The battery** (`tests/sample_alpha.rs`, 4 witnesses over the COMMITTED file — the deployment fact the copy list rides): the import oracle hand-computed from the mesh's own definition (24 verts/36-index u16 stream/the material/the walked bounds — independent of the importer's code path), the double-run identity, the HEADLESS-CLEAN file+identity pins (`ddc12a3b…` the file hash, `0f1fdfa6…` the admitted-mesh identity — the envelope re-derived via the public `Encoder`/`hash_object` as an oracle independent of the hub's private builder), the failed-reimport refusals message-exact (the magic-flip + the truncation shapes). **The §1e record** (`ALPHA-PORTABLE.md`): the VERIFIED runtime enumeration (release build exit 0; `ldd` = libm/libgcc_s/libc ONLY — SDL3 STATIC verified-not-assumed, SQLite bundled, every shader embedded, the room hard-coded, the Vulkan loader system-dlopen'd via `nm -D` evidence — **beside itself the release exe needs ZERO shipped files**; the Windows CRT the one piece the pod cannot witness, named for the walkthrough's first check; release-mode fingerprint parity = the main pins byte-identical), the copy list (exe + README.txt + crate-mesh.glb + sample-project/), the assembly recipe (a documented copy list — NO script, the §1e default), the recorded choices (root `sample/` — product content, not campaign evidence; the mesh COMMITTED [the flow's input] vs the project GENERATED at assembly [a derived form — a committed copy would freeze the format]), and the owner's clean-machine walkthrough checklist (the machine, the first run, the sample legs, the import leg, the refusal legs, the headless checks, **the semaphore-replacement validation BOTH branches — owner-rig**, and the distribute gate §4 verbatim). **The stop-and-record (the one flag)**: the sample-PROJECT generator could not land — the store seam is `pub(in crate::app)` and the hub's import form is private, both in single-writer files fenced read-only for the lane; two routes recorded (A in-crate ~4 declaration lines — NO public API change, recommended; B publish-the-seam — §4-adjacent, the owner's call). **DISPOSITION: the m5e lane (Route A) dispatched at the post-#137 main — the M5 exit bar's last piece** ("Use the sample project as the first-run guide"). Seat-verified: all 6 files read; the generator `--check` green (the committed bytes current, the hash cross-checked); teeth ×2 digit-for-digit (the file's first byte flipped → ALL FOUR witnesses RED; the F0 lerp neutralized → the oracle RED at `[0.6,0.4,0.2]` vs `[0.04;3]`; restored, 4/4 green); gates fmt 0 + clippy ws 0 + headless clippy 0 SEPARATE; the E10 headless gate VERBATIM green (graph clean; parity byte-identical engine=6504123a47cab66f state=937bd3b6f56f07e0); the headless identity leg 1/1; MEASURED heavy g1 **637/47/59** exit 0 zero failures workflow-verbatim WITH `--test sample_alpha` (the prediction 633+4/47/58+1 EXACT; raw log logs/m5d-heavy-g1-7afa875-seat.log). Companion `9b1e701` (g1 633→**637**, heavy sum 992→**996**, result lines 58→**59**, census 80→**81**, the step name 48→49, the 92→93 sum reference, the g1/g2/g3 census headers; ignored 47 + the g2/g3 pins unmoved — the AUDIT-4 lesson); **THE SELFTEST CAUGHT A SEAT PHANTOM-TARGET SLIP pre-push** (a `--test list` phrase in the seat's history comment harvested as a phantom — the m4c standing lesson repeating on the seat itself, reworded, the SECOND recorded instance: the designed catch working on the seat again). Report reports/m5d-7afa875.md. **The M5 chain continues**: m5e (the sample-project generator, Route A) then the exit-demonstration prep is COMPLETE — the walkthrough itself is the owner's (clean Windows machine), the semaphore validation is owner-rig, DISTRIBUTING stays closed.
- **15:0xZ** — **m5e LANDED (PR #138, 20/20 on the rerun — the t09 macos-15 timing flake's THIRD recorded occurrence, root-caused from the run log [a timing-flatness assertion under runner load, the engine-core diff EMPTY, rerun-green the witness], run 46668194488, main `c8fd15c`) — THE SAMPLE-PROJECT GENERATOR (Route A of the m5d stop-and-record, resolved — THE M5 CHAIN COMPLETE: m5a importer + m5b store + m5c flow + m5d alpha content + m5e generator)**: five files +967/−101 (`20b803c` compile-RED → `be3170c` impl → `b364251` companion + the FIRST-RUN truth fix). **The route** (ratified in the brief): IN-CRATE, NO public API change — `app.rs` +11 the `cfg(all(test, feature = "presentation")) mod sample;` declaration ONLY (test-tier: nothing compiles into the release exe or the headless composition; Route B, publishing the `pub(in crate::app)` seam, stays the owner's call, never taken); `app/sample.rs` NEW 761 — the generator driving the hub's own DURABLE decision sequence through the identical landed functions in the identical order (read typed → `gltf::import` FIRST [fail-early, the m5a contract] → the envelope re-derived through the public `Encoder` per its documented wire form [the m5d oracle precedent — the pinned identity makes drift loud in both batteries] → `register_asset` → `attach_asset` → the Save gesture at the born translation [the pipeline's no-op rule] → the graceful close; never a hand-assembled store) + the two fail-closed assembly gates: the IDENTITY gate (the mesh must be the committed sample — the scene records exactly `0f1fdfa6…`) and the repo-target guard (the never-committed law w/ mechanical teeth); the assembly entry = the `#[ignore]`d `generate_the_sample_project` reading `POSTRUST_SAMPLE_PROJECT` (the lavapipe invocation precedent — the recipe's exact command, nothing beyond cargo, `--release` reusing step 1's artifacts). **The battery** (7+1i, lib 299→306+1i): the identity gate (a diverged-but-importable mesh refuses before authoring), the fail-early corrupt refusal w/ the store untouched, the repo-target refusal, the two-run byte-identity over the m2c HONEST surfaces (the scene revision content == the hand-built expected form + the frozen content pin `0d37828e…` + the tick + the asset bytes + the shipped dir shape w/ NO SQLite sidecars — the whole-file surfaces honestly excluded per the m2c instance-specific finding), the reopen round-trip (born+moved: the reference, the translation, the readback→strip→re-import == the direct import, the m4b JournalUndo tail depth 1), the missing/corrupt/heal legs through the generated project, and **the relocated-copy location-binding refusal**. **THE MEASURED LOCATION-BINDING FINDING (the hard flag, an OWNER decision)**: projects are BOUND to the absolute creation path (the write-once journal-root binding — a landed PERSIST contract; measured via the CLI + witnessed); a pre-generated project inside a MOVED alpha refuses typed `journal-root/location-mismatch`. The M5 exit demonstration is UNAFFECTED (its legs create a project on the clean machine); the exposure is the first-run guide's shipped-project step. The option space recorded in ALPHA-PORTABLE.md: (a) ship no pre-generated project (the m5d interim — the guide's import-from-scratch path), (b) a first-run bootstrap in the hub, (c) a relocation/rebind feature (a PERSIST-contract change). FIRST-RUN.txt's "works on any copy" sentence measured FALSE — **fixed by the seat in the companion commit** (the priority-7 law: a doc that lies is a defect; the measured truth landed). Seat-verified: diff read all 5 files; teeth ×2 digit-for-digit (the identity gate neutralized → the diverged-mesh witness RED; the repo-target guard neutralized → the repo-tree witness RED); gates fmt 0 + clippy ws 0 + headless clippy 0 SEPARATE; the E10 headless gate VERBATIM green (headless lib 134 UNMOVED, graph clean, parity byte-identical); MEASURED heavy g1 **644/48/59** exit 0 zero failures workflow-verbatim (raw log logs/m5e-heavy-g1-be3170c-seat.log). Companion `b364251` FROM MEASURED ACTUALS: g1 637→**644**, ignored 47→**48**, heavy sum 996→**1003**, ignored sum 68→**69** (result lines 59 + the census 81 + the g2/g3 pins unmoved) — **THE LANE'S RETURN CARRIED A STALE SUM SLIP (1002 — computed from its survey-time 643 prediction; the true 644-measured sum is 1003, and the ignored-sum move 68→69 was missing from its list entirely): both corrected by the seat from actuals, the epoch-28 run-the-selftest lesson's exact class (the second seat-caught arithmetic slip this seat — the m5a 976-vs-986 precedent repeating); the selftest ALL GREEN pre-push**. Report reports/m5e-be3170c.md. **THE M5 CHAIN COMPLETE — the exit-demonstration prep is DONE**: the owner's clean-Windows walkthrough (ALPHA-PORTABLE.md's checklist — the machine, the first run, the sample legs, the import leg, the refusal legs, the headless checks, the semaphore-replacement validation BOTH branches [owner-rig], the distribute gate §4 verbatim); DISTRIBUTING stays closed; the morning report (§5) is the handoff.
- **16:39Z** — **imp1 LANDED (PR #139, 20/20 verified job-by-job, run 46690447277, main `768a97b`) — THE IMPORTER SLICE-BOUNDS HARDENING: the owner's external-audit MATERIAL defect closed before the walkthrough + THE TWO 2026-12-02 AUDIT-RULING RECORDS (record-only)**: provenance — the owner's personal-machine opencode session audited the overnight chain (the independent verification event of 2026-12-02 morning his-local: verdict TRUTHFUL, every load-bearing claim verified adversarially incl. its own Windows runs; ONE MATERIAL DEFECT + minors + the m5e recommendation on file; forwarded to the relay 2026-12-01 ~15:35Z, the directive + the rulings on file in the campaign logs). **The defect** (seat-verified on-tree at c8fd15c before dispatch): the glTF importer's unchecked `count * element` at the accessor slice bounds — app/gltf.rs :1822 (inside `data_at.checked_add(...)` — the ADD checked, the MULTIPLY not) and :1837/:1841 (the view-pairing comparison + the message recompute) — a crafted GLB declaring an accessor count near 2^62 over a 12-byte element wraps the product to 0 in RELEASE, slips past BOTH bounds checks, and panics the editor at `Vec::with_capacity` capacity-overflow (:1468/:1508); DEBUG panics at the multiply ('attempt to multiply with overflow') — why CI's debug legs and the 19 m5a witnesses (never fed counts near the domain) never saw it; the parser's own :790/:844 checked sites are exactly why a legitimate parsed u64 count reaches the wrapping multiplies. The na3 never-panic law (no panic on any public path with user-chosen file bytes) admits no exception. **The fix** (the owner's prescription): `span = count.checked_mul(element)` → typed `ImportRefusal::Subset`, computed ONCE, reused at both consuming sites AND in the messages (the unchecked message recompute gone); the :1821 offset add + the read-extent add closed with `checked_add`; the :1349 view check restructured onto its checked sum; bounded-upstream proofs for every other magnitude site (the decode loops, the capacities, the base64, the container split) in the report. **RED first** `76d367a` (the count-domain witness: the crafted 2^62 count over the real quad buffer, hermetic in-test GLB via the battery's own helpers — panicking the multiply at the base; GREEN at the tip: the typed refusal message-exact, w/ the 2^60 boundary neighbor keeping the honest runs-past-the-buffer message — the check discriminates, not just moves the boundary). Seat-verified (the orchestrator, never the lane's report): diff read COMPLETE (6 files +169/−32 exactly the grant — no weakening, no unsafe, no deps, no API change; region.rs comment-only; the ruling records faithful w/ verbatim provenance); teeth digit-for-digit (the checked multiply neutralized → the witness RED at the exact panic shape → restored byte-identical → the full lib 307/0/1 GREEN); gates SEPARATE all 0 (fmt; clippy ws; clippy SHELL-15 headless); the headless lib **134 UNMOVED** (the witness presentation-gated); replay_fixture 4/4 + sample_alpha 4/4; the E10 parity VERBATIM (a==b PARITY-OK, PINS-MATCH engine=6504123a47cab66f state=937bd3b6f56f07e0); **SEAT-MEASURED heavy g1 645/48/59 EXIT 0 zero failures** (the workflow-verbatim pair incl. the --doc leg, fresh dir; raw log logs/imp1-heavy-g1-4323017-seat.log; the lane's own run agrees digit-for-digit; the lib leg 307/1 = 306+1). Companion `43db6d7` (g1 644→645, the heavy sum 1003→**1004**; ignored 48 / result lines 59 / census 81 / headless 134 all UNMOVED — the AUDIT-4 three-literals lesson; **the selftest caught the seat's missed aggregate mirror pre-commit** — the third recorded instance of the designed catch firing on the seat, the m5e sum-reference class — all green 89/0 + the docs gate green BEFORE the push, the epoch-28 lesson). **The riding minors** (the audit's list): the ALPHA-PORTABLE stale never-edited-FIRST-RUN paragraph corrected to the m5e truth; FIRST-RUN.txt's import step carries the location-binding caveat UPFRONT (the full statement stays in "Where data lives"); the region.rs oracle's debug-only `should_panic`-in-release documented as intended (comment-only, zero product impact); the bounded O(n²) duplicate-member scan noted at its site. **The two 2026-12-02 rulings, RECORD-ONLY** (OWNER-DIRECTIVE-2026-12-02-audit-rulings.md, "I agree with both"): (1) the m5e location-binding RATIFIED — (a) ship-no-pre-generated IN FORCE for the alpha, (b) the first-run bootstrap RULED a POST-ALPHA product feature (the EDITOR-ROADMAP later-work row landed, queued behind the distribute gate), (c) REBIND REFUSED (the write-once binding's trusted-admission guarantees not traded; the copy case stays the pp_b1 isolated-provenance join) — ALPHA-PORTABLE :284's options paragraph became the ruling w/ provenance; (2) journal/ops presentation-gating RATIFIED as a POST-ALPHA cleanup lane, QUEUED not dispatched (un-gate app/journal.rs + app/ops.rs the play.rs always-compiled class; keep inspector/outliner/hub gated; E10 re-pins from measured actuals AT that lane) — the considered choice + the audit-named asymmetry (commit-side eviction capped at OP_HISTORY_DEPTH 128 newest pairs vs redo-side combined cap 256) recorded alongside UNCHANGED in DECISION-M4-journal-as-undo.md. **Neither ruling authorizes a lane today**; both ride this PR as records (the #120 docs-outside-the-paths-filter fold). Full report: ~/postrust-logs/review-campaign/reports/imp1-4323017.md; the raw logs logs/imp1-red-witness.log + logs/imp1-heavy-g1-4323017.log + the seat copy. **The owner's clean-machine walkthrough proceeds on the FIXED exe.**
- **18:0xZ** — **wf1 LANDED (PR #140, 20/20 verified job-by-job, run 46705662432, main `5c9d9d9`) — THE WALKTHROUGH FINDINGS: the front door (the owner-ruled E11 CLI-contract change) + the vcruntime fourth entry (both findings OWNER-RATIFIED, the LIVE rig walkthrough's first double-catch; the directive on file as OWNER-DIRECTIVE-2026-12-02-walkthrough-findings.md)**: five files +391/−121 (`623f1b7` RED → `4c61cbc` impl → `5aea367` docs → `50716b5` companion + the sample/README doc-truth touch-up). **The front door**: zero arguments OPENS THE HUB in presentation builds (the no-mode arm cfg-split: presentation+sqlite → `Command::AppHub` [the hub unchanged, the title already PostRust]; presentation-without-sqlite → the feature refusal mirroring `--app`'s; headless → the E10-vocabulary typed refusal naming the build, the remaining modes, and `--stdin` — never silent stdin); `--stdin` carries the workbench prompt behind its explicit flag (an option-less mode keyword — typo'd options refuse loudly); positional junk falls through to the same destination (the considered minimal change, recorded); the user-facing Sektor7 surfaces corrected to PostRust (the stdin banner, the help/usage — the classification table in the lane report dispositions EVERY crates occurrence: the workbench/demo/API-metadata/historical rows stay per recoverable-by-SHA); the console subsystem KEPT (a considered choice recorded at `main()` — terminal output is workbench load-bearing, the console window behind the hub a known cosmetic; GUI-subsystem = a POST-ALPHA owner decision on file); FIRST-RUN step 1 becomes TRUE with no edit (the point). **The vcruntime fourth entry** (ruled SHIP-IT beside the exe, the loader's documented application-directory-before-System32 search order, no toolchain change): ALPHA-PORTABLE's copy list gains `vcruntime140.dll` (~90 KB, the one non-in-box dynamic-CRT piece — the rig's import-table scan), the CRT paragraph RESOLVES w/ the loader reasoning + the LICENSING NOTE (a Microsoft redistributable file under the VC++ Redistributable terms, recorded beside the MIT/Apache tree) + the honest verification boundary (documented search order, NO System32-absent claim), the recipe's step 3 = the vcruntime copy (SOURCE: the build machine's System32, same-or-newer than link-time), the SHIPPED alpha carries NO sample-project (the m5e ruling (a) — the generator stays as the opt-in fixed-path tooling record), FIRST-RUN's map reconciled (+vcruntime140.dll, −sample-project, the refusal legs re-pointed to the user's project), the walkthrough checklist renumbered (the front-door step 2 w/ the pod-witness/rig-re-verification boundary; the import-from-scratch step 3; the distribute gate now step 7). **RED first** `623f1b7` (all four legs: default bins 16/2F, corpus 25/2F, headless bins 10/2F, headless_surface 4/1F — the finding's exact Sektor7-banner shape in the failure output). Seat-verified (the orchestrator, never the lane's report): diff read COMPLETE (5 files line-by-line + the classified sweep); teeth digit-for-digit (the AppHub dispatch neutralized to Stdin → `zero_arguments_open_the_project_hub` FAILED at the exact assert → restored byte-identical → lib 307/0/1 + bins 18/0 GREEN); gates SEPARATE all 0 (fmt; clippy ws; clippy SHELL-15 headless); the headless lib **134 UNMOVED**; the E10 headless counts **12 bins / 5 surface** (the predicted +2/+1, measured, never workflow-pinned); replay_fixture 4/4 + sample_alpha 4/4; the E10 parity VERBATIM (PARITY-OK, PINS-MATCH engine=6504123a47cab66f state=937bd3b6f56f07e0); **SEAT-MEASURED g1 647/48/59 + g3 257/7/20 EXIT 0 zero failures** (the workflow-verbatim pairs, fresh dirs; raw logs logs/wf1-heavy-g{1,3}-5aea367*-seat.log — the lane's runs agree digit-for-digit). Companion `50716b5` (g1 645→647 + g3 255→257 w/ the full history comments incl. the DELIBERATE-OWNER-CONTRACT-CHANGE rationale; the heavy sum 1004→**1008**; ignored 48/7, result lines 59/20, census 81, headless lib 134 all UNMOVED; the README snapshot; the selftest chain + the aggregate mirror) + the seat's doc-truth touch-up (sample/README.md's three stale pointers — the generation is the opt-in fixed-path form per the generator section, the lane's flag dispositioned); selftest 89/0 + docs gate green BEFORE the push. **Part-2 verification**: the assembled-directory fingerprint selftest green at the recorded pins (the Linux analog — the exe + the mesh + the guide; the DLL is the Windows-only fourth entry, documented not faked); the rig side re-builds + re-assembles the four-entry alpha + re-verifies the front door as the walkthrough's CLOSING step (the owner's session, never the relay's — no packaging automation per §1e). Full report: ~/postrust-logs/review-campaign/reports/wf1-5aea367a7ec75713a140028a5a74fd7482ee1571.md; the raw logs logs/wf1-red-*.log + logs/wf1-heavy-*.log. **BOTH WALKTHROUGH FINDINGS CLOSED — the alpha re-assembles rig-side.**
