//! The M4 journal-as-undo adapter (EDITOR-ROADMAP M4, the M4M5
//! chain directive §1b, OWNER-RATIFIED verbatim): "undo entries
//! are INVERSE TRANSACTIONS through the existing commit pipeline
//! (Project's versioned authored-scene revisions) — no new
//! durability surface, no second journal, no rebuild-by-replay."
//!
//! WHAT THIS MODULE OWNS: the ops↔journal adaptation — the two
//! directions between [`super::ops`]' reversible-op shape and what
//! the journal ALREADY stores. Pure CPU, read-only over the store
//! (the same read-only medium [`super::scene::load`] walks); no
//! window, no renderer, no wall clock.
//!
//! THE TWO DIRECTIONS:
//!
//! - *Ops → journal* (the journaled transaction): an undo commits
//!   the op's BEFORE-value as a new authored-scene revision, a
//!   redo re-commits the AFTER-value — both through
//!   [`Project::move_object`], the one append path every save
//!   already drives (the hub's `ProjectScreen::undo`/`redo` apply
//!   them; this module adds no write path of its own). The
//!   pipeline's own no-op rule carries the honest boundary: an
//!   edit that was never journaled forward has an inverse that
//!   commits NOTHING (the value already matches the durable head),
//!   so nothing survives for it — the history is the journal's
//!   transitions, never a persisted op-stack (no second journal).
//!
//! - *Journal → ops* (the recovery walk): the restart-surviving
//!   history is recovered at OPEN from the scene-family revision
//!   chain — the same family filter [`super::scene::load`] walks,
//!   read head→parent like `load` does — with consecutive decoded
//!   contents diffed into before/after pairs
//!   ([`SceneOp`]'s exact shape; a pair whose translation is
//!   UNCHANGED is skipped — the asset-only transition M5's
//!   `attach_asset` appends is not an undoable move, see
//!   [`JournalUndo::recover`]'s recorded choice), bounded by
//!   [`OP_HISTORY_DEPTH`]: at most the cap's worth of pairs, the
//!   NEWEST retained (the oldest falls off, the stack's own
//!   eviction semantics carried over — priority 3, costs bounded
//!   in history: the walk reads at most cap+1 scene revisions and
//!   the non-scene records interleaved among them). NO
//!   rebuild-by-replay: the state comes from the head through the
//!   normal load path; the walk recovers HISTORY, never
//!   re-executes it. No new format or public-API commitment: the
//!   walk consumes only stored shapes that exist at this tree.
//!
//! THE RECOVERY SEMANTICS (the recorded trade — see
//! DECISION-M4-journal-as-undo.md): the walk runs ONCE at project
//! open, and the recovered pairs live in this adapter's tail
//! BESIDE the op-stack — they are NOT committed into
//! [`super::ops::OpStack`], which stays the in-session minting
//! surface born empty at open (the m3e exit demonstration's own
//! assertions pin that contract). The screen's undo consults the
//! stack first (the newest, in-session history), then the tail;
//! a served pair LEAVES the tail for the op-stack's redo branch
//! ([`OpStack::offer_redo`] — one branch, one clear rule), so it
//! redoes through the ordinary pop and a new edit kills it under
//! the owner's redo-clear ruling. The tail is a snapshot: the
//! journaled transactions this session appends extend the chain
//! ABOVE the recovered pairs and never re-enter the walk (no
//! mid-session re-walk — the undo's own inverse append can never
//! be misread as fresh history). The combined offer is bounded at
//! twice the depth cap (the stack's 128 minted + the tail's 128
//! recovered); the journal owns everything deeper.
//!
//! THE WALK'S HONEST BOUND: a record the walk cannot read or
//! decode ENDS the recoverable history there (the readable prefix
//! is what the tail holds) — the journal owns what it can prove.
//! The authoring surface is [`super::scene::load`]'s own contract
//! and is unaffected. Unreachable in practice while the store is
//! intact (the head the walk starts from is the record `load`
//! just decoded); documented here rather than surfaced, the
//! bounded-recovery default [`super::scene::load`] itself set with
//! the scaffold-era projects.

use engine_persist::{CanonicalMedium, SqliteMedium};

use super::Project;
use super::ops::{OP_HISTORY_DEPTH, SceneField, SceneOp};
use super::scene::{SCENE_FAMILY, SceneObject};

/// The journal-recovered undo history: the scene-family chain's
/// consecutive before/after pairs, OLDEST-first (a served pair
/// pops from the end — the newest — exactly like the op-stack's
/// own undo walk), held beside the op-stack from project open to
/// close.
pub(super) struct JournalUndo {
    tail: Vec<SceneOp>,
}

