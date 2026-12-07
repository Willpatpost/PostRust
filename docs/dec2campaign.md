# dec2 campaign log — December 2026 register execution

Resume-from-disk artifact for the dec2 execution session (owner brief
`OWNER-BRIEF-2026-12-03-DEC2-EXECUTION.md`, filed at
`~/postrust-logs/review-campaign/`). The lead session reviews and merges every PR;
the owner is veto-holder; this session never merges. Register of record:
`docs/dec2consolidated.md` (merged via PR #142 at `dacde49`). Rulings:
`docs/dec2rulings.md` — never edited here.

**Base at C0 start:** `origin/main` = `1aef8bbf54bd0e325ac53b24ed90b58ed23fec14`.
**Landing constraint (resolved):** PR #142 MERGED 21:29:55Z (`dacde49`) and
PR #143 (the rig-lead-owned `docs/GLM*Dec2*.md` glob fix) MERGED 23:10:30Z
(`164f9dd`). The sequencing condition is MET — docs-only dec2 PRs now fire the
full CI matrix from `main`. Standing rule remains: re-check `origin/main` right
before every landing and merge it into the lane branch; the workflow file is
never touched here (`.github/workflows/engine-ci.yml` is one-writer,
rig-lead-owned). C0 landed as **PR #144** from head `fbfbf211` (merge
`83d99e9`; the branch's `a4baaae` commit's run was cancelled; carrying
`164f9dd`).

## Lane register

