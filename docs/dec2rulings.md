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
| CD-04 | R2 stage gating — D0, the scene-document contract design doc, as specified | **APPROVED — D0 as specified** (ruled 02:23:52Z, owner relay). D0 landed 2026-12-04 04:30:29Z via PR #150: `docs/engineering-excellence/designs/R2-D0-scene-document-contract.md` (main `cc27737`, tree `8aa3c05`). D1 and later stages remain gated on the owner ratifying the landed contract text (OD-1..OD-10 ride the morning ruling queue); CD-14/CD-11/CD-06/CD-09 are explicitly not decided by this entry |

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
| CD-04 | R2 scene-document contract (D0, PR #150) | **RATIFIED AS LANDED** — the D0 text (`docs/engineering-excellence/designs/R2-D0-scene-document-contract.md`) with OD-1..OD-10 as recommended; D1 authorized, D2/D3 at their natural staircase gates. Stands on its own today; also doubly confirms the overnight row above, whose 02:23:52Z owner-relay provenance is being verified against the relay record, not assumed |
| CD-07 | Control-plane adoption | **RULED — ADOPT**: `dec2consolidated.md` becomes the maintained control-plane entry doc (pointer + DECISIONS rows as the first housekeeping commit; the three source audits remain provenance) |
| CD-11 | Destructive-persistence policies (F-23) | **RULED IN SHAPE, IMPLEMENTATION GUARDED**: the SQLite provider refuses a deletion-prefix-shaped absence typed (pass 1 deletes inside one transaction, so the shape is always external degradation there); the local provider's tolerance is evidence-gated — accepted only where the hash-chained journal proves the interruption; prior-batch premises are trusted only where the journal chain proves them. The implementing lane tables the source audit's verbatim Option A/B/C mapped to this shape BEFORE implementing; any divergence is stop-and-record, never silent reinterpretation |

Channel law (reaffirmed, with the repair): `docs/dec2rulings.md` is lead-maintained;
remote sessions never edit it. Overnight rulings are recorded in the campaign relay
log with the `[relay-epoch, timestamp]` citation form; the lead folds them into this
file at next lead contact. The overnight CD-04 row stands as content (doubly
owner-ratified today); its channel deviation is recorded here as process history.

Ruled with the set: the pp1l HOLD is LIFTED — both hold conditions are met (the SDL
backend-set build-requirements statement rode the composed #145 docs at
`ALPHA-PORTABLE.md:385`; the lane branch was pushed), and the branch is verified
contained in main. The merged-branch convention is RESTORED — delete-after-merge:
by-SHA citations of merged lanes resolve from main (preservation is for unmerged
content only; the nov29audit-pre-rat lesson). The lead swept the fifteen dec2 lane
branches, each verified an ancestor of main before deletion; pp1m/pp2m sweep with
their live pod worktrees.
