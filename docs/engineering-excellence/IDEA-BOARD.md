# Engine idea board — the campaign record's deferred items

**What this is (bonus-wave lane bc3, 2026-11-29, base `aad7bf3`):** a truthful INDEX of
every item the project-review campaign (38/38 findings closed + audited, AUDIT-1..11)
explicitly deferred — the register rows' `owner-rig:` and `follow-ups flagged:` fields,
the DECISION docs' parked boundaries, and the lane reports' flagged engine ideas. Each
entry restates the record (WHAT / WHY / THE BAR / POINTERS); **nothing here is a new
promise or a new design** — work starts only when the owner dispatches it. The
owner-ratified FORWARD plan is the future-work pair
[FUTURE-APP.md](FUTURE-APP.md) and
[FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md) with its decision record
D-EE-13 in [DECISIONS.md](DECISIONS.md) (see §5) — this board is the campaign-record inventory
beneath it, not a rival of it.

**Pointer convention (inherited from the register):** `reports/<name>.md` and
`logs/<name>.log` lived in the campaign logs directory
(`~/postrust-logs/review-campaign/` on the previous pod, gone with it), OUTSIDE
this repository; everything else is in-tree. This pod's successors:
coordination state at `~/orchestration/state.md`, service logs under
`~/.local/state/opencode/`, scratch under `/tmp/opencode`. Row references (`R4`, `E8`, …) are [REVIEW-REGISTER.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fbf706e6159b6d555faa66875a865a1cf90/docs/engineering-excellence/REVIEW-REGISTER.md)
rows; `D-*` references are this campaign's `DECISION-*.md` docs in this directory
(the standing program decisions D-EE-* live in [DECISIONS.md](DECISIONS.md)).

---

## 1. Owner-rig device bars — the rig is the authority

Device behavior that cannot be verified on the pod (no physical GPU here; a
software-Vulkan lavapipe stack was installed mid-campaign solely for CI-parity
verification of named batteries). THE BAR for every entry in this section is
the owner's rig (RTX 5070 Ti + Windows) — the campaign landed the source-level halves
and named these bars; nothing below was chased in-campaign. Environment
fact (the 2026-12-01 rig session): the rig's NVIDIA Win32 driver does not
implement `VK_EXT_headless_surface` — the offscreen route is
lavapipe/CI-only; the rig route is `SDL_VIDEODRIVER=windows` (the real
driver, real windows).

