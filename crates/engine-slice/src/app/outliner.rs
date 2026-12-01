//! The M3 outliner (EDITOR-ROADMAP M3): the project's authored
//! objects as a list of stable IDs, selection synchronized with the
//! viewport's selected object.
//!
//! WHAT THIS MODULE OWNS: the selection slot the outliner and the
//! viewport SHARE — selecting in either place selects in both (the
//! roadmap's sync line). Pure decision-layer code like
//! [`super::edit`]: no window, no renderer, no wall clock. The
//! machine's camera-ray pick writes the slot through the hub's
//! per-frame mirror ([`Outliner::sync_from_viewport`] — a press on
//! the crate selects its row, a press elsewhere displaces it); a
//! row click writes it directly ([`Outliner::select`]) and the hub
//! mirrors the selection into the machine, arming authoring. The
//! slot carries the object's STABLE ID (the save format's identity,
//! the row label, and the inspector's edit target — one identity
//! from the authored scene to the UI).
//!
//! The row GEOMETRY lives in [`super::hub::view`] beside the
//! buttons' rects (the layout's own concern); this module never
//! learns positions, only decisions.

/// The shared selection slot: which authored object is selected,
/// if any. `None` on a freshly opened project (nothing selected —
/// the m2c clean-start contract) and after a displacement.
#[derive(Debug, Default)]
pub(super) struct Outliner {
    selected: Option<u64>,
}

impl Outliner {
    pub(super) fn new() -> Self {
        Self { selected: None }
    }

    /// The selected object's stable ID (the inspector's edit
    /// target; the row the view highlights).
    pub(super) fn selected(&self) -> Option<u64> {
        self.selected
    }

    /// A row click selects the object — in the outliner AND in the
    /// viewport (the hub mirrors this into the machine's selection,
    /// the sync ruling's panel half).
    pub(super) fn select(&mut self, object: u64) {
        self.selected = Some(object);
    }

    /// The viewport's pick state mirrors in every project frame:
    /// the picked object (the machine's selection mapped to its
    /// stable ID) selects the row; a displacement (a press
    /// elsewhere in the viewport) clears it. Idempotent — the
    /// same value writes nothing.
    pub(super) fn sync_from_viewport(&mut self, picked: Option<u64>) {
        self.selected = picked;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M3 WITNESS (the sync ruling): selecting in either place
    /// selects in both — a row click selects the object; the
    /// viewport's displacement clears it; the viewport's pick
    /// re-selects it; the state survives frames and a fresh
    /// outliner starts with nothing selected (a reopened project
    /// starts clean).
    #[test]
    fn selection_synchronizes_both_ways_and_survives_frames() {
        let mut outliner = Outliner::new();
        assert_eq!(
            outliner.selected(),
            None,
            "a freshly opened project selects nothing"
        );
        // A row click selects.
        outliner.select(1);
        assert_eq!(outliner.selected(), Some(1));
        // The viewport mirror holds the same value: idempotent
        // frames change nothing.
        outliner.sync_from_viewport(Some(1));
        assert_eq!(outliner.selected(), Some(1), "the picked state holds");
        outliner.sync_from_viewport(Some(1));
        assert_eq!(outliner.selected(), Some(1), "selection survives frames");
        // The viewport's displacement clears it.
        outliner.sync_from_viewport(None);
        assert_eq!(outliner.selected(), None, "a press elsewhere displaces");
        // The viewport's pick re-selects — selecting in the viewport
        // selects in the outliner.
        outliner.sync_from_viewport(Some(1));
        assert_eq!(outliner.selected(), Some(1));
        // The stable ID is the slot's identity: a different object
        // displaces the previous selection, one slot only.
        outliner.select(2);
        assert_eq!(outliner.selected(), Some(2), "one selection slot");
    }
}
