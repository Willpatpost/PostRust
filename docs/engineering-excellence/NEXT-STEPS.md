# Next steps — the closure scaffold

**What this is (bonus-wave lane bc3, 2026-11-29, base `aad7bf3`):** the scaffold for
what happens after the project-review campaign (38/38 findings closed + audited
through `aad7bf3` — see the status block in
[PROJECT-REVIEW-IMPLEMENTATION-PLAN.md](PROJECT-REVIEW-IMPLEMENTATION-PLAN.md)). A
map and a protocol, not a plan of record: **the owner decides everything below** —
every "suggestion" in §5 is subordinate to the owner-ratified forward plan
(§4a). Truthful to the campaign record; no new promises.

## 1. The closure protocol

The campaign stands **38/38 findings closed + audited** (the recursive audit chain
AUDIT-1..11, all ACCEPT or ACCEPT-WITH-NOTES, every material finding corrected
in-tree, zero open correctives) through the campaign-close HEAD `aad7bf3`
(the AUDIT-11 register-verdicts commit on
top of the last finding's landing wave: P5/PERSIST-05 merged `bca4c05` + steer fold
`137d0bc` + companion `b27414b`). The P5 wave is CI-verified (run `46297191422` at
`b27414b`, all five jobs green).

1. **Land the bonus cleanup wave** (owner directive 7 — this wave's lanes bc1–bc4)
   under the standard protocol: verify-before-merge, teeth checks, pin companions
   from measured actuals only, register rows by the orchestrator.
2. **The closure run — the gate.** On the FINAL SHA (the tree after everything
   intended for the branch has landed and been pushed), run the final CI closure run:
   `gh workflow run engine-ci --ref main` (the workflow's `workflow_dispatch` entry
   point; the former `--ref refactor/engineering-excellence` target was deleted with
   the branch after its PR #75 merge — nov29audit DOCS-07 corrected the runbook to
   the only live ref; a code-touching push to main auto-triggers the same workflow
   from the paths filter, which is expected, not a gap). **All five jobs green = the
   campaign closure gate**, enumerated from the workflow's own job list at the
   current tree: `build-and-test` (the main matrix, ubuntu + windows — 2 legs, and
   the job that carries the renderer-release battery), `config-batteries`
   (ubuntu + windows — 2 legs), `tests-shard` (the core/persist/renderer shards ×
   ubuntu/windows/macos-15 — 9 legs), `heavy-shard` (the g1/g2/g3 heavy groups ×
   ubuntu + windows — 6 legs), and `macos-arm64` (the macos-15 ARM64 serial job —
   1 leg). A failure means root-cause from the run log, never a guess; a
   Windows/non-Linux literal mismatch is a measured pin-correction commit (the t01
   discipline).
3. **THE OWNER'S FINAL INTEGRATION GO.** Merge-to-`main` is the owner's ALONE — never
   scripted, never automated, never delegated to an agent. The branch stays pushed and
   in sync until the owner's explicit GO; the [README](README.md) already carries this
   as the standing rule ("no merges into main until the owner's explicit final GO").
   Nothing in this document authorizes or schedules that merge.

## 2. The owner-rig checklist

Every deferred device bar lives in [IDEA-BOARD.md](IDEA-BOARD.md) §1 (19 rows: the
WHAT, the bar, and the pointers per item) and in the per-finding rows of
[REVIEW-REGISTER.md](REVIEW-REGISTER.md) (each row's `owner-rig:` field). The rig
(RTX 5070 Ti + Windows) is the authority for every one of them; the campaign landed
the source-level halves only. The decision docs' device-side consequences
(e.g. D-G1-2's flip-to-(B) fallback if the rig finds a misbehaving unclipped-swapchain
driver) are recorded where they belong.

## 3. The evidence map

| What | Where |
|---|---|
| **Master index** — every finding's row: owner, lane SHAs, merged SHA, status, evidence, owner-rig and follow-up flags | [REVIEW-REGISTER.md](REVIEW-REGISTER.md) |
| Lane/session registry (who ran what, where, final status) | [AGENTS.md](AGENTS.md) |
| The campaign's decision docs (OWNER-RATIFICATION markers live here) | [DECISION-G1](DECISION-G1-capture-publication-and-surface.md) · [DECISION-G5](DECISION-G5-color-and-sampling.md) · [DECISION-G8](DECISION-G8-resource-growth.md) · [DECISION-E9](DECISION-E9-interpolated-presentation.md) · [DECISION-E10](DECISION-E10-headless-presentation.md) · [DECISION-E11](DECISION-E11-cli-strictness.md) · [DECISION-P5](DECISION-P5-idempotent-ledger-publication.md) |
| Standing program decisions (D-EE-*) | [DECISIONS.md](DECISIONS.md) |
| Lane returns + the recursive audit reports (AUDIT-1..11, lane-review-*) | `~/postrust-logs/review-campaign/reports/` (outside the repo; cited as `reports/<name>.md` throughout the register) |
| Raw measurement logs (pin evidence: shard counts, residency rows) | `~/postrust-logs/review-campaign/logs/` |
| Orchestrator relay state + the append-only campaign journal | `~/postrust-logs/review-campaign/STATE.md` + `LOG.md` |
| The frozen prior-campaign records (load-bearing per the charter — never edit) | [FINDINGS.md](FINDINGS.md) · [EVIDENCE.md](EVIDENCE.md) · [OVERNIGHT-LOG.md](OVERNIGHT-LOG.md) · [audits/](audits/) |
| The project-review audit itself (the campaign's source) | [audits/project-review.md](audits/project-review.md) + its three subsystem reports |
| The implementation plan (the campaign's working record) | [PROJECT-REVIEW-IMPLEMENTATION-PLAN.md](PROJECT-REVIEW-IMPLEMENTATION-PLAN.md) |
| Control-plane index | [README.md](README.md) |
| Deferred items index | [IDEA-BOARD.md](IDEA-BOARD.md) |

## 4. The ratification queue

Every `OWNER-RATIFICATION REQUESTED/PENDING` marker in the campaign's DECISION docs,
swept (each decision doc records its options and the implemented choice; the campaign
rule was proceed-never-block — the owner may restate or overrule any clause, each a
localized revert with the pinned batteries as the safety net):

| Decision doc | What needs ratifying (one line) |
|---|---|
| [DECISION-G1](DECISION-G1-capture-publication-and-surface.md) (RATIFIED 2026-11-30) | All three sub-decisions accepted as implemented — D-G1-1 retry; D-G1-2 option (A) with the option-(B) fallback standing until the rig's exposed-vs-occluded comparison; D-G1-3 the alpha preference order. The four owner-rig bars remain open device legs (ratification closes the design choice, not the device evidence). |
| [DECISION-G5](DECISION-G5-color-and-sampling.md) (RATIFIED 2026-11-30) | All four accepted — D-G5-1 the procedural set as LinearData (pins preserved bit-for-bit); D-G5-2 the display-referred HUD convention; D-G5-3 the intended visual delta explicitly acknowledged (mid-tones brighten on the composed path — the audit's defect fix); D-G5-4 the exact mip accounting. The display/sampling bars (IDEA-BOARD rows 3–4) remain open device legs. |
| [DECISION-G8](DECISION-G8-resource-growth.md) (RATIFIED 2026-11-30) | All six accepted — D-G8-1 (the 16 MiB budget) and D-G8-4 (the scene-swap family boundary) with the revisit clauses standing; D-G8-3 ratified as a named deferral (the versioned-descriptor-set follow-up parked, IDEA-BOARD §3.6); D-G8-2 the pressure policy; D-G8-5 the already-re-pinned census consolidation; D-G8-6 the row grain. The R10 acceptance battery (row 9) remains an open device leg. |
| [DECISION-E9](DECISION-E9-interpolated-presentation.md) (RATIFIED 2026-11-30) | D-1 (option B first-person / option A third-person follow) and D-2 (the authoritative-ray reticle) accepted as recorded; the astra amendment to the exact-boundary rule (the plain fractional remainder including zero — continuous windows — with the scripted present-and-hold rule) explicitly ratified in scope. The display bars (input-to-photon latency; 144/240 Hz smoothness) remain open device legs. |
| [DECISION-E10](DECISION-E10-headless-presentation.md) (RATIFIED 2026-11-30) | All seven accepted as implemented — the one-feature graph with its named two-line split exit, the always-compiled twins, the crowd-spine split, the diagnostics classification, the typed parse-time refusal, the drift-pinned mirror, the headless-replay soak. No device legs (source-level; the CI composition gate stands). |
| [DECISION-E11](DECISION-E11-cli-strictness.md) (RATIFIED 2026-11-30) | All four accepted — D-1 strictness unified everywhere (the compatibility argument accepted in full: the lenient contract never existed uniformly, the harm concentrates in the measurement spells, the corpus proves no valid invocation relied on lenience); D-2 the clamps stay clamps; D-3 the minimal print scope; D-4 the corpus-verified refusals. No device legs. |
| [DECISION-P5](DECISION-P5-idempotent-ledger-publication.md) (RATIFIED 2026-11-30) | The law accepted as implemented — the chain-derived tick, the write-once/interrupted/empty-delta rules, the head-adjacency reuse (the shadow review's catch), the position-tied key; the five parked boundaries ratified AS PARKED (owner-dispatched, `[ASSUMPTION]` labels intact); the bloom/cadence calibration (row 13) the one open rig leg. |

**The pass is complete (2026-11-30): all seven decision docs OWNER-RATIFIED in the rig-session verdict pass** — G1 landed separately (`b9a0caa`, PR #77); E9/G5/G8/E10/E11/P5 in the batched ratification PR. The device legs each doc names remain open owner-rig work (§2 below); nothing above was closed on fake evidence.

Also open — RESOLVED (2026-11-30, the owner disposition): the stale pre-handover
`lane-t19-animation` RUNNING row in [AGENTS.md](AGENTS.md) is now the truthful LANDED
(E-S1) / RETIRED record — the extraction landed on the overnight line (`c9700eb`, in
main's history), the consumer rewiring landed beside it, and only the shim deletion +
B15 re-measure remain as owner-dispatched future work (the campaign-era A06 staged
plan's E-S3/E-S4 with the T1/T2/T3 triggers). No action was ever taken without owner
direction; the disposition was the owner's rig-session verdict.

The subsequent source and ancestry check located both follow-ups in main already.
E-S3 `fcecedd` removed the public shim, and `animation.rs` retains GPU pose packing.
E-S4 `915e09c` measured the standalone B15 consumer and reproduced the pose digest.
The measurements are recoverable in the archived `FOOTPRINT.md` at that commit.
Current-tree evidence is in the [Sol work log](WORKLOG-SOL.md#a06-history-and-m2-follow-through).

## 5. Suggested next candidates

The editor implementation follows the [editor roadmap](../EDITOR-ROADMAP.md). The
[Sol work log](WORKLOG-SOL.md) records the scaffold coverage survey, safety evidence,
and branch handoff.

**Suggestions only, owner decides — and explicitly SUBORDINATE to the owner's
ratified forward plan** ([FUTURE-APP.md](FUTURE-APP.md) and
[FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md), decision record D-EE-13 in
[DECISIONS.md](DECISIONS.md) — landed on the branch as `2e641b9`). Where that plan and a suggestion touch the
same surface, the owner's plan governs; the candidates below are simply what the
campaign record already prices and points at:

- **An owner-rig device session** ([IDEA-BOARD.md](IDEA-BOARD.md) §1): the highest
  information density per hour — the G1 exposed-vs-occluded comparison and the G2/G1
  FrameSubmit-fault exercises settle two ratifications' device legs and the D-G1-2
  fork; several more bars (G5's display delta, E8's pixel compare) ride the same
  setup.
- **The unlit-material scene-contract kind + the E8 resident upload-once route**
  (§3.1): the record's most concretely priced optimization (13,104 bytes/frame at the
  authored scale; pixel-identity bar already defined).
- **The G5 presentation follow-ups when the first authored texture assets arrive**
  (§3.2–§3.4): the pooled per-level mip copies, the `_SRGB` post generation, and the
  direct-path encode — all landing naturally with the G4 texture-role integration.
- **The variable-stride palette adoption** (§3.5): animation-side data in place,
  renderer-side coordinated change (G4/G6/G7).
- **The X2 CI archival wiring** (§3.7): small, additive, owner/orchestrator call.
- **Ratification cleanup** (§4): a single owner pass over the seven decision docs
  closes or amends every marker at once.
