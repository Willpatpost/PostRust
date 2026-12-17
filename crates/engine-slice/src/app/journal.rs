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
//!   [`ProjectService::move_object`], the one append path every save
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
//!   in history: the walk reads at most cap+1 scene revisions, and
//!   its TOTAL reads are bounded separately so the non-scene records
//!   interleaved among them cannot make open walk to the chain's
//!   end). NO rebuild-by-replay: the state comes from the head through the
//!   normal load path; the walk recovers HISTORY, never
//!   re-executes it. No new format or public-API commitment: the
//!   walk consumes only stored shapes that exist at this tree.
//!
//! THE RECOVERY SEMANTICS (the recorded trade — see
//! DECISIONS.md#m4-journal-undo): the walk runs ONCE at project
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

use engine_persist::SqliteMedium;

use super::ops::{OP_HISTORY_DEPTH, SceneOp};
use super::scene::triples_bit_identical;
use super::scene::walk_scene_window;
#[cfg(test)]
use super::service::ProjectService;

/// The journal-recovered undo history: the scene-family chain's
/// consecutive before/after pairs, OLDEST-first (a served pair
/// pops from the end — the newest — exactly like the op-stack's
/// own undo walk), held beside the op-stack from project open to
/// close.
#[derive(Default)]
pub(super) struct JournalUndo {
    tail: Vec<SceneOp>,
}

impl JournalUndo {
    pub(super) fn forget_object(&mut self, id: u64) {
        self.tail.retain(|op| op.object() != id);
    }

    /// Test a fresh read against the production recovery routine.
    #[cfg(test)]
    pub(super) fn recover(project: &ProjectService) -> Self {
        let mut medium = SqliteMedium::open_read_only(project.root().join("store.db")).unwrap();
        Self::recover_on(&mut medium)
    }