| # | Item | WHAT / WHY | THE BAR (owner rig) | POINTERS |
|---|---|---|---|---|
| 1 | G2/R6 FrameSubmit-fault witness | End-to-end transactional-admission witness on a validation-enabled device: prefilled capture destinations, request both on a visibly different frame, exercise the `FrameSubmit` fault knob — both takes pending, then the new frame after retry; color-only / shadow-only / submit-success/present-deferred arms. | Validation-enabled device run, both takes' dispositions observed; the audit's acceptance verbatim. | Register R6; `reports/review-g2-5a385c7.md`; AUDIT-1 notes |
| 2 | G1 FrameSubmit-fault exercise + surface bars | The same fault exercise against the landed capture-publication boundary, plus the exposed-vs-occluded capture comparison (`Clipped` vs `Unclipped`, the D-G1-2 A-vs-B evidence) and composite-alpha capability tables across drivers (incl. any without `OPAQUE`). | The D-G1 owner-rig bars 1–4; if the rig finds a driver misbehaving unclipped reads, decision D-G1-2 flips to option (B) as the named fallback. | Register R1/R3; [DECISION-G1](DECISION-G1-capture-publication-and-surface.md) "Owner-rig bars"; `reports/review-g1-bcfe042.md` |
| 3 | G1 D-G5-3 composed-path visual calibration | The composed path's presentation encode re-baseline was EXECUTED CPU-side (`c205fb8`, six oracle sites + the OETF arithmetic verified by AUDIT-11); the rig remains the calibration authority for the on-device VISUAL delta itself (mid-tones brighten: linear 0.5 → byte 188, 0.18 → 118). | On-device confirmation of the intended delta **OWNER-CONFIRMED 2026-11-30** (the rig session's maximal-composition `--post` free-look run, 16,157 frames validation-clean — [RIG-SESSION-2026-11-30](RIG-SESSION-2026-11-30.md)); the receding-checkerboard capture during subpixel motion (G5's bar, next row) remains open. | Register R2/R1; [DECISION-G5](DECISION-G5-color-and-sampling.md) D-G5-3; `reports/audit-11.md` |
| 4 | G5 display/sampling device bars | The display delta on a live surface; a device world-material chain (sRGB decode-once at sample, trilinear + offline mips); the sRGB-attachment post generation (§3.3); the receding-checkerboard capture. | Visual confirmation on the rig **OWNER-CONFIRMED 2026-11-30** (the same run — [RIG-SESSION-2026-11-30](RIG-SESSION-2026-11-30.md)); the world-material chain and the sRGB-attachment post generation remain asset/future-gated; the receding-checkerboard capture remains open; capture/digest comparisons per the ratified contract. | Register R2; [DECISION-G5](DECISION-G5-color-and-sampling.md); `reports/review-g5-b65c133.md` |
| 5 | G3 planar shadow depth + capture byte-identity + `cascade_for` retirement + `Option<SceneBounds>` evolution | The shadow-bounds half's device legs: planar shadow-depth behavior, capture byte-identity of the shadow path, retiring the legacy `cascade_for` wrapper once `try_cascade_for` is device-proven, and the bounds-type evolution. | Device-proven `try_cascade_for` before the legacy wrapper retires; byte-identity captures. **DEVICE-PROVEN 2026-12-01** (render_shadows 4/4 in 2.36 s; captures byte-identical on device — 262,144 B, 0 mismatches per slot, through the typed drop and the post-drop map — [RIG-SESSION-2026-12-01](RIG-SESSION-2026-12-01.md)); the legacy `cascade_for` retirement is thereby AUTHORIZED. | Register R5/R9; `reports/review-g3-7cd230f.md`; AUDIT-5 notes |
| 6 | G4 replacement-peak + palette census | A device scene-replacement peak run against `resident_device_bytes` (the SceneLedger publish/retire/reap cycle under real fence timing), and the variable-stride palette census interactions (§3.5). | Measured peak bytes ≤ the ledger's bound (old + new ≤ 2 generations); the census rows. | Register R4; `reports/review-g4-9034cd9.md`; AUDIT-7 notes |
| 7 | G6 skinned-vertex GPU comparison + census_composition | GPU skinned-vertex color/shadow comparison vs the CPU oracles; the `census_composition` rig run; Windows count confirmation. | GPU/CPU agreement on the rig; the census battery green. | Register R8; `reports/review-g6-3cbddb5.md` |
| 8 | G7 pose-half span writes | The G4 F-2 fence: `skinned_draw.rs`'s compiled `MATERIAL_COUNT` descriptor-family territory. G7 shipped revision-gated whole-region writes (span machinery recorded + measured, never engaged). | Engaging the pose carve's span writes is renderer-side work gated on rig evidence (descriptor-family rebuild). | Register R7; `reports/review-g7-e85ddd4.md` |
| 9 | G8 R10 acceptance battery on device | Three-arena growth, slow slot, >64 MiB stream, error-between-chunks retry; p99 / worst-frame / GPU idle / peak bytes; validation-layers runs; the rig ink gates (incl. the `census_attach` 2→1 re-pin, D-G8-5). | The audit's acceptance battery, run on the rig; the D-G8-1 chunk budget revisitable with rig evidence, never silently. | Register R10; [DECISION-G8](DECISION-G8-resource-growth.md); `reports/review-g8-d2c38cf.md` |
| 10 | P1 Windows MediumSource re-run | Real-I/O injection re-run against the integrated tree (the Linux seam is source-level; the Windows arm is the rig's). | The P1 battery green on Windows real I/O. | Register PERSIST-01; `reports/review-p1-ef238bf.md` |
| 11 | P3 Windows public-API re-run | The bound-backup/restore public-API arm on Windows. | The P3 gates green on the Windows rig. | Register PERSIST-02; `reports/review-p3-bf53c7e.md` |
| 12 | P4 matched-workload capture latency | Capture-latency confirmation on the rig at a matched workload (the JournalFrontier O(1)-handle half's device leg). | Latency rows recorded on the rig; no threshold was gated in-campaign. **CLOSED 2026-12-01** (capture median 2.738–2.877 ms / p90 2.808–3.367 ms FLAT across 8/32/128 publications; frontier bytes 608/1888/7008 linear; 0 journal bytes per capture — [RIG-SESSION-2026-12-01](RIG-SESSION-2026-12-01.md)). | Register PERSIST-03; `reports/review-p4-4fcb6eb.md` |
| 13 | P5 bloom/cadence calibration | The bloom/segment/cadence calibration is pod-measured only — the `[ASSUMPTION: pod-measured, rig calibration pending]` label; part of the five parked boundaries (§2). | Rig data point; may restate or extend the parked boundaries, never silently. | Register PERSIST-05; [DECISION-P5](DECISION-P5-idempotent-ledger-publication.md) §4; `reports/review-p5-137d0bc.md` |
| 14 | S4 offscreen render smoke + Windows count | SIM-03's device legs: offscreen render smoke of the compacted-history domains; Windows count confirmation. | Smoke green on the rig; counts confirmed. **CLOSED 2026-12-01** (history_retention 9/9 in 3.79 s; Windows count 9/0/0 = the CI pin — [RIG-SESSION-2026-12-01](RIG-SESSION-2026-12-01.md)). | Register SIM-03; `reports/review-s4-369d42e.md` |
| 15 | S7 input-to-photon latency + smoothness | E9's display-run bar: input-to-photon latency on the target display (mouse-look and movement channels separately — the CPU half proves the look channel adds zero presentation delay by construction) and perceptual smoothness of the chase camera at 144/240 Hz (human check). | Perceptual confirmation **OWNER-CONFIRMED 2026-11-30** (the free-look run at the display's native cadence, uncapped — mouse-look same-frame, smooth — [RIG-SESSION-2026-11-30](RIG-SESSION-2026-11-30.md)); formal input-to-photon numbers not instrumented (no end-to-end latency tooling exists; the CPU half carries the by-construction proof). | Register E9; [DECISION-E9](DECISION-E9-interpolated-presentation.md) "Owner-rig items"; `reports/review-s7-857e2f9.md` |
| 16 | E8 fixed-camera pixel compare + frame-time percentiles | The static-range reuse is byte-identical by differential pin ⇒ pixel-identical expectation; GPU frame-time percentiles for the retained-vs-regenerated comparison; the resident route's device confirmation (§3.1). | Fixed-camera pixel compare on the rig; GPU-side percentile rows. **CLOSED 2026-12-01** (pixel compare + the encounter phases GREEN; the A/B byte-equality gate WIN32-fixed same-session in PR #123 — 0 differing bytes of 1,920,000, merged 20/20 at `da5b27d`; the GPU frame-time percentile half (retained-vs-regenerated) remains the follow-up rig item — [RIG-SESSION-2026-12-01](RIG-SESSION-2026-12-01.md)). | Register E8; `reports/review-e8-b2dd08d.md`; AUDIT-10 |
| 17 | X2 Windows git-worktree witness battery | The build-provenance watch set (linked worktrees, per-worktree HEAD, packed-refs) on git-for-windows — path comparisons through the canonicalizing helper, symlink/junction tolerant. | The 10-test battery green on the Windows rig. **CLOSED 2026-12-01** (build_provenance 10/10 in 0.67 s — linked-worktree resolution, branch-tip advance, packed-refs — [RIG-SESSION-2026-12-01](RIG-SESSION-2026-12-01.md)). | Register E5; `reports/review-x2-7d98fcb.md` §8 |
| 18 | X4 populated-route real-run series | The RouteSeries four-quantity split (poll-to-present / post-present / whole-iteration / paced interval) on a populated real route — no Vulkan on the pod; plus the delay-injection bias size on device. | Real-run series + bias rows from the rig. | Register E3/E12; `reports/review-x4-c0f57e0.md` |
| 19 | instanced_draws syncval under load (pod artifact) | The 23 syncval SYNC-HAZARD events in `instanced_draws` exist ONLY under pod load (P5 + measurements concurrent); the gate PASSED on the dedicated runner (run `46293900492`); present at base `74328f0` on the identical package set — NOT a campaign regression. | Owner-rig confirmation that the dedicated-runner behavior holds on real hardware. **CLOSED 2026-12-01** (render_instanced 8/8 in 18.09 s, real driver, validation ON, zero errors, byte-equal frames, skinning oracle max RGB error 1/255 — the pod's 23 SYNC-HAZARD events confirmed pod-load artifact — [RIG-SESSION-2026-12-01](RIG-SESSION-2026-12-01.md)). | LOG.md epoch-11 entries (defect D); `reports/audit-11.md` |

## 2. Parked boundaries (decision docs — ratification may extend, never silently)

The campaign rule: decisions proceed on the recorded choice and NEVER block on
ratification; the owner may restate or extend any boundary below. The one-line
what-needs-ratifying list lives in [NEXT-STEPS.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fbf706e6159b6d555faa66875a865a1cf90/docs/engineering-excellence/NEXT-STEPS.md) §4 (the ratification
queue).

- **P5's five parked owner boundaries** (preserved from the t13/t14 design, unchanged,
  still parked — [DECISION-P5](DECISION-P5-idempotent-ledger-publication.md) §4):
  1. the generic-append family gate for the confirmed-ledger domain;
  2. ledger tiering past the segment/sketch budgets (saturation REPORTED in stats,
     never silently accepted);
  3. the literal chain-reads streaming restage;
  4. the bloom/segment/cadence calibration
     (`[ASSUMPTION: pod-measured, rig calibration pending]` — §1 row 13);
  5. the journal decoded-history generational bound.
- **G8's revisitable parameters** ([DECISION-G8](DECISION-G8-resource-growth.md)):
  the 16 MiB chunk budget (D-G8-1, marked **Revisitable** — with rig evidence, never
  silently) and the scene-swap family boundary (D-G8-4, likewise **Revisitable** — the
  dynamic-count rebuild removes blockers one family at a time; §3.6).

## 3. Deferred engine ideas — determinism pins / wire bytes are the bar

Optimizations and contract extensions the record flags as future engine work. Per owner
directive 7: **the bar for any optimization is determinism pins / wire bytes** (device
bars = owner rig, §1). Each entry names its natural landing surface as the record does.

- **3.1 The unlit-material scene-contract kind + the E8 resident upload-once route.**
  LANDED (2026-11-30, the s31 lane, PR #93): `RegionStatics` — the unlit
  vertex-colored kind with the full typed admission (empty/nonfinite/ragged
  refusals) — plus the context-held resident upload-once route (retained
  through swapchain/pipeline replacement, fence-drained replacement, atomic
  install); both consumers switched (the E8 encounter + the M2 room).
  MEASURED: the encounter's statics 13,104 bytes/frame → 0 (once at attach;
  full frame 104,112 → 91,008), the room 3,456 once. The pixel-identity bar's
  CPU half (triangle-set differential) + CI half (the NEW A/B byte-equality
  lavapipe gate in `render_encounter`) landed; the rig half stays §1 row 16.
  The room's look is the facet-shaded concrete stand-in until the
  lit-material integration — DECIDED 2026-11-30 (the owner's evening
  ratification pass): the room's lit material composes on the ADMITTED
  LIT-TEXTURED LitVertex pipeline (RegionStatics stays the unlit/static
  specialist — no second lighting contract; the lit pipeline is the
  teeth-proven route with shadow/skinning composition and is where M5's
  imported glTF meshes ride anyway, so the room integrated through it
  survives asset import unchanged). Provenance:
  OWNER-DIRECTIVE-2026-11-30-evening.md (the campaign logs).
  WHAT (the original entry): an unlit vertex-colored material kind in the
  R4/G4 scene contract (admission
  admits lit textured Blinn-Phong `LitVertex` meshes only; the encounter's statics are
  per-vertex-colored `SceneVertex` through the unlit region pipeline) AND/OR a retained
  region-static range (today `render_layers` copies `world` into a per-frame mapped
  buffer every frame). WHY: the E8 resident route's measured prize — the statics still
  ride the per-frame submitted batch; the CPU-computed resident column shows the
  expected saving (13,104 bytes/frame at the authored scale — the statics drop out of
  the per-frame batch entirely). THE BAR: pixel-identity
  vs the byte-identical batch path (E8's fixed-camera compare, §1 row 16), capture/digest
  pins preserved, admission consumed never bypassed. POINTERS: register E8 + R4;
  `reports/review-e8-b2dd08d.md` (the flagged route + the resident-comparison table);
  `reports/s31-870738e.md` (the landing report, campaign logs).
- **3.2 G5 `staging.rs` pooled per-level mip copies.** WHAT: a per-level
  `StagingRecord::TextureCopy` extension (mip level + per-level offsets) so mip chains
  ride the pooled batched upload; today the chain form uses the retained per-object
  shape (own submit + inline wait — the census records the wait) and nothing reaches it
  (the grandfathered plan is single-level). THE BAR: byte-identical device contents vs
  the retained shape; census counters only from measured actuals. POINTERS: register R2
  follow-ups; `reports/review-g5-b65c133.md` flags; the G4 texture-role integration is
  the natural landing point.
- **3.3 G5 `build.rs`/`post_draw.rs` `_SRGB` post generation.** WHAT: a second,
  no-encode post shader generation selected at pipeline build, so `*_SRGB` swapchain
  attachments can be supported (hardware encodes on write; the shader must stay
  linear). WHY: the surface ladder currently REFUSES sRGB-attachment-only surfaces
  fail-visibly rather than double-encode. THE BAR: the D-G5 contract item 3 (exactly
  one display transfer per pair); swatch/accounting witnesses; no double-encode.
  POINTERS: [DECISION-G5](DECISION-G5-color-and-sampling.md) contract item 3;
  `reports/review-g5-b65c133.md` flags.
- **3.4 G5 `scene.frag` direct-path encode.** WHAT: the postless diagnostic path's
  display transfer (shader-side encode, same as post) — defined in the ratified
  contract but not landed (its capture baselines are today's "plain" byte-equality
  surfaces). THE BAR: a deliberate, capture-re-baselined movement (the D-G5-3
  precedent: reference calculation + matched capture before any golden moves).
  POINTERS: [DECISION-G5](DECISION-G5-color-and-sampling.md) contract item 3 (direct
  rendering); the composed-path overlay draw is the same item's other flagged half.
- **3.5 Variable-stride palette adoption (G4/G6/G7).** WHAT: the renderer's skinned
  shader computes per-instance offsets at a fixed 11-matrix stride (`* 11u` in
  `skinning.wgsl`); adopting per-skeleton strides (shader stride, carve sizing,
  `SkinnedVertex` palette bound on the GPU path). The animation-side data is in place
  (`joint_count()`, `pose_block_stride()`, `pack_pose_block()`, `MAX_PALETTE_JOINTS`,
  the bounded-palette joint-index refusal). THE BAR: the compatibility shape stays
  byte-identical until the adoption lands as one coordinated change; GPU/CPU
  skinning oracles agree (§1 row 7); G4/G7 census interactions measured. POINTERS:
  register R4/R7/R8 owner-rig fields; `reports/review-g6-3cbddb5.md` (the documented
  palette boundary); `reports/review-g7-e85ddd4.md`.
- **3.6 G8 scene-swap family generalization + the pose tier's versioned descriptor
  sets.** WHAT: the D-G8-4 boundary — `attach_scene` replacement currently keeps a
  typed refusal while any scene-binding pass family is live; the dynamic-count rebuild
  (the CA-14 design record's migration plan step 1,
  `docs/engineering-excellence/designs/CA-14-scene-contract.md`) removes blockers one
  family at a time. And D-G8-3's follow-up — versioned DESCRIPTOR SETS for the pose
  tier (new pools/sets per pose generation, the shadowed family's binding-5 sets
  included; the pure `VersionedBackings` model already carries the contract). THE BAR:
  rig ink gates pin the current set topology; retirement provable per-slot; the
  audit's "version backing buffers AND THEIR DESCRIPTOR SETS". POINTERS: register R10
  flags F-G8-1/F-G8-2; [DECISION-G8](DECISION-G8-resource-growth.md) D-G8-3/D-G8-4.
- **3.7 X2 CI archival wiring + the runbook `/2` vocabulary.** WHAT: the archival
  mechanism is available but unwired — a release pipeline can stamp
  `S7_BUILD_REVISION` / `S7_BUILD_TREE_STATUS` for archival artifacts; wiring it into a
  workflow is an owner/orchestrator call (CI files were outside X2's ownership). The
  hardware runbook's summary-field documentation (if ever written) should carry the
  `s6-soak-summary/2` vocabulary (git_dirty trichotomy + git_provenance disclosure).
  THE BAR: additive workflow steps only; the s6-evidence/2 package layouts untouched.
  POINTERS: register E5 follow-ups; `reports/review-x2-7d98fcb.md` §8.
- **3.8 S6 `STRATA=8` re-pinnability.** WHAT: the coarse grid's stratum count is
  re-pinnable as a one-const change (`GRID_OVERSIZED_CELL_STRATA`; the 16 m coarse
  cell = STRATA × the 2 m fine cell, power-of-two exact division). WHY: tuning
  the coarse/residual split against real roster distributions. THE BAR: the lane's
  matrix re-run (authored census FIRST — every shipped world under the base 128 gate,
  no authored result changes), differential results vs the linear path bit-compared,
  pins only from measured actuals. POINTERS: register SIM-08 flags;
  `reports/review-s6-f30c7ea.md`.
- **3.9 G4 F-5 receiver-material coherence doc.** WHAT: the receiver-material
  coherence documentation flag carried from the R4 landing (the material-resolution
  chain's documented contract). POINTERS: register R4 follow-ups;
  `reports/review-g4-9034cd9.md`. (F-1 verified clean, F-3 LANDED by G8, F-2's
  revision-gated half shipped with G7 — §1 row 8 is what remains of F-2.)
- **3.10 X3 remaining edge-as-state readers.** WHAT: the four demo files' readers still
  deriving state from transient edge conditions — **LANDED by this wave's bc2 lane**
  (merged `0684942`: 7 readers migrated to the `window_minimized` carry; 4 documented
  skips — the semantics X3 itself keeps edge-based, pinned by counted tests).
  POINTERS: register E2/E6 + BONUS-WAVE; `reports/review-x3-3223121.md`;
  `reports/bc2-b2f8661.md`.
- **3.11 P5 publication per-segment `rows.clone()` before `canonical_bytes`.** WHAT:
  bc5's F-3 (IMPROVABLE-PRICED, analysis-only): `author_confirmed_ledger` clones the
  per-segment rows before canonical serialization — ~11.5 MB avoidable copy at the
  100k-identity row (≈5-10% of the publication path at that scale). WHY: the copy is
  pure serialization staging; the canonical stream could be emitted by walk. THE BAR:
  the canonical byte stream byte-identical (the record identity is SHA-256 over it —
  any divergence changes every downstream fingerprint); the idempotency twins + the
  both-provider convergence witness green. POINTERS: `reports/bc5-optimality-review.md`
  §3.2; register PERSIST-05.
- **3.12 The F-1 combat twin (the alloc-pin discriminator).** WHAT: bc6 landed F-1's
  static half (the movement tick's entire priced win — merged `8c19f01`); the combat
  twin (`CombatantGrid::candidates`) is blocked BY DESIGN: engine-slice
  `combat_adoption::fire_roster_fallback_arms` pins the combat grid arm's per-query
  alloc count > 0 as its fallback-arm discriminator, and the path has no production
  call site (the Q04 seam). IF a production combat-grid query path ever appears: apply
  the same RefCell scratch discipline AND re-pin the adoption test's discriminator to a
  non-alloc signal in the same change (a deliberate, documented pin movement — never a
  silent weakening). THE BAR: candidate sequences byte-identical + the re-pinned
  discriminator demand-equivalent. POINTERS: `reports/bc6-082b4e7.md` (the blocker
  analysis); register SIM-08 + BONUS-WAVE.

## 4. Recorded limitations the campaign accepted (context, not promises)

- **S6 known costs:** two pre-existing machine-speed flaky tests at base under load
  (`npc_perception` census, spine class-index — green in isolation; the diff touches
  neither), and combat rebuild +2.9 ms/revision at K=1,024 megastructure churn (bounded
  by the coarse cap; no authored roster has oversized hitboxes). Register SIM-08 flags.
- **P4 documented tightenings:** the generation-mismatch refusal is a deliberate
  documented tightening (an untested external-pointer window), and the thread-local
  classification instrument is parallel-test-isolated by design. Register PERSIST-03
  flags; `reports/review-p4-4fcb6eb.md`.
- **E9 out-of-file camera reads:** the playable/combat/encounter demos' own camera
  reads were left authoritative (out-of-file adoption surface; the mode-mismatch snap
  covers their toggles). Register E9 flags; `reports/review-s7-857e2f9.md`.
- **The open `lane-t19-animation` owner question:** the stale pre-handover RUNNING row
  in [AGENTS.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fbf706e6159b6d555faa66875a865a1cf90/docs/engineering-excellence/AGENTS.md) (worktree t19, branch `ee/overnight-t19-animation` —
  integrate the preserved lane work or retire it under the clean-slate plan) — an open
  owner question the orchestrator never acted on without direction. Register
  coordination notes.

## 5. Owner future-work docs — the ratified forward plan

The owner + epoch-1 concluded the engine-future discussion; the pair landed on the
branch as `2e641b9` (additive, after this lane's base `aad7bf3`):

- [FUTURE-APP.md](FUTURE-APP.md) — the engine-app/editor product plan.
- [FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md) — the scripting ladder +
  dependency elimination.
- D-EE-13 (a new row in [DECISIONS.md](DECISIONS.md)) — the decision record for that
  forward plan.

These are the OWNER-RATIFIED seed content for future work (the owner's own words: add
all of it to the doc for future work). This board deliberately does NOT duplicate them;
§1–§4 are the campaign-record inventory the owner can draw from when executing that
plan. Links reconciled at integration: the future-work pair landed as `2e641b9`.