| Lane | Item (register row) | Branch | PR | Evidence summary | Status |
|---|---|---|---|---|---|
| C0 | Completeness sweep + baseline manifest (`docs/dec2baseline.md`) | `ee/dec2-c0-baseline` | **#144** merged (`83d99e9`) | Sweep S-01..S-07; fmt/clippy/selftest/docs-gate 0; shards 2,033/2/48 + heavy 1,008/69/93 + renderer release 398/0/9 + headless E10 all match pins; fingerprint/save double-runs identical; forced dead-code census; physical/nonblank census | merged |
| C1 | Current-truth docs F-04..F-15 + F-17 (F-08 doc-truth half only; persist boundary, batch-domain prose, front door, roadmap, renderer prose, audio/encounter/composite headers, semantic anchors) + standing destructive-path doc-vs-code sweeps | `ee/dec2-c1-doctruth` | **#149** merged (`dc9896f`) | Synced through `70b3f2e` (#146 merged); fmt/clippy/selftest/docs-gate 0 at the synced tree; G2: engine-renderer 409/0 (debug binaries) + composite 1+14/0 + encounter_world 33/0; `render_glyph_atlas` 0/0/1 (Vulkan+validation drawable, CI/rig leg); no pin/count/fingerprint/save changes (comment/docs-only). F-08 behavioral remedy is CD-03/BLOCKED-ON-OWNER; reviewer M2/L1 and sweep/sibling packets adjudicated in-row; merged 2026-12-04T04:07:51Z → main `dc9896f`, merge-commit CI 20/20 | merged |
| C2 | Dead surface F-18/F-19/F-21 + C0 compiler-confirmed items | `ee/dec2-c2-dead-surface` | **#147** merged (`705fb34`) | at `4572362`: F-18/F-19 forced diagnostics gone; F-21 CA-14 record relocated byte-identically + marked provenance; shard/heavy/fingerprint/save pins exact; B.6/F-21 annotations integrated by C1; merged 2026-12-04T03:10:37Z → main `705fb34`, merge-commit CI 20/20 | merged |
| C3 | Lint/suppression narrowing: F-03, F-20, F-30 seen-sets, F-31 test-support, F-27 wording, v1 near-mask ordering + the two C1 file-handoffs below | `ee/dec2-c3-lint-narrowing` | **#148** merged (`ebbaabd`) | coordinate with pp2c (`ee/pp2m-mac-stack`, engine-renderer): no shared-file interleave; if F-03 lands first, new renderer code carries SAFETY comments; #148 landed F-03/F-20 + the F-15 assets.rs handoff 2026-12-04T03:33:27Z → main `ebbaabd`, merge-commit CI 20/20; the F-13 renderer-Cargo comment and the `vulkan/pipelines.rs:2092` old-path comment did not ride #148 (settle record below); F-27 landed via #175 (`f04964d`, 2026-12-05T01:11:46Z, comment-only `collision.rs`/`adversary.rs`); the v1 near-mask ordering via #176 (`03054c6`, 2026-12-05T01:41:13Z, the mask bound moved to the read ahead of the 1,000-element column walks); F-30 via #182 (`ee93a1b`, 2026-12-05T11:57:57Z, both head-down descents carry seen-sets); F-31 unlanded, queued behind the engine-ci.yml one-writer order | F-03/F-20 merged (#148); F-27 merged (#175 → `f04964d`); v1 near-mask ordering merged (#176 → `03054c6`); F-30 merged (#182 → `ee93a1b`); F-31 queued (the pen order) |
| C4 | Structural splits in CD-02 order: `engine-shell/src/audio.rs` (+CUES generation, F-28/CD-13), `crossing.rs`, `app/hub.rs`, remaining §2.4 candidates, `spine.rs` last | `ee/dec2-c4-audio-split` (first) | **#151** merged (`08442bf`) | ownership map per file before each split; pure-move + byte-identity proof; the audio.rs split landed 2026-12-04T04:51:40Z → main `08442bf`, merge-commit CI 20/20 (root `engine-shell/src/audio.rs` + `audio/cue.rs` + `audio/device.rs`); the night set (2026-12-04) ruled the continuation: the `crossing.rs` split is #167 (content-PASS at `9cc50b8` — the pure-move multiset proof; the pure fold `9b63c4e` + CI 20/20; merged as `5e258b3`); the `app/hub.rs` split landed as **#178** (2026-12-05T02:18:05Z → main `016a80f`; the #167 crossing template — pure move + byte-identity proof, engine-slice 1025/0/69 exact at the folded head `5c94cf9`, census 20/20); glTF follows; the §2.4 candidates ride feature work; `spine.rs` last | audio split merged (#151); crossing split merged (#167 → `5e258b3`); hub split merged (#178 → `016a80f`); glTF + `spine.rs` queued |
| C5 | Control-plane/presentation hygiene: F-16/F-36 (incl. S-01/S-02); F-37/F-38 queued; owns `docs/engineering-excellence/README.md` + `AGENTS.md` | `ee/dec2-c5-ctrl-hygiene` | **#146** merged (`70b3f2e`) | at `9c77f85`: F-16/F-36 owned-file reconciliation + index rows; measured whole tree 349 tracked Rust files / 413,654 physical lines at `90e5026`; docs gate/fmt/clippy 0; S-01 census packet integrated by C1 | merged |
| Harnesses | Unified baseline runner/manifest; editor cold-start; input-to-present; audio-callback timing | `ee/dec2-harness-wbase` (first) | **#156** merged (`1c451c0`) | CD-05 stage 1 pod-side leg: `scripts/perf-baseline.sh` (708 ln) + `scripts/perf-baseline-summary.py` (841 ln, stdlib-only) orchestrate the EXISTING routes with the full dec2audit §8.4 manifest per run (the pool cache-replay dir refused by guard); artifact tree `perf-artifacts/d81f120/<host>-2026-12-04/`: 233 process executions across 38 routes (19 timing × cold+10 measured serial, 19 correctness/oracle), all exit 0, `defects: []`, every timing route with stable logical lines identical across all 11 processes; `w12-shell-soak` gates on its own assertions and exit status (no stable logical lines, per its manifest caveat), oracle double-runs byte-identical, pins unmoved (`engine=6504123a47cab66f`, `state=937bd3b6f56f07e0`, `save-len=1209`, `save-fnv=c6c1b46c7d21843b`); correctness in a mixed shape — the cargo-test batteries CI-verbatim (debug), the oracle/double-run routes (`w1-sim-double`, `oracle-save`, `oracle-fingerprint`, `w5-persist-demo`) and `w8-census-repack` on the release build (pins re-verified under release), the release performance curve stays reserved to the rig legs (the engine-core K-slope release-floor finding queued there — settled by the CD-05 session below: release curve PASSED, the pod floor absent on the rig); W6/W7 owner-rig captured (CD-05 session 2026-12-04, record PR #172); W10/W11 + the exact-10k W2 cell + the paired-60Hz W5 runner named-unavailable per the audit's wrapper boundary; `.gitattributes` whitespace-gate scoping for the raw captures (hand-written files stay fully checked); merged 2026-12-04T09:20:32Z → main `1c451c0`, PR-run 47303149896 CI 20/20 on the exact head, zero reruns; lead-verified in full (composition 473 artifact + exactly 3 non-artifact files, crates/ + .github/ diff 0 lines, both-direction `.gitattributes` negative control, cross-run identity spot-checks, gates re-run from the lead's own hand) | baseline runner + W-baselines merged (#156); W6/W7 + K-slope rig legs captured (CD-05 session 2026-12-04, record PR #172); the W10 audio-callback + W11 editor-cold/input-to-present harnesses + the measured session landed via **#180** (2026-12-05T03:21:30Z → main `2c15049` pod-side, the audio-teardown fix riding it — the d81f120 session's two AVAILABILITY holes closed; W11's physical sessions remain owner-rig); the W2 exact-10k cell + the W5 paired-60Hz runner baselined via #170 (`0142d8a`) — portfolio 12/12 |
| R2 | Editor data model D0–D3 | `ee/dec2-r2d0-contract` | **#150** merged (`cc27737`) | D0 design-doc lane dispatched (architect @ GLM `#max`; one new `docs/engineering-excellence/designs/` file + one README index row); D1 authorized by the morning ratification and LANDED as #168 (head `1e1948f`, main `d9ce2be`, 2026-12-04T23:33:36Z — merge-commit CI 20/20, zero-delta proven; the 36-witness document battery + the g1 684/heavy_sum 1045 re-pins live on main); D2 LANDED as **#184** (head `64191e5` after the Windows Os-32 cleanup-fix arc, 2026-12-05T17:08:52Z → main `7e873b3` — the `ProjectService` service boundary: the 12-witness service battery + the persist-composition law + the main.rs Project→ProjectService migration; the pen take g1 686→700 + slice 1027→1041 + seams 1047→1061 all measured; fix-head census 20/20 + the landing push run 47546121954 20/20); D3 OWNER-GATED at the R2 staircase gate; D0 landed 2026-12-04T04:30:29Z → main `cc27737` (`docs/engineering-excellence/designs/R2-D0-scene-document-contract.md`, PROPOSED-FOR-OWNER-RATIFICATION), head-branch CI 20/20 | D0 merged (#150); D1 merged (#168 → `d9ce2be`); D2 merged (#184 → `7e873b3`); D3 owner-gated (the R2 staircase gate) |
| R3 | M5 distribution gate beyond the pp chain: headless replay/sample checks; owner-rig leg prep | `ee/dec2-r3-prep` | **#154** merged (`ebaf6e3`) | pp chain owns pp1l/pp2m/pp1m/composed PR (cross-reference only); the owner-rig leg prep landed as `docs/engineering-excellence/R3-RIG-LEG-PREP.md` (Windows-walkthrough + physical-GPU checklist, anchor-verified by the lead) 2026-12-04T06:45:28Z → main `ebaf6e3` (docs-only — no push run by the engine-ci.yml push-filter design; gate = PR-run 47281647889 on the exact merged head `b839c26`, 20/20); #154 itself made no register edits — this row settled by the lead's post-#156 rows pass; the Windows-walkthrough + physical-GPU legs themselves are owner-rig-only | prep merged (#154); rig legs owner-rig-pending |
| R4–R6 | Gameplay triad / measured optimization / breadth | — | — | the night set (2026-12-04) unblocked the heads: the CD-11 implementing lane landed as **#179** (2026-12-05T05:26:08Z → main `87c7328` — §4.2 the strong reading + §4.3 the ChainVerified graduation, RED-first, the reclamation-cost delta measured); R4-1a (the Rust-native behavior seam) landed as **#181** (2026-12-05T09:37:47Z → main `ce8ffba` — `engine_core::behavior` + the gatehouse replay fixture, the frozen trace pin `8f6b490648326d26` unchanged); R4-1b/1c owner-gated (the owner names the driving interaction); CD-18 RATIFIED (07's budgets are the R5 acceptance gates); R6 stays per-item owner-gated | R4-1a merged (#181 → `ce8ffba`); CD-11 merged (#179 → `87c7328`); R4-1b/1c owner-gated; R5 budgets ruled; R6 per-item gates |

