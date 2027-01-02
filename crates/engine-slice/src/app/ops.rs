//! The M3 undo op-stack (EDITOR-ROADMAP M3, extended at M4): the
//! reversible-op history behind undo/redo.
//!
//! WHAT THIS MODULE OWNS: the reversible-op record and its two
//! stacks. Pure CPU, fixed-order, no window, no renderer, no wall
//! clock — the same discipline as [`super::edit`]. The record's
//! shape is the owner's 2026-12-01 evening ruling (one op names its
//! object and before/after values), carried at Phase 1 as the
//! value/structural ops the editing surface mints (the Move op — the
//! owner's M3 "one op type" ruling for drags and numeric commits;
//! the Reparent op — the 2026-12-15 Phase-1 ruling's atomic
//! parent+local record), and extended at GIZMO-2 with the Rotate and
//! Scale ops (the Phase-2 charter's one-op-per-completed-gesture law
//! on the two transform triples the gizmos now gesture — the Move
//! op's own shape) — the shape the M4 journal-as-undo adapter
//! ([`super::journal`]) consumes: the stack MINTS the ops, the
//! adapter journals each undo/redo as an inverse/forward
//! transaction and recovers the restart-surviving history back
//! into the same shape. The stack itself stays IN-MEMORY ONLY (no
//! persistence, no serialization of its own — no second journal,
//! the owner's §1b constraint): it is BORN EMPTY at project open
//! and dies at close (the m3e exit demonstration asserts it), so
//! the IN-SESSION minting surface never survives restart — the
//! surviving history is the journal's, recovered at open into the
//! adapter's tail beside this stack.
//!
//! THE COMMIT RULES (the owner's rulings, binding): a COMPLETED
//! drag creates one entry (a drag that ends at a different
//! translation than it started — the same condition that sets the
//! dirty flag, reported by [`super::EditMachine`]'s committed
//! outcome); a CANCELLED drag creates none (the m2c cancel path
//! already restored the exact pre-drag bits — the op-stack rides
//! the commit, never the cancel); numeric edits commit through the
//! SAME op type ([`super::Inspector`]'s fields route through
//! [`OpStack::commit`]); and a new edit CLEARS the redo history —
//! including the journal-recovered pairs the adapter served onto
//! the branch (ONE branch, ONE rule: the re-applied states are no
//! longer reachable; the journal owns history, not the redo
//! stack).
//!
//! THE DEPTH BOUND (priority 3, costs bounded in history): the
//! undo stack holds at most [`OP_HISTORY_DEPTH`] ops — beyond the
//! cap the OLDEST falls off (documented, not silent). Eviction is
//! safe because every op is SELF-CONTAINED: each records its own
//! before/after pair, so undoing the oldest retained op still
//! restores a state that really existed. The bound only limits how
//! far back undo reaches; the durable journal owns the real
//! history (the adapter's recovery walk carries the SAME cap, so
//! the combined offer stays bounded — see [`super::journal`]). Redo
//! is bounded by construction: it can never exceed the undo depth
//! it branched from, plus the journal-recovered tail it served.

/// One reversible authored-scene edit. The M4 journal-as-undo
/// adapter ([`super::journal`]) consumes this shape — the ops the
/// stack mints journal as inverse/forward transactions, and the
/// restart-surviving history recovers back into it. The Move op is
/// the owner's M3 ruling (the drag and the numeric commit route
/// through ONE op type); the Reparent op is the owner's
/// 2026-12-15 Phase-1 ruling (requirements 1+2: the ONE atomic
/// reversible parent op — before/after parent refs + EXACT
/// before/after local triples, restored bit-for-bit, never
/// recomputed).
use super::scene::SceneObject;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum SceneOp {
    /// One object's whole translation change.
    Move {
        object: u64,
        /// The field's value before the edit — what undo restores.
        before: [f32; 3],
        /// The field's value after the edit — what redo re-applies.
        after: [f32; 3],
    },
    /// One object's whole rotation change (GIZMO-2 — the rotation
    /// gesture's and the numeric rotation commit's ONE op type, the
    /// Move op's own law on the Euler triple: exact bits both
    /// directions, restored verbatim, never recomposed).
    Rotate {
        object: u64,
        /// The Euler radians triple before the edit.
        before: [f32; 3],
        /// The Euler radians triple after the edit.
        after: [f32; 3],
    },
    /// One object's whole scale change (GIZMO-2 — the scale
    /// gesture's and the numeric scale commit's ONE op type, the
    /// Move op's own law on the scale triple).
    Scale {
        object: u64,
        /// The scale triple before the edit.
        before: [f32; 3],
        /// The scale triple after the edit.
        after: [f32; 3],
    },
    /// A structural mint (Phase 1, slice e — the create and the
    /// duplicate): the minted object's WHOLE recorded value — the
    /// undo REMOVES the object (the never-reuse watermark keeps the
    /// id safe), the redo RESTORES it verbatim at its original id.
    Create {
        /// The minted object's recorded value.
        object: SceneObject,
    },
    /// A structural removal (Phase 1, slice e — the delete): the
    /// removed object's WHOLE recorded value — the undo RESTORES it
    /// verbatim at its original id, the redo removes it again (the
    /// LIFO order guarantees any parenting above was already
    /// undone, so the in-use refusal cannot fire on the redo).
    Remove {
        /// The removed object's recorded value.
        object: SceneObject,
    },
    /// The reparent's atomic reversible op (Phase 1, slice d): the
    /// parent ref before/after AND the local triple before/after —
    /// undo restores `(parent_before, local_before)` verbatim, redo
    /// re-applies `(parent_after, local_after)` verbatim (the
    /// world-preservation arithmetic NEVER re-runs on undo; the
    /// recorded values are the exact wire bytes both directions).
    Reparent {
        object: u64,
        parent_before: Option<u64>,
        parent_after: Option<u64>,
        local_before: [f32; 3],
        local_after: [f32; 3],
    },
}