impl JournalUndo {
    /// Recovers the undo history an open project's journal holds:
    /// the scene-family revision chain read head→parent (the same
    /// family filter [`super::scene::load`] walks), decoded and
    /// diffed into consecutive before/after pairs, newest retained
    /// up to the depth cap. The empty history for a chain the walk
    /// cannot start (a store `load` did not just validate) is the
    /// honest default — see the module doc's bound.
    pub(super) fn recover(project: &Project) -> Self {
        let mut contents = Vec::new();
        if let Ok(mut medium) = SqliteMedium::open_read_only(project.root.join("store.db"))
            && let Ok(mut next) = medium.head()
        {
            while let Some(id) = next {
                // The honest bound: a record that fails to read,
                // decode, or match the scene shape ends the walk —
                // the readable prefix is the recoverable history.
                let Ok(record) = medium.read_record(&id) else {
                    break;
                };
                if record
                    .idempotency_key
                    .as_deref()
                    .is_some_and(|key| key.starts_with(SCENE_FAMILY.as_bytes()))
                {
                    let [hash] = record.content_refs.as_slice() else {
                        break;
                    };
                    let Ok(bytes) = medium.read_object(hash) else {
                        break;
                    };
                    let Ok(object) = SceneObject::decode(&bytes) else {
                        break;
                    };
                    contents.push((object.id, object.translation));
                    if contents.len() == OP_HISTORY_DEPTH + 1 {
                        break;
                    }
                }
                next = record.parent;
            }
        }
        // The walk collected NEWEST-first (head→parent); the tail
        // holds OLDEST-first, so a served pair pops newest-first —
        // the op-stack's own walk order. Consecutive contents pair
        // into the before/after record. RECORDED CHOICE (M5, both
        // M5 lanes flagged the defect this closes): a pair whose
        // translation is UNCHANGED is skipped — it is not an
        // undoable move. Through the landed append paths such a
        // pair is exactly the ASSET-ONLY transition (an
        // `attach_asset` revision: the same translation, a new
        // reference — `Project::move_object` refuses translation
        // no-ops and `attach_asset` saves only on a reference
        // change, so a revision unchanged in both fields cannot
        // exist): the pre-fix walk diffed translations only and
        // minted a PHANTOM pair for it — an undo step that
        // "restores" an already-current translation, consuming
        // history while the journal's own no-op rule would append
        // nothing for it. The rejected alternative: accept the
        // no-op step deliberately (it "succeeds" as a silent
        // no-op) — rejected because a step that cannot restore
        // anything is a lie offered as history. The skip keeps
        // every REAL pair honest: a pair still spans true chain
        // neighbors (the surviving before/after are adjacent in
        // translation space — the state between them really
        // existed), and the depth cap counts MOVES, with an
        // asset-only revision able to consume one of the walk's
        // cap+1 reads (bounded, never unbounded — the same shape
        // a non-scene record interleaved in the chain already
        // had).
        contents.reverse();
        let mut tail = Vec::with_capacity(contents.len());
        for pair in contents.windows(2) {
            if pair[0].1 == pair[1].1 {
                continue;
            }
            tail.push(SceneOp {
                object: pair[1].0,
                field: SceneField::Translation,
                before: pair[0].1,
                after: pair[1].1,
            });
        }
        Self { tail }
    }

    /// Whether the journal's tail still offers an undo step below
    /// the in-session history.
    pub(super) fn has_tail(&self) -> bool {
        !self.tail.is_empty()
    }

    /// The recovered history's remaining depth (the bounded-history
    /// census — the hub's undo hint reads it beside the stack's).
    pub(super) fn depth(&self) -> usize {
        self.tail.len()
    }

    /// Peeks the tail's newest pair — the undo step the screen
    /// takes when the in-session stack is empty. The caller
    /// JOURNALS the inverse transaction first and takes the pair
    /// only on success ([`Self::take_tail`]), so a refused append
    /// leaves the history unchanged.
    pub(super) fn next_tail(&self) -> Option<SceneOp> {
        self.tail.last().copied()
    }