    /// Recovers the undo history an open project's journal holds:
    /// the ONE bounded head→parent walk (the relocated core —
    /// [`super::scene::walk_scene_window`]; its budgets live
    /// canonically in the scene module, cross-checked against this
    /// module's op-stack depth cap by the test below), each
    /// revision decoded by ITS OWN domain tag (v1 object / v2
    /// document — R2-D0 §5.6). The empty history for a chain the
    /// walk cannot start (a store `load` did not just validate) is
    /// the honest default — see the module doc's bound.
    ///
    /// P0-EDITOR-2 (the owner's C law — recover eligible
    /// multi-object edits in ACTUAL REVISION ORDER by stable ID):
    /// the walk diffs WHOLE documents — consecutive revisions pair
    /// per OBJECT (ascending stable id, the per-object fields in
    /// the fixed translation→rotation→scale order, a changed parent
    /// edge as the COMBINED Reparent op carrying its local), so an
    /// edit to ANY object recovers as its own step, never the base
    /// tree's first-object projection that silently dropped every
    /// other object's history and offered an older unrelated undo
    /// across a newer invisible edit. A STRUCTURAL transition — an
    /// object present on one side of a pair and absent on the other
    /// — recovers as its OWN op exactly as the in-session stack
    /// mints it (`SceneOp::Create` carrying the newer side's whole
    /// recorded value, `SceneOp::Remove` the older side's): nothing
    /// representable is skipped, and history flows across creates
    /// and removals (the pre-P0E2 walk's first-object projection
    /// offered older moves across a create it could not see — the
    /// directive's forbidden shape — while losing every non-first
    /// object's history; the whole-document walk keeps the
    /// reachability AND makes every transition it crosses
    /// representable). The genuinely unrepresentable class — a
    /// record the walk cannot read or decode — ENDS the recoverable
    /// prefix (the module doc's honest bound, unchanged). The
    /// pairing direction is the walk's own (newest→oldest), so the
    /// minted order reverses into the OLDEST-first tail — a served
    /// pair pops newest-first, the op-stack's own walk order, and
    /// the ops of one revision stay grouped in revision order. The
    /// tail retains the newest [`OP_HISTORY_DEPTH`] OPS (the
    /// bounded-recovery law: the stack's own oldest-eviction, on
    /// the op count the combined offer actually serves — a
    /// multi-object revision can mint several ops, and the eviction
    /// is per-op exactly the stack's).
    pub(super) fn recover_on(medium: &mut SqliteMedium) -> Self {
        let window = walk_scene_window(medium);
        // The walk collected NEWEST-first (head→parent); the pairing
        // walks the same direction over consecutive (newer, older)
        // neighbors, minting NEWEST-first; the reversal below turns
        // the collection into the OLDEST-first tail.
        //
        // RECORDED CHOICE (M5, retained through the P0-EDITOR-2
        // rewrite): a pair whose recorded fields are ALL UNCHANGED
        // mints nothing — it is not an undoable edit (the asset-only
        // transition's own law; the fields are compared BIT-EXACT,
        // the #226 seam — a signed-zero flip is a real revision).
        // A PARENT-CHANGED object is different (the owner's
        // 2026-12-15 reparenting ruling, requirement 3): it recovers
        // as the COMBINED Reparent op — the recorded parent refs and
        // local triples from the SAME revision pair, restored
        // together, never a phantom translation-only step that
        // would leave the wrong parent installed. The GIZMO-2
        // per-field decomposition (a revision that changed SEVERAL
        // fields — the save gesture persists the whole working
        // transform as ONE revision) stays the fixed order
        // translation, rotation, scale per object: undo pops scale,
        // then rotation, then translation — each op restores exactly
        // the field it recorded.
        let mut recovered: Vec<SceneOp> = Vec::new();
        for pair in window.documents.windows(2) {
            let newer = pair[0].objects();
            let older = pair[1].objects();
            // The per-revision op group, minted in the merge walk's
            // canonical order (ascending stable id; per object the
            // fixed translation→rotation→scale order, the parent
            // edge as the combined Reparent, the structural ops at
            // their merge position) — the group is appended
            // REVERSED below so the global reversal restores it:
            // the tail holds each revision's ops in the canonical
            // order, and the serving pops read them backwards
            // (undo pops scale, then rotation, then translation —
            // the recorded GIZMO-2 law, the base tree's own order).
            let mut pair_ops: Vec<SceneOp> = Vec::new();
            // The merge walk over the two id-sorted collections, in
            // ascending stable-id order (the canonical per-revision
            // op order): an id present on BOTH sides takes the value
            // diff; an id present on the NEWER side alone is the
            // transition's CREATE (the op carries the newer side's
            // whole recorded value — the exact object the in-session
            // stack's Create op records); an id present on the OLDER
            // side alone is the transition's REMOVE (the older
            // side's whole value — what a restore needs).
            let mut newer_at = 0;
            let mut older_at = 0;
            loop {
                match (newer.get(newer_at), older.get(older_at)) {
                    (Some(newer_object), Some(older_object)) => {
                        match newer_object.id.cmp(&older_object.id) {
                            std::cmp::Ordering::Equal => {
                                if older_object.parent != newer_object.parent {
                                    pair_ops.push(SceneOp::Reparent {
                                        object: newer_object.id,
                                        parent_before: older_object.parent,
                                        parent_after: newer_object.parent,
                                        local_before: older_object.translation,
                                        local_after: newer_object.translation,
                                    });
                                } else {
                                    if !triples_bit_identical(
                                        &older_object.translation,
                                        &newer_object.translation,
                                    ) {
                                        pair_ops.push(SceneOp::Move {
                                            object: newer_object.id,
                                            before: older_object.translation,
                                            after: newer_object.translation,
                                        });
                                    }
                                    if !triples_bit_identical(
                                        &older_object.rotation,
                                        &newer_object.rotation,
                                    ) {
                                        pair_ops.push(SceneOp::Rotate {
                                            object: newer_object.id,
                                            before: older_object.rotation,
                                            after: newer_object.rotation,
                                        });
                                    }
                                    if !triples_bit_identical(
                                        &older_object.scale,
                                        &newer_object.scale,
                                    ) {
                                        pair_ops.push(SceneOp::Scale {
                                            object: newer_object.id,
                                            before: older_object.scale,
                                            after: newer_object.scale,
                                        });
                                    }
                                }
                                newer_at += 1;
                                older_at += 1;
                            }
                            // The object the NEWER revision holds and
                            // the older does not: the transition
                            // CREATED it — its own reversible op.
                            std::cmp::Ordering::Less => {
                                pair_ops.push(SceneOp::Create {
                                    object: newer_object.clone(),
                                });
                                newer_at += 1;
                            }
                            // The object the older revision holds and
                            // the newer does not: the transition
                            // REMOVED it — its own reversible op.
                            std::cmp::Ordering::Greater => {
                                pair_ops.push(SceneOp::Remove {
                                    object: older_object.clone(),
                                });
                                older_at += 1;
                            }
                        }
                    }
                    (None, None) => break,
                    (Some(newer_object), None) => {
                        pair_ops.push(SceneOp::Create {
                            object: newer_object.clone(),
                        });
                        newer_at += 1;
                    }
                    (None, Some(older_object)) => {
                        pair_ops.push(SceneOp::Remove {
                            object: older_object.clone(),
                        });
                        older_at += 1;
                    }
                }
            }
            recovered.extend(pair_ops.iter().rev().cloned());
        }
        recovered.reverse();
        // The bounded-recovery law (priority 3): at most the depth
        // cap's worth of OPS — the NEWEST retained, the oldest
        // evicted, the stack's own eviction semantics on the op
        // count the combined offer actually serves.
        if recovered.len() > OP_HISTORY_DEPTH {
            let excess = recovered.len() - OP_HISTORY_DEPTH;
            recovered.drain(..excess);
        }
        Self { tail: recovered }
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
        self.tail.last().cloned()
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

    use super::super::ProjectService;
    use super::super::ops::OP_HISTORY_DEPTH;
    use super::super::scene::MAX_HISTORY_WALK_RECORDS;
    use super::super::scene::{AssetKind, SceneObject};
    use engine_core::Encoder;
    use engine_persist::{AppendOutcome, CanonicalMedium, RevisionRecord};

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
    fn moved(project: &mut ProjectService, translation: [f32; 3]) {
        project
            .move_object(project.object().id, translation)
            .unwrap();
    }

    /// A closed-and-reopened project at `dir` — the restart the
    /// recovery walk runs against (the real open path, the state
    /// from the head through the normal load).
    fn reopened(dir: &Path) -> ProjectService {
        ProjectService::open(dir).unwrap()
    }

    /// A REAL pre-D2 project: runtime snapshot plus v1 scene
    /// revisions through the frozen test-tier v1 seam (the document
    /// battery's own shape) — the chain exists regardless of the
    /// save doors' no-op laws, isolating the pair-diff's own defect.
    fn create_v1_project(dir: &Path, moves: &[[f32; 3]]) {
        let runtime = super::super::ProjectRuntime::create(dir).unwrap();
        let mut medium = SqliteMedium::open_existing(runtime.root.join("store.db")).unwrap();
        let mut object = super::super::scene::SceneObject::default();
        super::super::scene::save(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
        for translation in moves {
            object.translation = *translation;
            super::super::scene::save(&mut medium, &object, runtime.spine.clock().as_u64())
                .unwrap();
        }
        drop(medium);
        runtime.close().unwrap();
    }

    /// Appends records from an unrelated family directly to a closed
    /// project's chain. The recovery walk must not treat these as
    /// scene history, and the total budget must not let an unbounded
    /// run of them stretch project open across the campaign's age.
    fn append_unrelated_records(dir: &Path, count: usize) {
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let mut head = medium
            .head()
            .unwrap()
            .expect("a created project has a head");
        for step in 0..count {
            let epoch = medium.read_record(&head).unwrap().epoch;
            let record = RevisionRecord::regular(head, epoch, 10_000 + step as u64)
                .with_idempotency_key(format!("postrust/test-history-noise/{step}").into_bytes());
            head = match medium.append(&record, &[], Some(head)).unwrap() {
                AppendOutcome::Accepted { id, .. } => id,
                other => panic!("the unrelated append must be accepted: {other:?}"),
            };
        }
    }

    /// WITNESS (the one-canonical-form pin, item 5): the relocated
    /// walk budgets (scene.rs — the non-gated module both
    /// compositions compile) keep their exact relation to this
    /// module's op-stack depth cap: the content budget is the depth
    /// cap + 1 (the deepest retained pair spans two states that
    /// really existed) and the record budget is four records per
    /// retained revision (the ordinary snapshot/checkpoint
    /// interleaving allowance). A silent edit of either side of the
    /// feature gate fails here.
    #[test]
    fn the_relocated_walk_budgets_match_the_op_history_depth() {
        assert_eq!(
            super::super::scene::MAX_HISTORY_WALK_CONTENTS,
            OP_HISTORY_DEPTH + 1,
            "the content budget is the op-stack depth cap plus one"
        );
        assert_eq!(
            MAX_HISTORY_WALK_RECORDS,
            (OP_HISTORY_DEPTH + 1) * 4,
            "the record budget is four records per retained revision"
        );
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
        let mut project = ProjectService::create(&dir).unwrap();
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
        let newest = SceneOp::Move {
            object: project.object().id,
            before: second,
            after: third,
        };
        assert_eq!(history.next_tail(), Some(newest.clone()));
        assert_eq!(history.take_tail(), newest);
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: project.object().id,
                before: first,
                after: second,
            }
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: project.object().id,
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
        ProjectService::create(&fresh_dir).unwrap().close().unwrap();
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
        let mut project = ProjectService::create(&dir).unwrap();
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
            Some(SceneOp::Move {
                object: project.object().id,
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

    /// WITNESS (the total recovery-work bound): a long run of
    /// unrelated records at the head cannot make project open walk
    /// to the chain's beginning in search of scene history. Without
    /// the total budget this chain would spend the whole walk on
    /// non-scene records and then still reach the move; with it, the
    /// readable scene prefix is empty and the open's recovered depth
    /// is honestly zero. The scene revision and its object remain
    /// intact — only the unbounded history search is refused.
    #[test]
    fn the_recovery_walk_stops_at_its_total_record_budget() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        moved(&mut project, [1.25, 0.0, -1.5]);
        project.close().unwrap();
        append_unrelated_records(&dir, MAX_HISTORY_WALK_RECORDS);

        // The real open path, not only the adapter called in
        // isolation: its recovered history observes the same bound.
        let project = reopened(&dir);
        assert_eq!(
            project.undo_depth(),
            0,
            "the bounded open-time walk never reaches the older move"
        );
        let history = JournalUndo::recover(&project);
        assert_eq!(history.depth(), 0);
        assert!(!history.has_tail());
        assert_eq!(
            project.object().translation,
            [1.25, 0.0, -1.5],
            "the authored value still loads normally from the head"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the pair-diff's asset-only leg, M5 — both M5 lanes
    /// flagged the defect, the m5c brief owns the fix): an
    /// asset-only scene append — [`ProjectService::attach_asset`], the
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
        let mut project = ProjectService::create(&single).unwrap();
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/admitted-mesh/1");
        encoder.write_bytes(b"m5c-pair-diff-single");
        let reference = project
            .register_asset(AssetKind::StaticMesh, encoder.into_bytes())
            .unwrap()
            .reference;
        project
            .attach_asset(project.object().id, reference)
            .unwrap();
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
        let mut project = ProjectService::create(&moved_dir).unwrap();
        let born = project.object().translation;
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/admitted-mesh/1");
        encoder.write_bytes(b"m5c-pair-diff-moved");
        let reference = project
            .register_asset(AssetKind::StaticMesh, encoder.into_bytes())
            .unwrap()
            .reference;
        project
            .attach_asset(project.object().id, reference)
            .unwrap();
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
            Some(SceneOp::Move {
                object: project.object().id,
                before: first,
                after: second,
            }),
            "the newest recovered pair is the second move"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: project.object().id,
                before: first,
                after: second,
            }
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: project.object().id,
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

    /// WITNESS (the pair-diff's own bit-exact law, the unified
    /// seam's journal consumer): a revision pair differing ONLY in
    /// a zero's sign is an undoable move — the pre-unification
    /// `f32 ==` equated the zeros and SKIPPED the pair, a real undo
    /// step lost. RED at base through the frozen v1 seam (the
    /// revisions exist on the chain regardless of the save doors'
    /// own no-op laws, isolating THIS site's defect).
    #[test]
    fn a_signed_zero_flip_between_revisions_is_an_undoable_move() {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[[-0.0, 0.0, 0.0]]);
        let project = reopened(&dir);
        let history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            1,
            "the flip pair recovers as one undoable step — the == form skipped it"
        );
        assert_eq!(
            history.next_tail(),
            Some(SceneOp::Move {
                object: project.object().id,
                before: [0.0, 0.0, 0.0],
                after: [-0.0, 0.0, 0.0],
            }),
            "the pair spans the sign-only flip honestly"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (GIZMO-2 — the SUPERSESSION of the step-2 recorded
    /// choice): a rotation or scale revision — the SAME
    /// translation, a NEW transform value — recovers as its OWN
    /// undo pair (the transform gesture's one-op law survives the
    /// restart, exactly the recovery the reparent landing gave
    /// parent edges), and the REAL moves around the transform
    /// revisions pair HONESTLY across them: the first move's
    /// before-value is the translation the chain really held
    /// before it, unchanged by the transform revisions between (no
    /// phantom translation step for them — the #211 lesson; the
    /// pre-GIZMO-2 walk skipped the transform revisions outright,
    /// pinned RED by the recovery witness above).
    #[test]
    fn a_transform_revision_recovers_as_its_own_pair_and_moves_pair_across_it() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let id = project.object().id;
        let born = project.object().translation;
        // The transform-only revisions between real moves.
        assert!(
            project
                .set_object_rotation(id, [90.0, 0.0, 0.0])
                .unwrap()
                .changed
        );
        assert!(
            project
                .set_object_scale(id, [2.0, 2.0, 2.0])
                .unwrap()
                .changed
        );
        let first = [1.25, 0.0, -1.5];
        let second = [2.5, 0.0, -1.5];
        moved(&mut project, first);
        moved(&mut project, second);
        project.close().unwrap();

        let project = reopened(&dir);
        let mut history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            4,
            "the two transform revisions and the two moves each recover their own pair"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: id,
                before: first,
                after: second,
            },
            "the newest recovered pair is the second move"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: id,
                before: born,
                after: first,
            },
            "the first move's pair spans the transform-only revisions honestly — the \
             translation the chain held before it is the born one"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Scale {
                object: id,
                before: [1.0, 1.0, 1.0],
                after: [2.0, 2.0, 2.0],
            },
            "the scale revision recovers its own pair"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Rotate {
                object: id,
                before: [0.0, 0.0, 0.0],
                after: [90.0, 0.0, 0.0],
            },
            "the rotation revision recovers its own pair"
        );
        assert!(!history.has_tail(), "the tail drained exactly");
        // The transform values are durable (the appends were real
        // revisions; the recovery now serves their undoability too).
        assert_eq!(project.object().rotation, [90.0, 0.0, 0.0]);
        assert_eq!(project.object().scale, [2.0, 2.0, 2.0]);
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }
    /// WITNESS (GIZMO-2, the Phase-2 design's decision 2 — the
    /// journal-recovery extension the reparent landing's own
    /// pattern): a rotation or scale revision the journal holds
    /// recovers as its OWN undo pair across restart, exactly as a
    /// translation move or a reparent does — the transform gesture's
    /// one-op-per-completed-gesture law survives the restart. At the
    /// pre-Phase-2 base the walk SKIPS transform-only revisions (the
    /// step-2 recorded choice), so this witness is RED there: the
    /// recovered depth reads 0 where the two pairs belong.
    #[test]
    fn transform_revisions_recover_their_undo_pairs_across_restart() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let id = project.object().id;
        assert!(
            project
                .set_object_rotation(id, [90.0, 0.0, 0.0])
                .unwrap()
                .changed
        );
        assert!(
            project
                .set_object_scale(id, [2.0, 2.0, 2.0])
                .unwrap()
                .changed
        );
        project.close().unwrap();

        let project = reopened(&dir);
        let mut history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            2,
            "the rotation and the scale revision each recover their own pair"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Scale {
                object: id,
                before: [1.0, 1.0, 1.0],
                after: [2.0, 2.0, 2.0],
            },
            "the newest recovered pair is the scale revision"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Rotate {
                object: id,
                before: [0.0, 0.0, 0.0],
                after: [90.0, 0.0, 0.0],
            },
            "the older recovered pair is the rotation revision"
        );
        assert!(!history.has_tail(), "the tail drained exactly");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0-EDITOR-2 C — the parent-edge recovery for EVERY
    /// object, superseding the step-3 recorded choice the
    /// first-object projection enforced): a parent revision on ANY
    /// object — the child's reparent, invisible to the base tree's
    /// first-object projection — recovers as the COMBINED Reparent
    /// op (the recorded parent refs and local triples from the SAME
    /// revision pair, restored together, never a phantom
    /// translation-only step that would leave the wrong parent
    /// installed), and the REAL moves around it pair HONESTLY across
    /// it: the first move's before-value is the translation the
    /// chain really held before it, unchanged by the parent revision
    /// between (no phantom step, the #211 lesson). The structural
    /// create BELOW the reparent ends the recoverable prefix — the
    /// born-state pair beneath it is never offered across it.
    #[test]
    fn a_reparent_of_any_object_recovers_as_the_combined_op() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let id = project.object().id;
        let born = project.object().translation;
        let child = project
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        // The child's parent revision between real moves: the
        // first-object translation is unchanged by it.
        assert!(project.set_object_parent(child, Some(id)).unwrap().changed);
        let first = [1.25, 0.0, -1.5];
        let second = [2.5, 0.0, -1.5];
        moved(&mut project, first);
        moved(&mut project, second);
        project.close().unwrap();