impl SceneOp {
    /// The op's target object (the history walk's identity).
    pub(super) fn object(&self) -> u64 {
        match self {
            Self::Move { object, .. }
            | Self::Rotate { object, .. }
            | Self::Scale { object, .. }
            | Self::Reparent { object, .. } => *object,
            Self::Create { object } | Self::Remove { object } => object.id,
        }
    }
}

/// The undo history's depth bound: how many committed ops the
/// in-memory stack retains. An authoring session's honest undo need
/// (typo and experiment correction) sits far below this; the
/// journal owns anything deeper.
pub(super) const OP_HISTORY_DEPTH: usize = 128;

/// The reversible-op stacks: undo (most recent last) and redo (the
/// branch a new edit clears).
pub(super) struct OpStack {
    undo: Vec<SceneOp>,
    redo: Vec<SceneOp>,
}

impl OpStack {
    /// Retires every op naming a removed object from BOTH stacks —
    /// the record-less removal's orphan-history law (an undo step
    /// for an object that is not there can only refuse).
    pub(super) fn forget_object(&mut self, id: u64) {
        self.undo.retain(|op| op.object() != id);
        self.redo.retain(|op| op.object() != id);
    }

    /// The history for a freshly opened project: EMPTY — undo does
    /// not survive restart (the owner's M3 ruling).
    pub(super) fn new() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// Whether an undo step exists.
    pub(super) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether a redo step exists (a branch not yet cleared by a
    /// new edit).
    pub(super) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The undo stack's current depth (the bounded-history census).
    pub(super) fn depth(&self) -> usize {
        self.undo.len()
    }

    /// Commits one edit: the op joins the undo history and the redo
    /// branch CLEARS (the owner's ruling — a new edit invalidates
    /// every redo it would have re-applied). Beyond the depth bound
    /// the oldest op falls off (the module doc's eviction rule).
    pub(super) fn commit(&mut self, op: SceneOp) {
        self.redo.clear();
        if self.undo.len() == OP_HISTORY_DEPTH {
            self.undo.remove(0);
        }
        self.undo.push(op);
    }

    /// Advance after the inverse commits. The caller can refresh the
    /// redo snapshot with the exact object removed by that inverse.
    pub(super) fn undo(&mut self) -> Option<&mut SceneOp> {
        let op = self.undo.pop()?;
        Some(self.offer_redo(op))
    }

    pub(super) fn clear_redo(&mut self) {
        self.redo.clear();
    }

    /// Pops one redo step back onto the undo stack, returning the
    /// op — the caller applies its after-value (the state the edit
    /// authored). `None` when the branch is empty.
    pub(super) fn redo(&mut self) -> Option<SceneOp> {
        let op = self.redo.pop()?;
        self.undo.push(op.clone());
        Some(op)
    }

    /// Peeks the undo step [`Self::undo`] would pop — the M4
    /// journal-facing seam: the caller JOURNALS the inverse
    /// transaction first ([`super::ProjectService::move_object`]) and pops
    /// only on success, so a refused append leaves the op retained
    /// (the history unchanged, the typed refusal surfaced).
    pub(super) fn next_undo(&self) -> Option<&SceneOp> {
        self.undo.last()
    }

    /// Peeks the redo step [`Self::redo`] would pop — the
    /// journal-facing peek's redo half (the forward transaction
    /// journals before the pop, same retention rule).
    pub(super) fn next_redo(&self) -> Option<&SceneOp> {
        self.redo.last()
    }

    /// Places a JOURNAL-RECOVERED op onto the redo branch — the M4
    /// adapter's serve path: a pair the recovery walk offered
    /// (below the in-session history) moves onto the ONE redo
    /// branch as its undo consumes it, so redo re-applies it
    /// through the same pop and a new edit's
    /// [`Self::commit`]-clear kills it under the same rule as every
    /// other redo (the owner's ruling, one branch).
    pub(super) fn offer_redo(&mut self, op: SceneOp) -> &mut SceneOp {
        self.redo.push(op);
        self.redo.last_mut().expect("just pushed a redo op")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One translation op for the authored starter crate (ID 1).
    fn op(before: [f32; 3], after: [f32; 3]) -> SceneOp {
        SceneOp::Move {
            object: 1,
            before,
            after,
        }
    }

    /// WITNESS (the undo/redo walk): commit three edits, and undo
    /// returns them in REVERSE order — each op's before-value is
    /// the state the previous edit authored, so walking back lands
    /// on the born state — then redo re-applies them in order, each
    /// op's after-value. The stacks empty and refill exactly; the
    /// ops move between them, never duplicate.
    #[test]
    fn commits_undo_and_redo_walk_the_history_both_ways() {
        let mut ops = OpStack::new();
        assert!(
            !ops.can_undo() && !ops.can_redo(),
            "a fresh history is empty"
        );
        ops.commit(op([0.0; 3], [1.0; 3]));
        ops.commit(op([1.0; 3], [2.0; 3]));
        ops.commit(op([2.0; 3], [3.0; 3]));
        assert!(ops.can_undo() && !ops.can_redo());
        // Undo walks back: 3 -> 2 -> 1 -> born.
        assert_eq!(ops.undo().cloned(), Some(op([2.0; 3], [3.0; 3])));
        assert_eq!(ops.undo().cloned(), Some(op([1.0; 3], [2.0; 3])));
        assert_eq!(ops.undo().cloned(), Some(op([0.0; 3], [1.0; 3])));
        assert!(!ops.can_undo(), "the undo history emptied");
        assert!(ops.can_redo(), "the redo branch holds the walk");
        // Redo re-applies in order: born -> 1 -> 2 -> 3.
        assert_eq!(ops.redo(), Some(op([0.0; 3], [1.0; 3])));
        assert_eq!(ops.redo(), Some(op([1.0; 3], [2.0; 3])));
        assert_eq!(ops.redo(), Some(op([2.0; 3], [3.0; 3])));
        assert!(!ops.can_redo() && ops.can_undo());
        assert_eq!(
            ops.depth(),
            3,
            "the ops moved between stacks, never duplicated"
        );
    }

    /// WITNESS (the owner's clearest ruling line): a new edit
    /// CLEARS the redo history. After undo opens a branch, the next
    /// commit obliterates it — the redo branch reads empty and
    /// stays empty (the re-applied states it held are no longer
    /// reachable; the journal owns history, not the redo stack).
    #[test]
    fn a_new_edit_clears_the_redo_history() {
        let mut ops = OpStack::new();
        ops.commit(op([0.0; 3], [1.0; 3]));
        ops.commit(op([1.0; 3], [2.0; 3]));
        assert_eq!(ops.undo().cloned(), Some(op([1.0; 3], [2.0; 3])));
        assert!(ops.can_redo(), "undo opened a redo branch");
        // The new edit clears it.
        ops.commit(op([1.0; 3], [9.0; 3]));
        assert!(!ops.can_redo(), "the new edit cleared the redo history");
        assert_eq!(ops.redo(), None, "the branch stays cleared");
        // The undo history carries both surviving edits.
        assert_eq!(ops.depth(), 2);
        assert_eq!(ops.undo().cloned(), Some(op([1.0; 3], [9.0; 3])));
        assert_eq!(ops.undo().cloned(), Some(op([0.0; 3], [1.0; 3])));
        assert!(!ops.can_undo());
    }

    /// WITNESS (the bounded-history law, priority 3): the undo
    /// stack's depth is BOUNDED — commits beyond
    /// [`OP_HISTORY_DEPTH`] evict the OLDEST op, never grow the
    /// stack — and the eviction is sound: the oldest RETAINED op's
    /// before-value is still a state that really existed (every op
    /// is self-contained), so undo keeps restoring honest states.
    #[test]
    fn the_undo_history_depth_is_bounded() {
        let mut ops = OpStack::new();
        for index in 0..OP_HISTORY_DEPTH + 8 {
            let before = [index as f32; 3];
            let after = [(index + 1) as f32; 3];
            ops.commit(op(before, after));
            assert!(
                ops.depth() <= OP_HISTORY_DEPTH,
                "the depth stays bounded at every commit ({})",
                ops.depth()
            );
        }
        assert_eq!(ops.depth(), OP_HISTORY_DEPTH, "the stack sits at the cap");
        // The oldest 8 commits fell off: undo pops NEWEST-first
        // (commit 135 first), and undoing the FULL retained
        // history lands on the oldest RETAINED op's before-value —
        // the state after the 8th commit (8), NOT the born state
        // (0). Every op is self-contained, so the eviction only
        // limits reach: the restored state really existed.
        assert_eq!(
            ops.undo().cloned(),
            Some(op([135.0; 3], [136.0; 3])),
            "undo pops the newest commit first"
        );
        let mut deepest = None;
        while ops.can_undo() {
            deepest = ops.undo().cloned();
        }
        assert_eq!(
            deepest,
            Some(op([8.0; 3], [9.0; 3])),
            "the deepest undo reaches the oldest RETAINED op, not the born state"
        );
        assert_eq!(ops.depth(), 0, "the undo history emptied");
        // Redo is bounded by the branch it came from: the full walk
        // back re-applies exactly the retained ops, never more.
        let mut count = 0;
        while ops.redo().is_some() {
            count += 1;
        }
        assert_eq!(
            count, OP_HISTORY_DEPTH,
            "redo replays exactly the retained history"
        );
        assert!(!ops.can_redo());
    }

    /// WITNESS (the journal-facing peeks, M4): `next_undo` and
    /// `next_redo` READ the step without moving it — the journaled
    /// transaction applies before the pop, so a refused append
    /// leaves the op retained — and the pops return the SAME op the
    /// peeks promised.
    #[test]
    fn the_journal_peeks_read_without_popping() {
        let mut ops = OpStack::new();
        assert_eq!(ops.next_undo(), None, "an empty history peeks nothing");
        assert_eq!(ops.next_redo(), None, "an empty branch peeks nothing");
        ops.commit(op([0.0; 3], [1.0; 3]));
        ops.commit(op([1.0; 3], [2.0; 3]));
        assert_eq!(ops.next_undo(), Some(&op([1.0; 3], [2.0; 3])));
        assert_eq!(ops.depth(), 2, "the undo peek moved nothing");
        ops.undo();
        assert_eq!(ops.next_redo(), Some(&op([1.0; 3], [2.0; 3])));
        assert_eq!(ops.depth(), 1, "the redo peek moved nothing");
        assert!(ops.can_redo(), "the branch still holds the step");
        // The pops return the peeked op — the peek is the pop's
        // promise.
        assert_eq!(ops.redo(), Some(op([1.0; 3], [2.0; 3])));
        assert_eq!(ops.undo().cloned(), Some(op([1.0; 3], [2.0; 3])));
        assert_eq!(ops.next_undo(), Some(&op([0.0; 3], [1.0; 3])));
    }

    /// WITNESS (the recovered pair's branch membership, M4): a
    /// journal-recovered op offered onto the redo branch is
    /// redoable through the ordinary pop, and a NEW EDIT clears it
    /// under the owner's one-branch rule — the re-applied state it
    /// held is no longer reachable (the journal owns history, not
    /// the redo stack).
    #[test]
    fn a_recovered_op_offered_to_the_branch_redoes_and_clears_on_edit() {
        let mut ops = OpStack::new();
        let recovered = op([3.0; 3], [4.0; 3]);
        ops.offer_redo(recovered.clone());
        assert!(ops.can_redo(), "the offered pair joins the branch");
        assert!(!ops.can_undo(), "the offer touches only the redo branch");
        assert_eq!(
            ops.redo(),
            Some(recovered.clone()),
            "the ordinary pop re-applies it"
        );
        assert!(ops.can_undo(), "the redone pair joined the undo history");
        // Walk back and offer again, then a NEW EDIT clears it.
        ops.undo();
        ops.offer_redo(recovered.clone());
        assert!(ops.can_redo());
        ops.commit(op([9.0; 3], [10.0; 3]));
        assert!(
            !ops.can_redo(),
            "the new edit cleared the recovered pair with the whole branch"
        );
        assert_eq!(ops.redo(), None, "the branch stays cleared");
    }
}
