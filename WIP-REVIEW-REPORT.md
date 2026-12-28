# PostRust Foundations review

The [current implementation and measurements](docs/engineering-excellence/ENGINE-READINESS.md#checked-play-and-routing)
and [decision record](docs/engineering-excellence/DECISIONS.md#checked-play-consumers)
cover the follow-up to the snapshot below on [PR #358](https://github.com/Willpatpost/PostRust/pull/358).

The report below is frozen at [the December 24 snapshot](https://github.com/Willpatpost/PostRust/blob/97ceb77faded919a3f42e9a4df34a89592acf134/WIP-REVIEW-REPORT.md).
Its checkout instructions, missing targets and failed count gate describe that snapshot.
The subsequent [hosted run](https://github.com/Willpatpost/PostRust/actions/runs/52022214082)
passed all 28 jobs at `62511a10` (tree `d2860777f810ae857218b8135a180a0ff4bf3956`).
Use the PR checks for later revisions. Hardware qualification and merge approval remain separate.

## Historical review and gate report

Snapshot prepared: 2026-12-24T20:28:09Z
Branch intended for inspection: `ee/foundations-wip`
Base: approved origin head `1f24f2aec918ee99861de2f9e73d54255173c599` / tree `b494240f92929bd28717485a4e739d71aed7650b`

> **Final WIP review package.** The consolidated Linux non-count gates and their numeric exits are recorded below. The count-selftest result is preserved separately. This is not a pin change, native-platform sign-off, integration approval, or merge.

## 1. Purpose and publication boundary

This snapshot is a **work-in-progress review package**, not an approved integration.

The latest owner request was interpreted narrowly as authorization to publish current work for inspection on a personal machine. It is **not** interpreted as ratification of any platform pin map, numerical/default policy, replay/save format, dependency, cook cap, or merge. The following remain unchanged:

- `main` at `d586dc7c4b542cb24aa002d30074633c5217de64`.
- `ee/marquee-neighbourhood` at approved origin head `1f24f2aec918ee99861de2f9e73d54255173c599`.
- PR #358, which is OPEN, MERGEABLE/CLEAN, and unmerged. The 2026-12-24T20:33:31Z heartbeat readback recorded **28/28 passing checks with exit 0**.
- Every independent HOLD and owner gate described below.

The local integration branch additionally contains region commit `25953957a71f3b4599cd54549a2075a00e151bf1` / tree `e10a7a11d5847c760f136ec3ef4fcff36a08f4e7`, which is **not pushed**. The WIP branch starts from the approved origin head, not from that local commit, and applies the region delta together with the other current lane diffs.

No force-push, branch deletion, direct `main` write, or merge is part of this package. Will owns every subsequent merge.

**Scope inventory:** this branch includes every dirty Foundations product lane and the local region delta. Older Marquee-campaign worktrees with separate historical changes and gates were inspected but left untouched; they are not silently folded into this Foundations snapshot. The primary checkout had no local modifications. Thus “all work” here means the complete current Foundations review surface, not a claim that unrelated historical campaigns were integrated.

## 2. Snapshot composition and identity

### 2.1 Composition method

- Base: `1f24f2aec918ee99861de2f9e73d54255173c599` / `b494240f92929bd28717485a4e739d71aed7650b`.
- Seven patch inputs: world-residency, replay-validation, navigation-consumer, collision-authoring, lighting-animation, gameplay-editor, and play-performance.
- Temporary per-lane Git indexes were used to include untracked test files without changing the real lane indexes.
- All patches applied cleanly to `ee/foundations-wip`; there were no shared-file conflicts.
- Exactly **18 product paths** are staged before the report file is added.
- `git diff --cached --check` exits 0.
- Every consolidated source file hash matches the corresponding latest reviewed source hash.
- Consolidated patch at composition time: `ce732b885abefba5857fdf1550a39821ac3e04dc3e660633571617b9694dadec`.
- Composition evidence: `composition-verification.json` and `.exit=0`; all checks and all 18 source-hash checks pass.

Patch serialization can differ between review reconstructions and this consolidated `git diff --cached` representation. Notably, collision’s reviewed six-path patch is `cb434c8101f473879163e7b571023d841edf3e5ff2ab139821102e228274a8ff`, while this snapshot’s collision patch is `561ab0d0dcd31aad512951a6740dfe4e7a62a87e1239df7c24509f44c4811119`. The current source bytes, including collision test SHA-256 `caf5d149701f662a40d200f9933354503ca81f06792f4e49e7c0500fca09af8f`, match the corrected review. A hash difference in patch serialization is not treated as a source difference.

### 2.2 Product paths and source hashes

| Lane | Path | Source SHA-256 |
|---|---|---|
| world-residency | `crates/engine-slice/src/region.rs` | `3a62e74b9e191fcf76153592b8b3b9275a31bbb5b9f37700b0fc796ef299a61b` |
| replay-validation | `crates/engine-slice/src/main.rs` | `036a6df3ecdf997373d5e36e7ed6685c89a13d4fde4bc934a5f7c1982184a7ac` |
| replay-validation | `crates/engine-slice/src/replay_checkpoint.rs` | `53ba25777cccf19f339b500d18ec43fa2757cd3b043987a35a1ad3d9b91bf7ad` |
| replay-validation | `crates/engine-slice/tests/replay_seek.rs` | `c38a4eba0b7b1c1ac7e3be3ae8676f8e00ae5c694d8dabcc5f5ef01a3e5fa21b` |
| navigation-consumer | `crates/engine-core/src/navigation.rs` | `9cead1f05f5364bc7569fea05cd5680e214eda314d7bfb4a8ad794b85b7e413d` |
| navigation-consumer | `crates/engine-core/src/npc_locomotion.rs` | `95da26365370dc5b16f222f1ea4dd59ee96c239729c6088a87f71eb9f50c8473` |
| collision-authoring | `crates/engine-slice/src/app/hub.rs` | `d880fc106f5e6566ac4a6236b41b38b476b7a77ac7843cf919449de90caf28d6` |
| collision-authoring | `crates/engine-slice/src/app/hub/battery.rs` | `f7026beee48b63fcd046ba5edad9e27ddfe9afe276545dff104257eb064dcd03` |
| collision-authoring | `crates/engine-slice/src/app/hub/preview.rs` | `a663befc2c6a72179d12c75cd131c5167b725a5dbbf6ff0fe1cabfed7279d5a9` |
| collision-authoring | `crates/engine-slice/src/app/scene.rs` | `ac5373377b217812276de17023e049f3e37c5d2ac140436fc76d33668fa31a33` |
| collision-authoring | `crates/engine-slice/src/app/service.rs` | `bfc57f8e87a5002bfc4a03d44c441586e54c3049e9cc93ce829686dd653aae49` |
| collision-authoring | `crates/engine-slice/tests/collision_authoring.rs` | `caf5d149701f662a40d200f9933354503ca81f06792f4e49e7c0500fca09af8f` |
| lighting-animation | `crates/engine-renderer/tests/geometry_recorder.rs` | `17d425c6a133130f3872f1ace88cff1f02199562924ddef8ad9b116613d7c837` |
| lighting-animation | `crates/engine-slice/src/app/hub/run.rs` | `5276f0e93ee64836add3a7239359074208ab87ab12d2039c6521711b307baac2` |
| gameplay-editor | `crates/engine-shell/src/input.rs` | `4eb05a02d4191511474a11a2f48d598706b066c79cd53acfd5ac27343cc25925` |
| gameplay-editor | `crates/engine-shell/tests/input_dispatch.rs` | `e1c79d8f4c5242812f0ed2900f450be300e7467ddcbbfd6545b275742b1d101b` |
| gameplay-editor | `crates/engine-slice/tests/gameplay_editor.rs` | `e698a377b3c81434e8e55a3d66ddf5c5f1e70e02d12274fc1a570d5d6dacc7d8` |
| play-performance | `crates/engine-slice/tests/play_performance.rs` | `bac40178b64c57100346e2a82ac7687ba32eee24472663c224860ce8541f7409` |

### 2.3 Patch hashes generated for this snapshot

| Lane | Patch SHA-256 |
|---|---|
| world-residency | `5f57a9e6d716ccd4c72033ce5ca1c51becf212f158f07437c125f0e555d755d0` |
| replay-validation | `8441dd478bbd02796df3a768380d2c915f8a303e6cbfc90a9053450ecf342617` |
| navigation-consumer | `a98ae0ef385e0c2c4a057535c2d3d18b9a6b865a9ace20400c59850b08e8e0f8` |
| collision-authoring | `561ab0d0dcd31aad512951a6740dfe4e7a62a87e1239df7c24509f44c4811119` |
| lighting-animation | `077c7c354ac93030be7ace65b656134f22621d10fee36934853a238f6f4da6dd` |
| gameplay-editor | `18ebcaa92dc8305a951ce16c7fba2339aeee532b1f71880cea5638dfc2892659` |
| play-performance | `71096fb40b69cb73cfcc18df6a00ff99578edaf30eab8605958507f5ec58809c` |

## 3. Existing verification evidence (not a consolidated pass)

The following are genuine prior readbacks, but they apply to their individual lane bases, not to this new consolidated tree. Their counts must not be added together or used as consolidated pin actuals.

| Evidence | Result |
|---|---|
| Region composed count verification | Exit 0; corrected doc-inclusive Linux totals and all identity checks pass |
| Navigation `051-final-flash-readback` | Exit 0; PASS with 43 numeric sidecars; current diff/source/record hashes match |
| Replay `impl-078-final-handoff-readback` | Exit 0; PASS **105/105**, `failures=[]`; current diff/source hashes match |
| Replay independent reconsideration | **HOLD narrowed**: current-truth/validator and tree-erratum findings resolved for this reconsideration; command/native/platform/owner/integration gates remain |
| Collision `062-ca-final-readback-corrected` | Exit 0; corrected package and records verified |
| Lighting `impl-037` / `impl-038` | Both exit 0; repaired records and exact two-path diff verified |
| Play-performance `review-v2-006-final-readback` | Exit 0; 64 consistency checks |
| Gameplay external corrections | 36/36 consistency checks reported and recorded in current lane records |
| PR #358 hosted checks | 28/28 passing with exit 0 at the latest pre-composition check |

## 4. Lane-by-lane engineering status and gates

### 4.1 Physics battery — integrated at the approved origin head

**Implemented and published already**

- Writer commit `401d137ba9c17a710a9023dddaba80b4effd61b9` was cherry-picked as `de5b51ecb2dc423376dff954bdfc52d5ee5f39cd`.
- Count companions were published through `4ae1ddd2…` and Darwin-corrected `1f24f2aec918ee99861de2f9e73d54255173c599`.
- Linux core actual: **817 passed / 3 ignored / 26 result lines**.
- Hosted Darwin actual: **746 passed / 2 ignored / 19 result lines**, correcting stale `745/2/18` from hosted job `159484936250`.
- Linux aggregate: **2250 passed / 17 ignored / 53 result lines**.
- PR #358 currently has 28/28 checks passing and remains unmerged.

**Measurement limits that remain binding**

- The newer 101-sample module is first-step evidence without raw samples and is excluded from warmed claims.
- The older 64-sample harness is descriptive CPU-only evidence.
- Leg 47 reused the candidate executable; it is not an independent fresh-build comparison.
- No physical-GPU or hardware-performance claim follows from these CPU measurements.

**Gate:** no further product-source correction is required for the existing approved head. Any new change needs a new review and applicable platform evidence. Will owns any merge.

### 4.2 World residency / region — local product complete, platform companion HOLD

**Implemented locally**

- Local commit: `25953957a71f3b4599cd54549a2075a00e151bf1` / tree `e10a7a11d5847c760f136ec3ef4fcff36a08f4e7`.
- One file, `region.rs`: 376 insertions and 3 deletions; source SHA-256 `3a62e74b9e191fcf76153592b8b3b9275a31bbb5b9f37700b0fc796ef299a61b`.
- Adds checked, bounds-safe `below_summary_boundary` handling to the stale/duplicate capture guard. Out-of-domain IDs retain prior behavior; this is not a general certification of later summarization/fingerprint paths.
- The witness uses real `SessionCrossing`/T1 journal, compaction, publication, recovery, and director activation/install machinery, including exact/below-frontier IDs, boundary+1, other-region independence, duplicates, invalid-ID preservation, activation refusal without credit/level mutation, and v3/v4 byte/fingerprint identity.

**Evidence**

- Fresh `v2-005` workspace: exit 0, 168 result lines, zero failures.
- `v2-007` final record and `v2-010` readback: exit 0.
- Composed g1/g1-doc/g2/g3 and driver: all exit 0 with zero failed result lines.
- Correct workflow-equivalent Linux actuals:
  - g1 **1301/80/69** (1301 passed, 80 ignored, 69 result lines including the doc leg);
  - g2 **109/14/16**;
  - g3 **260/7/20**;
  - heavy **1670/101/105**;
  - target census **93**.
- Delta from prior pins: **+1 passed only**; ignored/result lines/census unchanged.
- The original driver omitted the doc result line and reported g1=68/heavy=104. That summary error is preserved in `composed-heavy-counts.json` and `composed-heavy-counts-driver-error-001.json`; corrected records are `composed-heavy-counts-corrected.json` and `composed-count-verification.json/.exit=0`.
- External STATUS/REPORT-v2 current-truth corrections and comprehensive consistency readback pass. Lane-local duplicate `eb5de26510bc76d41f06360349117c75707d4751` is patch-identical and will not be integrated separately.

**GATE — `REGION-PLATFORM-001`: workflow/count companions and integration are HELD**

Required before a real cross-platform companion or integration recommendation:

1. Native Windows and macOS g1 (including the separate doc leg), g2, and g3 workflow logs at the same composed head, with verbatim commands, raw output, unmasked exits, identity, and zero failed result lines.
2. Explicit owner ratification of the resulting platform pin map, followed by atomic workflow/selftest edits and independent review of the exact companion diff.
3. Rerun count selftest and all applicable formatting, strict Clippy, feature, docs, dependency, and locked-workspace gates, requiring 93 unique listed/tree targets and all negative controls green.

Why: Windows `1295` is only a standing-delta composition hypothesis, and macOS-effective `1301` is unmeasured. The g1 base literal is shared with macOS, so changing it also changes the effective macOS value. Hosted verification alone does not waive this gate. An approved Windows-safe redesign is the only documented alternative. No pin has been edited.

### 4.3 Replay validation — strong current-baseline evidence, final review HOLD

**Product and current-baseline evidence**

- Final diff: `8441dd478bbd02796df3a768380d2c915f8a303e6cbfc90a9053450ecf342617`; 311 insertions and 13 deletions across exactly `main.rs`, `replay_checkpoint.rs`, and `tests/replay_seek.rs`.
- Implements first-nonzero continuation through later valid and duplicate targets, with diagnostic context limited to held checkpoints. Public enum shapes and fresh-door error objects remain unchanged; `NotFound`, original message, and `raw_os_error=Some(2)` are preserved.
- Current authorized marker: 373 bytes, SHA-256 `1ab75fb6d2852238835a346936914b87c2c28d1939661b34672384f636dfb798`; no `S7_BUILD_REVISION` or `S7_BUILD_TREE_STATUS` override.
- Current baseline/candidate binaries: `48e626e4440980681e49eee9e4928b61272d91f57cefc8e668ccd3ff6997e458` and `262ca347d95b7a633a5eb84cd9c1853bbbca26472b2ceddf3d6a455a2c3b9501`.
- Independent `procedure-011`: exit 0, `status: PASS`, `failures=[]`; comparator SHA-256 `f4140e8056ce4ce24423b709c0831079039dc3d53dbd34377830b25fe8a83b9c`.
- Canonical package report lines plus record-phase stdout controls satisfy revision step 4. Baseline io-first emits zero batch revision lines; that raw absence is preserved, not normalized. Every emitted revision line is controlled.
- Honest and typed stdout, stderr, exits, generations, canonical report/asset/checkpoint bytes, and symlink-aware package snapshots match. Unreadable differences are limited to the documented held diagnostic/continuation and generation effects. Dangling symlinks are recorded without being followed.
- Earlier procedures 006–010 and the older independent baseline/marker remain history, not substitutes for current procedure-011.

**Measured Linux actuals**

- g1 **1304/80/69**;
- g2 **109/14/16**;
- g3 **260/7/20**;
- heavy **1673/101/105**;
- full locked workspace **3933 passed / 118 ignored / 168 result lines**.

All listed cargo/driver exits are 0 with zero failed result lines. These are useful Linux measurements, not verbatim workflow pin evidence or native platform actuals.

**GATE — independent final-review HOLD, narrowed after reconsideration**

The original final-diff addendum at `REVIEW-v2.md:385-450` found no high-severity product-source defect and held integration for contradictory current-truth records, non-verbatim heavy commands, native platform/count gates, and a tree-literal typo. Those earlier findings and verdicts remain preserved as history.

The independent reviewer’s subsequent read-only reconsideration issued **HOLD — narrowed only for the current-truth/validator and tree-erratum findings**:

- **RFD-001 resolved for this reconsideration:** corrected current-truth records and validators independently parse as 26/26 documentation checks and 30/30 final-record checks, with `impl-078` at 105/105; the writer readback is still not independent approval.
- **RFD-004 resolved:** the full tree is `12901ba2f2decc6875d8bee124080971d11d0f0a`; the earlier truncated literal remains documented as a typo without rewriting history.
- **Still HOLD:** `REPLAY-WORKFLOW-COMMAND-001`, native Windows/macOS actuals, count/listing companions, owner/platform-pin ratification, and product integration. Local measurements are not verbatim workflow pin evidence; no supplementary no-`--locked` leg was authorized or run.

Verdict evidence: `foundations/evidence/replay-validation/impl-078-independent-relay-20261224T203500Z/INDEPENDENT-VERDICT.md`, SHA-256 `0f670ce6fd6b23b34f0e342998a94b7726d8cdbbc4095fca33d7f92123e51027`.

**Corrections completed by the writer**

- `impl-078-final-handoff-readback`: exit 0, **PASS 105/105**, `failures=[]`.
- STATUS/REPORT now describe first-nonzero continuation and close F2’s specific coverage gap while retaining genuine limitations.
- Completed Linux measurements are labeled as neither verbatim-workflow nor native-platform evidence.
- Old validator bytes and historical logs are preserved. Current validators pass 26/26 documentation checks and 30/30 final-record checks; the incorrect earlier 25/29 harness expectation and failed readback harness are preserved rather than weakened or hidden.
- `impl-078` binds corrected records, COMMANDS.log, source hashes, HEAD/tree, and unchanged final diff `8441dd47…`.

**GATE — `REPLAY-WORKFLOW-COMMAND-001` and native platform evidence**

The campaign requires heavy legs with `flock`, `CARGO_BUILD_JOBS=4`, `CARGO_INCREMENTAL=0`, and `--locked`; workflow heavy invocations omit `--locked`, while independent review requires verbatim workflow commands for pin evidence.

The independent clarification records **no currently authorized option** satisfying both requirements:

- A supplementary no-`--locked` leg requires explicit owner ratification and cannot replace required locked gates.
- Same-head native hosted-CI logs are a potential route only when all campaign-required locked gates are also independently satisfied and recorded with exact commands, raw logs, unmasked exits, identity, and occurrence-based counts.
- Any other alternative requires explicit owner ratification.

No no-`--locked` leg was run and no ratification is inferred. Independent reconsideration has narrowed only the record/tree findings; native same-head verbatim g1/g2/g3 including doc, native Windows/macOS actuals, count/listing companions, and owner/platform-pin ratification remain open. No commit, push, integration, merge, or general compatibility claim is approved by the writer readback or the narrowed independent HOLD.

### 4.4 Navigation consumer — scoped Flash approval, evidence limitations and CLI handoff open

**Product and review**

- Final diff: `a98ae0ef385e0c2c4a057535c2d3d18b9a6b865a9ace20400c59850b08e8e0f8` across `navigation.rs` and `npc_locomotion.rs` only; no staged paths and no `main.rs`, completion-script, engine-slice, manifest, workflow, or pin edits.
- Independent Flash review: **APPROVE_EXACT_PRODUCT_AND_COMPANION_PROCEDURE_ONLY**, with no high-severity product finding and no heavy rerun, Muse, or subagents.
- Review artifacts: `REVIEW.md` SHA-256 `75e71028483c627f94c16af3597298ef5bc138d24d9b7410c5dc526dd209b160`; `REVIEW-STATUS.json` SHA-256 `b15a6cac455f84791a7f3b27b2880ec00b6566bb7916a9b5223b02a353db3a5a`.
- Core actual `035`: **680 passed / 2 ignored / 0 failed / 15 result lines**.
- Full workspace `045`: **3940 passed / 118 ignored / 0 failed / 168 result lines**, zero failed lines/error markers; raw log SHA-256 `c68b7c0094eefd03e37c61e53332acf71d7ff8690aec3f58e4f40fc710d29855`.
- Final record `047` and readback `048`: PASS. Post-review `050`: PASS. Latest `051`: PASS with **43 numeric sidecars**, current diff/source/record hashes verified.

**Behavior reviewed**

- Shared clearance versus collision depenetration, `start_route`, repeated `run`, current/next-leg clearance failure, and terminal obstruction versus explicit fresh query/new execution.
- One-point arrival at tick zero, shortest-leg/tick-distance bounds, paused/exhaustion outcomes, and no automatic re-plan or numerical/default policy change.
- Thin moving-wall swept preflight, collision=None behavior, direct cell-centre mutation, removed-preflight mutation, and byte-exact restoration.

**Gates and claim limits**

- **M-01:** external current-truth corrections were required and have been produced through `050` and `051`; orchestrator identity verification passes. This is not integration approval.
- **L-01:** raw mutation `018` proves `Progress` versus `Obstruction`, but prints no crossed-wall position. Exact mutant command/source diffs for `016`/`018` are not preserved. A stronger crossed-wall claim requires a new exact mutation command/diff with position assertion/output, numeric exit, byte-exact restoration, restored GREEN, and fresh review. Existing valid RED evidence is retained.
- **L-02:** derived `PartialEq` is float-value equality, not bit-level `to_bits` proof; signed zeros compare equal. Repeated terminal `run` behavior is source-derived, not an explicit same-execution repeated-run witness. A field-wise bit witness or explicit repeated-run witness would be a new source change, change the candidate hash, and require new gates/re-review. No cross-platform bit-identity or performance claim is made.
- Authored-project CLI/`main.rs` and completion-script integration remains deferred until replay integrates and a later shared-file handoff arrives. Native count companions and independent review remain required.

**Model gate — `MODEL-CONTEXT-001`**

Muse reviewer `ses_d5681aacaffeDjkd9O6FSpvgW0` was stopped at owner request for insufficient context before issuing a verdict. Its 110 messages and current evidence are archived at `foundations/evidence/navigation-consumer/muse-stop-20261224T193406Z/`; deletion exited 0 and readback returned 404. The parent received a no-Muse-for-future-reviews directive and records `independent-review-cancelled-retry`. The independent Flash replacement completed. Muse is excluded from new review fallback unless explicitly reauthorized; other active writers were not migrated.

### 4.5 Collision authoring — corrected product/procedure approved, native companions and deferred scopes open

**Corrected behavior**

- Reviewed six-path patch: `cb434c8101f473879163e7b571023d841edf3e5ff2ab139821102e228274a8ff`; current test SHA-256 `caf5d149701f662a40d200f9933354503ca81f06792f4e49e7c0500fca09af8f`.
- Independent addendum: **APPROVE_EXACT_CORRECTED_PRODUCT_AND_COMPANION_PROCEDURE_ONLY**. The earlier HOLD remains preserved as history.
- **CA-001 resolved:** spawn refusal skips only the moving held-body mirror. Independent authored obstacles and room geometry still refuse before a tick. Checked and legacy moving-body first-step depenetration match exactly in player position, dynamics bytes, fingerprints, and colliders; initial-overlap policy is not silently changed.
- **CA-002 resolved:** the new checked API validates every effective local transform, including held working values and stashed pending editor values. Non-finite transforms, non-identity rotation, reflection, non-unit scale, and zero scale produce object-specific `ServiceError` refusals without mutation. Legacy public derivation remains unchanged and its unit-AABB fallback is explicitly unsupported; no full-TRS claim.
- **CA-003 resolved:** preview role-classification errors retain legacy fallback boxes, while valid checked roles retain checked filtering. Legacy sessions do not lose prior fallback behavior.
- **CA-004 resolved for current truth:** STATUS contains 62 command records, 16 heavy-leg records, and five measurement records; current contract and remaining deficiencies are reconciled.

**Evidence**

- RED `041`: 0 passed / 3 failed; integration RED `043`: 4 passed / 5 failed.
- GREEN `044`: 3 passed; `045`/`046`: 9 passed each; complete focused `055`: 7 passed.
- App `047`: **512 passed / 0 failed / 3 ignored**.
- Formatting `050`, strict Clippy `051`, docs `052`, and dependency `053`: exit 0.
- Full workspace `056`/`057`: **3945 passed / 0 failed / 118 ignored / 169 result lines**, zero failed result lines.
- Final record `060` and corrected readback `062`: exit 0; verifier errors `058` and `061` remain preserved.
- Corrected direct counts are **7 lib tests and 9 default/headless integration tests**, not the earlier 4/4 values.

**Gates**

- Count selftest `054` intentionally remains exit 1: `collision_authoring` is unlisted and tree enumeration is 94 versus 93.
- Recommended only: list once in g1 between `cli_fps_rejection` and `combat_world`, use actual post-listing title **60** and census **94**, and measure exact heavy duration. This is not integration authorization.
- Native Ubuntu/Windows/macOS g1/doc/g2/g3 measurements and explicit owner/platform-pin ratification are required before any pin or integration.
- `main.rs`/CLI migration, full TRS, multi-body Play, explicit persisted collision roles (`OWNER-RATIFICATION / COLLISION-AUTHORING-001`), performance, and physical platform sign-off remain deferred.
- No commit, workflow/pin edit, push, integration, merge, performance/scalability claim, or deferred-scope completion is approved by the corrected review.

### 4.6 Lighting animation — product/procedure approved, composed head and device gates open

**Product and controls**

- Exact two-path diff: `077c7c354ac93030be7ace65b656134f22621d10fee36934853a238f6f4da6dd`; 247 insertions and 4 deletions across `app/hub/run.rs` and `geometry_recorder.rs`.
- Independent review: **APPROVE_EXACT_PRODUCT_AND_COMPANION_PROCEDURE_ONLY**.
- Allocation-free strict union expands attached bounds only by the current dynamic-world casters. Empty and contained worlds and signed-zero endpoints remain bit-identical; foreground and HUD never participate.
- Outside-AABB cascade coverage/depth controls and F8 off-by-default behavior are preserved. No renderer-wide bounds, post/HDR, animation-format, numerical/default, or device-policy change is authorized.

**Evidence**

- Original RED `impl-002` exit 101; strict-union GREEN `impl-005`/`006`/`007`.
- Recorder target `impl-009`: 5 passed / 5 ignored; authoring/F8 `impl-012` passes.
- Default lib `impl-018`: 828 passed / 0 failed / 3 ignored; headless SQLite `impl-019`: 419 passed / 0 failed / 2 ignored.
- Formatting `impl-015` and final `impl-028`: exit 0; valid strict Clippy `impl-024`: exit 0.
- Docs `impl-025`: exit 0; dependency `impl-026`: **4/4/0/12/18**; structural count selftest `impl-027`: exit 0.
- Full workspace `impl-029`/`030`: **3932 passed / 0 failed / 118 ignored / 168 result lines**, exit 0.
- Renderer debug `impl-031` and release `impl-032`: **499/14/13**, +1 over the lane’s pin 498.
- Heavy g1 `impl-033`: **1302/80/69**, +2 over 1300; g2 `impl-034`: **109/14/16**; g3 `impl-035`: **260/7/20**.

**Record repair**

- Earlier STATUS contained repeated `findings` blocks and stray braces. Corrupt bytes are preserved as `impl-036-STATUS-corrupt-preserved.json`, SHA-256 `1caa81f4cbfeb610378ab8e7ae369b220bcbb59efc72080cd99b09c2f589a93c`.
- Repaired STATUS SHA-256 is `2ca39f7f6f9bab8751e3c5d23e06853ffd70dbc5eaadf2cdb42c7d92466730e8`.
- `impl-037` final readback and `impl-038` exact product diff both exit 0. Current JSON validation passes with one top-level findings array and 47 unique command records; no exits were fabricated and no historical failures were deleted.
- Earlier incomplete `impl-020` and raw-log-less `impl-023` remain evidence-handler history, not product failures.

**Gates**

- A lighting-inclusive composed head and native measurements with owner/platform-pin ratification are required before companions or integration, including renderer 499 versus pin 498 and heavy g1 1302 versus pin 1300. g2 and g3 match their current pins.
- No device leg was run. Physical GPU, visual, Windows/macOS, hardware-performance, and performance-improvement sign-off remain open. No pin, push, integration, or performance claim is approved.

### 4.7 Gameplay editor — enabling product/procedure approved, count and authored-hub gates open

**Product and input contract**

- Exactly three paths: `engine-shell/src/input.rs` (`4eb05a02…`), `engine-shell/tests/input_dispatch.rs` (`e1c79d8f…`), and new `engine-slice/tests/gameplay_editor.rs` (`e698a377…`). `app/hub/run.rs` is unchanged.
- Independent review: **APPROVE_EXACT_PRODUCT_AND_COMPANION_PROCEDURE_ONLY**; no critical or high product correctness defect was confirmed within the enabling scope.
- Capture predicate: `requested = active && focused && !snapshot.window_minimized`.
- Default is `focused=true, captured=false`. Focus loss releases active capture; an empty unfocused poll does not recapture; later focus gain while active and not minimized recaptures.
- `window_minimized` is persistent final window state, not the per-poll `minimized` edge. Minimized and subsequent empty minimized polls remain released; restore permits recapture only when active and focused.
- `active=false` represents pause/step/stop and releases capture. A paused step remains released; resume recaptures only while focused and not minimized; stop releases.
- The caller supplies final focused state for each event batch. The controller deliberately does not infer opposite focus-event order from per-poll flags. Undo and reopen do not alter the controller or authored bytes.
- Implementation uses booleans only: no clock, randomness, iteration order, floating-point arithmetic, or allocation on the controller path.

**Evidence**

- Intentional RED `004`: 1 passed / 3 failed; RED `005`: 0 passed / 1 failed.
- GREEN `006`: 4 passed; GREEN `007`: 1 passed; complete dispatch `008` and post-format `020`: **21 passed**.
- Feature-gated `009`/`021`: zero tests by design, a compile leg rather than behavioral coverage.
- App `010`/`022`: **505 passed / 0 failed / 3 ignored**; headless-SQLite `030`: **201 passed / 0 failed / 2 ignored**.
- Initial formatting `011` was confined to the new test’s import order/assert layouts. `015`/`016`/`017` pass; both shell files remain byte-identical to their pre-format versions.
- Post-format focused `018`/`019` pass; strict workspace and presentation Clippy `023`/`029` pass.
- Full workspace `024`/`025`: **3933 passed / 0 failed / 118 ignored / 169 result occurrences**, zero failed occurrences.
- Docs `027` and dependency `028`: exit 0 with **4/4/0/12/18**; local-only all-target check `031`: exit 0.
- Final record `032` and JSON recheck `033`: exit 0; external current-truth corrections pass **36/36** consistency checks.

**Evidence boundaries**

- Real `ShellApp` synthetic SDL dispatch applies non-`Unchanged` transitions through `ShellApp::set_relative_mouse` and checks SDL-reported state, held-key clearing, lost releases, fresh presses, and allocation/event-order controls. This is synthetic dispatch, not physical input.
- The public workflow uses real `ProjectService`/`PlaySession` APIs and a disposable SQLite-backed authored project for edit/derive/pause/step/resume/drop/undo/close/reopen with document-byte/bit assertions. It constructs no renderer or audio device and is not authored-hub execution.
- Snapshot-driven minimize/focus cases are valid pure-controller witnesses, but they do not prove actual authored-hub capture transitions or human recovery. Existing `window_state.rs` tests support snapshot minimize/order semantics; the later shared-hub handoff must add capture-specific batch/router tests.

**Gates**

- Count selftest `026` intentionally exits 1: `gameplay_editor` is unlisted and tree enumeration is 94 versus 93.
- Recommended only: list once in g1 between `frame_timing` and `headless_surface`, use actual post-listing title **60** and census **94**, and measure exact heavy duration. No workflow or pin edit is approved by review.
- Engine-shell lib has 11 `#[test]` attributes before and after; the controller adds no lib test. `input_dispatch` rises from 18 to 21 tests (+3), with no new target or ignored test. Other shell targets (`audio`, `lifecycle`, `soak`, `window_state`) share core-shard and macOS metadata-discovery/E4 families.
- Required native evidence includes g1/g2/g3 on Ubuntu/Windows/macOS, relevant `tests-shard core` legs, and macOS ARM64 engine-shell library, metadata-discovered integration, and E4 accounting. Darwin core excludes engine-shell; no shell delta may be inferred into the Darwin core pin.
- Actual authored-hub relative-pointer capture and human-visible recovery UX, shared `app/hub/run.rs` handoff, capture-specific real final-event-order/router integration, physical focus/pointer/minimize/modal/high-DPI qualification, physical GPU/visual/audio-device/Windows/macOS sign-off, and performance claims remain deferred.

### 4.8 Play performance — public measurement complete, target/native/hub-optimization gates open

**Measurement product**

- New `play_performance.rs`, SHA-256 `bac40178b64c57100346e2a82ac7687ba32eee24472663c224860ce8541f7409`.
- Public `ProjectService`/`PlaySession` CPU measurements only. It does not call private `push_play_crate`, hub vertex composition, renderer submission, or a cache.
- Workloads: wide 8/32/124/125/128 objects and deep 8/32 linked objects, including the 128-collider broad-phase gate.
- Phases: startup, first frame, steady, paused, and stop/restart: **35 workload/phase rows**, each with **101 samples**.
- Median is sorted index 50; p99 is nearest-rank `ceil(0.99*N)`, sorted index 99. Raw `(ns, allocation_calls, peak_live_bytes)` tuples are retained.
- Every measured sample is compared with a fresh reference session for behavior bytes, dynamics/collision order, fingerprints, presented state, and authored document bytes. Changed-input and signed-zero controls are included.
- RED reference mutation `impl-009` exited 101; original bytes were restored exactly before GREEN `impl-011` passed 2/2.

**Evidence and current-head observations**

- Default and headless-SQLite logs each contain 35 measurement rows and 35 oracle lines; all 35 oracle digests match. Timing is not compared across those feature builds.
- Full workspace `impl-022`/`023`: **3931 passed / 0 failed / 118 ignored / 169 result lines**.
- Strict default/headless/workspace Clippy, affected Play/replay tests, docs, and dependency census `4/4/0/12/18` pass. Final formatting and **64 consistency checks** pass.
- Startup median/p99 rises at the broad-phase gate and with hierarchy depth. Every warm paused row reported zero allocation calls and zero peak bytes while behavioral bytes remained frozen.
- Running-frame allocation rows include trace storage because the public session has no trace-off switch; they must not be compared with trace-off paired-tick zero-allocation results as though workloads were equivalent.
- Outliers remain in raw samples, including wide-124 stop/restart p99 65,460 ns. No averaging, filtering, or historical denominator was substituted.
- Serialized focused release rows finished in 0.46 s (default) and 0.48 s (headless SQLite), while the workspace debug target row finished in 2.80 s. These are different profiles/execution conditions and are not CI-duration evidence.
- External STATUS/report wording now limits fixtures to unmeshed objects created through committed structural moves and parent links. Mixed placed meshes, pending editor poses, `push_play_crate`, attached programs, and hub rendering are explicitly deferred.

**Gates**

- Count selftest `impl-021` intentionally exits 1: `play_performance` is unlisted and tree enumeration is 94 versus 93, so the target would run on no heavy platform.
- Independent procedure assigns g1 only: insert once between `occ3_cp1_begin_routing` and `player_movement`, correct the real post-change title to **60** and census to **94**, and measure exact heavy duration. Any LPT rebalance requires separate review, not convenience-based movement.
- Required before pins: same-composed-head native g1/g2/g3 on Ubuntu/Windows/macOS, including g1’s separate doc append, occurrence-based counts, target rows, and wall durations. Windows/macOS values, platform uniformity, ignored/result counts, and heavy sums must not be inferred from Linux focused/workspace rows.
- This is current-head measurement evidence, not an equivalent baseline/candidate optimization comparison. The actual `push_play_crate` hotspot and any cache require real hub handoffs and measured benefit; no cache is approved.
- Physical GPU, renderer, visual, Windows/macOS, hub-vertex, hardware-performance, and optimization claims remain unapproved.

## 5. Cross-cutting owner and engineering gates

### 5.1 `REPLAY-WORKFLOW-COMMAND-001` — command-policy conflict

As detailed in §4.3, no supplementary no-`--locked` leg is authorized while the conflict is unresolved. Current-truth and validator corrections may proceed, but product integration and pins remain held. The independent clarification is not owner ratification.

### 5.2 `COLLISION-AUTHORING-001` — persisted collision roles

Explicit persisted collision roles still require **OWNER-RATIFICATION / COLLISION-AUTHORING-001**. The corrected checked-API behavior does not implement or approve those persisted roles. CLI, full TRS, multi-body Play, performance, and physical sign-off remain separate.

### 5.3 `MODEL-CONTEXT-001` — model context and fallback

Muse is prohibited for the navigation review and for new review-agent fallback unless explicitly reauthorized. Use Flash or Nano with health probes and compact bounded prompts. The stopped Muse session was archived; other active writers were not migrated. Replacement Flash review completed with Muse excluded from fallback.

### 5.4 Dependency, format, numerical, and platform policy

No new dependencies, purchases, codec/platform commitments, automatic migrations, replay/save format changes, authored-value resets, numerical/default/platform policy changes, graphics default promotions, or cook-cap changes are authorized without explicit **OWNER-RATIFICATION**.

Preserve determinism, fixed ordering, existing fingerprints/save bytes, crate layering, renderer/persistence isolation, zero-dependency `engine-core`, compatibility, and test integrity. Dependency census remains **4/4/0/12/18**. No test may be weakened and no count pin may move except from measured actuals with reviewed rationale and required platform ratification.

### 5.5 Hardware and merge authority

Physical GPU, visual, device, Windows, macOS, and hardware-performance sign-off remain owner-desktop work. llvmpipe/software results are correctness evidence only. No physical device leg is claimed in this package.

Will owns every subsequent merge. No force-push, branch deletion, direct `main` write, or subsequent merge is authorized by this WIP report. Publishing a WIP review branch is not a merge or gate waiver.

### 5.6 Current-truth and validator integrity

Earlier stale STATUS/REPORT fields have required explicit correction in navigation, replay, gameplay, region, and lighting. Old validators, incorrect harness expectations, comparator failures, and evidence-handler errors are preserved rather than deleted or relabeled as product failures. Independent replay reconsideration has now resolved only the current-truth/validator and tree-erratum findings; the integration HOLD remains for command policy, native/platform/count evidence, and owner ratification. A writer PASS is not independent approval.

## 6. Consolidated verification matrix

Driver: `/tmp/opencode/run_wip_verification_flock.py`
Target: `/tmp/opencode/foundations-target-foundations-wip-flock`
Lock: `/home/coder/orchestration/foundations/build.lock` (`external util-linux flock process; no Python flock substitution`)
Evidence directory: `/home/coder/orchestration/foundations/evidence/wip-snapshot-20261224T202809Z/flock-matrix`
Preliminary diagnostic status: `PASS` (root `matrix.json`; not procedure-compliant evidence)
Configuration: `CARGO_BUILD_JOBS=4`, `CARGO_INCREMENTAL=0`, `CARGO_TERM_COLOR=never`, separate target, exact command/log/numeric exit/HEAD/tree/OS/features/driver records.

The preliminary Python-`fcntl.flock` driver and its first lock-variable `NameError` are preserved as `driver-error-001.log/.exit=1` and the root `matrix.json`; that preliminary run does not satisfy the literal external-`flock` procedure and is retained only as diagnostic history, not campaign-compliant pin/integration evidence. This section uses the separate external-`flock` matrix. No failed attempt is hidden. No supplementary no-`--locked` heavy-group leg was run while `REPLAY-WORKFLOW-COMMAND-001` is unresolved. Native Windows/macOS legs are not available in this Linux workspace.

### Final consolidated result

**Matrix status: PASS.** This is a Linux consolidated-tree result only; it is not native Windows/macOS evidence, a count-pin update, integration approval, or a merge.

OS: `Linux 6.8.0-94-generic x86_64 GNU/Linux`; features: `workspace default features unless the exact command states otherwise`; driver SHA-256: `c1a6cbe53953bd250929fcee9b446f30b06af03aa2627213b434ccc366c32aa2`. Raw evidence: `matrix.json`, `05-workspace.log`, `06-count-selftest.log`, and each leg's `.cmd` / `.exit` sidecar in this snapshot directory.

| Leg | Exact command | Numeric exit |
|---|---|---:|
| `01-fmt` | `flock /home/coder/orchestration/foundations/build.lock -c 'cargo fmt --all -- --check'` | 0 |
| `02-clippy` | `flock /home/coder/orchestration/foundations/build.lock -c 'cargo clippy --locked --workspace --all-targets -- -D warnings'` | 0 |
| `03-docs` | `flock /home/coder/orchestration/foundations/build.lock -c 'bash scripts/ci-docs-gate.sh'` | 0 |
| `04-dependency` | `flock /home/coder/orchestration/foundations/build.lock -c 'bash scripts/dep-census.sh'` | 0 |
| `05-workspace` | `flock /home/coder/orchestration/foundations/build.lock -c 'cargo test --locked --workspace --no-fail-fast'` | 0 |
| `06-count-selftest` | `flock /home/coder/orchestration/foundations/build.lock -c 'bash scripts/ci-count-gate-selftest.sh'` | 1 |

Full locked workspace Cargo exit: **0**. Occurrence-based raw-log totals: **3971 passed / 0 failed / 118 ignored / 172 result occurrences**; failed result occurrences: **0**. Passed/ignored sums use `ok` segments only and failed sums all segments, matching the workflow parser. `filtered_out_row_sum` is 143 and is not a unique-test census.

#### New and directly affected target rows

| Target | Raw result |
|---|---|
| `geometry_recorder` | 5 passed / 0 failed / 5 ignored; 0.14s |
| `input_dispatch` | 21 passed / 0 failed / 0 ignored; 0.16s |
| `collision_authoring` | 9 passed / 0 failed / 0 ignored; 0.13s |
| `gameplay_editor` | 1 passed / 0 failed / 0 ignored; 0.09s |
| `play_performance` | 2 passed / 0 failed / 0 ignored; 2.68s |
| `replay_seek` | 24 passed / 0 failed / 0 ignored; 0.13s |

Target-row durations are raw wall times for this workspace profile, not benchmark, optimization, or CI-duration evidence.

Independent workflow-parser readback (`independent-counts.txt`, numeric exit 0):

```text
passed=3971
ignored=118
result_occurrences=172
failed_result_occurrences=0
```

Count selftest exit: **1**. Its failure lines are preserved verbatim below; no workflow, listing, or pin file was edited to make them green.

```text
  FAIL: tree target(s) NO heavy group lists (would run on NO platform): collision_authoring
gameplay_editor
play_performance
  FAIL: tree enumeration counts 96 but the groups list 93
ci-count-gate-selftest: 2 FAILURE(S)
```

The count selftest is intentionally not hidden or reclassified as a product-test pass. Its nonzero result remains a gate for the unlisted new targets and any measured pin deltas. No supplementary no-`--locked` heavy-group leg was run while `REPLAY-WORKFLOW-COMMAND-001` is unresolved.

All lane-local listing positions, title counts, and census recommendations in §7 are historical lane procedures, not an additive consolidated pin map. Any future companion must be rebuilt from same-head native actuals for the exact composed tree and independently reviewed.

## 7. Gate register — exact status and next required action

| Gate / lane | Current status | Exact next required action | Why it remains closed |
|---|---|---|---|
| Consolidated WIP composition | Mechanical identity/composition and Linux verification only; **no independent composed-tree integration approval** | Independent review of the exact consolidated diff and its interactions before any integration recommendation | Seven lane-scoped verdicts do not approve shared-file interactions, combined count maps, native companions, or integration |
| `REGION-PLATFORM-001` | HOLD for companions/integration | Native Windows/macOS g1/doc/g2/g3 logs at the same head, then owner-ratified atomic pin map and independent diff review; or approved Windows-safe redesign | Windows/macOS values are unmeasured; shared base affects macOS; hosted verification alone is insufficient |
| `REPLAY-WORKFLOW-COMMAND-001` | HOLD; no no-`--locked` leg authorized | Establish a compliant command route; supplementary no-`--locked` only with owner exception, hosted logs only with locked-gate evidence, or owner-ratified alternative | Campaign `--locked` rule conflicts with verbatim workflow pin-evidence rule |
| Replay independent final review | **NARROWED HOLD**: RFD-001/RFD-004 resolved for reconsideration; integration HOLD remains | Native same-head verbatim workflow and Windows/macOS actuals, count/listing companions, owner/platform-pin ratification, and integration review | Independent verdict narrows record/tree findings only; it does not approve product integration or pins |
| Navigation M-01 | External corrections produced through `050`/`051`; orchestrator identity verification passes | Complete orchestrator disposition and any required native count review | Scoped product/procedure approval is not integration approval |
| Navigation L-01 | Claim narrowed; no crossed-wall position proof | Only if stronger claim is desired: new exact mutant command/diff with position output, exit, restoration, GREEN, and review | Raw `018` proves outcome change, not position; exact mutant command/diff absent |
| Navigation L-02 | Claim limited to value equality/source derivation | Only if stronger proof is desired: new field-wise `to_bits` and/or explicit repeated-run witness with new identity/gates/review | Derived `PartialEq` is not bit proof; repeated run is not explicitly witnessed; new source changes invalidate exact-diff approval |
| Navigation CLI/completion | Deferred | Later `main.rs`/completion handoff after replay integrates | Core adapter is enabling machinery, not authored-project consumer completion |
| `MODEL-CONTEXT-001` | Muse stopped; Flash review complete | Do not use Muse for new review/fallback unless explicitly reauthorized | Muse context was insufficient; archive and no-Muse parent directive preserved |
| `COLLISION-COMPAT-001` | CA-001/002/003/004 corrected and independently approved for product/procedure only | Native full-matrix measurements, owner/platform-pin ratification, and final companion diff review | Corrected review does not approve pins, commit, push, integration, or deferred scopes |
| `COLLISION-AUTHORING-001` | Persisted roles unimplemented | Explicit owner ratification before persisted-role design/implementation | Persisted roles are a distinct policy decision, not implied by checked derivation |
| Collision target/count | `054` exit 1, unlisted 94 versus 93 | Recommended g1 listing between `cli_fps_rejection` and `combat_world`, title 60/census 94, then native actuals and ratification | New target currently runs on no heavy platform; 7 lib + 9 integration counts are not pin actuals |
| Lighting composed head/counts | Product/procedure approved; records repaired | Lighting-inclusive composed head, native measurements, owner/platform-pin ratification | Renderer 499 vs 498 and g1 1302 vs 1300 are lane measurements, not approved new pins |
| Lighting device/hardware | No device leg | Separate environment release and owner-desktop qualification | llvmpipe/software evidence is correctness only, not physical GPU/visual/performance sign-off |
| Gameplay target/count | `026` exit 1, unlisted 94 versus 93 | Recommended g1 listing between `frame_timing` and `headless_surface`, title 60/census 94, native heavy and shell/E4 measurements | New target and shell count families lack native actuals |
| Gameplay authored hub | Enabling controller/workflow only | Shared `app/hub/run.rs` release plus real batch/router witnesses and physical qualification | Snapshot/controller/public workflow does not prove authored-hub capture or human recovery |
| Play-performance target/count | `impl-021` exit 1, unlisted 94 versus 93 | Recommended g1 listing between `occ3_cp1_begin_routing` and `player_movement`, title 60/census 94, native full matrix/durations | New target currently runs on no heavy platform; focused/workspace rows are not pin sources |
| Play-performance hub optimization | Measurement only; no cache | Real hub handoffs and equivalent baseline/candidate measurements demonstrating material benefit | Public session measurements do not cover `push_play_crate` or prove optimization |
| Physics measurement claims | Approved origin head exists | Preserve first-step/raw-sample exclusions and obtain fresh independent evidence for any new claim | 101-sample module lacks raw samples; older harness is descriptive CPU-only; leg 47 reused candidate executable |
| General dependencies/formats/defaults | No changes authorized | Explicit OWNER-RATIFICATION for any new dependency, format/migration, numerical/default/platform, graphics default, or cook-cap change | These are owner policy decisions, not lane conveniences |
| Hardware and merge | Owner-desktop and Will gates remain | Physical GPU/visual/device/Windows/macOS/hardware qualification and Will’s merge decision | Software correctness and green hosted checks are not hardware sign-off or merge authority |

## 8. Publication and checkout

Publication is limited to the separate WIP review ref `ee/foundations-wip` (`https://github.com/Willpatpost/PostRust/tree/ee/foundations-wip`); it is not an integration approval, PR merge, pin change, or gate waiver. The product snapshot has exactly 18 paths. `WIP-REVIEW-REPORT.md` is an additional non-product root report file.

```text
PUSHED_COMMIT=external:publication-readback.json:.commit
PUSHED_TREE=external:publication-readback.json:.tree
```

On successful publication, the actual pushed commit and tree are recorded in the external `publication-readback.json` and in the final delivery message. They are not embedded as literal values in this report because the commit containing the report cannot contain its own commit/tree identity without changing that identity. The receipt also records the push exit, fresh origin readback, and unchanged `main` / `ee/marquee-neighbourhood` refs; a failed push is reported as failed, not relabeled as published.

After publication, use:

```bash
git fetch origin ee/foundations-wip
git checkout ee/foundations-wip
```

No force-push, branch deletion, direct `main` write, PR creation, or merge is part of this package. Will owns every subsequent merge.

## 9. Evidence and packaging limitations

- Raw logs, manifests, review files, and readback scripts are under `/home/coder/orchestration/foundations/evidence/` and `/home/coder/orchestration/foundations/lanes/`. Those local evidence directories are **not automatically included** in the product branch.
- Evidence-handler failures are preserved, not relabeled as product failures: the initial manifest `tee` could not open its log before the directory existed (`prepare-wrapper-error-001`, rerun exit 0); the first verification driver had a lock-variable `NameError` before any leg (`driver-error-001`, corrected before testing); the first queued external-`flock` runner was cancelled while waiting before any compliant leg because its preliminary-status handoff could race the final summary write (`flock-driver-cancelled-001.log/.exit=143`), and the corrected runner was relaunched; and the earlier idle-readback suffix error was corrected in `idle-status-verification-verified.json` with all checks passing. The original error logs/exits remain available locally.
- Count tooling was corrected before final use: the first summarizer could undercount merged result lines and omit unprefixed FAIL continuation lines. The corrected parser counts every result segment, applies the workflow’s `ok`-only passed/ignored rule, preserves all three unlisted-target names, and passed synthetic merged/failed fixtures. An independent workflow-awk/grep readback must match the Python totals before publication; the preliminary independent readback is `preliminary-independent-counts.txt/.exit=0` and matches 3971/118/172/0.
- This report records identities, counts, commands, and gate rationales so the product snapshot can be reviewed without mistaking local evidence for consolidated proof.
- No ZIP or evidence bundle is created; the earlier owner packaging cancellation remains intact.
- Counts from different lane bases are not additive and are not consolidated pin actuals. The consolidated matrix and subsequent native matrices are required.
- No physical GPU, visual, Windows, macOS, hardware-performance, or merge sign-off is claimed.

## 10. Final status

- Composition and all 18 product source identities: **PASS**.
- Consolidated formatting, strict Clippy, docs, dependency census, and locked workspace: **PASS** with the numeric exits and occurrence-based totals in §6.
- Count selftest: **PRESERVED NONZERO / GATE OPEN** (numeric exit `1`); no pin or workflow edit was made to hide it.
- Product integration: **NOT APPROVED**.
- Native platform companions and owner/platform-pin ratification: **OPEN**.
- Push: **WIP branch only; see the external publication receipt and final delivery for the actual result**.
- Merge: **NOT PERFORMED AND NOT AUTHORIZED**.
