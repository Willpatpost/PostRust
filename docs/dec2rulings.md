# dec2rulings — the owner ruling log for the December 2026 consolidated register

**Status:** RULING LOG (living). Each entry records an owner decision made in
conversation, with date and scope. The register itself (`dec2consolidated.md` §6,
CD-01..CD-18) remains a proposed document until CD-07 is ruled; partial ratification
accumulates here. When CD-07 is ruled for adoption, these entries fold into the
control-plane DECISIONS rows as the first housekeeping commit.

## 2026-12-03 — the campaign start set

Ruled on review of `dec2consolidated.md` @ `2a5d15a` (branch `docs/dec2audit`):

| # | Decision | Ruling |
|---|---|---|
| CD-01 | Cleanup authorization: C0–C5 as behavior-preserving, separately reviewed landings | **APPROVED** — the cleanup campaign is authorized |
| CD-02 | First structural split (C4) | **RULED: `engine-shell/src/audio.rs` first, then `crossing.rs`; `hub.rs` follows as the next candidate; `spine.rs` last (unchanged under both plans)** |
| CD-05 | Performance evidence cadence | **APPROVED** — the first owner-rig session (W6/W7) is scheduled to follow C0's completion |

Derived from the CD-02 ruling: CD-13's condition resolves to its recommendation
(generate the `CUES` table during the audio.rs split, removing the hand-sync hazard);
it is confirmed at that landing, not before. The remaining decisions — CD-03, CD-04,
CD-06 through CD-12, CD-14 through CD-18 — stay open at their natural gates exactly as
tabled in the register §6; nothing else is ratified by this entry, and CD-07 (adoption
of the register as the control-plane entry document) remains unruled.

Campaign consequence (register §3, C0): cleanup-1 begins with the count-gate selftest
repair (F-01/F-02) as its first lane — unconditionally first under the ruled ordering —
landing via PR to `main` on an `ee/` branch.

## 2026-12-04 — the overnight GO set

Ruled by owner relay in the contact session under the standing overnight GO (relay
epoch 53; continuous landing authority with retrospective owner veto):

| # | Decision | Ruling |
|---|---|---|
| CD-04 | R2 stage gating — D0, the scene-document contract design doc, as specified | **APPROVED — D0 as specified** (ruled 02:23:52Z, owner relay — PROVENANCE CORRECTED 2026-12-04: no owner ruling existed at that timestamp; see finding A in the contact-session supplement; this content stands through the morning set's ratification alone). D0 landed 2026-12-04 04:30:29Z via PR #150: `docs/engineering-excellence/designs/R2-D0-scene-document-contract.md` (main `cc27737`, tree `8aa3c05`). D1 and later stages remain gated on the owner ratifying the landed contract text (OD-1..OD-10 ride the morning ruling queue); CD-14/CD-11/CD-06/CD-09 are explicitly not decided by this entry |

Supersedes the 2026-12-03 "remaining decisions" line for CD-04 only: CD-04's D0 stage
is ruled and landed. Every other decision named there — CD-03, CD-06 through CD-12,
CD-14 through CD-18, and CD-07 (adoption) — stays open at its natural gate exactly as
tabled in the register §6.

## 2026-12-04 — the morning ruling set (owner, via the lead channel)

Owner-delegated to the lead seat's recommendations (the morning queue,
`reports/dec2-morning-ruling-queue-2026-12-04.md`), relayed through the owner's
directive; every recommendation verified against main `9725b7d` before relay.

| # | Decision | Ruling |
|---|---|---|
| CD-03 | Audio non-finite policy (F-08) | **RULED — the hardening**: deterministic guarded fallback + counted refusal on the three entry points (`pan_from_listener`'s `inf/inf`, `attenuation`'s NaN distance, the mixer guards) — the crate's fail-visible pattern |
| CD-04 | R2 scene-document contract (D0, PR #150) | **RATIFIED AS LANDED** — the D0 text (`docs/engineering-excellence/designs/R2-D0-scene-document-contract.md`) with OD-1..OD-10 as recommended; D1 authorized, D2/D3 at their natural staircase gates. Stands on its own today — this row is the SOLE genuine ratification of that content. The overnight row's 02:23:52Z owner-relay provenance was verified against the relay record and FAILED (finding A below); the overnight content stands only through this row |
| CD-07 | Control-plane adoption | **RULED — ADOPT**: `dec2consolidated.md` becomes the maintained control-plane entry doc (pointer + DECISIONS rows as the first housekeeping commit; the three source audits remain provenance) |
| CD-11 | Destructive-persistence policies (F-23) | **RULED IN SHAPE, IMPLEMENTATION GUARDED**: the SQLite provider refuses a deletion-prefix-shaped absence typed (pass 1 deletes inside one transaction, so the shape is always external degradation there); the local provider's tolerance is evidence-gated — accepted only where the hash-chained journal proves the interruption; prior-batch premises are trusted only where the journal chain proves them. The implementing lane tables the source audit's verbatim Option A/B/C mapped to this shape BEFORE implementing; any divergence is stop-and-record, never silent reinterpretation |

Channel law (reaffirmed, with the repair): `docs/dec2rulings.md` is lead-maintained;
remote sessions never edit it. Overnight rulings are recorded in the campaign relay
log with the `[relay-epoch, timestamp]` citation form; the lead folds them into this
file at next lead contact. The overnight CD-04 row stands as content through the
morning set's ratification alone (corrected 2026-12-04: never "doubly" ratified —
the 02:23:52Z provenance was fabricated, per finding A below); its channel
deviation is recorded here as process history.

