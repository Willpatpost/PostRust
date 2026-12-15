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

use super::scene::SceneObject;

/// One outliner row: the object's stable id (the row's identity)
/// and its DEPTH — the parent-chain length the view indents by
/// (capped at render; the chain itself is bounded by the forest
/// law and the 2^16 count ceiling).
pub(super) struct OutlinerRow {
    pub(super) id: u64,
    pub(super) depth: u32,
}

/// Derives the outliner's rows — the depth-first preorder of the
/// parent forest (roots in id order, each object's children under
/// it in id order), at most `cap` rows — into the caller's WARMED
/// buffers (cleared and refilled: no allocation once warm, the
/// overlay battery's zero-allocation law). Derived on access from
/// the document's id-sorted collection plus the parent edges, the
/// same derived-on-access law [`SceneDocument::asset_table`]
/// rides: no persisted row state, no reorder mutation, nothing to
/// drift. THE HONEST UI BOUND (beside the data bound): the walk
/// emits at most `cap` rows, so its cost is bounded by `cap` scans
/// of the collection (each an O(objects) pass over the id-sorted
/// slice — a handful of comparisons per row at the authoring
/// scales the panel serves; the 2^16 at-ceiling document pays
/// `cap × 2^16` simple comparisons, never a walk of the chain).
/// The document's admission already proves the parent graph a
/// forest (the marking-walk rule), so the walk terminates without
/// its own cycle defense: every successor strictly advances (a
/// child, a later sibling, or a later root).
pub(super) fn forest_rows(
    objects: &[SceneObject],
    stack: &mut Vec<u64>,
    rows: &mut Vec<OutlinerRow>,
    cap: usize,
) {
    rows.clear();
    stack.clear();
    if cap == 0 {
        return;
    }
    // The first root: the collection is id-sorted, so the first
    // parentless object is the smallest-id root.
    let Some(root) = objects.iter().find(|object| object.parent.is_none()) else {
        return;
    };
    rows.push(OutlinerRow {
        id: root.id,
        depth: 0,
    });
    // `stack` holds the CURRENT node's ancestor chain (its length
    // is the current depth); `last_root` bounds the root scan.
    let mut current = root.id;
    let mut last_root = root.id;
    while rows.len() < cap {
        // The current node's first child (children in id order:
        // the first held object naming it as parent).
        if let Some(child) = objects.iter().find(|object| object.parent == Some(current)) {
            let depth = stack.len() as u32 + 1;
            rows.push(OutlinerRow {
                id: child.id,
                depth,
            });
            stack.push(current);
            current = child.id;
            continue;
        }
        // No child: walk up until an ancestor holds a LATER
        // sibling, or the root line ends and a later root follows.
        loop {
            let Some(&parent) = stack.last() else {
                let Some(next) = objects
                    .iter()
                    .find(|object| object.parent.is_none() && object.id > last_root)
                else {
                    return;
                };
                rows.push(OutlinerRow {
                    id: next.id,
                    depth: 0,
                });
                last_root = next.id;
                current = next.id;
                break;
            };
            if let Some(sibling) = objects
                .iter()
                .find(|object| object.parent == Some(parent) && object.id > current)
            {
                let depth = stack.len() as u32;
                rows.push(OutlinerRow {
                    id: sibling.id,
                    depth,
                });
                current = sibling.id;
                break;
            }
            stack.pop();
            current = parent;
        }
    }
}

/// The stable id of visible row `index` (the press decision's
/// resolver, the ladder's step 3): derives the first `index + 1`
/// rows of the same forest order and names the row's object. The
/// CALLER bounds `index` to the layout's VISIBLE row window — the
/// pointer hit test (`outliner_row_at`) and the keyboard
/// activation route (`keyboard_route`) both do — so an invisible
/// row is never resolved (an index past the collection's rows
/// resolves to `None`; the press consumes). Event-rate work: the
/// small bounded derivation allocates its own two buffers (the
/// input path, never the render path — the overlay battery's
/// zero-allocation law is the view's own).
pub(super) fn row_id(objects: &[SceneObject], index: usize) -> Option<u64> {
    let (mut stack, mut rows) = (Vec::new(), Vec::new());
    forest_rows(objects, &mut stack, &mut rows, index + 1);
    rows.get(index).map(|row| row.id)
}

/// The shared selection slot: which authored object is selected,
/// if any. `None` on a freshly opened project (nothing selected —
/// the m2c clean-start contract) and after a displacement.
#[derive(Debug, Default)]
pub(super) struct Outliner {
    selected: Option<u64>,
    /// The last viewport pick this slot mirrored (the write-on-
    /// change edge): the machine's steady pick state re-asserts
    /// nothing frame over frame, so a ROW press (the panel's own
    /// writer, which may name an object the machine's crate-ray
    /// cannot pick) survives frames until the next pick or
    /// displacement EDGE writes through.
    synced_pick: Option<u64>,
}