    /// Takes the peeked pair — the undo consumed it (it leaves for
    /// the op-stack's redo branch, never back to the tail).
    pub(super) fn take_tail(&mut self) -> SceneOp {
        self.tail
            .pop()
            .expect("next_tail promised the pair the caller peeked")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::super::scene::AssetKind;
    use engine_core::Encoder;

    /// The monotonic per-process scratch counter — the hub
    /// battery's own nonce discipline (parallel threads can draw
    /// the same nanosecond on coarse clocks; the counter + pid
    /// cannot collide).
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    fn scratch_root() -> PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-journal-{}-{seq}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    /// One authored move through the pipeline — the journal's only
    /// write path, the same one the hub's save and the `--app move`
    /// scaffold drive.
    fn moved(project: &mut Project, translation: [f32; 3]) {
        project
            .move_object(project.object().id, translation)
            .unwrap();
    }

    /// A closed-and-reopened project at `dir` — the restart the
    /// recovery walk runs against (the real open path, the state
    /// from the head through the normal load).
    fn reopened(dir: &Path) -> Project {
        Project::open(dir).unwrap()
    }

    /// WITNESS (the recovery walk): a project's journaled
    /// transitions recover as consecutive before/after pairs — the
    /// family filter passes the NON-scene records the chain
    /// interleaves (the create snapshot, the close checkpoint) and
    /// counts only the scene revisions; the translations recover
    /// BIT-EXACT (the save path packs f32 bits, the walk never
    /// re-derives them); the tail serves NEWEST-first and drains
    /// exactly; a fresh project offers nothing (no transition was
    /// ever journaled); and the walk is read-only — recovering
    /// twice yields the same history against the same chain.
    #[test]
    fn the_walk_diffs_consecutive_revisions_into_pairs() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = Project::create(&dir).unwrap();
        let born = project.object().translation;
        let first = [1.25, 0.0, -1.5];
        let second = [2.5, 0.0, -1.5];
        let third = [2.5, 1.0, -1.5];
        moved(&mut project, first);
        moved(&mut project, second);
        moved(&mut project, third);
        project.close().unwrap();

        let project = reopened(&dir);
        let mut history = JournalUndo::recover(&project);
        assert_eq!(history.depth(), 3, "three journaled transitions");
        assert!(history.has_tail());
        // Newest-first: the third move's pair is the next step, and
        // the take consumes exactly the peeked pair.
        let newest = SceneOp {
            object: project.object().id,
            field: SceneField::Translation,
            before: second,
            after: third,
        };
        assert_eq!(history.next_tail(), Some(newest));
        assert_eq!(history.take_tail(), newest);
        assert_eq!(
            history.take_tail(),
            SceneOp {
                object: project.object().id,
                field: SceneField::Translation,
                before: first,
                after: second,
            }
        );
        assert_eq!(
            history.take_tail(),
            SceneOp {
                object: project.object().id,
                field: SceneField::Translation,
                before: born,
                after: first,
            }
        );
        assert!(!history.has_tail(), "the tail drained exactly");
        assert_eq!(history.next_tail(), None);

        // Read-only: the second recovery over the same chain yields
        // the same history (and the walk appended nothing).
        let again = JournalUndo::recover(&project);
        assert_eq!(again.depth(), 3);
        assert_eq!(again.next_tail(), Some(newest));

        // A fresh project (only the born revision in the chain)
        // offers no history: no transition was ever journaled.
        let fresh_dir = root.join("fresh");
        Project::create(&fresh_dir).unwrap().close().unwrap();
        let fresh = reopened(&fresh_dir);
        let empty = JournalUndo::recover(&fresh);
        assert!(!empty.has_tail(), "the born revision pairs with nothing");
        assert_eq!(empty.depth(), 0);
        // Close every opened project BEFORE the cleanup: an open
        // Project holds store.db for its whole life (the crossing
        // lock), and Windows refuses to delete a file an open
        // handle backs (Linux unlinks open files, so the pod stayed
        // green — CI's Windows leg caught it, run 46625293184). The
        // hub batteries' own close-then-cleanup discipline.
        project.close().unwrap();
        fresh.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the bounded recovery, priority 3): the walk retains
    /// at most [`OP_HISTORY_DEPTH`] pairs — the NEWEST — from a
    /// chain longer than the cap, mirroring the op-stack's own
    /// oldest-eviction: the deepest retained pair's before-value is
    /// the state after the evicted edits (a state that really
    /// existed), so the recovered walk keeps restoring honest
    /// states; the cap only limits reach, and the journal owns the
    /// deeper history.
    #[test]
    fn the_recovery_is_bounded_by_the_op_history_cap() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = Project::create(&dir).unwrap();
        // Each edit moves +X, so every append is a real transition
        // and the pairs stay distinguishable.
        for step in 0..OP_HISTORY_DEPTH + 2 {
            moved(&mut project, [step as f32 + 1.0, 0.0, 0.0]);
        }
        project.close().unwrap();