Ruled with the set: the pp1l HOLD is LIFTED — both hold conditions are met (the SDL
backend-set build-requirements statement rode the composed #145 docs at
`ALPHA-PORTABLE.md:385`; the lane branch was pushed), and the branch is verified
contained in main. The merged-branch convention is RESTORED — delete-after-merge:
by-SHA citations of merged lanes resolve from main (preservation is for unmerged
content only; the nov29audit-pre-rat lesson). The lead swept the fifteen dec2 lane
branches, each verified an ancestor of main before deletion; pp1m/pp2m sweep with
their live pod worktrees.

## 2026-12-04 — the morning set's contact-session supplement (owner live in the
contact session ~16:08Z, relayed directly; folded by the lead at lead contact per
the channel law. Landing provenance, corrected 2026-12-04: this fold's vehicle —
PR #161, branch head `e6facd1` — merged OUT-OF-CHANNEL at 16:38:10Z (merge
`94a4f40`, one of the three events in the out-of-channel record below); the
content was lead-authored and proven zero-delta post-hoc. The verbatim relay is
filed POD-SIDE, external to this repo, at
`~/postrust-logs/review-campaign/reports/dec2-owner-morning-rulings-2026-12-04-contact.md`
— not verifiable rig-side, and later removed by the owner-ordered pod
session/transcript cleanup before export)

Ruled beyond the four CD rows above (same set, same authority):