impl Outliner {
    pub(super) fn new() -> Self {
        Self {
            selected: None,
            synced_pick: None,
        }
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

    /// Displaces the selection (the delete gesture's own writer —
    /// the removed object cannot stay selected): nothing selected,
    /// and the pick mirror resets so the next viewport pick edge
    /// writes through cleanly.
    pub(super) fn displace(&mut self) {
        self.selected = None;
        self.synced_pick = None;
    }

    /// The viewport's pick state mirrors in every project frame:
    /// the picked object (the machine's selection mapped to its
    /// stable ID) selects the row; a displacement (a press
    /// elsewhere in the viewport) clears it. Writes on CHANGE —
    /// the machine's pick EDGE (a pick, a displacement) writes the
    /// slot; a steady re-assertion of the same pick writes
    /// nothing, so the panel's own row selection (an object the
    /// crate-ray cannot pick) survives frames until the next edge.
    pub(super) fn sync_from_viewport(&mut self, picked: Option<u64>) {
        if picked != self.synced_pick {
            self.synced_pick = picked;
            self.selected = picked;
        }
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

    /// WITNESS (the ladder's step 3 — the row order): a
    /// deterministic depth-first traversal of the parent forest —
    /// roots in id order, each object's children under it in id
    /// order, the depth the parent-chain length. The 3-object
    /// chain the design names (1 ← 2 ← 3) renders 2 under 1 and 3
    /// under 2; a branching forest interleaves subtrees
    /// contiguously; a re-parent that moves a branch across roots
    /// moves its rows with it (the row identity stays the stable
    /// id — only the order and depth derive).
    #[test]
    fn forest_rows_follow_depth_first_id_order() {
        fn object(id: u64, parent: Option<u64>) -> SceneObject {
            SceneObject {
                id,
                parent,
                ..SceneObject::default()
            }
        }
        let (mut stack, mut rows) = (Vec::new(), Vec::new());
        let rows_of =
            |objects: &[SceneObject], stack: &mut Vec<u64>, rows: &mut Vec<OutlinerRow>| {
                forest_rows(objects, stack, rows, usize::MAX);
                (rows.iter().map(|row| (row.id, row.depth))).collect::<Vec<_>>()
            };
        // The design's chain: 1 ← 2 ← 3.
        let chain = [object(1, None), object(2, Some(1)), object(3, Some(2))];
        assert_eq!(
            rows_of(&chain, &mut stack, &mut rows),
            vec![(1, 0), (2, 1), (3, 2)],
            "the chain renders 2 indented under 1, 3 under 2"
        );
        // A branching forest: 1 has children 2 and 3 (in id
        // order), 3 has child 4, and 5 is a later root — each
        // subtree is contiguous, siblings sorted by id.
        let forest = [
            object(1, None),
            object(2, Some(1)),
            object(3, Some(1)),
            object(4, Some(3)),
            object(5, None),
        ];
        assert_eq!(
            rows_of(&forest, &mut stack, &mut rows),
            vec![(1, 0), (2, 1), (3, 1), (4, 2), (5, 0)],
            "subtrees are contiguous; children and roots sort by id"
        );
        // A cross-branch re-parent moves the rows: 4 now grows
        // from the LATER root 5 — the order and depth follow the
        // edges, never a persisted row state.
        let moved = [
            object(1, None),
            object(2, Some(1)),
            object(3, Some(1)),
            object(4, Some(5)),
            object(5, None),
        ];
        assert_eq!(
            rows_of(&moved, &mut stack, &mut rows),
            vec![(1, 0), (2, 1), (3, 1), (5, 0), (4, 1)],
            "the re-parented row moves under its new root"
        );
        // A parent LATER than its child is legal editorially (the
        // forest rule alone governs): the collection stays
        // id-sorted, the walk still finds the edges.
        let later_parent = [object(1, Some(3)), object(2, None), object(3, None)];
        assert_eq!(
            rows_of(&later_parent, &mut stack, &mut rows),
            vec![(2, 0), (3, 0), (1, 1)],
            "roots in id order; the child renders under its later-id parent"
        );
        // An empty collection (the emptied document) has no rows —
        // the honest panel for an empty scene.
        assert_eq!(
            rows_of(&[], &mut stack, &mut rows),
            vec![],
            "an empty document renders no rows"
        );
    }

    /// WITNESS (the honest UI bound): the walk emits at most `cap`
    /// rows — the visible window the layout names — and the cap
    /// zero renders nothing (the compact panel's own shape).
    #[test]
    fn forest_rows_cap_the_visible_window() {
        fn object(id: u64, parent: Option<u64>) -> SceneObject {
            SceneObject {
                id,
                parent,
                ..SceneObject::default()
            }
        }
        let chain = [object(1, None), object(2, Some(1)), object(3, Some(2))];
        let (mut stack, mut rows) = (Vec::new(), Vec::new());
        forest_rows(&chain, &mut stack, &mut rows, 2);
        assert_eq!(
            (rows.iter().map(|row| (row.id, row.depth))).collect::<Vec<_>>(),
            vec![(1, 0), (2, 1)],
            "the cap bounds the derived rows"
        );
        forest_rows(&chain, &mut stack, &mut rows, 0);
        assert!(rows.is_empty(), "a zero cap renders nothing");
    }

    /// WITNESS (the sync edge): the viewport's pick mirror writes
    /// on CHANGE — a pick or displacement edge writes the slot,
    /// and a steady re-assertion writes nothing, so the panel's
    /// own row selection (an object the machine's crate-ray cannot
    /// pick) survives frames until the next edge. The design's
    /// reorder battery rides this: the selection id survives.
    #[test]
    fn the_pick_mirror_writes_on_edges_and_row_selection_survives_frames() {
        let mut outliner = Outliner::new();
        // A pick edge selects.
        outliner.sync_from_viewport(Some(1));
        assert_eq!(outliner.selected(), Some(1));
        // A row press names an object the crate-ray cannot pick.
        outliner.select(3);
        assert_eq!(outliner.selected(), Some(3));
        // Steady frames re-asserting the SAME machine pick write
        // nothing — the row selection survives.
        outliner.sync_from_viewport(Some(1));
        assert_eq!(
            outliner.selected(),
            Some(3),
            "the steady pick re-assertion does not clobber the row selection"
        );
        // A displacement edge clears (a press elsewhere).
        outliner.sync_from_viewport(None);
        assert_eq!(outliner.selected(), None);
        // The next pick edge writes through again.
        outliner.sync_from_viewport(Some(1));
        assert_eq!(outliner.selected(), Some(1));
    }
}