        let project = reopened(&dir);
        let mut history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            OP_HISTORY_DEPTH,
            "the walk retains exactly the cap's worth of pairs"
        );
        // The chain holds 130 transitions; the newest 128 survive,
        // so the deepest (LAST-served) pair spans the states after
        // the second and third edits — the two oldest evicted.
        let mut deepest = None;
        while history.has_tail() {
            deepest = Some(history.take_tail());
        }
        assert_eq!(
            deepest,
            Some(SceneOp {
                object: project.object().id,
                field: SceneField::Translation,
                before: [2.0, 0.0, 0.0],
                after: [3.0, 0.0, 0.0],
            }),
            "the deepest retained pair reaches past the evicted oldest"
        );
        // Same Windows close-before-cleanup discipline as the walk
        // witness above (run 46625293184, the sharing-violation
        // corrective).
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the pair-diff's asset-only leg, M5 — both M5 lanes
    /// flagged the defect, the m5c brief owns the fix): an
    /// asset-only scene append — [`Project::attach_asset`], the
    /// SAME translation, a NEW reference — is NOT an undoable
    /// move, so the recovery walk's pair-diff must offer NO step
    /// for it. The pre-fix walk diffed consecutive revisions by
    /// TRANSLATION ONLY, so the append minted a phantom pair: an
    /// undo step that "restores" an already-current translation
    /// (it consumes history and changes nothing — the honest
    /// boundary's no-op rule would make the journal append
    /// nothing, stranding the step). RED at base: the minimal
    /// chain (born → attach) offered ONE phantom step, and the
    /// interleaved chain offered the phantom BESIDE the real
    /// moves. The fix skips the translation-no-op pair at the
    /// pairing step — see [`JournalUndo::recover`]'s doc for the
    /// recorded choice and its rejected alternative.
    #[test]
    fn an_asset_only_append_is_not_an_undoable_move() {
        let root = scratch_root();
        // The minimal chain: born → attach (the brief's own RED
        // shape — attach, quit, reopen: the tail offers a no-op
        // step at base).
        let single = root.join("single");
        let mut project = Project::create(&single).unwrap();
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/admitted-mesh/1");
        encoder.write_bytes(b"m5c-pair-diff-single");
        let reference = project
            .register_asset(AssetKind::StaticMesh, encoder.into_bytes())
            .unwrap();
        project.attach_asset(reference).unwrap();
        project.close().unwrap();
        let project = reopened(&single);
        let history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            0,
            "the asset-only append is not an undoable move — no step for it"
        );
        assert!(!history.has_tail());
        assert_eq!(history.next_tail(), None);
        // The scene still records the reference (the append was
        // durable; only its undoability is refused).
        assert_eq!(project.asset_references(), &[reference]);
        project.close().unwrap();

        // The interleaved chain: born → attach → move → move. The
        // honest pairs are the TWO moves (the attach pair is
        // skipped, and the first move's before-value is the state
        // the chain really held before it — the born translation,
        // unchanged by the append between them).
        let moved_dir = root.join("moved");
        let mut project = Project::create(&moved_dir).unwrap();
        let born = project.object().translation;
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/admitted-mesh/1");
        encoder.write_bytes(b"m5c-pair-diff-moved");
        let reference = project
            .register_asset(AssetKind::StaticMesh, encoder.into_bytes())
            .unwrap();
        project.attach_asset(reference).unwrap();
        let first = [1.25, 0.0, -1.5];
        let second = [2.5, 0.0, -1.5];
        moved(&mut project, first);
        moved(&mut project, second);
        project.close().unwrap();

        let project = reopened(&moved_dir);
        let mut history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            2,
            "two journaled moves recover; the asset-only pair between them does not"
        );
        assert_eq!(
            history.next_tail(),
            Some(SceneOp {
                object: project.object().id,
                field: SceneField::Translation,
                before: first,
                after: second,
            }),
            "the newest recovered pair is the second move"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp {
                object: project.object().id,
                field: SceneField::Translation,
                before: first,
                after: second,
            }
        );
        assert_eq!(
            history.take_tail(),
            SceneOp {
                object: project.object().id,
                field: SceneField::Translation,
                before: born,
                after: first,
            },
            "the first move's pair spans the append honestly — the \
             translation the chain held before it is the born one"
        );
        assert!(!history.has_tail(), "the tail drained exactly");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