        let project = reopened(&dir);
        let mut history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            4,
            "the two moves, the child's reparent, and the create each recover their own step"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: project.object().id,
                before: first,
                after: second,
            },
            "the newest recovered pair is the second move"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: project.object().id,
                before: born,
                after: first,
            },
            "the middle recovered pair is the first move (the revision above the reparent)"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Reparent {
                object: child,
                parent_before: None,
                parent_after: Some(id),
                local_before: [1.0, 0.0, 0.0],
                local_after: [1.0, 0.0, 0.0],
            },
            "the next recovered revision is the child's reparent — the COMBINED op \
             the first-object projection never saw"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Create {
                object: SceneObject {
                    id: child,
                    name: "Pallet".to_owned(),
                    translation: [1.0, 0.0, 0.0],
                    ..SceneObject::default()
                },
            },
            "the oldest recoverable revision is the create (its own structural op)"
        );
        assert!(!history.has_tail(), "the tail drained exactly");
        // The parent value is durable (the append was real; the
        // recovery now serves its undoability).
        assert_eq!(project.object_with(child).unwrap().parent, Some(id));
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0-EDITOR-2 C — the recovery walk diffs WHOLE
    /// documents): edits to EVERY object recover as their own undo
    /// steps in ACTUAL REVISION ORDER — the serving order follows
    /// the journal's revisions (the two first-object moves bracket
    /// the second object's move exactly as they were authored), never
    /// a first-object projection that silently drops every other
    /// object's history. At the base tree the walk projected each
    /// revision onto `objects().first()` alone, so this chain
    /// recovered only the two first-object moves (depth 2 where 3
    /// belong).
    #[test]
    fn p0e2_edits_to_every_object_recover_in_revision_order() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let first = project.object().id;
        let born = project.object().translation;
        let second = project
            .create_object("Pallet".to_owned(), [5.0, 0.0, 0.0])
            .unwrap();
        // The interleaved chain: a first-object move, a
        // second-object move, another first-object move.
        moved(&mut project, [1.0, 0.0, 0.0]);
        project.move_object(second, [6.0, 0.0, 0.0]).unwrap();
        moved(&mut project, [2.0, 0.0, 0.0]);
        project.close().unwrap();

        let project = reopened(&dir);
        let mut history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            4,
            "every object's edits recovered, the create below them included (its own \
             structural op)"
        );
        // Newest-first serving in REVISION ORDER: the second
        // first-object move, the second-object move, the first
        // first-object move, the create.
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: first,
                before: [1.0, 0.0, 0.0],
                after: [2.0, 0.0, 0.0],
            },
            "the newest revision is the second first-object move"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: second,
                before: [5.0, 0.0, 0.0],
                after: [6.0, 0.0, 0.0],
            },
            "the middle revision is the second object's own move (never dropped)"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: first,
                before: born,
                after: [1.0, 0.0, 0.0],
            },
            "the older recoverable revision is the first move (above the create)"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Create {
                object: SceneObject {
                    id: second,
                    name: "Pallet".to_owned(),
                    translation: [5.0, 0.0, 0.0],
                    ..SceneObject::default()
                },
            },
            "the oldest recoverable revision is the create itself (its own structural op)"
        );
        assert!(!history.has_tail(), "the tail drained exactly");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0-EDITOR-2 C — structural transitions recover as
    /// their OWN ops, and history flows across them): a create
    /// between two first-object moves recovers as the reversible
    /// `SceneOp::Create` carrying the minted value (its undo REMOVES
    /// the object, its redo restores it verbatim — exactly the
    /// in-session stack's own op), and the moves on BOTH sides of it
    /// stay reachable — nothing is skipped, never the base tree's
    /// first-object projection offering an older move across a
    /// create it could not see (the directive's forbidden shape)
    /// while a whole-document walk that STOPPED at the boundary
    /// would lose the older move entirely.
    #[test]
    fn p0e2_structural_transitions_recover_as_their_own_ops() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let first = project.object().id;
        // A move BENEATH the structural boundary, then the create,
        // then a move above it.
        moved(&mut project, [5.0, 0.0, 0.0]);
        let second = project
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        moved(&mut project, [1.0, 0.0, 0.0]);
        project.close().unwrap();

        let project = reopened(&dir);
        let mut history = JournalUndo::recover(&project);
        assert_eq!(
            history.depth(),
            3,
            "the two moves and the create each recover their own step"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: first,
                before: [5.0, 0.0, 0.0],
                after: [1.0, 0.0, 0.0],
            },
            "the newest revision is the move above the create"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Create {
                object: SceneObject {
                    id: second,
                    name: "Pallet".to_owned(),
                    translation: [1.0, 0.0, 0.0],
                    ..SceneObject::default()
                },
            },
            "the create recovers as its own reversible op (the minted value verbatim)"
        );
        assert_eq!(
            history.take_tail(),
            SceneOp::Move {
                object: first,
                before: [0.0, 0.0, 0.0],
                after: [5.0, 0.0, 0.0],
            },
            "the move BELOW the create stays reachable (history flows across the \
             structural boundary — nothing skipped)"
        );
        assert!(!history.has_tail(), "the tail drained exactly");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
