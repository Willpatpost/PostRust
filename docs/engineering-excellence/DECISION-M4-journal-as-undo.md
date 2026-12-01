# DECISION-M4 — the journal-as-undo adapter's recovery semantics

Status: **LANE-RECORDED, proceeding on the recorded choice** (the
standing directive: a genuine trade is recorded with its
OWNER-RATIFICATION basis and the queue never blocks). Lane m4b,
branch `ee/m4-undo`, base `3bc8858`.

## The owner's ratified decision this implements (M4M5 chain directive §1b, VERBATIM)

> "(b) Journal-as-undo — OWNER-RATIFIED: undo entries are INVERSE
> TRANSACTIONS through the existing commit pipeline (Project's
> versioned authored-scene revisions) — no new durability surface,
> no second journal, no rebuild-by-replay. The M3 in-memory op-log
> is the adapter's input shape; M4's replay fixture is the second
> consumer that earns the abstraction (AGENTS.md priority 8). Once
> landed and proven (undo across a restart in the exit
> demonstration), project-level undo may be advertised; not
> before."

The constraints that follow from it (also owner-ratified): NO new
durability surface, NO second journal, NO rebuild-by-replay (state
comes from the head via the normal load path — the walk recovers
HISTORY, never re-executes it), and NO new format/public-API
commitment (the recovery uses only stored shapes that exist at the
base tree).

## The recorded choice (what landed)

1. **The journaled transactions.** An undo commits the op's
   BEFORE-value through `Project::move_object` (the one append
   path every save drives); a redo re-commits the AFTER-value. No
   new write path. The pipeline's own no-op rule carries the
   honest boundary: the inverse of an edit that was never journaled
   forward appends NOTHING (the value already matches the durable
   head), so nothing survives for it — witnessed
   (`an_unjournaled_undo_leaves_no_history_to_survive`).

2. **The recovery walk.** At project open, the scene-family
   revision chain (the same family filter `scene::load` walks, read
   head→parent through the read-only medium) is decoded and its
   CONSECUTIVE contents diffed into before/after pairs — `SceneOp`'s
   exact shape — bounded by `OP_HISTORY_DEPTH` (the newest 128
   pairs retained; the oldest falls off, the op-stack's own
   eviction semantics). The walk reads at most cap+1 scene
   revisions plus the non-scene records interleaved among them —
   bounded in history (priority 3), witnessed
   (`the_recovery_is_bounded_by_the_op_history_cap`).

3. **The recovered history lives BESIDE the op-stack, not in it.**
   The tail is held by the adapter (`app/journal.rs`) from open to
   close; the `OpStack` stays the in-session minting surface born
   empty at open (the m3e exit demonstration's own assertions —
   `ops.depth() == 0` after reopen, `!can_undo && !can_redo` — stay
   green UNMODIFIED). The screen's undo consults the stack first
   (the newest, in-session history), then the tail; a served pair
   LEAVES the tail for the op-stack's redo branch
   (`OpStack::offer_redo`), so redo re-applies it through the
   ordinary pop and a new edit kills it under the owner's one
   redo-clear rule.

4. **Snapshot semantics, no mid-session re-walk.** The walk runs
   ONCE at open. The journaled transactions this session appends
   extend the chain ABOVE the recovered pairs and never re-enter
   the walk — the undo's own inverse append can never be misread as
   fresh history.

5. **The walk's honest bound.** A record the walk cannot read or
   decode ENDS the recoverable history there (the readable prefix
   is what the tail holds) — the journal owns what it can prove;
   the authoring surface is `scene::load`'s own contract and is
   unaffected. Unreachable in practice on an intact store (the
   head the walk starts from is the record `load` just decoded);
   documented, not surfaced — the bounded-recovery default
   `scene::load` itself set with the scaffold-era projects.

## The alternatives considered

- **Recovery INTO the op-stack at open** (commit the recovered
  pairs via `OpStack::commit`): REJECTED — it breaks the m3e exit
  demonstration's reopen assertions (`ops.depth() == 0`,
  `!ops.can_undo()`) which the M4 mandate keeps green UNMODIFIED.
  The m3e witness pins the owner's M3 ruling that the in-memory
  STACK dies at close; §1b supersedes the SURVIVAL claim, not the
  stack's own contract. The beside-the-stack shape satisfies both
  rulings simultaneously.