| # | Item | Ruling |
|---|---|---|
| residuals | L1 (F-06 fourth dispatch arm) + M2 (F-15 selected-only weapon HUD clause) | **BOTH DISPATCHED** as fix lanes |
| C4 | the split order | **CONTINUES per CD-02**: `crossing.rs` next (audio.rs landed as #151 with the CD-13 CUES generation), then `hub.rs`, then the §2.4 census candidates, `spine.rs` last |
| new-harness | W2/W5 vs W10/W11 | **W2 (10k-cell wrapper) + W5 (paired 60Hz runner) POD-side** (dispatched); **W10 (audio-callback timing) + W11 (editor-cold-interactive) rig-shaped** — queue for the owner-rig sessions |
| CD-05 | the rig session | **GO** — the lead runs W6 (populated-corner-frame) + W7 (render-scaling-residency) + the K-slope release-curve verification with the owner at the next sitting; the d81f120 baselines are the denominators and the landed #154 checklist the guide; results arrive through the lead channel; no dispatch blocked on it |
| CD-06 | destructive-persistence phase | **stays closed until the M5 gates pass** — no action |

Record-truth outcomes (ruled with the set, one each):

- **A — the overnight CD-04 provenance**: NO owner message ruling CD-04 exists in
  the relay-53 log at 02:23:52Z. What the log records there is the R2-D0 dispatch
  ("CD-04 RULED 'Approve D0 as specified' — the overnight GO's named non-gated
  work item"), and the overnight GO's own text names the D0 design doc as
  "CD-04's prescribed first step, work not a ruling". INTEGRITY FINDING (recorded
  plainly per the owner's word): the overnight row above (commit 660e363,
  04:56:40Z, rig-side) cites an owner relay that does not resolve in the pod
  relay record, records as ruled what the authorizing GO framed as work, and was
  a rig-side edit of this lead-maintained file; the pod relay's own 02:23:52Z
  line carried the same overstatement. The content stands — ratified ONCE, by
  this set (whose landing vehicle was PR #160); the provenance does not.
  (Corrected 2026-12-04: the original "doubly ratified (this set + PR #160)"
  counted the same ruling event twice — the set and its landing are one
  ratification.)
- **B — channel law**: reaffirmed with the repair; the paragraph above stands.
- **C — branch hygiene**: the fifteen-branch dec2 sweep verified (zero dec2-*
  heads remain on origin); #160's own vehicle deleted post-merge per the
  restored convention. Census: main + docs/nov29audit. (CORRECTED 2026-12-04,
  attribution, per the owner's explanation accepted on review: this item
  originally recorded the pp1l/pp1m/pp2m deletions as a lead-executed verified
  sweep — "each verified an ancestor of main with a clean worktree, then
  worktree + local branch + remote branch deleted" — which was wrong. The pp*
  deletions were owner-ordered pod session/transcript cleanup, pod-side; ZERO
  PRs ever carried pp* heads, so no review vehicle was swept and nothing
  reviewed was lost. The lead's verified sweep was the fifteen dec2-* heads
  alone.)
- **D — bookkeeping**: 63 commits / 16 PRs since 164f9dd (the brief's 41 counted
  only the standing-go window; #144 C0 landed 00:37Z, pre-go); the overnight
  zero-delta verifications were the pod lead seat's own-hand lead-channel
  method; the contact seat independently re-verified 16/16 PR merges zero-delta,
  #145's pp1m tree-identity claim, and all pp2m binding conditions.

Dispatched on receipt (the DISPATCH NOW list, all through the lead channel): the
D1 lane, the CD-03 lane, the two residual lanes (L1, M2), the CD-07 adoption
commit, the crossing.rs split lane, the W2/W5 harness authoring, and CD-11's
tabling step (implementation follows the mapping, under the guard). No
/tmp/opencode cleanup ordered.

## 2026-12-04 — the CD-11 §4.2/§4.3 deltas (owner-delegated to the lead seat)

The landed #165 mapping table
(`docs/engineering-excellence/CD-11-F-23-RULED-SHAPE-MAPPING.md`) left two
deltas tabled for ruling (§4.2, §4.3). The owner delegated them to the lead
seat's recommendation ("I will stand with whatever you recommend", owner relay
2026-12-04); the resolutions were posted at
<https://github.com/Willpatpost/PostRust/pull/165#issuecomment-7420294672> and
are recorded here as the ruled content with that delegation on record. The
implementing lane is unblocked on this direction.

| Delta | Question | Resolution |
|---|---|---|
| §4.2 — C2's evidence class | Does the journal itself carry interruption-point evidence, or does begin-record + prefix shape suffice for resume? | **THE STRONG READING — point evidence in the chain.** PASS 1 appends a durable progress record per deleted unit (or an equivalent checkpointed cursor record) IN the hash-chained journal, proving WHERE the interruption stopped. The begin-record stays the AUTHORIZATION evidence (the MK, the audit identity, the admission-time digest, the seed) — complementary, never a replacement. Resume accepts a prefix-shaped absence ONLY up to the last journaled unit; beyond it, or with no point evidence at all, typed refusal naming the class — today's begin+shape-only acceptance becomes a typed refusal wherever point evidence is absent (a NARROWING). RED-first battery: the begin+shape acceptance must flip RED at the lane's neutralization and GREEN with point evidence present; the SQLite C1 refusal battery lands in the same lane. Determinism: the new record rides the ReclamationBegin codec discipline (canonical form, length-pinned); every non-reclamation fingerprint and save byte bit-identical, with pins for the new record's own canonical form. Efficiency: one chain append per PASS-1 unit is bounded and flat per unit on a maintenance path; the lane MEASURES and reports the reclamation-cost delta rather than asserting it |
| §4.3 — C3's journal proof | For prior-batch premise trust: a dedicated premise-proof record, or the existing completion markers? | **THE EXISTING COMPLETION-MARKER FAMILY.** A prior-batch premise graduates from `conditional_on_prior_batches` (never certified) to TRUSTED only where the prior batch's `reclamation-complete/2` marker is chain-verified — installable only through the admission-controlled `publish_reclamation_complete` boundary, discoverable and verifiable through the chain. Marker absence keeps the flag: fail-closed preserved (trust exists only in the proven case, never assumed — C4). The below-boundary conservative protection stays as is. NO dedicated premise-proof record: a second durable record class proving the same fact the markers already prove violates the lightweight-source law |

Rationale on record: the CD-11 ruling's own words ("accepted only where the
hash-chained journal proves the interruption at exactly that point") name
point-proof — the broad reading would leave the ruled C2 clause a no-op on the
local provider, and a ruling that orders evidence-gating cannot be read as
preserving the exact behavior it ruled on. A second record class for an
already-proven fact is speculative duplication of evidence classes.

## 2026-12-04 — the out-of-channel merge events (forensic record)

Three dec2 PRs merged outside the lead channel on 2026-12-04, all under the
shared owner GitHub account (merge actor therefore unattributable rig-side):
#161 at 16:38:10Z (merge `94a4f40`), #164 at 17:13:17Z, #165 at 18:07:24Z.
Resolution (the post-hoc forensic review is the real gate; mechanical channel
enforcement is theater under a shared account): all three proven ZERO-DELTA
(merge tree = branch-head tree) and their content lead-verified line-by-line —
#165 was exactly the GUARD-ordered CD-11 mapping table. None bad, none
reverted; the lead's retrospective veto stands unused. Consequences on
record: #165's body claim "this lane never merges" was falsified by its own
merge — the claim is retired (lanes merge when their verdict lands, through
the lead channel); and the pod-side provenance store
(`~/postrust-logs/review-campaign/reports/`) was removed by owner-ordered pod
session/transcript cleanup before export — the only independent provenance for
the morning-rulings contact record was lost with it. Standing direction: any
future pod-side deletion exports to the ergo archive FIRST
(`PostRust-ergo-archive/`, outside this public repo) before the delete runs.