## Found, not in register (unrelated defects)

None yet. The C0 sweep findings S-01..S-07 are *register-completeness* findings
(routed to C5/F-36 or named lanes), recorded in `docs/dec2baseline.md` Part A —
they are not unrelated code defects.

## Session routing and events

- **Owner routing ruling (23:29Z, future spawned agents only):** lane agents that
  would have run Ergo (normal or hard) run `odu/glm-5.3-w4a8#max` explicitly;
  explore/read-only agents stay `odu/glm-5.3-w4a8#high`. The lead session stays
  Ergo#high. Per-lane start/end timestamps go in `[dec2]` LOG lines where
  convenient (the next hard lane doubles as a GLM#max vs pp2c A/B).
- **Worktree isolation (owner relay, binding):** one dedicated worktree per lane
  under `/home/coder/PostRust-worktrees/dec2-<slug>` created before any writes or
  gate runs; `/home/coder/PostRust` is never a write surface; one writer per file;
  measurement serialization stands; file-disjoint lanes run in parallel.
- **Sync checkpoints:** C0 branch merged `dacde49` at `8a8109f` and `164f9dd` at
  `0a80739`; landing head `fbfbf211` after the B.7 amend (the pre-amend
  `a4baaae` commit's run was cancelled), merged as #144 at
  `83d99e9`. C1 started at `164f9dd`, then fast-forwarded to `83d99e9` before its
  final gate run and campaign-log write.
- **C1 file-ownership handoffs (scale-out, 2026-12-04):** F-16 left C1 for C5
  (the pool dispatch names C5 owner of `docs/engineering-excellence/README.md` +
  `AGENTS.md`). Two C1 comment hunks likewise stay with C3's single-writer
  files: the F-13 `engine-renderer/Cargo.toml` dependency-comment correction
  (C3 edits that manifest for `[lints]`) and the F-15
  `engine-slice/src/app/scene/assets.rs` suppression-comment correction (C3
  narrows that `#[allow(dead_code)]`). C1's pre-notice source-comment set is
  FROZEN. One narrow post-notice F-08 doc-truth correction is permitted in
  `engine-core/src/audio_mix.rs`: engine-core is absent from the pool notice's
  sibling-owned read-only set, and the owner brief explicitly routes this half
  to C1. The lead's later sweep steer also routes the matching
  `sample/FIRST-RUN.txt` F-14 warning to this lane. Every other post-notice C1
  write is confined to `docs/dec2*` (sibling B.6/F-36 doc-side notes are
  integrated there). C2/C3 own subsequent edits to
  their named files, including `scene_description.rs` after C1's frozen
  F-09/F-10 hunks; the lead sequences the merges and each sibling syncs main
  before landing.
- **C1 independent review closeout (2026-12-04):** reviewer child
  `ses_dc14440f4ffeEvtd0VzknaigXB` returned M1/M2/L1. M1 (the required F-08
  doc-truth half) is RESOLVED in `audio_mix.rs`: the three "never a NaN" claims
  are now scoped to finite/guarded inputs and explicitly defer non-finite
  public-boundary policy to CD-03; no behavior or tests changed. M2 is
  REGISTERED FOR LEAD/FILE-OWNER ROUTING: `combat_demo.rs:1981-1985` still says
  the weapon HUD block includes "the other weapon's readiness sub-line", but
  the selected-only `WeaponHudLine` (`encounter_demo.rs:861-865`) and the
  rendered HUD have no such sub-line; engine-slice is read-only to C1 this wave.
  L1 is REGISTERED FOR THE SAME ROUTING: the zero-argument dispatcher also has a
  presentation-without-SQLite typed refusal (`main.rs:554-557`) that the
  three-branch prose in `engine-slice/src/lib.rs` and root `README.md` omits;
  the register's own three-branch wording carried the gap, so C1 does not
  silently broaden its frozen source/README set. Neither residual is claimed
  fixed by C1.
- **Sweep1 integration (lead steer, 2026-12-04):** the read-only sweep at
  `90e5026` returned 23 SOUND / 2 DRIFTED (one F-14 family) / 0 DEFECT. Its
  DC-sweep1-1 anchors are adjudicated into C1: the roadmap's three-state F-14
  wording was already repaired in this lane (`backup.rs:857-874` read-only
  validation + `pp_b1_backup` 17/0/1 at C0; exact-HEAD execution + owner
  decision open; power-loss durability separate), the restore-contract link now
  targets `restore_backup` `#L1407` and bound-root authorization
  `#L1420-L1434`, and `sample/FIRST-RUN.txt:182-185` now carries the same
  defect-fixed / owner-gate-open / exact-HEAD-execution distinction without
  weakening the user-facing warning. DC-sweep1-2 is recorded in
  `dec2consolidated.md`'s CD-11 evidence row: SQLite pass 1 is one transaction,
  so prefix-shaped absence there is always external degradation although the
  same unratified Option A/B/C tolerance accepts it; the local provider's
  genuine-interruption rationale does not transfer. Behavior description only;
  CD-11 remains **BLOCKED-ON-OWNER**, no option ratified or recommended by C1.
- **Sibling-return integration (lead steer, 2026-12-04):** C5 (`9c77f85`, PR
  #146) and C2 (`4572362`, PR #147) reached the lead's final-CI merge queue;
  #146 has since MERGED at `70b3f2e` and is incorporated into C1's synced base;
  #147 remained open at that sync. Both lane reports are filed under
  `postrust-logs/review-campaign/reports/`.
  C5's S-01 packet is adjudicated into `dec2consolidated.md` §2.4: the seven
  omitted source-census rows are now carried (4,603/4,467, 4,031/3,984,
  3,240/2,993, 5,759/5,477, 8,072/7,847, 7,533/7,340, 9,251/9,161), making the
  complete 19-row B.5 union; only `npc_memory` retains a structural-home pointer,
  no new split is implied. The GLM §15 variance records and `dec2audit.md:383`
  are annotated as historical/mixed-convention evidence with §2.4 as census of
  record; C5's whole-tree 349 / 413,654 at `90e5026` is recorded separately
  from the prior 348 / 412,786 event-time snapshot. C2's B.6/F-18/F-19/F-20/F-21
  confirmations are event-time annotated in `dec2consolidated.md`,
  `dec2audit.md` (all three old-path sites), and `dec2baseline.md`: the F-18/F-19
  diagnostics are gone at `4572362`, `discover_keyed_set` remains C3/F-20, and
  the CA-14 record's byte-identical relocation + provenance is complete on PR
  #147. The remaining `vulkan/pipelines.rs:2092` old-path comment no longer
  stays C3-owned — post-wave #153 repaired it (2026-12-04, merged at `39a22c2`)
  together with the `DECISION-G8-resource-growth.md:100` + `IDEA-BOARD.md:153`
  old-path repairs and the engineering-excellence README's CA-14 index row;
  C2's engineering-excellence old-path queue (outside C1 throughout) is
  cleared by the same landing.
- **Pool expansion (lead LOG 2026-12-04T01:26Z; overnight GO ~01:35Z):** C2,
  C3, C4 (audio first), C5, and the read-only sweep1 were dispatched at
  GLM-5.3 `#max`; shared build target `/tmp/opencode/dec2-pool-build`; one
  branch/PR each, lead merges on 20/20 CI without a per-PR owner wait (owner
  veto retrospective); CD-gated items stay BLOCKED-ON-OWNER. The C1 lane is
  unchanged (Ergo#high, owner exemption) and keeps `docs/dec2*` exclusive
  ownership.
- **Composed pp2 landing + C1 re-sync:** PR #145 MERGED 01:34:26Z; `main` =
  `90e5026` (macOS loader stack; renderer pin 409/0/9; shard sum 2044). C1
  merged `origin/main` at `90e5026` after the pool notice and re-runs its gates
  on that synced tree.
- **Subagent-depth empirical check (pool notice item 4):** the C1 lane's first
  post-config natural fan-out SUCCEEDED — a read-only reviewer child spawned as
  session `ses_dc14440f4ffeEvtd0VzknaigXB` on `odu/glm-5.3-w4a8#high` (no model
  restart needed). Its findings are integrated before the C1 landing; the
  lane's remaining direct gates stay serialized.
- **Settle record (sweep2-repairs lane, 2026-12-04):** the dec2 wave is settled
  — #141–#153 ALL MERGED, settled head `39a22c2` (PR #153 merged
  2026-12-04T05:48:37Z; push run 47276595952 on the merge head completed 20/20).
  Per-lane remainders at this write: C3's unlanded comment residues did not
  ride #148 — the `vulkan/pipelines.rs:2092` old-path comment landed via
  post-wave #153 and the F-13 `engine-renderer/Cargo.toml` dependency comment
  lands in this sweep2-repairs PR, while the F-15 assets.rs handoff did ride
  #148; C4's remaining splits (`crossing.rs`, `app/hub.rs`, §2.4 candidates,
  `spine.rs`) remain queued on their owner-gated dispatch ruling; R2's D1–D3
  are **BLOCKED-ON-OWNER CD-04** (D1 gated on the owner ratifying the landed
  `docs/engineering-excellence/designs/R2-D0-scene-document-contract.md` text);
  R3-prep's PR #154 merged after the settled head (2026-12-04T06:45:28Z → main
  `ebaf6e3`, merged into this lane's base before its gates). Source: sweep2,
  the settled-tree register audit (2026-12-04, tree `39a22c2`), whose RH-1/RH-2
  findings dispatched this lane.
- **Settle record (lead rows pass, 2026-12-04, post-#156):** the W-baseline
  lane's PR #156 merged 2026-12-04T09:20:32Z → main `1c451c0` (merge
  `4f304d3 8fbe129`; tree zero-delta lead-verified both sides
  `27341956df91bcd3576de87e79483099d6167737`; PR-run 47303149896 CI 20/20 on
  the exact head `8fbe129`, zero reruns; the merge-head push run is
  47305624520). This pass settles the two rows the landings left stale: the
  Harnesses row (planned/`—`/pending → the #156 merged facts in-row) and the
  R3 row (planned/`—`/pending → the #154 prep-landing facts in-row; #154
  itself made no register edits — its diff vs the settled head `39a22c2` is
  empty for this file — and the sweep2-repairs settle record above had carried
  the fact in its tail only). The lane's two disclosures are lead-accepted:
  the engine-core K-slope release-floor finding is queued for the owner-rig
  W6/W7 legs (the battery untouched — correctness ran a mixed shape: the
  cargo-test batteries CI-verbatim debug, the oracle/double-run routes
  (`w1-sim-double`, `oracle-save`, `oracle-fingerprint`, `w5-persist-demo`)
  and `w8-census-repack` on the release build, pins re-verified under
  release, its own comment reserves the release performance curve to the
  rig lane), and the summarizer dispersion re-fold was re-folded from intact
  raw samples (no raw byte touched). Remaining Harnesses items (editor
  cold-start, input-to-present, audio-callback timing harnesses) and the
  named-unavailable routes (W10/W11, the exact-10k W2 cell, the paired-60Hz
  W5 runner) await their follow-up lanes per the audit's wrapper boundary.
- **Owner-rig CD-05 session (lead-seat-executed under the owner's standing GO,
  2026-12-04, main `d2b0019`):** W6/W7 first physical capture + the K-slope
  release curve, every leg green. W6: the scripted maximal corner route
  (`--corner --populated --shadows --sky --post --wet --weather rain
  --day-night 240`) in the `perf-baseline.sh` trial shape (1 cold uncounted +
  10 measured, serial) — 11/11 exit 0, frame interval p50 16.67 ms (60 fps
  held; p99 ≤ 17.18), CPU frame work p50 ≈ 0.21–0.23 ms, GPU pass p50 ≈
  0.06–0.07 ms, peak RSS 164,308–164,604 KiB, rain/ripple digests and the
  Vulkan allocation census byte-identical ×11, validation 0/0; soak legs 4/4
  (`--soak 5 --real` 301 frames, `--soak 60 --real` 3601 frames max 16.79 ms,
  the 40 s demo-persist real soak PASS — registered 9920 · rejected 0, cohorts
  200/60/40/9600/20 full-ledger, terminal ticks 399/300 — and the recovery
  relaunch recovered at tick 399, closed at 429, conservation true). W7: the
  21-battery ignored set serial on the real driver, all green. K-slope
  (`witness_query_cost_is_flat_in_ledger_size`) run alone in release: PASSED,
  every ratio assert held — indexed flat 6.5→6.9 µs (1.06×), scan 28.7× growth,
  32× indexed advantage at 100k records; **the pod's ~100 µs release floor did
  not appear on the rig** — the #156-queued engine-core K-slope finding is
  settled by measurement. Comparability vs the d81f120 denominators
  (counts/digests/pins only — timings not comparable, no physical GPU on the
  pod): census-repack carve/mixes/skips/digests identical, the real-soak
  recovery chain byte-identical pod↔rig (recovered `e13e05f4e4dedddf`, final
  revision `5712b904d498e4fb…`), C0 oracle pins identical cross-pod. Record:
  `docs/engineering-excellence/RIG-SESSION-2026-12-04-CD05.md` (PR #172,
  docs-only; four honest notes recorded verbatim; raw artifacts at the ergo
  archive `cd05-rig-2026-12-04/`, 57 files). The phase-B free-look maximal run
  stays owner-gated (offered, not executed). Interleaved review queue: #168 and
  #170 verdicts posted (content PASS ×2; freshness folds + owed seats before
  any merge — and #163's seats/freshness + #167's rebase still owed by the
  pod).

- **D2 W11 service-boundary record (2026-12-05, `ee/dec2-d2`):** the
  R2-D0 §8 D2 stable workload is the `ProjectService` boundary, not a new
  timing harness. The existing W11 `new` / `open` / `move` arms drive the
  `--app` routes that now create/open/edit/save through the same service the
  hub consumes, and the `sample` arm composes its document/asset operations
  there too; the route's fresh-process cold-start, RSS/VmHWM, and
  path-stripped project/save-equivalence oracle therefore measure one stable
  service-boundary workload. The service battery carries operation and
  durability semantics. `perf-artifacts/d584443/...` remains the pre-D2
  measured denominator (the artifact is not rewritten); this lane claims NO
  timing delta. First usable frame, input-to-present, steady-state
  interactive, and VRAM remain named owner-rig absences — no interactive
  latency was measured on the deviceless pod. The companion D2 hotspot delta
  (hub split shape −19/+28/0, net +9 physical/+9 nonblank) is recorded in the
  register §2.4.
- **Night settle record (lead rows pass, 2026-12-04 night, post-#167):** the
  owner's night rulings arrived relay-delivered (armed relay, fired verbatim
  22:05:22Z; archived rig-side in the owner's local evidence store -
  `~/postrust-local-evidence/RELAY-2026-12-04-night.md`, moved 2026-12-06 from
  the ergo archive at machine cleanup - the ruling of record until
  the dec2rulings fold): **CD-18 RATIFIED** (07's budgets §7.2–7.8 are
  acceptance gates; 144/240 stay qualification tiers), **CD-17 CONFIRMED** (the
  W-union folds, no new rows), **the R2 staircase CONFIRMED** (D2 after the hub
  split, now that #168 landed). Five lanes dispatched, collision-free: the
  CD-11 implementing lane; the residuals wave (FIRST the #163 seats, then
  F-27/F-30/F-31/v1 near-mask, F-37/F-38, M2 — engine-ci.yml one writer at a
  time: #168's clippy seat → the #163 seats → F-37); the W10/W11 harnesses;
  the hub.rs split; R4-1a. Night landings: #163 merged OUT-OF-CHANNEL as
  `f83c0c2` 21:46:34Z (the fourth shared-account merge; content verdicted
  PASS, no revert; the two missing CI seats became the residuals wave's first
  item — #168's delivered clippy seat has since fulfilled the clippy half);
  #170 merged `0142d8a` 22:13:04Z by the lead (W2/W5 baselines in-channel;
  portfolio 10/12); #168 merged `d9ce2be` 23:33:36Z by the lead (R2-D1
  complete; 20/20 on the exact head; zero-delta proven; push run 47447717906
  green); #167's pure fold `9b63c4e` (payload-identity diff empty; 20/20 on
  the exact head) then merged OUT-OF-CHANNEL as `5e258b3` 23:56:16Z (the
  FIFTH shared-account merge; zero-delta proven post-hoc; no revert — the
  verdicted outcome; the lead's ordered merge aborted on its state re-check,
  no double merge). The original four-PR night queue is FLUSHED. This settle
  pass brings the R2/Harnesses/C4/R4–R6 rows current; the rulings fold in this
  same landing's `dec2rulings.md` + `dec2consolidated.md` edits (the night
  entry + the CD-04/CD-05/CD-17/CD-18 row annotations + the forensic entry at
  five).
- **Settle record (lead rows pass, 2026-12-05, post-#184 — sweep4 S4-1):** the
  morning wave is settled — #158–#184 ALL MERGED, settled head `7e873b3`
  (PR #184 merged 2026-12-05T17:08:52Z; the merge-head push run 47546121954
  completed 20/20). Dispatched from sweep4's S4-1 finding
  (`~/postrust-logs/review-campaign/reports/dec2-sweep4-7e873b3.md`); every
  merge fact re-pulled own-hand via the PR API (`gh pr view
  state,mergedAt,mergeCommit,title` — all MERGED, SHAs as cited in-row).
  This pass settles the five rows the wave left stale: the C4 row (hub split
  dispatched → merged #178 `016a80f`), the C3 row (F-27 #175 `f04964d`, the
  v1 near-mask ordering #176 `03054c6`, F-30 #182 `ee93a1b` landed in-row),
  the Harnesses row (W10/W11 dispatched → merged #180 `2c15049` pod-side
  with the measured session), the R2 row (D2 dispatched → merged #184
  `7e873b3`; D3 owner-gated at the staircase gate), and the R4–R6 row (CD-11
  #179 `87c7328` + R4-1a #181 `ce8ffba` merged; R4-1b/1c owner-gated).
  Per-lane remainders at this write: F-31/F-37 queue behind the
  engine-ci.yml one-writer order (the near-mask witness lane holds the pen,
  then F-31, then F-37 last per the ruled order); C4's remaining splits
  (glTF, the §2.4 candidates, `spine.rs`) queued on their owner-gated
  dispatch ruling; R2's D3 and R4-1b/1c owner-gated; R3's rig legs
  owner-rig-pending. Zero count movement (docs-only; the count-gate selftest
  green with md5 `f010bde4220025dc6fb31d94bbdd72b9` byte-identical at this
  tree).

## Cross-references (never edited here)

- pp program: `~/postrust-logs/review-campaign/STATE.md`, `LOG.md`, lane reports;
  pp2c live in `/home/coder/PostRust-worktrees/pp2m` on `ee/pp2m-mac-stack`.
- Rulings: `docs/dec2rulings.md` (lead-maintained). Owner rulings arrive as
  commits on main — pull before acting on a gated item.
