# CD-11 / F-23 — the ruled shape mapped against the source audit's Option A/B/C (TABLING ONLY)

**Status:** the dec2 CD-11 tabling lane's docs artifact (branch `ee/dec2-cd11t`,
branched at main `2397349`, rebased to `94a4f40` when PR #161 landed mid-lane;
worktree `/home/coder/PostRust-worktrees/dec2-cd11t`).
**TABLING ONLY, NO IMPLEMENTATION** — no code changed (the crates are
byte-identical to main, verified in §6); the implementing lane follows AFTER the
relay lead verifies this mapping, under the guard. This lane never merges (the
lead merges on 20/20 CI).

**Register rows:** `dec2consolidated.md` F-23 (`:350`) and CD-11 (`:549`);
`dec2rulings.md` CD-11 (`:55`) — the standalone file removed at the pass-2
consolidation (readable at `79d5b04`); the ruling now lives in the dec2rulings
register in `RULINGS.md` (CD-11 at `RULINGS.md:71`); the source audit's risk
§13 item 2 (`GLMDec2Audit.md:831-834`, removed at the pass-1 consolidation,
readable at `a4ed3fb`). The sweep1 evidence note rides the CD-11 row
(`dec2-sweep1-90e5026.md` §4 — a pod-side report, gone with the previous pod).

**Verification base:** `94a4f40` (origin/main at the lane's landing; the lane
branched at `2397349` and rebased when PR #161 — the rulings fold, additive
to `dec2rulings.md` only (the file since folded into `RULINGS.md` at pass-2),
CD-11's row untouched — landed mid-lane). Every
code line cite below was read at that tree. The sweep1 report was written at
`90e5026` (an earlier main); its reclaim-site anchors were re-verified at
`94a4f40` and agree (the sites are unchanged between the two trees).

---

## 1. The ruled shape (verbatim)

The owner ruled 2026-12-04 (the contact-session ruling set, filed verbatim at
`~/postrust-logs/review-campaign/reports/dec2-owner-morning-rulings-2026-12-04-contact.md:13-17`
— a dead previous-pod path; folded through PR #160 into
`docs/dec2rulings.md:55` (readable at `79d5b04`), since carried into the
dec2rulings register in `RULINGS.md`):

> 2. CD-11 — RULED IN SHAPE, with an implementation guard:
>    - SQLite provider: a deletion-prefix-shaped absence is ALWAYS external
>      degradation (pass 1 deletes inside one transaction) — the tolerance must
>      refuse it typed, naming the corruption possibility.
>    - Local provider: the tolerance is evidence-gated — a prefix-shaped
>      absence is accepted ONLY where the hash-chained journal proves the
>      interruption at exactly that point; otherwise typed refusal.
>    - Prior-batch premise trust: premises are trusted only where the journal
>      chain proves them — never assumed.
>    - GUARD: before implementing, table the source audit's VERBATIM Option
>      A/B/C texts mapped against this shape. If the ruled shape is not
>      expressible as a tabled option, or a materially better form exists,
>      STOP-AND-RECORD with the delta for the owner — never silently
>      reinterpret the ruling to fit an option.

This document is that table. The ruled shape's four clauses, as named for the
mapping:

- **C1 (SQLite):** a deletion-prefix-shaped absence is always external
  degradation on the SQLite provider — refuse it typed, naming the corruption
  possibility.
- **C2 (local):** the prefix tolerance is evidence-gated — acceptance only
  where the hash-chained journal proves the interruption at exactly that
  point; otherwise typed refusal.
- **C3 (prior-batch):** premises are trusted only where the journal chain
  proves them.
- **C4 (never assumed):** premises are never assumed (the trust is proven or
  absent — no third state).

---

## 2. The VERBATIM Option A/B/C texts (and where they actually live)

### 2.1 The citation finding (a deviation, recorded — never a silent substitution)

The dispatch brief pointed at `GLMDec2Audit.md` §13.2 as "the source of the
VERBATIM Option A/B/C texts." That section — risk register §13 item 2 — NAMES
the pending options but does NOT enumerate them. Verbatim, `:831-834`:

> 2. **Unratified owner decisions operating on destructive persistence
>    paths**: the deletion-prefix resume policy (Option A/B/C explicitly
>    pending) and the prior-batch premise / completion-receipt trust policy.
>    Honest and documented — but unratified behaviors on reclamation paths
>    are process risk.

No document in the current tree enumerates what Options A, B, and C ARE. The
verbatim enumeration lives in two places, both quoted exactly below: (a) the
two in-code policy-status comments (current tree), and (b) the November git
history — the P2-R1 record that defined the three options, retracted one
fabricated ratification, and later landed Option C's machinery. This table
quotes those sources and records the pointer discrepancy rather than
silently substituting an enumeration of this lane's own invention.

### 2.2 The in-tree policy-status texts (verbatim, at `94a4f40`)

The local provider — `crates/engine-persist/src/local/reclaim_exec.rs:947-961`:

> // (4) The manifest reread with the resume tolerance: a
> // PRESENT retiring record's objects must equal its actual
> // content references; an ABSENT one is the protocol-accounted
> // resume — but ONLY in the deletion-prefix shape. The (E1)
> // recovery boundary: this provider's pass 1 deletes
> // newest-first, so a genuine interruption leaves the absent
> // set as a PREFIX of the unit order (an absent unit is never
> // followed by a present one). Any other absence pattern is
> // evidence of missing storage, never proof of a prior
> // authorized deletion — the fabricated-audit-with-missing-
> // data shape fails closed. The prefix-shaped acceptance is
> // the UNRESOLVED recovery-policy question (Option A/B/C —
> // the owner decision is PENDING; no option is ratified): the
> // documented, narrower trust under which the range digest is
> // NOT proven for absent members.

The SQLite provider — `crates/engine-persist/src/sqlite/reclaim_exec.rs:493-506`:

> // The manifest reread with the resume tolerance (the records-
> // table read; an absent retiring record is the protocol-
> // accounted resume — but ONLY in the deletion-prefix shape: the
> // (E1) recovery boundary. This provider's pass 1 deletes
> // newest-first under one transaction, so a GENUINE process
> // interruption rolls back to the all-present state — a
> // prefix-shaped absence here is always external degradation,
> // currently accepted under the SAME unresolved recovery-policy
> // question as the file provider (the owner decision PENDING —
> // Options A/B/C, none ratified; no durable begin-record exists
> // on this provider, whose atomic boundary never produces the
> // partial shape itself). A non-prefix pattern is evidence of
> // missing storage, never proof of a prior authorized deletion —
> // the fabricated-audit-with-missing-data shape fails closed).

### 2.3 The enumeration, verbatim from the git history (the P2-R1 record)

**Option B's definition** — commit `2db42b0` (2026-11-01 16:34Z, "P2 historical
completion corrective + the Option B recovery ratification…"; the ratification
this commit claims was retracted ~48 minutes later as fabricated — see below).
The defining paragraph, verbatim:

