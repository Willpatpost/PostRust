# The rulings log — one append-only record of every owner ruling

**Status:** the one-rulings law, owner-ruled 2026-12-07 (the docs
consolidation, pass 2): every ruling in every campaign lands in THIS file as
a dated section, append-only, never rewritten. The pre-consolidation logs
(docs/dec2rulings.md, docs/depelim-rulings.md) are carried below
VERBATIM, in campaign-start order; their final states are readable at
`79d5b04`, the pre-pass-2 main. Later rulings append at the end.

---
# dec2rulings — the owner ruling log for the December 2026 consolidated register

**Status:** RULING LOG (living). Each entry records an owner decision made in
conversation, with date and scope. (Corrected at the night fold, 2026-12-04: this
paragraph's pre-adoption wording — "the register itself (`dec2consolidated.md` §6,
CD-01..CD-18) remains a proposed document until CD-07 is ruled; partial
ratification accumulates here. When CD-07 is ruled for adoption, these entries
fold into the control-plane DECISIONS rows as the first housekeeping commit" — is
superseded: CD-07 was RULED ADOPT in the 2026-12-04 morning set and that first
housekeeping fold landed with it. The register is the adopted control-plane entry
doc; rulings made after adoption record here first and fold onto its §6 rows as
each docs vehicle lands — the night set's CD-17/CD-18/staircase row updates are
that fold.)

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
`ALPHA-PORTABLE.md` (“The Linux build-requirements statement”); the lane branch was pushed), and the branch is verified
contained in main. The merged-branch convention is RESTORED — delete-after-merge:
by-SHA citations of merged lanes resolve from main (preservation is for unmerged
content only; the nov29audit-pre-rat lesson). The lead swept the fifteen dec2 lane
branches, each verified an ancestor of main before deletion; pp1m/pp2m sweep with
their live pod worktrees.

