# DECISION-P5 — The idempotent rotation-authored ledger publication

**Status:** IMPLEMENTED (this lane) · **OWNER-RATIFIED 2026-11-30** — the idempotent-publication
law accepted as implemented on the owner's rig-session review: the chain-derived tick (§2.1,
no wall-clock input representable), the write-once reuse (§2.2), the interrupted-authorship
and empty-delta rules (§2.3), the head-adjacency in-process reuse closing §4's window (the
shadow review's Phase B.2 catch accepted, the record's own honesty about the first draft's
wrong claim preserved), the position-tied idempotency key
`f(key-domain, directory content, parent head)` over the collision-classification
alternative (§3 — the ambiguity made unrepresentable, the fail-closed-by-construction
precedent), and the different-logical-cut boundary reading (§4). The five parked owner
boundaries (§4's carried list) RATIFIED AS PARKED — owner-dispatched future work with
their `[ASSUMPTION]` labels intact; the bloom/segment/cadence calibration
(IDEA-BOARD §1 row 13) remains the one open rig leg among them. Ratification may still
restate or extend any boundary below, never silently.

**Scope:** PERSIST-05 (the historical-evidence residency / eviction re-landing). This decision
record is self-contained: every claim is restated here with its source anchor, so it survives
docs reorganization without losing meaning.

## 1. The defect this decision closes (the t13/t14 revert's named blocker)

The prior program's t13+t14 eviction (`7adb09b`, reverted at `74328f0`) broke the kill/resume
convergence invariant — the resumed retirement's audit head must be byte-identical to the clean
twin's — because the rotation-authored confirmed-ledger revision record was stamped with a
WALL-CLOCK tick (`SystemTime::now().as_nanos()`). A revision record's identity is SHA-256 over
its canonical bytes (tick included, `crates/engine-persist/src/record.rs`), so two INDEPENDENT
executions of the same logical cut (the death-retry child and the clean twin) published ledger
records with different identities, and every later append (the reclamation audit, the
retirement's durable begin revision, the terminal completion marker — all of which embed their
parent hash) inherited the divergence. The forensic record: both stores' ledger records sat at
the same parent, the same epoch, the same content-derived key and the same content refs, and
differed ONLY in the tick (wall-clock nanos ~4.3 s apart); the downstream audit/begin/marker
records used the DETERMINISTIC `head.tick + 1` rule on both sides and inherited the split
through their parents.

## 2. The corrected law (as implemented)

**A retry observing the same logical cut must reuse the same published result.** Three rules in
`crates/engine-persist/src/residency.rs::author_confirmed_ledger` realize it:

1. **Deterministic by cut.** The ledger revision's tick is derived from the chain — the head
   record's own tick + 1, the same precedent every deterministic reclamation publication already
   uses (the audit revision in `crates/engine-slice/src/crossing.rs`). The publication's bytes
   are a pure function of (the parent head, the epoch, the directory content); no wall-clock
   input can enter them. The API makes this unrepresentable otherwise: the authorship takes no
   tick parameter at all.
2. **Write-once.** The revision's idempotency key is derived from the directory's content
   identity AND the parent head (see §3), so a retried authorship of the same cut finds the
   installed record through the keyed descent and verifies it byte for byte — never a double
   install, never a second boundary.
3. **The interrupted-authorship retry reuses.** A rotation observing an INSTALLED boundary with
   an EMPTY delta (the death-between-authorship-and-flip shape: the ledger was appended, the
   flip never happened, nothing new was confirmed above the boundary) returns the installed
   publication — the same revision and directory, verified standing through the medium's
   hash-verified reads — never a second chained directory, never a double-counted cumulative.
   The symmetric rule: an empty delta over an UNBOUNDED store (a rotation with no confirmed
   history) publishes NOTHING — the store keeps the no-ledger compatibility shape of every
   pre-eviction save.
4. **The in-process retry reuses the head publication** (§4's closed window): when the current
   head record's content refs contain the recomputed directory's identity — the session's own
   first publication standing at the head after a post-append failure — the authorship returns
   it, verified byte for byte (the head-adjacency rule; the shadow review's Phase B.2 finding).

The convergence proofs live in `crates/engine-persist/src/residency_cold_differential.rs`
(the same-cut twins on both providers, the interrupted-retry reuse, the empty-delta
no-publication) and in `crates/engine-slice/tests/pp_b3_reclaim.rs` (the local rotation-retry
convergence twin; the window-B death/resume twins over both providers asserting the
byte-identical audit heads).

## 3. The position-tied idempotency key (the adversarial pre-commit review's material finding)

The first draft keyed the publication by the directory content ALONE — position-independent.
The reviewed edge: the medium's reclaimed-key discipline (a reclaimed record's idempotency key
stays spent forever — the S1-reuse rejection), while the ledger RECORDS stay reclaimable (only
the directory/segment OBJECTS are reclamation survivors, by the survivor-closure expansion in
`crates/engine-persist/src/reclaim/execution.rs`). A later publication arriving at the same
content-derived key after the original record was reclaimed would find the key spent with the
keyed descent unable to locate the gone record — the append refuses `duplicate-idempotency-key`
on every retry: a LIVELOCK.

**The close (option (a) of the reviewed alternatives): the key is
`f(key-domain, directory content, parent head)`.** The authorship appends at the current head,
which strictly advances, so a reclaimed publication's (content, parent) pair is unrepresentable
at any later authorship — the only key recurrence is the genuine same-cut retry (the same head,
the same content), which is exactly what the keyed descent must find and verify. Option (b) —
a find-and-verify arm classifying key collisions — was rejected as the weaker close: it leaves
the collision detectable but must then guess between "reuse" and "refuse", while the
position-tied key makes the ambiguity unrepresentable.

## 4. The owner boundary (documented, never silent)

**The in-process retry after a post-append failure — CLOSED, not an open boundary.** A rotation failing
AFTER the ledger append (the ownership-record fault clearing, a journal-manifest I/O error, an Unknown
outcome that actually installed) and retried by the SAME session finds the head advanced to its own first
ledger record while the session's cold-boundary state is still the pre-authorship one — the position-tied
key recomputes against the moved parent and the keyed descent misses. The **head-adjacency reuse** closes
it inside `author_confirmed_ledger`: when the current head record's content refs contain the recomputed
directory's identity, the head IS this cut's own publication — reuse it, verified byte for byte. Sound
against every other shape: a genuine new rotation at a ledger-topped head computes a DIFFERENT directory
(its previous is the installed boundary's directory and its rows the new confirmations — a fresh process —
or a superset chaining the stale previous — an in-process rotation after new confirms), so the hash
equality is reachable only by the same-cut retry. Pinned at both levels: the battery's
`an_in_process_retry_after_the_append_reuses_the_head_publication` (unit) and pp_b3_rotation's
`a_manifest_fault_in_process_retry_converges_onto_the_clean_twin` (the session-level convergence over the
manifest-fault window — the window this decision's first draft WRONGLY claimed untested; the shadow
review's Phase B.2 finding proved it reachable and empirically double-publishing before the fix).

**A retry after NEW confirmations is a different logical cut.** If confirmations land between the
interrupted authorship and the retry, the retry's delta is non-empty and it publishes the
INCREMENT chained onto the installed directory — a new record, correctly so (the cut changed).
The convergence invariant covers the SAME cut only; the chain shapes of "one rotation, one
publication" and "an interrupted publication plus its increment" are intentionally different
histories. The reclamation death windows never re-rotate (the recovery completes the retirement
without a second rotation), and the rotation driver's durability-retry path
(`reestablish_pointer_durability`) re-establishes durability without re-rotating; the boundary
is recorded here because the invariant's wording could otherwise be read as demanding cross-cut
convergence.

**The parked owner boundaries carried from the preserved t13/t14 design** (unchanged, still
parked): the generic-append family gate for the confirmed-ledger domain; ledger tiering past
the segment/sketch budgets (saturation REPORTED in stats, never silently accepted); the literal
chain-reads streaming restage; the bloom/segment/cadence calibration
([ASSUMPTION: pod-measured, rig calibration pending]); the journal decoded-history generational
bound.

## 5. The head-advance contract's agreement with P4's landed frontiers

The rotation advances the canonical head by EXACTLY its ledger revision when it publishes (the
pp_b4_maintenance observation pin), and by NOTHING when it reuses or publishes none. P4's
`JournalFrontier` handles track the JOURNAL's committed-identity membership per generation and
are untouched by this design: the post-flip tracked-key reseed derives from the retained
transactions alone — the same derivation a fresh open performs — so the frontier's per-generation
view and the reseeded obligation pins never disagree (both name the retained set; the
`pp_b4_frontiers` oracle tests pin the frontier side, the rotation-retry twin pins the reseed
side). The `JournalFrontier` root re-export in `crates/engine-persist/src/lib.rs` is P4's
carried cosmetic follow-up, landed with this lane.

## 6. The residency surface accounting (P4's carried flag)

The eviction's resident-set reporting (the audit's RSS rows) accounts P4's ~56 B/node
`FrontierNode` surface: it is a JOURNAL-side residency, reported through
`JournalFrontier::retained_bytes_of` (the orchestration's census), deliberately NOT folded into
the persist `RetentionStats` rows — the two surfaces name different owners (the journal
generation's decoded evidence vs the confirmed map). The measurement rows in this lane's report
print both families separately.