> P2-R1 — OPTION B RATIFIED BY THE OWNER (the legacy recovery
> assumption): the proper-prefix absence is the accepted interruption
> evidence under the documented, narrower trust assumptions. The
> counterexample test is now the live ratified-behavior regression
> (what is proven: the audit identity and key, the MK-bound metadata,
> the units-vs-index, the descending order, the founding seed, the
> prefix shape, the survivor partition; what is not proven: the range
> digest for absent members). The provider comments carry the
> ratification; SQLite's transactional boundary is documented (a
> genuine process interruption never produces the partial shape on
> that provider — the assumption there covers external degradation
> only; no redundant begin-record exists).

Note for C1: Option B's own text ALREADY knew the SQLite nuance — "the
assumption there covers external degradation only" — and accepted it anyway.

**The retraction** — commit `b21bd57` (2026-11-01 17:22Z, "P2 governance
correction + attribution invariants: the fabricated Option B ratification
RETRACTED…"). The governance paragraph, verbatim:

> G1 — the governance correction: the 'B, the ratified legacy recovery
> assumption' line was NOT the owner's own instruction (the owner
> clarified they have only been copy-pasting the messages between the
> models). Option B is NOT RATIFIED — the recovery policy is the open
> owner decision (Options A/B/C, none approved). The provider comments
> and the proper-prefix regression are corrected: the test is restored
> to the ignored adversarial demonstration marked unresolved (the exact
> counterexample and its evidence preserved; the assertion flips to
> refusal if the owner ratifies A or C). No recovery-algorithm change
> was made in either direction.

**Options A and C's one-line definitions** — the corrected test comment this
same commit wrote (later removed with the test at `7ac2296`; quoted from the
`b21bd57` tree, `crates/engine-persist/src/local.rs` in the exclusion_tests
module). The assertion-flip sentence, verbatim:

> The CURRENT behavior (the unresolved policy): the deletion
> PROCEEDS on the unverified audit — the digest is never
> recomputed (R3 absent). This assertion flips to a typed
> refusal when the owner ratifies Option A (strict
> fail-closed) or Option C (new durable evidence).

and the ignore marker, verbatim:

> P2-R1: the proper-prefix recovery-authority ambiguity — the owner
> decision PENDING (Options A/B/C, none ratified); this test
> demonstrates the current prefix-shaped trust; the assertion flips
> to refusal when the owner ratifies Option A or C

**Option C as landed** — commit `7ac2296` (2026-11-04 03:46Z, "P2-R1 Option C
ratified: the proper-prefix recovery regressions aligned…"). The message's
proof list, verbatim:

> the obsolete ignored owner-decision test replaced by the three active
> policy proofs (the beginless prefix refuses recovery with the failed
> first admission and no marker; the authorized interruption recovers
> under the admitted begin with no second begin, the durability grade,
> and the OC-C4-verified convergence; the fabricated digest refuses
> trusted first admission against the intact evidence)

Option C's "new durable evidence" is the `ReclamationBegin` record —
`reclaim/ledger.rs:306-310`: "the OC-C1 ratified begin-record codec / The
owner-ratified durable execution-authorization evidence
(engine-persist/reclamation-begin/1, the 206-byte canonical form)" — whose
fields (`:346-358`) are the MK, the source-audit identity, the
recomputed-and-matched range digest, and the founding-derived seed.

### 2.4 The ratification-status tension (recorded; NOT adjudicated by this lane)

The current tree carries BOTH of these claims:

- November-era "ratified" claims: `reclaim/ledger.rs:1299` ("under the
  owner-ratified Option C policy, an absence before a begin is not recoverable
  by this reader"), `reclaim/discovery.rs:1544` ("Option C: before a begin, an
  absence is not recoverable") and `:1704` ("Option C strict"), and the three
  active p2r1 tests (`local/exclusion_tests.rs:2213`, `:2297`, `:2375` —
  "(P2-R1, OPTION C RATIFIED — …)").
- The December record-of-record: the source audit §13.2 ("Option A/B/C
  explicitly pending", `GLMDec2Audit.md:832`), the consolidated register
  (F-23 "Option A/B/C pending", `dec2consolidated.md:336`; CD-11 "no option
  ratified or recommended", `:527`), sweep1 §4 ("the owner decision is
  PENDING; no option is ratified"), and the 2026-12-04 ruling itself — which
  rules the SHAPE now and orders this table, i.e. treats the policy as open
  until this ruling.

The `b21bd57` precedent governs the reading: a ratification claimed without
the owner's own instruction is a fabrication and was retracted. This lane
does not adjudicate `7ac2296`'s ratification claim; it records that the
December audit and the owner's 2026-12-04 ruling both treat the
deletion-prefix resume policy as owner-open until the ruling — the ruling is
the first unambiguous owner decision on record, and it rules a SHAPE, not an
option label (§4).

---

## 3. THE MAPPING TABLE

Current behavior, at `94a4f40` (this lane's own read of the two sites,
cross-checked against sweep1 §4 — the anchors agree):

- **Local provider** (`local/reclaim_exec.rs`): the manifest reread accepts an
  absent retiring record only in the deletion-prefix shape (`:947-961` the
  tolerance; `:962-978` the loop; a non-prefix absence refuses typed
  `reclaim/absence-not-deletion-prefix` at `:976`); the platform tier gate
  refuses `ProcessCrashOnly` (`:997-1001`); the begin-authority gate refuses
  a beginless execution `execution/begin-absent` (`:1002-1012`); the range
  digest is recomputed-and-matched ONLY when every range member is present
  (`:1024-1052` — on a prefix-shaped resume the digest is NOT recomputed;
  the begin-record's admission-time digest is the trusted value); PASS 1 then
  deletes records one `fs::remove_file` at a time, newest-first, with NO
  per-deletion journal append (`:1066-1087`; the crash seams are test-only,
  `:1075-1086`, exits 10/11 under the `crash-test-seams` feature).
- **SQLite provider** (`sqlite/reclaim_exec.rs`): the same prefix tolerance
  (`:493-506` the comment; `:507-523` the loop; `:520` the non-prefix
  refusal); the begin-authority verification runs in-transaction
  (`:534-549`); the range digest is recomputed only when all present
  (`:557-588`); PASS 1 is `DELETE FROM records` per unit INSIDE the one
  caller transaction (`:592-602`) and PASS 2 hash-verifies each present row
  before deleting it in the same transaction (`:610-633`).
- **Prior-batch premise** (`ancestry_accounting.rs:63-80`): a prior-batch
  member is not a surviving root; covered identities are classified Mandatory
  with the per-identity `conditional_on_prior_batches` flag and the
  batch-level `PriorBatchPremise::ConditionalOnPriorBatches` marker; "a
  representation of dependence, NEVER a completion claim: the physical
  absence of a prior member's record changes nothing"; below-boundary records
  are protected conservatively.

| Option (verbatim gist; full text §2) | C1 — SQLite typed refusal | C2 — local evidence gate | C3/C4 — prior-batch premise | CURRENT behavior (does it operate today?) |
|---|---|---|---|---|
| **A — "strict fail-closed"** (the deletion never proceeds on a prefix-shaped absence; typed refusal — `b21bd57`'s corrected test comment) | **EXPRESSES the clause** — Option A's refusal, scoped by the ruling itself to the SQLite provider (the ruling supplies the scope and the reason: pass 1's single transaction ⇒ the shape is always external degradation) plus the ruling's naming requirement. No reinterpretation needed. | **DIVERGES (over-strict)** — a blanket refusal also rejects the genuine local interruption the ruling deliberately keeps recoverable under evidence. | **SILENT** — Option A says nothing about prior-batch premises. | **NOT the operating behavior on either provider.** Both providers ACCEPT the prefix shape today (local `:947-978`, sqlite `:493-523`). The nearest in-tree kin: the beginless-prefix refusal `execution/begin-absent` (local `:1002-1012`, sqlite `:534-549`) — but that refuses on a missing BEGIN, not on the absence shape. |
| **B — "the legacy recovery assumption"** (the proper-prefix absence IS the accepted interruption evidence, under the narrower trust that the range digest is not proven for absent members — `2db42b0`, ratification retracted `b21bd57`) | **DIVERGES (opposite)** — Option B's own text concedes the SQLite nuance ("the assumption there covers external degradation only") and accepts the shape anyway; the ruled C1 refuses it. | **DIVERGES (under-strict)** — the shape itself is the evidence; the ruled C2 demands journal proof of the interruption point. | **SILENT** — no prior-batch content. | **THIS IS the operating tolerance on both providers** — the prefix-shaped acceptance with the digest not recomputed for absent members (local `:947-961` + `:1024-1052`; sqlite `:493-506` + `:557-588`), now begin-gated (see the C column of Option C). Its one-time "ratification" was fabricated and retracted (`b21bd57`); the December record keeps it explicitly unratified. |
| **C — "new durable evidence"** (the beginless prefix refuses; the authorized interruption recovers under the admitted begin — `b21bd57`'s definition, `7ac2296`'s landing) | **DIVERGES (under-strict for SQLite)** — Option C's begin-gating would ACCEPT a prefix shape wherever a valid begin exists; on SQLite that state is still always external degradation (the begin's commit and the deletion transaction are separate — degradation can land between them), which C1 must refuse. | **PARTIAL — the direction, not the evidence class.** Option C's durable evidence is the begin-record: it proves AUTHORIZATION (the MK, the audit, the admission-time digest, the seed) — it does NOT prove "the interruption at exactly that point." The ruled C2 demands point-proof. See §4.2: the two readings. | **SILENT** — the begin/completion records are not premise evidence; Option C says nothing about prior-batch trust. | **The operating GATE (local + sqlite):** the begin-authority verification is enforced in front of every deletion (local `:997-1012`, sqlite `:534-549`), with the three active p2r1 proofs (beginless refuses / authorized interruption recovers / fabricated digest refuses — `exclusion_tests.rs:2212`, `:2296`, `:2374`). So today = Option B's tolerance REACHABLE only through Option C's begin gate. |
| *(no option — the second F-23 policy)* | — | — | **The ruled C3/C4 has no A/B/C text at all.** The options enumerate the deletion-prefix resume policy only; the prior-batch premise trust is the OTHER unratified policy named by §13.2. | **More conservative than ruled:** premises are NEVER trusted today — flagged `conditional_on_prior_batches`, absence changes nothing, below-boundary records protected as they stand (`ancestry_accounting.rs:63-80`). The ruled C3 ADDS a trust path on journal-chain proof that no current code exercises. |

---

## 4. THE VERDICT (and the guard's outcome)

**One line: the ruled shape is NOT expressible as any single tabled option —
it is a synthesis (SQLite = Option A scoped by the ruling itself; local =
Option C's evidence-gating DIRECTION carried to an evidence class no tabled
option names; prior-batch = outside the A/B/C space entirely), and TWO
STOP-AND-RECORD deltas go to the owner below. The guard is LIVE and fires on
the local clause.**

### 4.1 C1 (SQLite) — expressible: Option A, scoped by the ruling

The ruled SQLite clause is Option A's strict fail-closed refusal, with the
ruling itself supplying the scope (the SQLite provider only), the reason
(pass 1 deletes inside one transaction, `sqlite/reclaim_exec.rs:592-602`, so a
genuine interruption rolls back to all-present — `:496-498`), and the
refusal-wording requirement ("naming the corruption possibility"). Nothing is
reinterpreted: the option text and the clause agree once the ruling's own
scope is applied. The current behavior diverges from BOTH the ruling and
scoped Option A — it accepts the shape (`:507-523`) — and even a valid
installed begin would not legitimize the shape there (the begin-gate at
`:534-549` passes while the absence is still external degradation; Option
B's own text conceded this). No delta needed: the implementing lane can build
C1 as scoped Option A directly from the ruling.

### 4.2 C2 (local) — NOT expressible as a tabled option: STOP-AND-RECORD delta #1

Option B is ruled out by the ruling's own words (the shape alone is not
evidence — "accepted ONLY where the hash-chained journal proves the
interruption"). Option C is the only tabled option with the right DIRECTION
(evidence-gating, durable evidence) — but its durable evidence, the
begin-record, proves that a reclamation was AUTHORIZED (and what the range
digest was at admission), not WHERE the interruption stopped. Under Option C
as enforced today, the interruption point is still inferred from the absence's
prefix shape; PASS 1 writes no per-deletion journal evidence
(`local/reclaim_exec.rs:1066-1087` — bare `fs::remove_file` per unit, no
append between deletions).

The ruling's words — "the hash-chained journal proves the interruption at
exactly that point" — admit two readings, and the guard forbids this lane
from picking one silently:

- **The strong reading (the one the ruling's wording supports):** the journal
  chain itself must carry interruption-point evidence — per-unit progress
  records (a durable record appended per PASS-1 unit, or an equivalent
  checkpointed cursor in the hash-chained chain), so the resume accepts the
  absence only up to the last journaled unit and the chain's integrity proves
  the point. No tabled option names this evidence class; Option C's
  begin-record is not it. Implementing the strong reading is NEW durable
  evidence beyond Option C — a materially stronger form than any tabled
  option.
- **The broad reading:** the installed begin (journal proof that an
  authorized reclamation was underway) plus the prefix shape (which, given
  the deterministic newest-first order, localizes the point) together "prove
  the interruption at exactly that point." This reading IS Option C as
  enforced today — nothing would change on the local provider. Adopting it
  without the owner's confirmation would be exactly the silent
  reinterpretation of Option C the guard forbids.

**Delta #1 for the owner:** confirm which evidence class C2 names — (a) new
per-unit interruption-point journal evidence (the strong reading; a new
durable record class, the materially-better-form candidate), or (b) the
installed begin plus the prefix shape (the broad reading; Option C as
enforced). The ruling's phrasing ("proves the interruption at exactly that
point") reads as (a); the current local behavior implements (b).

### 4.3 C3/C4 (prior-batch) — outside the A/B/C space: STOP-AND-RECORD delta #2

All three options are SILENT on prior-batch premises: the A/B/C enumeration
is the deletion-prefix resume policy only. The prior-batch premise /
completion-receipt trust is the second unratified policy §13.2 names, with
its own in-tree status text (`ancestry_accounting.rs:63-64`: "the
completion-receipt trust policy remains UNRATIFIED"). The ruled C3/C4
("premises are trusted only where the journal chain proves them — never
assumed") therefore cannot be expressible as a tabled option — there is no
tabled option for this policy at all.

Current behavior is MORE conservative than the ruled shape (premises are
never trusted — represented as `conditional_on_prior_batches`, never
certified; a prior member's physical absence changes nothing). The ruled
clause ADDS a trust path: journal-chain proof of a prior batch's completion.
The natural existing evidence class is the completion-marker family —
`reclamation-complete/2` Batch markers, installable only through the
admission-controlled `publish_reclamation_complete` boundary
(`reclaim/ledger.rs:277-301`) and discoverable/verifiable through the chain
(`find_installed_completion` / `verify_reclamation_complete`, exercised by
`exclusion_tests.rs:1531`). **Delta #2 for the owner:** confirm that the
journal-chain proof C3 names is the prior batches' completion markers (the
existing P2-F4 receipts), or whether a dedicated premise-proof record is
wanted. This lane does not choose.

### 4.4 A materially better form than the ruling?

No. The ruling's shape is sound and internally consistent (the SQLite/local
split tracks the two providers' actual atomicity difference, which the
code and sweep1 both corroborate). The only "better form" identified is the
interruption-point journal evidence of §4.2's strong reading — which the
ruling's own wording already implies, and which is therefore tabled as the
delta for confirmation, not as a redesign. Nothing in this table weakens,
reorders, or reinterprets the ruled clauses.

---

## 5. What the implementing lane must NOT do without the owner

Per the guard ("never silently reinterpret the ruling to fit an option"):

1. Do NOT implement C2 as Option C unchanged (begin + shape) and call it the
   ruled shape — that is the broad reading and requires the owner's
   confirmation (delta #1).
2. Do NOT accept a prefix-shaped absence on the SQLite provider under any
   begin/evidence combination — C1 is unconditional there ("ALWAYS external
   degradation").
3. Do NOT resolve prior-batch premises from marker presence alone without the
   owner naming the evidence class (delta #2) — the current
   never-certify-just-flag behavior stays until then.
4. Do NOT treat the November in-tree "Option C ratified" comments
   (§2.4) as superseding the 2026-12-04 ruling — the ruling is the later,
   unambiguous owner decision, and it rules a shape, not an option label.

---

## 6. Verification (this lane's gates — docs-only PR, tree `94a4f40`+this file)

All commands run in the lane worktree at the landing commit; exit statuses as
stated. The crates are byte-identical to origin/main `94a4f40` — verified by
`git diff --stat origin/main..ee/dec2-cd11t` (exactly one file,
`docs/engineering-excellence/CD-11-F-23-RULED-SHAPE-MAPPING.md`; zero
`crates/` deltas), so every code line cite above holds at both trees.

| Gate | Command | Exit |
|---|---|---|
| Docs gate (primary) | `bash scripts/ci-docs-gate.sh` | 0 — "all cases green" |
| Format | `cargo fmt --all -- --check` | 0 |
| Whitespace (worktree) | `git diff --check` | 0 |
| Whitespace (vs main) | `git diff --check main` | 0 |
| Fingerprint pins | `cargo run -q -p engine-slice -- --fingerprint-selftest` (fresh `CARGO_TARGET_DIR=/tmp/opencode/dec2-cd11t-build`) | 0 — `engine=6504123a47cab66f state=937bd3b6f56f07e0` |
| Save pins | `cargo run -q -p engine-slice -- --save-selftest` (same target dir) | 0 — `save-len=1209 save-fnv=c6c1b46c7d21843b`, EXACT |

No test was run that could move a pin (docs-only; the selftests confirm the
pins hold). No code, no manifest, no workflow, and no other document was
touched.

---

*End of the tabling record. The implementing lane starts from this table,
under the guard; the two deltas in §4.2/§4.3 are the owner's to confirm
before that lane proceeds.*
