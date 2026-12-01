//! The M3 undo op-stack (EDITOR-ROADMAP M3): the in-memory
//! reversible-op history behind undo/redo.
//!
//! WHAT THIS MODULE OWNS: the reversible-op record and its two
//! stacks. Pure CPU, fixed-order, no window, no renderer, no wall
//! clock — the same discipline as [`super::edit`]. The record's
//! shape is the owner's 2026-12-01 evening ruling VERBATIM: one op
//! names `{object id, field, before-value, after-value}` — the
//! four-part shape an M4 journal adapter can serialize verbatim
//! (replay is its second consumer; THE WEDGE STAYS OPEN). M3 keeps
//! the log IN-MEMORY ONLY: no persistence, no speculative
//! serialization — the stack is born empty at project open and
//! dies at close, so undo history does NOT survive restart and
//! project-level undo is not advertised until the journal form
//! lands.
//!
//! THE COMMIT RULES (the owner's rulings, binding): a COMPLETED
//! drag creates one entry (a drag that ends at a different
//! translation than it started — the same condition that sets the
//! dirty flag, reported by [`super::EditMachine`]'s committed
//! outcome); a CANCELLED drag creates none (the m2c cancel path
//! already restored the exact pre-drag bits — the op-stack rides
//! the commit, never the cancel); numeric edits commit through the
//! SAME op type ([`super::Inspector`]'s fields route through
//! [`OpStack::commit`]); and a new edit CLEARS the redo history.
//!
//! THE DEPTH BOUND (priority 3, costs bounded in history): the
//! undo stack holds at most [`OP_HISTORY_DEPTH`] ops — beyond the
//! cap the OLDEST falls off (documented, not silent). Eviction is
//! safe because every op is SELF-CONTAINED: each records its own
//! before/after pair, so undoing the oldest retained op still
//! restores a state that really existed. The bound only limits how
//! far back undo reaches; the durable journal owns the real
//! history. Redo is bounded by construction: it can never exceed
//! the undo depth it branched from.

/// The authored field one op edits — the journal-nameable half of
/// the op record's shape. M3 owns exactly one field; the M4 journal
/// adapter names it when the op-log shape gains its serializer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SceneField {
    /// The object's whole translation `[x, y, z]` — the m2c gizmo's
    /// ground-plane drag and the inspector's numeric commit are ONE
    /// operation (the owner's M3 ruling: they route through the same
    /// op type).
    Translation,
}

/// One reversible authored-scene edit: the object, the field, the
/// before-value, and the after-value. In-memory only at M3 (see the
/// module doc — the M4 journal adapter is the wedge this shape
/// stays open for).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SceneOp {
    /// The authored object's stable ID (the outliner's row identity).
    pub(super) object: u64,
    /// The field the op edits.
    pub(super) field: SceneField,
    /// The field's value before the edit — what undo restores.
    pub(super) before: [f32; 3],
    /// The field's value after the edit — what redo re-applies.
    pub(super) after: [f32; 3],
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

    /// Pops one undo step onto the redo stack, returning the op —
    /// the caller applies its before-value (the state the edit
    /// found). `None` when the history is empty.
    pub(super) fn undo(&mut self) -> Option<SceneOp> {
        let op = self.undo.pop()?;
        self.redo.push(op);
        Some(op)
    }

    /// Pops one redo step back onto the undo stack, returning the
    /// op — the caller applies its after-value (the state the edit
    /// authored). `None` when the branch is empty.
    pub(super) fn redo(&mut self) -> Option<SceneOp> {
        let op = self.redo.pop()?;
        self.undo.push(op);
        Some(op)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One translation op for the authored starter crate (ID 1).
    fn op(before: [f32; 3], after: [f32; 3]) -> SceneOp {
        SceneOp {
            object: 1,
            field: SceneField::Translation,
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
        assert_eq!(ops.undo(), Some(op([2.0; 3], [3.0; 3])));
        assert_eq!(ops.undo(), Some(op([1.0; 3], [2.0; 3])));
        assert_eq!(ops.undo(), Some(op([0.0; 3], [1.0; 3])));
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
        assert_eq!(ops.undo(), Some(op([1.0; 3], [2.0; 3])));
        assert!(ops.can_redo(), "undo opened a redo branch");
        // The new edit clears it.
        ops.commit(op([1.0; 3], [9.0; 3]));
        assert!(!ops.can_redo(), "the new edit cleared the redo history");
        assert_eq!(ops.redo(), None, "the branch stays cleared");
        // The undo history carries both surviving edits.
        assert_eq!(ops.depth(), 2);
        assert_eq!(ops.undo(), Some(op([1.0; 3], [9.0; 3])));
        assert_eq!(ops.undo(), Some(op([0.0; 3], [1.0; 3])));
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
            ops.undo(),
            Some(op([135.0; 3], [136.0; 3])),
            "undo pops the newest commit first"
        );
        let mut deepest = None;
        while ops.can_undo() {
            deepest = ops.undo();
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
}