- **A lazy walk on demand** (diff the chain when the undo gesture
  finds the stack empty): REJECTED — after an undo appends its
  inverse, a re-walk from the new head would read the session's
  own inverse appends as fresh history (undo-of-undo misread as
  undo). The eager snapshot needs no position tracking and no
  re-entrancy reasoning.
- **Position derivation at reopen** (reconstruct the m3e
  session's undo/redo CURSOR from the head's position in the
  chain — e.g. a trailing inverse pair re-offered as redo): REJECTED
  — it re-derives the closed session's transient branch state from
  durable bytes the journal never committed to holding (the
  in-memory branch was never a durability contract). The journal's
  transitions recover as a linear, all-applied history; the
  reopened author walks back from the head, which is exactly what
  the exit demonstration's legs exercise.
- **The combined depth cap** (stack 128 + tail 128 = at most 256
  offerable): each surface is bounded at `OP_HISTORY_DEPTH`
  individually; shrinking the tail as the stack grows was
  considered and rejected (the tail is a snapshot of the journal's
  already-recoverable history; trimming it discards reachable
  states to chase a constant). The offer stays bounded — the
  priority-3 law is the bound, not the constant.
- **Duplicating `SceneObject::decode` in the adapter**: REJECTED —
  two decoders for one format is the determinism pillar's enemy.
  The one-word `pub(super)` visibility widening on
  `scene.rs`'s existing `decode` (and `SCENE_FAMILY`) is the
  minimal unavoidable companion, flagged in the lane report per
  the m3e app.rs-declaration precedent.

## The dirty-flag interplay (recorded, not a trade)

The M3 flag derives from working-vs-last-SAVE-gesture
(`EditMachine::mark_saved`), and the m3e witness itself asserts
dirty after a redo in a state the journaled forward has already
made durable — so the journaled undo/redo deliberately do NOT
touch `machine.saved`. After a journaled undo the flag reads dirty
until the next Save gesture, which then appends nothing (the state
is already durable) and clears it: conservative by the flag's own
M3 definition ("a committed edit the save has not written" — the
write gesture, not the journal append), never a false negative.

## The second consumer (priority 8, the §1b clause)

The op-shape's consumers: the op-stack (the minter), the adapter
(the journal tail's pairs recover INTO the shape). The m4c replay
fixture (landed beside this lane as `tests/replay_fixture.rs`)
consumes the scripting surface; the shape's serialization to a
replay record remains the m4c/m4M5 territory — this lane adds no
format commitment (the walk consumes only stored shapes).

## The presentation gating (the considered choice + the owner's 2026-12-02 ruling, queued)

As landed (m3e/m4b), the adapter and its ops surface ride the
`presentation` feature gate (`app.rs`'s `#[cfg(feature =
"presentation")] mod journal; mod ops;`): they were authored as
hub-screen-tier consumers, and the gate was the E10-era default
for everything under `app/` that the headless composition did not
yet name. The content itself is pure CPU over engine-persist +
scene — the `play.rs` always-compiled class — so the gating is a
placement artifact of the landing order, not a capability
boundary.

THE OWNER'S RULING (2026-12-02, OWNER-RATIFIED — the owner
reviewed the overnight-chain audit and ruled "I agree with both";
the verbatim record lives in the campaign logs,
`OWNER-DIRECTIVE-2026-12-02-audit-rulings.md`): un-gate
`app/journal.rs` and `app/ops.rs` in a POST-ALPHA CLEANUP LANE,
queued not dispatched (the `play.rs` class), while
`inspector`/`outliner`/`hub` stay screen-tier gated; the E10
headless gate re-pins from measured actuals at that lane. Nothing
changes in this record's own semantics — the queue entry is the
whole disposition.

Recorded alongside, UNCHANGED (the audit-named asymmetry): the
commit-side eviction is capped — the journal-recovered tail
retains the newest `OP_HISTORY_DEPTH` (128) pairs, the oldest
falling off — while the redo-side offer combines the stack and
the tail for at most 256 offerable pairs (the alternatives'
combined-cap bullet below records why each surface is bounded
individually). The asymmetry stands as landed; any reconciliation
of the two caps is the post-alpha cleanup lane's or the owner's
call, never a silent change.
