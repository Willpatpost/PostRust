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