## 2026-12-04 — the morning set's contact-session supplement (owner live in the
contact session ~16:08Z, relayed directly; folded by the lead at lead contact per
the channel law. Landing provenance, corrected 2026-12-04: this fold's vehicle —
PR #161, branch head `e6facd1` — merged OUT-OF-CHANNEL at 16:38:10Z (merge
`94a4f40`, one of the then-three events in the out-of-channel record below —
the fourth and fifth (#163 at 21:46:34Z, #167 at 23:56:16Z) postdate this fold
and are recorded in the night set); the
content was lead-authored and proven zero-delta post-hoc. The verbatim relay is
filed POD-SIDE, external to this repo, at
`~/postrust-logs/review-campaign/reports/dec2-owner-morning-rulings-2026-12-04-contact.md`
— not verifiable rig-side, and later removed by the owner-ordered pod
session/transcript cleanup before export; the pod that carried it is
gone too)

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
([DECISIONS.md's CD-11 shape mapping](DECISIONS.md#cd-11-shape-mapping) — the
original `CD-11-F-23-RULED-SHAPE-MAPPING.md` at `4d0fd29`) left two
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

Five dec2 PRs merged outside the lead channel on 2026-12-04, all under the
shared owner GitHub account (merge actor therefore unattributable rig-side):
#161 at 16:38:10Z (merge `94a4f40`), #164 at 17:13:17Z, #165 at 18:07:24Z, #163
at 21:46:34Z (merge `f83c0c2`), and #167 at 23:56:16Z (merge `5e258b3` — the
crossing split, recorded with its adjudication in the night set below).
(Corrected at the night fold, 2026-12-04: this entry originally said "Three",
written before the #163 and #167 events; #167's merge landed during this fold's
own authoring, minutes after the lead had verified its final gates and ordered
the merge — the ordered merge's abort-on-state-change held, no double merge.)
Resolution (the post-hoc forensic review is the real gate; mechanical channel
enforcement is theater under a shared account): all five proven ZERO-DELTA
(merge tree = branch-head tree) and their content lead-verified line-by-line —
#165 was exactly the GUARD-ordered CD-11 mapping table. None bad, none
reverted; the lead's retrospective veto stands unused. Consequences on
record: #165's body claim "this lane never merges" was falsified by its own
merge — the claim is retired (lanes merge when their verdict lands, through
the lead channel); and the pod-side provenance store
(`~/postrust-logs/review-campaign/reports/`) was removed by owner-ordered pod
session/transcript cleanup before export, and the pod itself is since gone —
the only independent provenance for
the morning-rulings contact record was lost with it. Standing direction: any
future pod-side deletion exports to the ergo archive FIRST
(`PostRust-ergo-archive/`, outside this public repo) before the delete runs.

## 2026-12-04 — the night ruling set (owner, via the armed relay)

Ruled by the owner on the lead's night recommendations ("I agree with your
recommendations"), delivered verbatim through the armed relay agent at
2026-12-04 22:05:22Z. The relay text is archived rig-side, outside this public
repo, at `PostRust-ergo-archive/RELAY-2026-12-04-night.md` (the standing
export-first direction); from delivery until this fold it was the ruling of
record — the fold was deferred to the open-PR queue flush by the relay's own
instruction, so the in-flight branches would not go behind twice. Main stood at
`f83c0c2` at relay time; it stands at `d9ce2be` at this fold (the night's
landings, below).

| # | Decision | Ruling |
|---|---|---|
| CD-18 | 07's proposed budget numbers (register §4 pointer) | **RATIFIED — acceptance gates, as tabled.** Source of record: `docs/ergo-archive/reports/07-define-optimization-strategy.md` §7.2–7.8. In full: the correctness gate binds every performance landing (zero unexplained fingerprint/trace/canonical-save/packed-byte/approved-pixel differences, zero new validation errors, zero omitted vertices in W9, exact conservation, no test weakening); the interactive frame budget is 60 Hz — CPU p99 ≤ 16.667 ms AND GPU p99 ≤ 16.667 ms on the named W9 route, with complete GPU timestamps and presented cadence reported separately; 5% is a screening threshold, never proof, and every optimization must beat observed run-to-run noise with no guardrail metric regressing materially; the simulation/backlog budget (low demand = zero backlog growth; near-saturation = bounded/oscillating; overload reported as overload, never converted into a favorable throughput claim); the allocation/residency budget (zero-alloc contracts stay exactly zero; no unexplained post-warmup growth; peak AND end-state reported); the persistence budget (frontier capture stays O(1) in publication count; any sync op whose p99 approaches the frame reference is explicitly flagged as frame-boundary risk); the audio budget (zero write rejections, zero dropped triggers on the maximal route; the absolute callback threshold only after the distribution is established). 144/240 Hz remain qualification tiers until separately ratified as product requirements. These bind every R5 optimization landing from here on. The current denominator set: the `d81f120` pod session + the 2026-12-04 CD-05 rig session (`docs/engineering-excellence/RIG-SESSION-2026-12-04-CD05.md`); no historical number is a denominator |
| CD-17 | The W-union folds (register §4) | **CONFIRMED** — as tabled: 07's six workload questions enter as modes/variants of W1–W12, no new rows |
| R2 staircase | CD-04's D2/D3 gating | **CONFIRMED** — D2 (the project/application service boundary + the editor migration onto it) dispatches the moment #168 lands, sequenced AFTER the hub split (one writer per file on `app/hub.rs`; D2 builds on the decomposed shape); D3 follows D2 at its natural gate. Precondition met at this fold: #168 landed as `d9ce2be` — R2-D1 complete |

Dispatched with the set (owner GO, collision-free as listed):

1. The CD-11/F-23 implementing lane — the ruled shape (the §4.2/§4.3 resolutions
   in the entry above) mapped against the source audit's verbatim Option A/B/C in
   [DECISIONS.md's CD-11 shape mapping](DECISIONS.md#cd-11-shape-mapping)
   (the original `CD-11-F-23-RULED-SHAPE-MAPPING.md` readable at `4d0fd29`); RED-first
   batteries with teeth ×2 minimum; fail-closed preserved; no dedicated
   premise-proof record; the lane MEASURES the reclamation-cost delta; any
   divergence from the mapping table is stop-and-record, never silent
   reinterpretation.
2. The residuals wave — FIRST ITEM the #163 seat completion main-side (both seats
   exactly as verdicted, `issuecomment-7421518373`: the single-test seat at the
   :1194 precedent, name-exact, no pin moves, plus the composition clippy seat),
   then F-27/F-30/F-31/the v1 near-mask gate ordering, F-37/F-38, and the M2
   prose line. `engine-ci.yml` strictly one writer at a time: #168's clippy seat
   first (it rode the #168 branch), then the #163 seats lane, then F-37.
3. The W10/W11 harnesses (the audit's §8.2 list, the #156 manifest discipline) +
   their first baseline captures; W11's physical sessions are owner-rig,
   dispatched separately by the owner.
4. The `hub.rs` split (CD-02 continuation): the ownership map first, then the
   pure-move split with byte-identity proof — the #151 template; `app.rs` stays
   the composition point; glTF follows; the §2.4 candidates ride feature work;
   `spine.rs` last.
5. R4-1a, the Rust-native behavior seam (scripting ladder step 1, zero new
   dependencies — CD-09's standing posture): the replay fixture the first
   consumer, the sample project the second, scripted logic inside the
   determinism perimeter; 1b/1c dispatch after, driven by the one real
   interaction the owner names.

Part 4 of the relay restated the law every lane inherits (one concern per
landing, one writer per file per lane, no test weakening, pure moves proved,
pins from measured actuals only, the rig discipline) — unchanged; nothing new
was ruled there.

The #163 out-of-channel event (the fourth — the forensic entry above is
corrected to four by this fold): #163 merged OUT-OF-CHANNEL as `f83c0c2` at
21:46:34Z on head `dca1a02`, against the verdict hold `issuecomment-7421518373`,
under the shared owner GitHub account (actor unattributable rig-side). CI was
green on the head, but NEITHER seat landed: the fourth-arm witness
`presentation_without_sqlite` reached main compiled and run by no CI leg.
Adjudication (no revert): the content had been verdicted PASS (additive,
cfg-gated); the seats became the residuals wave's FIRST item (dispatch 2); the
push run on `f83c0c2` (47431878103) completed green; the forensic record is
`issuecomment-7425316984`. #168's delivered clippy seat (`15601fc`, merged in
`d9ce2be`) has since fulfilled the remedy's clippy half — the seats lane's
remaining item is the single-test seat alone, under the one-writer chain above.

Night landings (lead-channel merges; 20/20 CI on the exact heads; zero-delta
proven on both; the push runs on `f83c0c2` 47431878103, `0142d8a` 47436079524,
and `d9ce2be` 47447717906 all completed green): #170 merged as `0142d8a` at
22:13:04Z (head `b732ccf`; both wrapper Cargo.locks verified equal to the root
pins on every drifted name; the W2/W5 baselines captured — the workload
portfolio stands at 10/12); #168 merged as `d9ce2be` at 23:33:36Z (head
`1e1948f`; the g1 684 / heavy_sum 1045 re-pins live on main; the 36-witness D1
document battery in-channel; the clippy seat closes the composition matrix —
the staircase's D2 precondition is met). #167 (the `crossing.rs` split) stands
content-PASS at `9cc50b8` (`issuecomment-7425877761` — the pure-move multiset
proof, lead-executed); the pod delivered the pure freshness fold `9b63c4e`
onto `d9ce2be` (merge-base = the main tip; the payload-identity diff over the
crossing corpus + EDITOR-ROADMAP.md EMPTY) with CI 20/20 on the exact head —
and the merge then landed OUT-OF-CHANNEL as `5e258b3` at 23:56:16Z (the fifth
event, forensic entry above), minutes ahead of the lead's own ordered merge
(the ordered merge's abort-on-state-change held). Verified post-hoc:
zero-delta PROVEN (merge tree = branch tree `c024862d`); no revert — it
delivered exactly the verdicted outcome. With it the original four-PR night
queue is FLUSHED, and this fold's PR is the queue's closing act.

---

# depelim-rulings — the owner ruling log for the dependency-elimination campaign

**Status:** RULING LOG (living), seeded at lane E-0 from the owner brief
`OWNER-BRIEF-2026-12-05-DEPELIM.md` (§0: "Where this brief marks a
recommendation, handing it down constitutes the owner's ruling unless the owner
strikes the row at hand-off"). Each entry records an owner decision — made,
pre-ruled by the brief's own hand-down clause, or explicitly pending — with
date and scope. Rulings made after this seed record here first and fold onto
the register rows in `depelim-campaign.md` as each docs vehicle lands. This
file is lead-maintained; remote sessions never edit it. Owner rulings arrive
as commits on main — pull before acting on a gated item.

Row IDs: DE-1.. (depelim ruling rows; the numbering is this campaign's own,
independent of the dec2 CD- series).

## 2026-12-05 — the campaign authority set (the brief itself, handed down at dispatch)

The brief is the authority of record for the whole campaign: the five targets
(`ash`, `rusqlite`, `sha2`, `bytemuck`, `font8x8`), the SDL3 family as the one
owner-carved runtime exception, the end state (local-only
`--no-default-features` at ZERO external registry crates), and the OUT-OF-SCOPE
line (SDL3, `naga` pending §10, any NEW dependency of any kind including dev-
and build-deps — "a new dependency is an owner decision, and this owner is
saying no"). Recorded here so the gates below cite one authority.

## 2026-12-06 — the seeded gate set (E-0's seed; every known gate, its state at campaign start)

| # | Gate | State at seed |
|---|---|---|
| DE-1 | E-2 design recommendation (bytemuck replacement shape) | **PRE-RULED by brief §6, handed down unless the owner strikes it at hand-off**: (1) hand-written `unsafe impl Pod/Zeroable` per type, each with its per-type SAFETY comment (all-fields-Pod, no padding, no invalid repr) — NOT an in-workspace proc-macro; (2) the traits + the `cast_slice`/`bytes_of` helpers live in **engine-animation** (the SkinnedVertex byte boundary is the owner-justified site; renderer already depends on animation; engine-core stays pure); (3) engine-animation inherits workspace `unsafe_code = "deny"` — one scoped, documented exception for exactly this module (the SHELL-15 precedent shape: crate-level comment naming the exception, item-level allows, nothing else uncovered). The E-2 lane still tables its design note as a confirm row before implementation; any divergence from this shape is stop-and-record |
| DE-2 | E-4 rusqlite shape (Shape A delete-the-provider vs Shape B hand-rolled FFI over a vendored amalgamation) | **SHAPE-GATED PENDING — the owner's alone.** Brief §8 records Shape B as RECOMMENDED (preserves every ratified product contract — the front-door presentation+SQLite contract, D-EE-10 §4 sqlite default-on — while ending the registry dependency; the SDL precedent's pinned, statically linked, reviewed-once C snapshot, a second pinned-C asterisk, NOT a registry dependency). A recommendation is not a ruling on this row: both shapes, with measured surface numbers, are tabled in the E-4 design note ([docs/depelim-e4-design.md](https://github.com/Willpatpost/PostRust/blob/44b8367/docs/depelim-e4-design.md), landed 2026-12-06 at main `44b8367` by the relay lead — the §B.5 surface re-verified unmoved there); the ruling lands HERE before any implementation. If Shape B: the C-subset inventory (open_v2, prepare_v2, bind_*, step, column_*, finalize, exec, errmsg, extended_result_codes, busy_timeout, limit, backup_init/step/finish, close_v2) transcribed against a pinned public-domain SQLite release; the transaction contract (`BEGIN IMMEDIATE`, the typed ROLLBACK path, the WAL snapshot read) is the load-bearing invariant and its existing 5,236 measured test lines are the teeth |
| DE-3 | E-5.1 ash design doc | **REQUIRES owner ratification before any implementation.** The design doc (the FFI core — bootstrap via `vkGetInstanceProcAddr` with hand-rolled library loading, `LoadLibraryA`/`dlopen` raw externs, NO `libloading`; function-pointer tables; `repr(C)` struct transcription from the Khronos Vulkan registry, Apache-2.0, spec version cited per struct, ash's tables a cross-check only; the extension-loader shape; the Entry/Instance/Device lifetime wrappers; the module-by-module migration order; the coexistence strategy — `ash` leaves `Cargo.toml` only at the final landing; the sdl3 `ash`-feature re-point early) tables for ratification; no E-5.2..n lane dispatches before the ruling lands here. The measured foundation — the E-5.0 read-only inventory — landed 2026-12-06 ([docs/depelim-e5-inventory.md](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-inventory); the surface re-verified UNMOVED at main `2482eea` through the E-1/E-2/E-3 landings: 2,416 lines/2,474 occurrences/21 files, 159 unique `vk::` symbols, 38 `ash::` code paths, the Entry/Instance/Device wrapper histograms, the bounded sdl3 re-point surface); the design doc consumes it. The design doc LANDED 2026-12-06 ([docs/depelim-e5-design.md](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration) — TABLED FOR RATIFICATION: the FFI core and bootstrap chain, the table derivation rule with fail-closed loading, the registry-as-source `repr(C)` transcription at the 1.3.281 pin, the loader/wrapper shapes over the measured 2/8/64+11 surface, the sdl3 re-point as the first landing with its two candidate call forms, the migration order, the raw-handle coexistence, the per-landing teeth + the DE-4 rig gate); the ruling is requested here |
| DE-4 | The final ash-removal landing's owner-rig gate | **NAMED, binding:** the capture-publication byte-equality proofs (the S1g machinery, plain + composed captures), GPU timestamps live, the Vulkan allocation census byte-identical, the CD-05 corner route re-run on the physical GPU. CI/lavapipe is correctness-only (the paired protocol); **no merge of the final landing before the rig session.** Explicitly NOT in scope anywhere in E-5: no Vulkan version bumps, no feature additions, no incidental improvements |
| DE-5 | Determinism + test-law posture for every lane | **Inherited standing law, restated by the brief §1/§3:** every landing byte-identical on every determinism surface; zero test weakening; count pins move only from measured actuals; no performance claims (CD-18 — any allocation-census effect measured and reported, never advertised); every landing RED-first teeth; the divergence law (any byte difference on any pinned surface is stop-and-record) |
| DE-6 | `naga` (brief §10 — build+dev dependency, outside the five) | **TABLED UNRULED — the owner's call, NO lane without a ruling.** The ladder's end-state sentence ("literally free of registry dependencies") would require it. The feasible mechanism, if ruled: commit the precompiled SPIR-V blobs (already byte-pinned by the existing layout-pin machinery) with a checksum gate, keep naga as a dev-only regeneration tool. Do not act unruled |

## 2026-12-06 — the E-0 baseline divergence, RECONCILED (record-truth outcome, disclosed for the owner; not a ruling)

The brief's §2 baseline table does not reproduce on the LINUX host at the base
of record `bb80fe0`: measured with the commands of record and the documented
extraction rule, the default shape is **30** external crates (brief: 31),
presentation-no-sqlite **22** (brief: 23), local-only **15** (brief: 15 —
matches), default incl. build-deps **62** (brief: 63), Cargo.lock unique
externals **81** (brief: 81 — matches). The divergence is RECONCILED, not
open: re-measured at the Windows targets, `x86_64-pc-windows-msvc` AND
`x86_64-pc-windows-gnu` resolve **exactly 31/23/15/63** — the brief's numbers
are the WINDOWS-host resolution (`windows-link` is the one target-gated
external the Windows graphs add; the owner's rig is Windows), while the census
gate pins the LINUX resolution because its CI step runs on the Linux leg
(`cargo tree` resolves for the host target). local-only and the lock census
are platform-independent and match on both hosts. Before the reconciliation
every alternative extraction rule was probed and ruled out (full-line
uniqueness, `--target all`, `-e all`, `--all-features`, `-e normal,dev`, the
workspace union — none reproduces the brief's row either); one further
platform variance is recorded (aarch64-apple-darwin local-only 16, sha2's
cpufeatures pulling libc there — no CI exposure: the census step is
Linux-only by design). Disposition per the brief's own re-measure law
("never inherit this brief's numbers unmeasured") and the tie-break law (pins
only from measured actuals): the census gate pins the MEASURED LINUX values,
the reconciliation is recorded — never silently repined, never reinterpreted.
The full probing record lives in the original `depelim-baseline.md` Part A
(readable at `4d0fd29`; the [document-history](README.md#document-history) row maps
it), whose maintained continuation is the [census
baseline](FUTURE-SCRIPTING-AND-DEPS.md#census-baseline). The per-target
inventories carry the same class of delta (persist sha2 files: 8 measured vs
"~10"; bytemuck files: 13 measured vs "~30"; the ash 1,145 reconciles exactly
as the non-`passes/` 13-file line subset of the full 2,416-line/21-file
surface; the rusqlite surface reconciles exactly on nonblank lines; the
ash "~32 test refs" estimate vs 59 measured occurrences over 3 renderer
test files) — each recorded in the manifest with its measured value as the
scope of record. The owner may strike or correct any row here; nothing below
depends on the brief's unmeasured numbers.

## 2026-12-06 — the Phase 1 rulings (DE-2, DE-3, DE-6; the owner's, after the Phase 1 verification)

The Phase 1 report was verified first-hand before these rulings were taken:
merges #189–#195 confirmed against remote and API, the three eliminations
confirmed in the manifests and sources, the census gate green at
15/7/0/51/70 on the CI Linux leg, the named local-only ZERO re-measured on
the owner's Windows host, all four determinism pins exact, and the platform
reconciliation closed by direct measurement (the Windows and Linux-target
graphs differ by exactly `windows-link` ↔ `cfg-if` on the presentation-
carrying shapes, a clean +1/−1 cancel). The E-4/E-5/§10 register rows fold
in this same landing.

### DE-2 — RULED: Shape B, the vendored amalgamation + hand-rolled FFI, pinned at SQLite 3.54.1

Shape B (the brief §8 recommendation, now the ruling): the existing facade
and `sqlite/` modules keep their contracts; the rusqlite calls re-point at
an in-tree FFI over a pinned, statically linked, reviewed-once SQLite
amalgamation — the SDL precedent, a second pinned-C asterisk, NOT a
registry dependency.

- **The pinned release of record: SQLite 3.54.1** (released 2026-10-16,
  public domain, the current upstream release at ruling time). The lane's
  OPENING GATE, before the amalgamation lands: verify the applicability of
  the 2026 SQLite information-disclosure advisory (CVE-2026-50813 as
  recorded in the vulnerability databases) to 3.54.1 against the upstream
  record. If 3.54.1 is in the affected range, STOP-AND-RECORD with the
  affected-range evidence and table the pin choice back to the owner — the
  pin moves only by owner re-ruling, never by lane substitution. A newer
  upstream release alone does not move the pin.
- The C subset of record is the design note's list (open_v2, prepare_v2,
  bind_*, step, column_*, finalize, exec, errmsg, extended_result_codes,
  busy_timeout, limit, backup_init/step/finish, close_v2), transcribed
  against the pinned amalgamation.
- The load-bearing invariant, unchanged in force: the transaction
  contract — `BEGIN IMMEDIATE`, the typed ROLLBACK path, the WAL snapshot
  read — with the 5,236-line oracle as the teeth, byte-identical and
  unweakened.
- Gates at the lane: every persist SQLite battery green unregressed; the
  W5 paired-60Hz persistence harness re-run with the CD-18 budget
  unchanged or explained; the front-door contract tests unregressed; the
  census re-measured with the script's own commands of record (expected
  default 15→7, the measured sqlite tree of 8; presentation 7 and
  local-only 0 unmoved; build-deps and lock per the baseline §A.5
  survivor law — the lane's own measurements, never extrapolated).
- E-4 is dispatchable on this ruling; persist stays single-writer (no
  other persist lane may run concurrently).

### DE-3 — RULED: the E-5.1 design RATIFIED as tabled, with two pinned expectations

The design doc ([docs/depelim-e5-design.md](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration)) is
ratified as tabled — §1–§10 in full: the FFI core and bootstrap chain
(§2), the table derivation rule with fail-closed loading (§3), the
registry-as-source `repr(C)` transcription at the 1.3.281 pin (§4), the
loader/wrapper shapes (§5–§6), the sdl3 re-point as the first landing
(§7), the migration order and raw-handle coexistence (§8–§9), and the
per-landing teeth with the DE-4 rig gate (§10). Two expectations are
PINNED INTO the ruling (additions to the design, not amendments of it):

1. The wrapper Drop/destroy-semantics verification (design §6) is a
   NAMED GATE ARTIFACT of the first FFI landing (the design's L2): a
   written expectation in the lane's teeth list with its evidence,
   never an intent — the wrapper's destroy behavior is verified against
   ash's at that landing and the record shows it.
2. The §7 sdl3 re-point call form is DELEGATED to the lane: pick the
   smaller measured surface of the two candidate forms — (a) sdl3's
   non-`ash` raw-handle API, (b) the direct
   `sdl3::sys::vulkan::SDL_Vulkan_CreateSurface` extern (the
   `loader_stack.rs:473` precedent) — and record the choice with its
   rationale in the lane record. Either form satisfies this ruling.

The scope law rides unchanged: no Vulkan version bumps (the 1.1 request
stays), no feature additions, no incidental improvements; SPIR-V pins
untouched (naga unchanged). E-5.2 — the design's L1, the sdl3 re-point —
is dispatchable on this ruling; every later landing follows the design's
migration order (§8); the final ash-removal landing carries DE-4
unchanged (no merge before the owner's rig session; CI/lavapipe is
correctness-only, the paired protocol).

### DE-6 — RULED (disposition): DEFERRED, explicitly

No naga lane, no preparation, no partial steps. The ladder's literal
"free of registry dependencies" end-state sentence is not pursued at this
time: the campaign's delivered end state is the local-only product-shape
ZERO (achieved at E-2, census-pinned), with naga a build/dev-only
asterisk outside the product surface. The precompiled-blob mechanism
recorded in the seed row (commit the byte-pinned SPIR-V blobs with a
checksum gate, keep naga as a dev-only regeneration tool) remains the
feasible shape if a future owner ruling reopens it; reopening is the
owner's alone.

## 2026-12-07 — DE-6 REOPENED AND RULED: the full hand-rolled WGSL shader compiler

The owner reopened DE-6 (the reopen right reserved above) and ruled the
destination: **full replacement — naga leaves the build graph, the dev
graph, and the lock entirely.** The precompiled-blob interim is NOT taken
(throwaway against the ruled destination). The ruled shape:

- **WGSL-only.** The arc's first step migrates the four legacy GLSL shaders
  (the scene/overlay variant pairs) to WGSL; the compiler implements ONE
  frontend. (39 of 43 authored shader files are WGSL today; every SPIR-V
  pin moves in this arc regardless, so the migration adds no pin churn
  beyond the arc's own.)
- **Sequencing (hard):** the arc begins only after E-5 completes and the
  DE-4 rig gate closes — E-5's verification law is "SPIR-V pins untouched
  (naga unchanged)"; this arc moves every SPIR-V pin of record. One writer
  on the pin field.
- **The landing gate:** an owner-rig pixel-identity session across the
  corner routes on the physical GPU (the DE-4 shape) — "valid SPIR-V" is
  not "renders identically"; the driver is the only oracle for that. No
  merge before the rig session.
- **Pins and census:** every SPIR-V digest pin and spv-in round-trip test
  moves with measured rationale; the census drops the naga tree (build
  graph and lock, including the gated petgraph/crunchy resolutions);
  local-only stays ZERO; the pinned-compiler law ("naga unchanged")
  becomes unnecessary — there is no compiler left to pin.
- **Charter:** [FUTURE-SCRIPTING-AND-DEPS.md's shader-compiler
  section](FUTURE-SCRIPTING-AND-DEPS.md#4-why-hand-roll-the-shader-compiler-the-e-6-charter)
  (the E-6 charter, from the original `FUTURE-DEPS-AT-SCALE.md` §4 — readable at
  `4d0fd29`; the full lane brief is written at dispatch time, not now —
  the lightweight-source law; register row E-6).

The same 2026-12-07 session ruled the scripting stack (the hand-rolled
WASM interpreter; rhai and wasmi never enter — wasmi sanctioned only as the
interpreter arc's temporary dev-only differential-fuzz oracle, deleted
before landing). That ruling's record of record is the [dependency
rulings](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) section of
`FUTURE-SCRIPTING-AND-DEPS.md` (the original `FUTURE-DEPS-AT-SCALE.md`, readable
at `4d0fd29`, amended the D-EE-13 ladder); it is noted here
because the two rulings together fix the dependency end state the campaign
is building toward: the SDL3 carve as the sole remaining registry surface.

## 2026-12-18 — E65: THE OWNER'S PIXEL-IDENTITY VERDICT SIGNED PASS — PR #291 approved; naga officially deleted

The E-6 charter's mandatory owner-rig pixel-identity gate (ruling 6 of the
2026-12-07 dependency rulings — the DE-4 shape: "no merge before the rig
session") is **CLOSED by the owner's signed verdict**. The decision of
record is `E65-OWNER-DECISION.md` (the desktop rig package, preserved at
`~/.local/state/opencode/wave-e6-evidence/e65-qualification/` on the pod;
outer package SHA-256
`5a9d9bfb5c37875d1a606ed11b1896e0cb1c13e2b79f5d245134a5a877343ade`, with
the executor's inner evidence zip preserved byte-for-byte at SHA-256
`daaa1298750014ce2f4a616922b9673b86895395ba6333ecaae4019cc5caf725`).

The signed verdict line:

> **E65 PIXEL-IDENTITY VERDICT: PASS** — reference `8f4cb3d9` vs candidate
> `5918a366`; L-A..L-D green; all capture digests equal; validation 0/0 on
> every leg — signed off Willpatpost (owner), 2026-12-18T16:56:43-05:00.

The owner's directive, verbatim: "The PR 291 has my approval to merge and
officially delete naga." PR #291 MERGED at main `40c77918` (the 98th
landing) — **the official naga deletion**: every crate hand-rolled or
path-internal except the SDL3 carve; the lock drops 50 → 18 (the 32-name
naga chain leaves); the census end state 4/4/0/12/18, measured at the
merged tree by the standing orchestrator. The rig ran on the owner's
physical RTX 5070 Ti (driver 621.47, Vulkan 1.4.357), the four frozen
tree SHAs verified clean at both session ends, lavapipe never the
arbiter. The named residual (the unused legacy overlay pair — no runtime
consumer, not qualified by the session) rides the register's open-items
inventory for the owner's normal dispatch.

## 2026-12-19 · Desktop review of D1 through D9

The owner adopted the desktop recommendations and requested GPU-specific work
on a feature branch before returning the worktree to the pod. The
[handoff](DESKTOP-HANDOFF.md) describes the approved scope and evidence.

- D1 permits a separate per-material candidate. Final promotion still requires
  explicit sign-off on the exact reviewed change.
- D2 keeps PRCOOK02 and its 64 MiB ceiling. Repair the existing publication
  paths. Hold envelope ratification, compatibility promises, migrations and
  valuable projects. Any incompatible envelope change needs a new domain.
- D3 keeps live reparenting unchanged pending a measured reconstruction rule.
- D4 approves a 16 MiB replay report ceiling on both sides, streaming asset
  digests and exact recorder spellings for checkpoint ownership. Preserve aliases.
- D5 authorizes the shared read-only session, CLI and then timeline integration.
- D6 authorizes a generated interactive street and independent lot residency.
  Purchases, new dependencies or codecs, binding budgets and expansion beyond
  this demonstration remain reserved.
- D7 permits a focused test of the legacy shader pair. Production stays on the atlas.
- D8 authorizes preparation and clock verification. Model routing and actual
  succession still require explicit owner approval.
- D9 retains every fingerprint and workload pin. Finish the scoped multi-selection
  design if still open. Browser hosting and checkpoint v2 remain deferred.

## 2026-12-22 — After Rain #351 merge authorization

The owner chose **"Merge #351, close #350"** after the exact-head package passed fresh
independent review (NANO-3 APPROVE) and hosted CI (`50912633772`, 28/28 success). #351
was marked ready and merged with head-match protection; `main` advanced
`a0bd3ee2b8c39b5d1cdbbe4e0f08a692a3ac9074` ->
`e1d25f8b9742f0a6eb8b1b5f8a0b0137eacc9b27` from head
`a4c88b9abe5ea2683eeb4e1945d9f6a36fa76596`.

#350 head `32c92db23fc07f8ae90f81972b8b3dd395d823db` became an ancestor of `main`, so
GitHub marked #350 MERGED automatically; the requested close was therefore unnecessary
and was not retried after GitHub reported that the PR was no longer open. No branch was
deleted. This ruling grants no production rollout, migration, dependency change,
purchase, public compatibility promise, valuable-data action, or late-duplicate history-law
ratification; those remain separate owner gates.

---

## Post-#351 merge-status annotations — record reconciliation, not new rulings

The following entries reconcile the ruling log with later Git history. They record merge facts only; they do not infer a new owner directive, expand any earlier authorization, or convert a candidate into a public compatibility promise.

- **#353 — session snapshot classification:** merged at `7e1a35cb`. Decoded domains share the slash-delimited predicate while the raw recovery recognizer intentionally retains its broader prefix and separate length checks. See [DECISIONS](DECISIONS.md#session-snapshot-classification).
- **#356 — desktop graphics:** merged at `5b3bdc9891aca0fc48b9470e9934944bce99ed73` (tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`). See [PROGRAM-REGISTER](PROGRAM-REGISTER.md#historical-status--2026-12-28-main-5e58d811) and [DECISIONS](DECISIONS.md#marquee).
- **#357 — ORBIT and districts:** merged at `d586dc7c4b542cb24aa002d30074633c5217de64` on 2026-12-24, preserving tree `12901ba2f2decc6875d8bee124080971d11d0f0a` after 28/28 successful checks at `34b2e4a69c0e3bb0d5cd34b420b38d62b0c9385e`.
- **#358 — checked Play and pointer changes:** merged at `f59c8c67d077d8d412c03a282ed284409e2757c8` on 2026-12-27, tree `a589dcf508c653c9bd21977c593f099712266fc7`.
- **#359 — scripted room editing and cross-build verification:** current main at `5e58d811dcb99f08fedda78cf0ad98317afde77c` on 2026-12-28, tree `494295b886722edbb14b32c16cde8f58e76d308d`, parents `f59c8c67d077d8d412c03a282ed284409e2757c8` and `d02207bc9a9b25feae17035f4776d0d4cec275cb`. See [ENGINE-READINESS](ENGINE-READINESS.md#historical-status--pr-359-2026-12-28).

These annotations do not close physical-device, release, migration, valuable-data, or public-compatibility gates.
