//! (P5 / PERSIST-05, the T13+T14 re-landing with the idempotent
//! publication) THE COLD-PATH DIFFERENTIAL BATTERY — the lane's
//! mandatory battery-first shape: the resident form, the cold path,
//! and the permanent reference probe proven EQUIVALENT over the
//! corpus families and the fault matrix BEFORE any eviction
//! mechanism lands, and re-proven after (the
//! `journal_streaming_differential` discipline: the reference reader
//! stays in-tree forever; the production path is proven against it,
//! never trusted).
//!
//! **Why in-module (the `#[path]` precedent):** the battery drives
//! crate-private surfaces — [`super::probe_confirmed`] (the
//! permanent reference oracle), the rotation mechanism
//! (`rotate_journal_with`), the ledger authorship
//! ([`super::author_confirmed_ledger`]) — and constructs corruption
//! fixtures through the writers' own encoders, so it lives inside
//! the crate's test build exactly as the journal streaming
//! differential does; the production API grows by nothing.
//!
//! **The oracle triangle (every corpus runs it):**
//!
//! 1. **The reference** — [`super::probe_confirmed`]: the full
//!    head-down hash-verified descent, O(chain) per query, never
//!    removed, never accelerated. Whatever it answers is THE
//!    chain's answer.
//! 2. **The production cold path** —
//!    [`crate::pipeline::CommitPipeline::cold_confirmed`]: on a
//!    chain with no ledger (every pre-eviction save) the probe
//!    itself; under a rotation-authored ledger boundary the
//!    sketch-accelerated, strictly point-verified restage path. The
//!    battery's first law: the production cold answer EQUALS the
//!    reference, always — every acceleration is a differential,
//!    never a trust change.
//! 3. **The resident form** — `is_confirmed` /
//!    `confirmed_coverage` / `confirmed_evidence`: the in-memory
//!    map's answer. The battery's second law: the resident answer
//!    equals the cold answer for every identity the map holds
//!    (pre-eviction: every chain-provable identity; post-eviction:
//!    the pinned and above-boundary identities, with the evicted
//!    identities' REFUSAL the documented cold contract — the
//!    stage-2 arms extend this battery, they do not weaken it).
//!
//! **The idempotent-publication law (P5's named blocker, the t13/t14
//! revert's convergence regression):** the rotation's ledger
//! publication must be DETERMINISTIC BY CUT and WRITE-ONCE — a
//! retry observing the same logical cut reuses the same published
//! result. The reverted implementation stamped the ledger revision
//! with a wall-clock tick, so two independent executions of the same
//! cut (the death-retry child and the clean twin) published
//! different records and every later append inherited the
//! divergence (the kill/resume convergence invariant broke at
//! pp_b3_reclaim's audit-head byte-identity assertion). The arms
//! below pin the corrected law end to end: two independent stores
//! built by the same logical history rotate into BYTE-IDENTICAL
//! ledger revisions (the tick derived from the chain, the
//! reclamation audit's own `head.tick + 1` precedent); an authorship
//! retried over an installed boundary (the interrupted rotation's
//! shape) REUSES it rather than chaining a second directory; and an
//! empty delta over an unbounded store publishes NOTHING (the
//! no-ledger compatibility shape is preserved for stores with no
//! confirmed history).
//!
//! **The fault matrix (T14's list, the fail-closed arms):** corrupt
//! cold records (a byte-flipped batch object), duplicate identities
//! on old/new revisions (the hand-appended conflicting claim),
//! compacted/reclaimed ancestry (a real MK with a skip table over a
//! deleted range), repeated misses (bounded, stateless, stable),
//! and reopen (session independence, across the journal-rotation
//! mechanism too).
//!
//! **Old-save compatibility, stage 1:** every corpus in the
//! stage-1 arms is authored with NO rotation ledger on the chain —
//! the pre-eviction store shape. The stage-2 mechanism must keep
//! these arms green UNCHANGED (the no-ledger path is the
//! compatibility path: the full open walk plus the probe fallback).

use super::probe_confirmed;
use crate::checkpoint::{
    CheckpointMetadata, ReclaimedIndexEntry, SkipEntry, chain_range_digest, compute_digest_seed,
    publish_checkpoint_mk,
};
use crate::consequence::{AwardCheckpoint, ConsequenceId, Coverage, OccurrenceSpan};
use crate::envelope::{
    ClassifiedSpan, ConsequenceEnvelope, CounterValues, DurabilityClass, SignalLane,
    SourceBaseline, SourcePosition,
};
use crate::hash::Hash;
use crate::journal::{FrontierEntry, T1Journal, TransactionId};
use crate::local::{LocalFileMedium, OBJECTS_DIR};
use crate::medium::{AppendOutcome, CanonicalMedium, MediumError, StoredObject};
use crate::pipeline::{BatchEntry, CommitOutcome, CommitPipeline, ConsequenceBatch, PipelineError};
use crate::record::RevisionRecord;
use crate::rotation::{active_journal_path, rotate_journal_with};
#[cfg(feature = "sqlite")]
use crate::sqlite::SqliteMedium;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

// ------------------------------------------------------------- fixtures

/// A disposable per-test directory (the batteries' `s7-*` temp-dir
/// discipline; never owner data).
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("s7-p5cd-{label}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create differential scratch root");
        Scratch(path)
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }

    fn journal(&self) -> PathBuf {
        self.0.join("journal.t1")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One staged envelope for the bulk fixtures — the pipeline tests'
/// shape, parameterized for unique identities.
fn bulk_envelope(episode: u64, npc: u64) -> ConsequenceEnvelope {
    ConsequenceEnvelope::capture(
        ConsequenceId::new(1, episode, npc as u32),
        vec![ClassifiedSpan {
            span: OccurrenceSpan::new(2 * (npc - 1), 2 * npc).unwrap(),
            class: DurabilityClass::DurableEligible,
        }],
        SignalLane::Captured,
        CounterValues::default(),
        SourceBaseline {
            counters: CounterValues::default(),
            award: AwardCheckpoint {
                durable: Coverage::new(),
                provisional: Coverage::new(),
            },
        },
        SourcePosition {
            head: None,
            tick: 100 + episode,
        },
    )
    .unwrap()
}

/// The capture boundary for a bulk batch.
fn bulk_boundary(
    episode: u64,
) -> (
    SourcePosition,
    DurabilityClass,
    Vec<TransactionId>,
    Vec<FrontierEntry>,
    Vec<u8>,
) {
    (
        SourcePosition {
            head: None,
            tick: 100 + episode,
        },
        DurabilityClass::DurableEligible,
        Vec::new(),
        vec![FrontierEntry { region: 1, episode }],
        format!("plan-{episode}").into_bytes(),
    )
}

/// Commits one transaction of `per_batch` identities at `episode`.
fn commit_batch<M: CanonicalMedium>(
    pipeline: &mut CommitPipeline<M>,
    episode: u64,
    per_batch: u64,
) {
    for npc in 1..=per_batch {
        pipeline.stage(bulk_envelope(episode, npc)).unwrap();
    }
    let (position, classification, dependencies, frontier, plan) = bulk_boundary(episode);
    pipeline
        .capture(position, classification, dependencies, frontier, plan)
        .unwrap();
    let CommitOutcome::Confirmed(receipt) = pipeline.commit_canonical().unwrap() else {
        panic!("the bulk batch {episode} must confirm");
    };
    assert_eq!(receipt.keys.len(), per_batch as usize);
}

/// Stages-but-does-not-commit one live unsettled batch.
fn stage_live_unsettled<M: CanonicalMedium>(pipeline: &mut CommitPipeline<M>, episode: u64) {
    pipeline.stage(bulk_envelope(episode, 1)).unwrap();
    let (position, classification, dependencies, frontier, plan) = bulk_boundary(episode);
    pipeline
        .capture(position, classification, dependencies, frontier, plan)
        .unwrap();
}

fn local_pipeline_at(journal: &Path, store: &Path) -> CommitPipeline<LocalFileMedium> {
    let mut medium = LocalFileMedium::open(store).unwrap();
    if medium.head().unwrap().is_none() {
        let founding =
            RevisionRecord::founding(crate::record::AuthorityMode::Standalone, "p5cd-campaign", 0);
        match medium.append(&founding, &[], None).unwrap() {
            AppendOutcome::Accepted { .. } => {}
            other => panic!("the founding must accept: {other:?}"),
        }
    }
    drop(medium);
    let journal = T1Journal::open(journal).unwrap();
    CommitPipeline::open(LocalFileMedium::open(store).unwrap(), journal).unwrap()
}

fn local_pipeline(dir: &Scratch) -> CommitPipeline<LocalFileMedium> {
    local_pipeline_at(&dir.journal(), &dir.store())
}

#[cfg(feature = "sqlite")]
fn sqlite_pipeline(dir: &Scratch) -> CommitPipeline<SqliteMedium> {
    let mut medium = SqliteMedium::open(dir.0.join("store.db")).unwrap();
    if medium.head().unwrap().is_none() {
        let founding =
            RevisionRecord::founding(crate::record::AuthorityMode::Standalone, "p5cd-campaign", 0);
        match medium.append(&founding, &[], None).unwrap() {
            AppendOutcome::Accepted { .. } => {}
            other => panic!("the founding must accept: {other:?}"),
        }
    }
    drop(medium);
    let journal = T1Journal::open(dir.journal()).unwrap();
    CommitPipeline::open(SqliteMedium::open(dir.0.join("store.db")).unwrap(), journal).unwrap()
}

// -------------------------------------------------- the oracle triangle

/// THE ORACLE TRIANGLE for one identity: the production cold path,
/// the reference probe, and the resident map must agree —
/// membership, coverage, producing transaction, and effect
/// commitment — or refuse identically. `None`/`false` agreement is
/// as load-bearing as `Some`/`true` (a false negative is the
/// duplicate-consequence hazard; a false positive is the
/// false-confirmation hazard).
fn assert_oracle_triangle(
    pipeline: &mut CommitPipeline<LocalFileMedium>,
    store: &Path,
    id: ConsequenceId,
) {
    // (1) The production cold path, through the public surface.
    let cold = pipeline.cold_confirmed(id).unwrap();
    // (2) The permanent reference — a separate medium handle, the
    // full descent, no shared state with the pipeline.
    let mut reference_medium = LocalFileMedium::open(store).unwrap();
    let reference = probe_confirmed(&mut reference_medium, id).unwrap();
    // (3) The resident form.
    let resident = pipeline.is_confirmed(id);
    let evidence = pipeline
        .confirmed_evidence()
        .unwrap()
        .into_iter()
        .find(|(evidence_id, _)| *evidence_id == id)
        .map(|(_, evidence)| evidence);
    match (&cold, &reference, resident, evidence) {
        (None, None, false, None) => {}
        (Some(cold_entry), Some(reference_entry), true, Some(evidence)) => {
            assert_eq!(
                cold_entry.coverage, reference_entry.coverage,
                "the cold/reference coverage agrees for {id:?}"
            );
            assert_eq!(
                cold_entry.transaction, reference_entry.transaction,
                "the cold/reference producer agrees for {id:?}"
            );
            assert_eq!(
                cold_entry.effect, reference_entry.effect,
                "the cold/reference effect agrees for {id:?}"
            );
            assert_eq!(
                cold_entry.revision, reference_entry.revision,
                "the cold/reference confirming revision agrees for {id:?}"
            );
            assert_eq!(
                cold_entry.epoch, reference_entry.epoch,
                "the cold/reference epoch agrees for {id:?}"
            );
            assert_eq!(
                cold_entry.coverage, evidence.coverage,
                "the resident coverage agrees for {id:?}"
            );
            assert_eq!(
                cold_entry.transaction, evidence.transaction,
                "the resident producer agrees for {id:?}"
            );
            assert_eq!(
                cold_entry.effect, evidence.effect,
                "the resident effect agrees for {id:?}"
            );
        }
        (cold, reference, resident, evidence) => panic!(
            "the oracle triangle disagrees for {id:?}: cold {cold:?}, reference {reference:?}, \
             resident {resident}, evidence {evidence:?}"
        ),
    }
    drop(reference_medium);
}

// ------------------------------------------------------------ corpora

/// (Battery law 1, local) THE EQUIVALENCE ORACLE over a growing
/// history: three confirmed transactions plus one live unsettled
/// batch — every confirmed identity, the journaled-only identity,
/// and absent identities all answer identically on the three paths.
#[test]
fn oracle_over_growing_history_local() {
    let dir = Scratch::new("growing-local");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 40);
    commit_batch(&mut pipeline, 2, 40);
    commit_batch(&mut pipeline, 3, 40);
    stage_live_unsettled(&mut pipeline, 4);
    for episode in 1..=3u64 {
        for npc in [1u64, 7, 20, 40] {
            assert_oracle_triangle(
                &mut pipeline,
                &dir.store(),
                ConsequenceId::new(1, episode, npc as u32),
            );
        }
    }
    // The journaled-but-unconfirmed identity: the journal is not the
    // chain — all three paths answer unconfirmed.
    assert_oracle_triangle(&mut pipeline, &dir.store(), ConsequenceId::new(1, 4, 1));
    // Absent identities: never-confirmed episodes and untracked NPCs.
    assert_oracle_triangle(&mut pipeline, &dir.store(), ConsequenceId::new(1, 99, 1));
    assert_oracle_triangle(&mut pipeline, &dir.store(), ConsequenceId::new(2, 1, 1));
    assert_oracle_triangle(&mut pipeline, &dir.store(), ConsequenceId::new(1, 1, 99));
}

/// (Battery law 1, sqlite) THE SAME ORACLE over the SQLite provider
/// (the both-providers preservation duty; feature-gated per the
/// D-EE-10 item 4 discipline).
#[cfg(feature = "sqlite")]
#[test]
fn oracle_over_growing_history_sqlite() {
    let dir = Scratch::new("growing-sqlite");
    let mut pipeline = sqlite_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 40);
    commit_batch(&mut pipeline, 2, 40);
    commit_batch(&mut pipeline, 3, 40);
    stage_live_unsettled(&mut pipeline, 4);
    for episode in 1..=3u64 {
        for npc in [1u64, 7, 20, 40] {
            let id = ConsequenceId::new(1, episode, npc as u32);
            let cold = pipeline.cold_confirmed(id).unwrap();
            let resident = pipeline.is_confirmed(id);
            let evidence = pipeline
                .confirmed_evidence()
                .unwrap()
                .into_iter()
                .find(|(evidence_id, _)| *evidence_id == id);
            assert_eq!(cold.is_some(), resident, "membership agrees for {id:?}");
            assert_eq!(
                cold.is_some(),
                evidence.is_some(),
                "the evidence export agrees for {id:?}"
            );
            if let Some(entry) = cold {
                let evidence = evidence.expect("checked above").1;
                assert_eq!(entry.coverage, evidence.coverage);
                assert_eq!(entry.transaction, evidence.transaction);
                assert_eq!(entry.effect, evidence.effect);
            }
        }
    }
    let unsettled = ConsequenceId::new(1, 4, 1);
    assert!(pipeline.cold_confirmed(unsettled).unwrap().is_none());
    assert!(!pipeline.is_confirmed(unsettled));
}

/// (Battery law 2) REOPEN: the cold answer is session-independent —
/// identical before and after the drop/reopen boundary, and the
/// reopened resident map (a fresh walk's collection) agrees with it.
#[test]
fn oracle_survives_reopen() {
    let dir = Scratch::new("reopen");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 25);
    commit_batch(&mut pipeline, 2, 25);
    let target = ConsequenceId::new(1, 2, 7);
    let before = pipeline.cold_confirmed(target).unwrap();
    assert!(before.is_some());
    drop(pipeline);
    let mut reopened = local_pipeline(&dir);
    let after = reopened.cold_confirmed(target).unwrap();
    assert_eq!(
        before, after,
        "the cold answer is session-independent (the chain is the authority)"
    );
    assert_oracle_triangle(&mut reopened, &dir.store(), target);
    assert_oracle_triangle(&mut reopened, &dir.store(), ConsequenceId::new(1, 1, 25));
    assert_oracle_triangle(&mut reopened, &dir.store(), ConsequenceId::new(1, 3, 1));
}

/// (Battery law 3) THE ROTATION TRANSPARENCY: the journal rotation
/// (the mechanism form — the retained/retired re-anchoring, the
/// pointer flip) does not disturb the cold answers: identical
/// before and after, and the reopened pipeline (over the ACTIVE
/// journal the pointer now names) answers identically on all three
/// paths. This is the pre-eviction shape: no ledger is authored
/// (the corpus settles nothing — the battery's rotate driver below
/// is NOT used); the rotation must be invisible to the oracle.
#[test]
fn oracle_survives_journal_rotation() {
    let dir = Scratch::new("rotation");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 30);
    commit_batch(&mut pipeline, 2, 30);
    // Settle everything (the rotation's retirement input).
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let target = ConsequenceId::new(1, 2, 7);
    let before = pipeline.cold_confirmed(target).unwrap();
    assert!(before.is_some());
    let retained: Vec<crate::journal::CommittedTransaction> =
        pipeline.journal().transactions().to_vec();
    let retired: Vec<TransactionId> = retained.iter().map(|t| t.id).collect();
    drop(pipeline);
    let (rotation, _verified) =
        rotate_journal_with(&dir.journal(), retained, &[], &retired, None).unwrap();
    assert_eq!(rotation.retired.len(), 2);
    // Reopen over the pointer-resolved ACTIVE journal.
    let active = active_journal_path(&dir.journal()).unwrap();
    let mut reopened = local_pipeline_at(&active, &dir.store());
    let after = reopened.cold_confirmed(target).unwrap();
    assert_eq!(before, after, "the rotation does not move the cold answer");
    assert_oracle_triangle(&mut reopened, &dir.store(), target);
    assert_oracle_triangle(&mut reopened, &dir.store(), ConsequenceId::new(1, 1, 1));
    assert_oracle_triangle(&mut reopened, &dir.store(), ConsequenceId::new(1, 99, 1));
}

/// (Battery law 4, fault matrix) CORRUPT COLD RECORDS: a byte
/// flipped inside a stored consequence-batch object — the cold path
/// and the reference refuse with the SAME typed corruption class
/// (the hash-verified read's referenced-corruption refusal), never a
/// silent `None` over damaged evidence. A fresh open over the
/// damaged chain refuses at its own walk for the same reason.
#[test]
fn corrupt_cold_record_refuses_identically() {
    let dir = Scratch::new("corrupt-batch");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 20);
    commit_batch(&mut pipeline, 2, 20);
    drop(pipeline);
    // Locate the batch object confirming episode 2's npc 5.
    let target = ConsequenceId::new(1, 2, 5);
    // The cold-tier consumer's handle — opened BEFORE the damage
    // (a live session; the corruption lands between validations, the
    // corruption-between-walks class the hash-verified reads catch).
    let mut probe_medium = LocalFileMedium::open(dir.store()).unwrap();
    let mut medium = LocalFileMedium::open(dir.store()).unwrap();
    let batch_object =
        find_confirming_batch_object(&mut medium, target).expect("the target is chain-confirmed");
    drop(medium);
    // Flip one payload byte (keep the file present — the corruption
    // class is content damage, not absence).
    let path = dir.store().join(OBJECTS_DIR).join(batch_object.hex());
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x40;
    std::fs::write(&path, &bytes).unwrap();
    // The cold path refuses typed (the handle's own hash-verified
    // read catches the damaged evidence — never a silent None; the
    // live-handle form refuses HashMismatch, the cold-walk form
    // escalates to ReferencedObjectCorrupt — the same fail-closed
    // family).
    let cold = probe_confirmed(&mut probe_medium, target);
    assert!(
        matches!(
            cold,
            Err(PipelineError::Medium(
                MediumError::ReferencedObjectCorrupt { .. }
            ))
        ) | matches!(
            cold,
            Err(PipelineError::Medium(MediumError::MissingObject { .. }))
        ) | matches!(
            cold,
            Err(PipelineError::Medium(MediumError::HashMismatch { .. }))
        ),
        "the corrupt batch refuses the cold path typed, got {cold:?}"
    );
    // A pipeline OPEN over the damaged chain refuses — at the
    // medium's own open validation or at the session walk (either
    // way: never a silently-degraded map).
    let journal = T1Journal::open(dir.journal()).unwrap();
    let opened = LocalFileMedium::open(dir.store())
        .map_err(PipelineError::from)
        .and_then(|medium| CommitPipeline::open(medium, journal));
    match opened {
        Err(PipelineError::Medium(MediumError::ReferencedObjectCorrupt { .. }))
        | Err(PipelineError::Medium(MediumError::MissingObject { .. }))
        | Err(PipelineError::Medium(MediumError::HashMismatch { .. })) => {}
        Err(other) => panic!("the fresh open refuses the damaged chain, got {other:?}"),
        Ok(_) => panic!("the fresh open must refuse the damaged chain"),
    }
}

/// (Battery law 5, fault matrix) DUPLICATE IDENTITIES ON OLD/NEW
/// REVISIONS: a second chain revision claiming an already-confirmed
/// identity (hand-appended past the pipeline under a fresh
/// idempotency key — the medium cannot refuse it) fails the cold
/// path AND the reference with EXACTLY the walk's conflict shape:
/// the older legitimate claim first, the newer foreign claim second.
#[test]
fn duplicate_identity_on_old_and_new_revisions_refuses() {
    let dir = Scratch::new("duplicate-claim");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 20);
    drop(pipeline);
    let target = ConsequenceId::new(1, 1, 1);
    let foreign = ConsequenceBatch {
        entries: vec![BatchEntry {
            id: target,
            transaction: TransactionId(crate::hash::hash_object(b"p5cd-foreign")),
            coverage: vec![ClassifiedSpan {
                span: OccurrenceSpan::new(0, 2).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            effect: crate::hash::hash_object(b"p5cd-foreign-effect"),
        }],
    };
    let object = StoredObject::new(foreign.canonical_bytes().unwrap()).unwrap();
    let mut medium = LocalFileMedium::open(dir.store()).unwrap();
    let parent = medium.head().unwrap().unwrap();
    let parent_epoch = medium.read_record(&parent).unwrap().epoch;
    let record = RevisionRecord::regular(parent, parent_epoch, 999)
        .with_idempotency_key(b"p5cd-foreign-conflict".to_vec())
        .with_content_refs(vec![object.hash()]);
    let foreign_revision = match medium
        .append(&record, std::slice::from_ref(&object), Some(parent))
        .unwrap()
    {
        AppendOutcome::Accepted { id, .. } => id,
        other => panic!("the foreign revision must accept: {other:?}"),
    };
    // The cold path and the reference refuse with the identical
    // shape (the same variant; the older claim first, the newer
    // second).
    let cold = probe_confirmed(&mut medium, target).expect_err("the conflict refuses");
    let PipelineError::CanonicalIdentityConflict { first_revision, .. } = cold else {
        panic!("the cold path must refuse CanonicalIdentityConflict, got {cold:?}")
    };
    // The OLDER legitimate claim is first: it is the revision that
    // confirms the target's sibling identity.
    let older = probe_confirmed(&mut medium, ConsequenceId::new(1, 1, 2))
        .unwrap()
        .map(|entry| entry.revision);
    assert_eq!(Some(first_revision), older);
    drop(medium);
    // The fresh open's walk refuses the same chain the same way.
    let journal = T1Journal::open(dir.journal()).unwrap();
    match CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal) {
        Err(PipelineError::CanonicalIdentityConflict {
            first_revision: walk_first,
            second_revision: walk_second,
            ..
        }) => {
            assert_eq!(walk_first, first_revision);
            assert_eq!(walk_second, foreign_revision);
        }
        Err(other) => panic!("the fresh walk must refuse the conflicting chain, got {other:?}"),
        Ok(_) => panic!("the fresh walk must refuse the conflicting chain"),
    }
}

/// (Battery law 6, fault matrix) COMPACTED/RECLAIMED ANCESTRY: a
/// real checkpoint (MK) with a skip table whose range's records and
/// batch objects are gone — the walk, the cold path, and the
/// reference all answer through the sanctioned gap: the retained
/// revision's identities confirm, the reclaimed range's identities
/// are UNPROVABLE (the honest `None` — reclaimed proof is gone, the
/// pre-eviction semantics), and nothing refuses (the gap is
/// sanctioned by the on-chain skip table, exactly as the medium's
/// own validation sanctions it).
#[test]
fn compacted_ancestry_answers_through_the_sanctioned_gap() {
    let dir = Scratch::new("compacted");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 20);
    commit_batch(&mut pipeline, 2, 20);
    commit_batch(&mut pipeline, 3, 20);
    drop(pipeline);
    // The chain: founding → r1(ep1) → r2(ep2) → r3(ep3). Publish the
    // MK on r3 reclaiming r3 and r2 (SK is retired together with its
    // range — the exclusion fixture's shape), the self-skip landing
    // on r1.
    let mut medium = LocalFileMedium::open(dir.store()).unwrap();
    let head = medium.head().unwrap().unwrap();
    let r3 = head;
    let r3_record = medium.read_record(&r3).unwrap();
    let r2 = r3_record.parent.unwrap();
    let r2_record = medium.read_record(&r2).unwrap();
    let r1 = r2_record.parent.unwrap();
    let founding = medium.read_record(&r1).unwrap().parent.unwrap();
    let seed = compute_digest_seed(&founding);
    let r3_bytes = r3_record.canonical_bytes();
    let r2_bytes = r2_record.canonical_bytes();
    let range_digest = chain_range_digest(&seed, &[r2_bytes, r3_bytes]);
    let metadata = CheckpointMetadata::new(
        r3,
        r2,
        vec![SkipEntry::new(Hash::ZERO, r1)],
        vec![
            ReclaimedIndexEntry::new(None, r2, r2_record.epoch),
            ReclaimedIndexEntry::new(None, r3, r3_record.epoch),
        ],
        range_digest,
        seed,
    );
    let (mk, outcome) = publish_checkpoint_mk(&mut medium, r3, r3_record.epoch, &metadata, 5)
        .expect("the MK publishes");
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // Execute the range's deletion (the reclaim's effect — the
    // records and their batch objects leave the store).
    for record in [r2, r3] {
        let record_object = medium.read_record(&record).unwrap();
        let mut gone: Vec<crate::hash::Hash> = vec![record];
        gone.extend(record_object.content_refs.iter().copied());
        drop(record_object);
        for hash in gone {
            let path = dir.store().join(OBJECTS_DIR).join(hash.hex());
            std::fs::remove_file(&path).unwrap();
        }
    }
    drop(medium);
    let _ = mk;
    // The fresh open over the compacted store: the walk sanctions
    // the gap, the map holds exactly the retained proof.
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut compacted =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal).unwrap();
    // Retained ancestry: episode 1 confirms on all three paths.
    for npc in [1u64, 10, 20] {
        assert_oracle_triangle(
            &mut compacted,
            &dir.store(),
            ConsequenceId::new(1, 1, npc as u32),
        );
    }
    assert!(compacted.is_confirmed(ConsequenceId::new(1, 1, 1)));
    // Reclaimed ancestry: episodes 2 and 3 are unprovable — the
    // honest None on every path (never a refusal: the gap is
    // sanctioned; never a phantom confirmation).
    for episode in [2u64, 3] {
        for npc in [1u64, 10, 20] {
            let id = ConsequenceId::new(1, episode, npc as u32);
            assert!(
                compacted.cold_confirmed(id).unwrap().is_none(),
                "the reclaimed range's identity is unprovable"
            );
            assert!(!compacted.is_confirmed(id));
            let mut reference_medium = LocalFileMedium::open(dir.store()).unwrap();
            assert!(
                probe_confirmed(&mut reference_medium, id)
                    .unwrap()
                    .is_none()
            );
        }
    }
    // The absent identity: still absent.
    assert_oracle_triangle(&mut compacted, &dir.store(), ConsequenceId::new(1, 99, 1));
}

/// (Battery law 7, fault matrix) REPEATED MISSES: one hundred cold
/// lookups of absent identities over a growing history — every
/// answer `None`, every answer stable, and the resident map's
/// population unchanged (a miss is stateless: no cache growth, no
/// degradation, no accumulation).
#[test]
fn repeated_misses_are_stable_and_stateless() {
    let dir = Scratch::new("repeated-misses");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 64);
    commit_batch(&mut pipeline, 2, 64);
    let before = pipeline.retention_stats().confirmed_keys;
    for round in 0..100u64 {
        let id = ConsequenceId::new(9, round % 7, (round % 13) as u32 + 1);
        assert!(
            pipeline.cold_confirmed(id).unwrap().is_none(),
            "the absent identity answers None on every round"
        );
        assert!(!pipeline.is_confirmed(id));
    }
    let after = pipeline.retention_stats().confirmed_keys;
    assert_eq!(
        before, after,
        "the misses grow no state (the map population is unchanged)"
    );
    // The confirmed identity still answers amid the misses.
    assert_oracle_triangle(&mut pipeline, &dir.store(), ConsequenceId::new(1, 2, 64));
}

/// Locates the content-object hash of the batch confirming one
/// identity (the corruption fixture's targeting read — through the
/// medium's own verified reads).
fn find_confirming_batch_object(
    medium: &mut LocalFileMedium,
    id: ConsequenceId,
) -> Option<crate::hash::Hash> {
    let mut cursor = medium.head().unwrap()?;
    loop {
        let record = medium.read_record(&cursor).unwrap();
        for content in &record.content_refs {
            let bytes = medium.read_object(content).unwrap();
            if let Ok(batch) = ConsequenceBatch::decode(&bytes)
                && batch.entries.iter().any(|entry| entry.id == id)
            {
                return Some(*content);
            }
        }
        cursor = record.parent?;
    }
}

// ============================== the stage-2 arms (the mechanism landed)
//
// Every arm below drives the MECHANISM pieces the rotation driver
// composes — the authorship (`author_confirmed_ledger`), the
// journal-rotation mechanism (`rotate_journal_with`), the absorption
// walk, the pin reseed, and the eviction sweep — through the same
// crate-internal surface the driver uses (the anchor-dependent
// classification is the DRIVER's business; the battery settles
// everything first, the retire-all shape).

/// The battery's rotation driver: settle-everything, author the
/// ledger (the idempotent publication — deterministic by cut,
/// write-once), flip the journal, absorb, reseed the pins, evict.
/// Returns the rotation report (with the ledger publication, when
/// one was warranted) and asserts the absorption invariant (the
/// walk's boundary IS the authored revision).
fn rotate_with_ledger(
    pipeline: &mut CommitPipeline<LocalFileMedium>,
    dir: &Scratch,
) -> crate::rotation::JournalRotation {
    let founding = pipeline
        .founding_snapshot()
        .expect("the campaign is founded");
    let cold = pipeline.cold_ledger().cloned();
    let delta = pipeline.ledger_delta();
    let authored = crate::residency::author_confirmed_ledger(
        pipeline.medium_mut(),
        &delta,
        cold.as_ref(),
        (founding.0, founding.1, founding.2.as_str()),
    )
    .expect("the ledger authors");
    // The battery's classification: everything settled (the caller
    // drained to NothingPending first) — the retire-all shape the
    // driver's anchor-verified classification produces for fully
    // subsumed history. The fresh journal carries NO survivors; the
    // reseeded pins are the caller's post-rotation obligations.
    let settled: Vec<crate::journal::CommittedTransaction> =
        pipeline.journal().transactions().to_vec();
    let retired: Vec<TransactionId> = settled.iter().map(|t| t.id).collect();
    let (mut rotation, _verified) =
        rotate_journal_with(&dir.journal(), Vec::new(), &[], &retired, None).unwrap();
    rotation.retired_canceled = Vec::new();
    rotation.retired_subsumed = retired;
    pipeline.reseed_retained(&[]);
    pipeline.walk_chain_for_rotation().unwrap();
    if let Some(authored) = &authored {
        let absorbed = pipeline
            .cold_ledger()
            .expect("the walk absorbed the ledger");
        assert_eq!(absorbed.boundary, authored.revision);
        assert_eq!(absorbed.directory_hash, authored.directory_hash);
    }
    let evicted = pipeline.evict_ledger_covered();
    pipeline.promote_tracked();
    rotation.confirmed_ledger =
        authored.map(|authored| crate::rotation::ConfirmedLedgerPublication {
            revision: authored.revision,
            directory: authored.directory_hash,
            cumulative: authored.directory.cumulative,
            evicted_resident: evicted,
        });
    rotation
}

/// (Stage-2 law 1) THE RESIDENT-VS-RESTAGED EQUIVALENCE ACROSS THE
/// EVICTION BOUNDARY — the payoff assertion: the resident answers
/// captured BEFORE the rotation equal the COLD answers after it
/// (membership, coverage, producing transaction, effect commitment,
/// confirming revision, epoch), and both equal the permanent probe
/// reference. The evicted identity's resident form REFUSES
/// (`is_confirmed` false — the documented cold-refusal contract, the
/// shed's own shape); the cold path answers with the FULL
/// chain-proven evidence, strictly point-verified.
#[test]
fn eviction_restages_equivalently_across_the_boundary() {
    let dir = Scratch::new("eviction-equivalence");
    let mut pipeline = local_pipeline(&dir);
    // The L6 shed fixture's scale: 1,400 settled identities against
    // the 1,024 grace bound — past the grace the sweep really
    // evicts (within the grace, the documented retention pins).
    const PER_TRANSACTION: u64 = 140;
    const TRANSACTIONS: u64 = 10;
    for episode in 1..=TRANSACTIONS {
        commit_batch(&mut pipeline, episode, PER_TRANSACTION);
    }
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    // The PRE-rotation resident answers — the oracle's expected
    // values, captured while the map is complete.
    let mut before: std::collections::BTreeMap<ConsequenceId, crate::pipeline::ConfirmedEntry> =
        std::collections::BTreeMap::new();
    for episode in 1..=TRANSACTIONS {
        for npc in 1..=PER_TRANSACTION {
            let id = ConsequenceId::new(1, episode, npc as u32);
            before.insert(id, pipeline.cold_confirmed(id).unwrap().expect("confirmed"));
        }
    }
    let rotation = rotate_with_ledger(&mut pipeline, &dir);
    let publication = rotation.confirmed_ledger.as_ref().unwrap();
    assert_eq!(publication.cumulative, PER_TRANSACTION * TRANSACTIONS);
    assert!(
        publication.evicted_resident > 0,
        "the sweep evicted past the grace bound"
    );
    // The resident set is bounded: the reseeded pins are the RETAINED
    // (empty here — everything settled and retired) plus the restage
    // LRU; the stats report the cold regime.
    let stats = pipeline.retention_stats();
    assert!(stats.cold_boundary, "the cold boundary is active");
    assert_eq!(stats.cold_ledger_cumulative, PER_TRANSACTION * TRANSACTIONS);
    assert_eq!(
        stats.cold_bloom_bits,
        crate::residency::CONFIRMED_LEDGER_BLOOM_BITS
    );
    assert!(!stats.cold_bloom_saturated);
    assert_eq!(stats.evicted_confirmed_total, publication.evicted_resident);
    // THE EQUIVALENCE: every identity answers cold EXACTLY as before
    // (the evicted ones through the restage, the grace-retained ones
    // from the resident map), the evicted ones REFUSE the resident
    // form (the cold contract), and the probe reference agrees.
    let mut reference_medium = LocalFileMedium::open(dir.store()).unwrap();
    let mut evicted_seen = 0u64;
    for (id, expected) in &before {
        if !pipeline.is_confirmed(*id) {
            evicted_seen += 1;
        }
        let cold = pipeline
            .cold_confirmed(*id)
            .unwrap()
            .expect("the cold path restages");
        assert_eq!(
            cold.coverage, expected.coverage,
            "the coverage restores for {id:?}"
        );
        assert_eq!(cold.transaction, expected.transaction);
        assert_eq!(cold.effect, expected.effect);
        assert_eq!(cold.revision, expected.revision);
        assert_eq!(cold.epoch, expected.epoch);
        let reference = probe_confirmed(&mut reference_medium, *id)
            .unwrap()
            .expect("the reference agrees");
        assert_eq!(cold.coverage, reference.coverage);
        assert_eq!(cold.revision, reference.revision);
        assert_eq!(cold.transaction, reference.transaction);
    }
    assert!(
        evicted_seen > 0,
        "identities past the grace bound left the resident set ({evicted_seen} evicted)"
    );
    // The absent identity stays absent (the sketch negative).
    assert!(
        pipeline
            .cold_confirmed(ConsequenceId::new(1, 99, 1))
            .unwrap()
            .is_none()
    );
    drop(pipeline);
    drop(reference_medium);
    // REOPEN over the pointer-resolved active journal: the open walk
    // bounds at the ledger (the map holds nothing below it), the cold
    // answers are session-independent, and the probe still agrees.
    let active = active_journal_path(&dir.journal()).unwrap();
    let mut reopened = local_pipeline_at(&active, &dir.store());
    let stats = reopened.retention_stats();
    assert!(stats.cold_boundary);
    assert_eq!(
        stats.confirmed_keys, 0,
        "the reopened map holds nothing below the boundary (nothing tracked, \
         nothing restaged)"
    );
    for (id, expected) in before.iter().take(17) {
        let cold = reopened
            .cold_confirmed(*id)
            .unwrap()
            .expect("the cold path answers");
        assert_eq!(cold.coverage, expected.coverage);
        assert_eq!(cold.revision, expected.revision);
        assert!(!reopened.is_confirmed(*id));
    }
    let mut reference_medium = LocalFileMedium::open(dir.store()).unwrap();
    let reference = probe_confirmed(&mut reference_medium, ConsequenceId::new(1, 2, 7))
        .unwrap()
        .expect("the reference agrees");
    assert_eq!(
        reopened
            .cold_confirmed(ConsequenceId::new(1, 2, 7))
            .unwrap()
            .unwrap()
            .revision,
        reference.revision
    );
}

/// (Stage-2 law 1, sqlite) The same equivalence over the SQLite
/// provider (the both-providers preservation duty).
#[cfg(feature = "sqlite")]
#[test]
fn eviction_restages_equivalently_across_the_boundary_sqlite() {
    let dir = Scratch::new("eviction-equivalence-sqlite");
    let mut pipeline = sqlite_pipeline(&dir);
    const PER_TRANSACTION: u64 = 140;
    const TRANSACTIONS: u64 = 10;
    for episode in 1..=TRANSACTIONS {
        commit_batch(&mut pipeline, episode, PER_TRANSACTION);
    }
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let mut before: std::collections::BTreeMap<ConsequenceId, crate::pipeline::ConfirmedEntry> =
        std::collections::BTreeMap::new();
    for episode in 1..=TRANSACTIONS {
        for npc in 1..=PER_TRANSACTION {
            let id = ConsequenceId::new(1, episode, npc as u32);
            before.insert(id, pipeline.cold_confirmed(id).unwrap().expect("confirmed"));
        }
    }
    // The sqlite twin of the battery's rotation driver (the journal
    // root is the same legacy path; the store is the db).
    let founding = pipeline.founding_snapshot().expect("founded");
    let cold = pipeline.cold_ledger().cloned();
    let delta = pipeline.ledger_delta();
    let authored = crate::residency::author_confirmed_ledger(
        pipeline.medium_mut(),
        &delta,
        cold.as_ref(),
        (founding.0, founding.1, founding.2.as_str()),
    )
    .expect("the ledger authors")
    .expect("the non-empty delta publishes");
    let settled: Vec<crate::journal::CommittedTransaction> =
        pipeline.journal().transactions().to_vec();
    let retired: Vec<TransactionId> = settled.iter().map(|t| t.id).collect();
    let _rotation = rotate_journal_with(&dir.journal(), Vec::new(), &[], &retired, None).unwrap();
    pipeline.reseed_retained(&[]);
    pipeline.walk_chain_for_rotation().unwrap();
    let absorbed = pipeline.cold_ledger().expect("absorbed");
    assert_eq!(absorbed.boundary, authored.revision);
    let evicted = pipeline.evict_ledger_covered();
    assert!(evicted > 0, "the sweep evicted past the grace bound");
    for (id, expected) in before.iter().take(11) {
        assert!(!pipeline.is_confirmed(*id));
        let cold = pipeline.cold_confirmed(*id).unwrap().expect("restages");
        assert_eq!(cold.coverage, expected.coverage);
        assert_eq!(cold.revision, expected.revision);
    }
    assert!(
        pipeline
            .cold_confirmed(ConsequenceId::new(1, 99, 1))
            .unwrap()
            .is_none()
    );
}

/// (Stage-2 law 2) THE DUPLICATE-CONSEQUENCE DEFENSE — an evicted
/// identity re-submitted through a FRESH transaction after the
/// rotation: the commit's pre-restage restores the cold confirmation
/// and the exact-provenance comparison REFUSES the re-submission
/// (never a double install); a genuinely new identity commits
/// cleanly through the sketch-negative fast path.
#[test]
fn evicted_identity_restage_refuses_the_duplicate_consequence() {
    let dir = Scratch::new("duplicate-defense");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 20);
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    rotate_with_ledger(&mut pipeline, &dir);
    drop(pipeline);
    // Reopen over the ACTIVE journal (the production shape — the
    // crossing's post-flip swap).
    let active = active_journal_path(&dir.journal()).unwrap();
    let mut reopened = local_pipeline_at(&active, &dir.store());
    // The evicted identity re-staged through a fresh transaction.
    let evicted = ConsequenceId::new(1, 1, 1);
    reopened.stage(bulk_envelope(1, 1)).unwrap();
    let (position, classification, dependencies, frontier, plan) = bulk_boundary(50);
    let poisoned = reopened
        .capture(position, classification, dependencies, frontier, plan)
        .unwrap()
        .journal
        .id;
    let refusal = reopened
        .commit_canonical()
        .expect_err("the re-submission of a cold-confirmed identity refuses");
    assert!(
        matches!(
            refusal,
            PipelineError::ConfirmedProvenanceMismatch { id } if id == evicted
        ),
        "the exact-provenance refusal fires (never a duplicate consequence), got {refusal:?}"
    );
    // The poisoned transaction holds the watermark (fail-closed —
    // the honest hold); the operator's durable resolution is the
    // explicit cancellation, after which the pipeline flows again.
    reopened
        .cancel_transaction(
            poisoned,
            crate::journal::CancellationReason::ApplicationPolicy,
            b"p5cd: the re-raised subsumed identity",
        )
        .unwrap();
    // A genuinely new identity commits cleanly (the sketch-negative
    // fast path — no restage, no refusal).
    reopened.stage(bulk_envelope(60, 1)).unwrap();
    let (position, classification, dependencies, frontier, plan) = bulk_boundary(60);
    reopened
        .capture(position, classification, dependencies, frontier, plan)
        .unwrap();
    let CommitOutcome::Confirmed(receipt) = reopened.commit_canonical().unwrap() else {
        panic!("the new identity confirms");
    };
    assert_eq!(receipt.keys.len(), 1);
    assert!(reopened.is_confirmed(ConsequenceId::new(1, 60, 1)));
}

/// (Stage-2 law 3, fault matrix) CORRUPT LEDGER OBJECTS: a byte
/// flipped in the directory or a segment object — the fresh open
/// refuses (the walk hash-verifies every referenced object and
/// strictly decodes the directory), and a live session's cold
/// lookups refuse typed (never a silent None over damaged evidence,
/// never a false answer).
#[test]
fn corrupt_ledger_objects_refuse_fail_closed() {
    let dir = Scratch::new("corrupt-ledger");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 20);
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let rotation = rotate_with_ledger(&mut pipeline, &dir);
    let directory_hash = rotation.confirmed_ledger.as_ref().unwrap().directory;
    drop(pipeline);
    // (a) A corrupted SEGMENT object: hash-verified classification
    // refuses the fresh open.
    let mut live = local_pipeline_at(&active_journal_path(&dir.journal()).unwrap(), &dir.store());
    let cold = live.cold_ledger().expect("the boundary is set");
    let segment_hash = cold.directory.segments[0].hash;
    let segment_path = dir.store().join(OBJECTS_DIR).join(segment_hash.hex());
    let mut bytes = std::fs::read(&segment_path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x40;
    std::fs::write(&segment_path, &bytes).unwrap();
    // A live session's cold lookup for an identity inside that
    // segment refuses typed.
    let target = cold.directory.segments[0].first;
    let refused = live.cold_confirmed(target);
    assert!(
        matches!(
            refused,
            Err(PipelineError::Medium(MediumError::HashMismatch { .. }))
        ) | matches!(
            refused,
            Err(PipelineError::Medium(
                MediumError::ReferencedObjectCorrupt { .. }
            ))
        ) | matches!(
            refused,
            Err(PipelineError::Medium(MediumError::MissingObject { .. }))
        ),
        "the corrupted segment refuses the cold lookup typed, got {refused:?}"
    );
    drop(live);
    // The fresh open over the damaged chain refuses — at the
    // medium's own open validation or at the session walk (either
    // way: the walk hash-verifies the ledger's referenced objects,
    // never a silently-degraded cold store).
    let journal = T1Journal::open(active_journal_path(&dir.journal()).unwrap()).unwrap();
    let opened = LocalFileMedium::open(dir.store())
        .map_err(PipelineError::from)
        .and_then(|medium| CommitPipeline::open(medium, journal));
    match opened {
        Err(PipelineError::Medium(MediumError::ReferencedObjectCorrupt { .. }))
        | Err(PipelineError::Medium(MediumError::MissingObject { .. }))
        | Err(PipelineError::Medium(MediumError::HashMismatch { .. })) => {}
        Err(other) => panic!("the fresh open refuses the damaged ledger, got {other:?}"),
        Ok(_) => panic!("the fresh open must refuse the damaged ledger"),
    }
    // (b) A corrupted DIRECTORY object: restore the segment, damage
    // the directory — the same refusals. The live handle opens
    // BEFORE the damage (the corruption-between-validations class:
    // the hash-verified reads catch it, never a silent answer).
    let mut bytes = std::fs::read(&segment_path).unwrap();
    bytes[last] ^= 0x40;
    std::fs::write(&segment_path, &bytes).unwrap();
    let mut live = local_pipeline_at(&active_journal_path(&dir.journal()).unwrap(), &dir.store());
    let directory_path = dir.store().join(OBJECTS_DIR).join(directory_hash.hex());
    let mut bytes = std::fs::read(&directory_path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x40;
    std::fs::write(&directory_path, &bytes).unwrap();
    // The LIVE session's answers stand on its walk-verified cache
    // (the corruption-between-validations timing guarantee — the
    // same guarantee every cached walk state carries; the cold
    // answer's evidence — the segments and the batches — is intact
    // and hash-verified per read). The FRESH open refuses: the
    // medium's own cold walk hash-verifies the damaged directory
    // object and fails closed.
    assert!(
        live.cold_confirmed(ConsequenceId::new(1, 1, 1))
            .unwrap()
            .is_some(),
        "the live session answers from its verified cache (the timing guarantee)"
    );
    drop(live);
    let journal = T1Journal::open(active_journal_path(&dir.journal()).unwrap()).unwrap();
    let opened = LocalFileMedium::open(dir.store())
        .map_err(PipelineError::from)
        .and_then(|medium| CommitPipeline::open(medium, journal));
    match opened {
        Err(PipelineError::Medium(MediumError::ReferencedObjectCorrupt { .. }))
        | Err(PipelineError::Medium(MediumError::MissingObject { .. }))
        | Err(PipelineError::Medium(MediumError::HashMismatch { .. })) => {}
        Err(other) => panic!("the fresh open refuses the damaged directory, got {other:?}"),
        Ok(_) => panic!("the fresh open must refuse the damaged directory"),
    }
}

/// (Stage-2 law 4, fault matrix) THE BOGUS HAND-APPENDED LEDGER —
/// the parked family gate's residual exposure, pinned: a
/// hand-crafted ledger revision (appended through the unrestricted
/// generic append — the medium cannot refuse the domain) claiming
/// an identity its named revision does NOT confirm. The restage's
/// STRICT point verification refuses the claim typed
/// (`ColdEvidenceMismatch`) — a fabricated ledger row can never
/// fabricate a confirmation. The fresh open over the bogus-topped
/// chain absorbs the bogus boundary and the cold lookups refuse.
#[test]
fn bogus_hand_appended_ledger_row_refuses_at_restage() {
    let dir = Scratch::new("bogus-ledger");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 20);
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let rotation = rotate_with_ledger(&mut pipeline, &dir);
    let directory_hash = rotation.confirmed_ledger.as_ref().unwrap().directory;
    drop(pipeline);
    // The bogus directory: the REAL directory's rows with one row's
    // confirming revision REPLACED by a different real revision (one
    // that confirms other identities, not the claimed one).
    let mut medium = LocalFileMedium::open(dir.store()).unwrap();
    let real_bytes = medium.read_object(&directory_hash).unwrap();
    let mut directory = crate::residency::ConfirmedLedgerDirectory::decode(&real_bytes).unwrap();
    let target = directory.segments[0].first;
    let honest_row_revision = {
        let live = local_pipeline_at(&active_journal_path(&dir.journal()).unwrap(), &dir.store());
        let cold = live.cold_ledger().unwrap();
        cold.directory
            .segments
            .iter()
            .flat_map(|s| {
                let bytes = medium.read_object(&s.hash).unwrap();
                crate::residency::ConfirmedLedgerSegment::decode(&bytes)
                    .unwrap()
                    .entries
            })
            .find(|row| row.id == target)
            .unwrap()
            .revision
    };
    let other_revision = medium.head().unwrap().unwrap();
    assert_ne!(other_revision, honest_row_revision);
    // Rewrite the segment carrying the target with the bogus
    // revision, then the directory referencing the rewritten
    // segment.
    let mut segment = {
        let bytes = medium.read_object(&directory.segments[0].hash).unwrap();
        crate::residency::ConfirmedLedgerSegment::decode(&bytes).unwrap()
    };
    for row in &mut segment.entries {
        if row.id == target {
            row.revision = other_revision;
        }
    }
    let segment_object = StoredObject::new(segment.canonical_bytes().unwrap()).unwrap();
    directory.segments[0] = crate::residency::ConfirmedLedgerSegmentRef {
        hash: segment_object.hash(),
        entries: directory.segments[0].entries,
        first: directory.segments[0].first,
        last: directory.segments[0].last,
    };
    let directory_object = StoredObject::new(directory.canonical_bytes().unwrap()).unwrap();
    // The hand append through the UNRESTRICTED generic path — the
    // parked family gate's exposure, exactly as documented.
    let parent = medium.head().unwrap().unwrap();
    let parent_epoch = medium.read_record(&parent).unwrap().epoch;
    let record = RevisionRecord::regular(parent, parent_epoch, 998)
        .with_idempotency_key(b"p5cd-bogus-ledger".to_vec())
        .with_content_refs(vec![directory_object.hash(), segment_object.hash()]);
    let objects = vec![directory_object.clone(), segment_object];
    match medium.append(&record, &objects, Some(parent)).unwrap() {
        AppendOutcome::Accepted { .. } => {}
        other => panic!("the bogus append must accept (the parked gate): {other:?}"),
    }
    drop(medium);
    // The fresh open absorbs the BOGUS ledger as the boundary (it is
    // the newest) — and the cold lookup for the fabricated row
    // REFUSES at the strict point verification.
    let journal = T1Journal::open(active_journal_path(&dir.journal()).unwrap()).unwrap();
    let mut opened =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal).unwrap();
    assert!(opened.retention_stats().cold_boundary);
    let refused = opened
        .cold_confirmed(target)
        .expect_err("the fabricated row refuses");
    assert!(
        matches!(refused, PipelineError::ColdEvidenceMismatch { id, .. } if id == target),
        "the strict point verification refuses the fabricated claim, got {refused:?}"
    );
    // The HONEST rows (untouched revisions) still answer through the
    // bogus directory — the damage is per-claim, never global.
    if let Some(other) = directory.segments.last() {
        let honest_id = other.last;
        if honest_id != target {
            assert!(
                opened.cold_confirmed(honest_id).unwrap().is_some(),
                "the honest rows still answer"
            );
        }
    }
}

/// (Stage-2 law 5) THE SKETCH'S CONSTRUCTION COMPLETENESS AND THE
/// BOUNDED MISS: every row on the whole directory chain answers
/// positive in the cumulative sketch (the authorship's same-loop
/// construction, pinned), and repeated misses of absent identities
/// are the sketch-negative terminals — counted, stable, stateless
/// (the bounded-miss row: one head read and k hash checks, never a
/// segment read, never a descent).
#[test]
fn sketch_completeness_and_the_bounded_miss() {
    let dir = Scratch::new("sketch-completeness");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 40);
    commit_batch(&mut pipeline, 2, 40);
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    rotate_with_ledger(&mut pipeline, &dir);
    let cold = pipeline.cold_ledger().unwrap().clone();
    let rows = crate::residency::collect_covered_rows(pipeline.medium_mut(), Some(&cold)).unwrap();
    assert_eq!(rows.len(), 80);
    for row in &rows {
        assert!(
            cold.directory.may_cover(&row.id),
            "every table identity answers positive in the sketch (the \
             construction's completeness)"
        );
    }
    // The bounded miss: repeated absent queries are sketch-negative
    // terminals — counted, no state growth.
    let stats_before = pipeline.retention_stats();
    for round in 0..50u64 {
        assert!(
            pipeline
                .cold_confirmed(ConsequenceId::new(9, round % 7, 1))
                .unwrap()
                .is_none()
        );
    }
    let stats_after = pipeline.retention_stats();
    assert_eq!(stats_after.cold_lookups - stats_before.cold_lookups, 50);
    assert_eq!(stats_after.cold_misses - stats_before.cold_misses, 50);
    assert_eq!(
        stats_after.confirmed_keys, stats_before.confirmed_keys,
        "the misses grow no state"
    );
}

/// (Stage-2 law 6) THE RECOVERY RESTORE — the canonical-recovery
/// condition: `confirmed_evidence` under a cold boundary RESTORES
/// the full covered history (the pre-eviction export, exactly), so
/// the recovery composition's inputs are identical before and after
/// the eviction. The restored entries are restage-origin: the next
/// commit's bound sweep re-evicts them past the documented LRU.
#[test]
fn recovery_restore_reproduces_the_pre_eviction_export() {
    let dir = Scratch::new("recovery-restore");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 30);
    commit_batch(&mut pipeline, 2, 30);
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let before = pipeline.confirmed_evidence().unwrap();
    assert_eq!(before.len(), 60);
    rotate_with_ledger(&mut pipeline, &dir);
    assert!(
        pipeline.retention_stats().confirmed_keys
            <= crate::pipeline::SETTLED_COVERAGE_RETAINED as u64,
        "the resident set is bounded post-eviction (the grace window's \
         documented retention at most)"
    );
    let after = pipeline.confirmed_evidence().unwrap();
    assert_eq!(after.len(), 60, "the restore reproduces the full export");
    for (id, evidence) in &before {
        let restored = after
            .get(id)
            .unwrap_or_else(|| panic!("the restore covers {id:?}"));
        assert_eq!(restored.coverage, evidence.coverage);
        assert_eq!(restored.transaction, evidence.transaction);
        assert_eq!(restored.effect, evidence.effect);
    }
    // The restored entries are restage-origin: the LRU bound
    // re-evicts them at the next commit's sweep (the transient is
    // the recovery's documented one-shot cost, never a standing
    // residency).
    pipeline.stage(bulk_envelope(70, 1)).unwrap();
    let (position, classification, dependencies, frontier, plan) = bulk_boundary(70);
    pipeline
        .capture(position, classification, dependencies, frontier, plan)
        .unwrap();
    let CommitOutcome::Confirmed(_) = pipeline.commit_canonical().unwrap() else {
        panic!("the fresh identity confirms");
    };
    assert!(
        pipeline.retention_stats().confirmed_keys <= pipeline.retention_stats().restaged_bound + 2,
        "the bound sweep re-evicted the restored history past the LRU"
    );
}

// ========================= the idempotent-publication law (P5's blocker)
//
// The reverted t13/t14 implementation stamped the ledger revision
// with a wall-clock tick (`SystemTime::now` nanoseconds); the record
// identity is SHA-256 over the canonical bytes, so the death-retry
// child and the clean twin — two INDEPENDENT executions of the same
// logical cut — published different ledger records, and every later
// append (the reclamation audit, the retirement begin, the terminal
// marker) inherited the divergence through its parent hash. The
// convergence invariant (the kill/resume twin's audit head
// byte-identical to the clean twin's) broke. The arms below pin the
// corrected law: DETERMINISTIC BY CUT (the tick derived from the
// chain — the reclamation audit's own `head.tick + 1` precedent)
// and WRITE-ONCE (an authorship observing an installed boundary
// over the same cut REUSES it; an empty delta over an unbounded
// store publishes nothing).

/// (Idempotence law 1, local) THE SAME LOGICAL CUT PUBLISHES
/// BYTE-IDENTICAL LEDGERS: two INDEPENDENT stores built by the same
/// deterministic history (the same founding, the same batches —
/// every identity content-derived), each rotated once. The two
/// ledger revisions must be the SAME identity with BYTE-IDENTICAL
/// records — the publication is a pure function of the cut, so the
/// death-retry twin and the clean twin converge — and the record's
/// tick is the pre-rotation head's tick + 1 (the deterministic
/// derivation; the wall clock never enters the publication). This
/// is the exact assertion the reverted implementation failed: its
/// wall-clock tick made the two records differ.
#[test]
fn the_same_logical_cut_publishes_byte_identical_ledgers() {
    let build = |dir: &Scratch| {
        let mut pipeline = local_pipeline(dir);
        commit_batch(&mut pipeline, 1, 30);
        commit_batch(&mut pipeline, 2, 30);
        assert_eq!(
            pipeline.commit_canonical().unwrap(),
            CommitOutcome::NothingPending
        );
        let pre_rotation_head = pipeline.medium_mut().head().unwrap().unwrap();
        let pre_rotation_tick = pipeline
            .medium_mut()
            .read_record(&pre_rotation_head)
            .unwrap()
            .tick;
        let rotation = rotate_with_ledger(&mut pipeline, dir);
        let publication = rotation
            .confirmed_ledger
            .expect("the non-empty delta publishes");
        let mut medium = LocalFileMedium::open(dir.store()).unwrap();
        let ledger_record = medium.read_record(&publication.revision).unwrap();
        (publication, ledger_record, pre_rotation_tick)
    };
    let dir_a = Scratch::new("same-cut-a");
    let dir_b = Scratch::new("same-cut-b");
    let (publication_a, record_a, tick_a) = build(&dir_a);
    // The two builds run at DIFFERENT wall-clock instants by
    // construction (the second store is built after the first); a
    // wall-clock tick in the publication would diverge here.
    let (publication_b, record_b, tick_b) = build(&dir_b);
    assert_eq!(publication_a.revision, publication_b.revision);
    assert_eq!(publication_a.directory, publication_b.directory);
    assert_eq!(publication_a.cumulative, publication_b.cumulative);
    assert_eq!(
        record_a.canonical_bytes(),
        record_b.canonical_bytes(),
        "the ledger revision is byte-identical across the two independent \
         executions of the same cut"
    );
    // THE DETERMINISTIC TICK: the record's tick is the chain's own
    // (head.tick + 1, the reclamation audit's precedent), never the
    // wall clock — pinned on both stores.
    assert_eq!(record_a.tick, tick_a.saturating_add(1));
    assert_eq!(record_b.tick, tick_b.saturating_add(1));
    assert_eq!(record_a.tick, record_b.tick);
    // The whole store states agree (every object content-derived):
    // the convergence the kill/resume twin demands.
    let names = |dir: &Scratch| -> std::collections::BTreeSet<String> {
        std::fs::read_dir(dir.store().join(OBJECTS_DIR))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(names(&dir_a), names(&dir_b));
    let mut medium_a = LocalFileMedium::open(dir_a.store()).unwrap();
    let mut medium_b = LocalFileMedium::open(dir_b.store()).unwrap();
    assert_eq!(medium_a.head().unwrap(), medium_b.head().unwrap());
}

/// (Idempotence law 1, sqlite) THE SAME CUT over the SQLite
/// provider: the both-providers duty for the convergence invariant.
#[cfg(feature = "sqlite")]
#[test]
fn the_same_logical_cut_publishes_byte_identical_ledgers_sqlite() {
    // One independent build-and-rotate per scratch store: the same
    // deterministic history (the same founding, the same batches),
    // the same single-authorship rotation. The two builds run at
    // different wall-clock instants by construction.
    let build_and_rotate = |dir: &Scratch| -> crate::hash::Hash {
        let mut pipeline = sqlite_pipeline(dir);
        commit_batch(&mut pipeline, 1, 30);
        commit_batch(&mut pipeline, 2, 30);
        assert_eq!(
            pipeline.commit_canonical().unwrap(),
            CommitOutcome::NothingPending
        );
        let founding = pipeline.founding_snapshot().expect("founded");
        let cold = pipeline.cold_ledger().cloned();
        let delta = pipeline.ledger_delta();
        let authored = crate::residency::author_confirmed_ledger(
            pipeline.medium_mut(),
            &delta,
            cold.as_ref(),
            (founding.0, founding.1, founding.2.as_str()),
        )
        .unwrap()
        .expect("the non-empty delta publishes");
        let settled: Vec<crate::journal::CommittedTransaction> =
            pipeline.journal().transactions().to_vec();
        let retired: Vec<TransactionId> = settled.iter().map(|t| t.id).collect();
        rotate_journal_with(&dir.journal(), Vec::new(), &[], &retired, None).unwrap();
        drop(pipeline);
        authored.revision
    };
    let read_record = |dir: &Scratch, revision: crate::hash::Hash| {
        let mut medium = SqliteMedium::open(dir.0.join("store.db")).unwrap();
        medium.read_record(&revision).unwrap().canonical_bytes()
    };
    let dir_a = Scratch::new("same-cut-sqlite-a");
    let dir_b = Scratch::new("same-cut-sqlite-b");
    let revision_a = build_and_rotate(&dir_a);
    let revision_b = build_and_rotate(&dir_b);
    assert_eq!(
        revision_a, revision_b,
        "the two independent sqlite executions of the same cut publish the \
         identical ledger revision"
    );
    assert_eq!(
        read_record(&dir_a, revision_a),
        read_record(&dir_b, revision_b)
    );
}

/// (Idempotence law 2) THE INTERRUPTED-AUTHORSHIP RETRY REUSES THE
/// INSTALLED LEDGER: the death-between-authorship-and-flip shape —
/// a rotation whose ledger was appended but whose flip never
/// happened (the GENERATIONS_IO_FAULT class: the ownership record
/// precedes the flip and the authorship precedes the ownership
/// record). The retried authorship observes the installed boundary
/// with an EMPTY delta (nothing new confirmed above it) and MUST
/// return the installed publication — the same revision, the same
/// directory — never a second chained directory, never a
/// double-counted cumulative.
#[test]
fn an_interrupted_authorship_retry_reuses_the_installed_ledger() {
    let dir = Scratch::new("retry-reuse");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 20);
    commit_batch(&mut pipeline, 2, 20);
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    // The first (interrupted) authorship: the ledger IS appended,
    // nothing flips (the battery simulates the death window exactly:
    // the authorship runs, the flip never does).
    let founding = pipeline
        .founding_snapshot()
        .expect("the campaign is founded");
    let cold_before = pipeline.cold_ledger().cloned();
    assert!(cold_before.is_none(), "no ledger bounds the store yet");
    let delta = pipeline.ledger_delta();
    assert!(!delta.is_empty(), "the confirmed history is the delta");
    let first = crate::residency::author_confirmed_ledger(
        pipeline.medium_mut(),
        &delta,
        cold_before.as_ref(),
        (founding.0, founding.1, founding.2.as_str()),
    )
    .unwrap()
    .expect("the first authorship publishes");
    // The interrupted state: the ledger is on the chain, nothing
    // else happened. The retried rotation re-opens the pipeline (the
    // walk bounds at the installed ledger) and observes the cut.
    drop(pipeline);
    let mut retry = local_pipeline(&dir);
    let cold_after = retry.cold_ledger().cloned();
    let installed = cold_after
        .as_ref()
        .expect("the open walk bounds at the installed ledger");
    assert_eq!(installed.boundary, first.revision);
    assert_eq!(installed.directory_hash, first.directory_hash);
    let retry_delta = retry.ledger_delta();
    assert!(
        retry_delta.is_empty(),
        "nothing new confirmed above the installed boundary"
    );
    let records_before = {
        let mut medium = LocalFileMedium::open(dir.store()).unwrap();
        medium.validate().unwrap().records
    };
    let reused = crate::residency::author_confirmed_ledger(
        retry.medium_mut(),
        &retry_delta,
        cold_after.as_ref(),
        (founding.0, founding.1, founding.2.as_str()),
    )
    .unwrap()
    .expect("the same cut reuses the installed publication");
    assert_eq!(reused.revision, first.revision);
    assert_eq!(reused.directory_hash, first.directory_hash);
    assert_eq!(reused.directory.cumulative, first.directory.cumulative);
    // WRITE-ONCE: no second record was appended by the retry.
    let records_after = {
        let mut medium = LocalFileMedium::open(dir.store()).unwrap();
        medium.validate().unwrap().records
    };
    assert_eq!(
        records_before, records_after,
        "the retry appended nothing — the installed publication IS the result"
    );
}

/// (Idempotence law 2b) THE IN-PROCESS RETRY AFTER THE APPEND — the
/// shadow review's Phase B.2 finding, pinned at the unit level: a
/// rotation failing AFTER the ledger append (the ownership-record
/// fault, a manifest I/O error, an Unknown outcome that installed)
/// and retried by the SAME session — no recovery, no reopen, the
/// cold-boundary state still the pre-authorship one, the delta
/// unchanged — finds the head advanced to its OWN first ledger
/// record. The retried authorship must REUSE that head publication
/// (the head-adjacency rule: the head record names the recomputed
/// directory's identity — the same cut), never append a second
/// chained record naming the same directory.
#[test]
fn an_in_process_retry_after_the_append_reuses_the_head_publication() {
    let dir = Scratch::new("in-process-retry");
    let mut pipeline = local_pipeline(&dir);
    commit_batch(&mut pipeline, 1, 20);
    commit_batch(&mut pipeline, 2, 20);
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let founding = pipeline
        .founding_snapshot()
        .expect("the campaign is founded");
    // The first (failed-after-the-append) authorship: the ledger IS
    // appended; the session's cold state stays pre-authorship (the
    // in-process pipeline never re-walked).
    let cold = pipeline.cold_ledger().cloned();
    assert!(cold.is_none());
    let delta = pipeline.ledger_delta();
    assert!(!delta.is_empty());
    let first = crate::residency::author_confirmed_ledger(
        pipeline.medium_mut(),
        &delta,
        cold.as_ref(),
        (founding.0, founding.1, founding.2.as_str()),
    )
    .unwrap()
    .expect("the first authorship publishes");
    let records_after_first = {
        let mut medium = LocalFileMedium::open(dir.store()).unwrap();
        medium.validate().unwrap().records
    };
    // THE IN-PROCESS RETRY: the SAME pipeline (the same stale cold
    // state, the same delta — exactly what a post-failure retry
    // observes), the head now the first ledger record.
    let retried = crate::residency::author_confirmed_ledger(
        pipeline.medium_mut(),
        &delta,
        cold.as_ref(),
        (founding.0, founding.1, founding.2.as_str()),
    )
    .unwrap()
    .expect("the in-process retry reuses the head publication");
    assert_eq!(
        retried.revision, first.revision,
        "the head-adjacency reuse returns the first publication's revision"
    );
    assert_eq!(retried.directory_hash, first.directory_hash);
    assert_eq!(retried.directory.cumulative, first.directory.cumulative);
    let records_after_retry = {
        let mut medium = LocalFileMedium::open(dir.store()).unwrap();
        medium.validate().unwrap().records
    };
    assert_eq!(
        records_after_first, records_after_retry,
        "the in-process retry appended nothing (no double publication)"
    );
    // The head IS the reused revision (the first publication stands
    // at the head, named by nothing newer).
    let head = pipeline.medium_mut().head().unwrap().unwrap();
    assert_eq!(head, first.revision);
}

/// (Idempotence law 3) THE EMPTY DELTA OVER AN UNBOUNDED STORE
/// PUBLISHES NOTHING: a rotation with no confirmed history authors
/// no ledger — the store keeps the no-ledger compatibility shape
/// (every pre-eviction save's form; the full walk, the complete
/// map, the probe fallback), and a rotation over a store whose
/// confirmed map is empty evicts nothing and publishes nothing.
#[test]
fn an_empty_delta_on_an_unbounded_store_publishes_nothing() {
    let dir = Scratch::new("empty-delta");
    let mut pipeline = local_pipeline(&dir);
    // No commit_batch: nothing is ever confirmed. One live unsettled
    // transaction exists (the rotation's retained set).
    stage_live_unsettled(&mut pipeline, 1);
    let founding = pipeline
        .founding_snapshot()
        .expect("the campaign is founded");
    let cold = pipeline.cold_ledger().cloned();
    assert!(cold.is_none());
    let delta = pipeline.ledger_delta();
    assert!(delta.is_empty());
    let authored = crate::residency::author_confirmed_ledger(
        pipeline.medium_mut(),
        &delta,
        cold.as_ref(),
        (founding.0, founding.1, founding.2.as_str()),
    )
    .unwrap();
    assert!(
        authored.is_none(),
        "an empty delta over an unbounded store publishes nothing (the \
         no-ledger compatibility shape)"
    );
    // The full rotation over the same store: the mechanism (the
    // journal re-anchor and the flip) proceeds, no ledger exists
    // afterward, and the cold regime stays off.
    let rotation = rotate_with_ledger(&mut pipeline, &dir);
    assert!(
        rotation.confirmed_ledger.is_none(),
        "the rotation report carries no publication"
    );
    let stats = pipeline.retention_stats();
    assert!(!stats.cold_boundary, "the store keeps the no-ledger shape");
    assert_eq!(stats.cold_ledger_cumulative, 0);
}

/// (Stage-2 law 7) THE MEASUREMENT ROW (pod-observational, printed
/// never pinned): the residency at FIXED live obligations over
/// growing histories UNDER THE ROTATION CADENCE — the
/// active-working-set proportionality. The pre-mechanism rows (the
/// CA-17 census) grow linearly in the lifetime count; these rows
/// track the WORKING SET: at a FIXED per-generation cadence the
/// peak resident set is IDENTICAL across a 10x history step (flat),
/// and at a scaled cadence it tracks the per-generation population
/// (the rotation-cadence threshold — the documented knob), never
/// the lifetime count. The one history-scaled term is the
/// fixed-budget sketch (~1.25 B/identity).
#[test]
fn residency_tracks_the_working_set_under_rotation_not_the_history() {
    // (history, per-generation population): the first two share the
    // FIXED cadence (the flatness pair); the third scales the
    // generation to keep the rotation count — and the reopen cost —
    // bounded (the proportionality witness).
    let shapes = [(1_000u64, 1_000u64), (10_000, 1_000), (100_000, 25_000)];
    let mut rows: Vec<(u64, u64, u64, u64)> = Vec::new();
    for &(history, per_generation) in &shapes {
        let dir = Scratch::new(format!("working-set-{history}").as_str());
        let mut pipeline = local_pipeline(&dir);
        const PER_BATCH: u64 = 250;
        let batches = history / PER_BATCH;
        let rotation_every = per_generation / PER_BATCH;
        let mut peak_resident = 0u64;
        for episode in 1..=batches {
            commit_batch(&mut pipeline, episode, PER_BATCH);
            if episode % rotation_every == 0 {
                assert_eq!(
                    pipeline.commit_canonical().unwrap(),
                    CommitOutcome::NothingPending
                );
                // The pre-rotation reading: the generation's full
                // above-boundary collection is resident — the peak
                // the cadence's working set demands.
                peak_resident =
                    peak_resident.max(pipeline.retention_stats().confirmed_residency_bytes);
                rotate_with_ledger(&mut pipeline, &dir);
                // The production swap shape: the pipeline reopens
                // over the pointer-resolved ACTIVE journal (the
                // crossing's own post-flip reopen; the keys reseeded,
                // the walk bounded at the new boundary).
                drop(pipeline);
                pipeline =
                    local_pipeline_at(&active_journal_path(&dir.journal()).unwrap(), &dir.store());
            }
        }
        assert_eq!(
            pipeline.commit_canonical().unwrap(),
            CommitOutcome::NothingPending
        );
        peak_resident = peak_resident.max(pipeline.retention_stats().confirmed_residency_bytes);
        // The fixed live obligation: eight staged, journaled,
        // never-confirmed envelopes held at every scale.
        for live in 0..8u64 {
            pipeline.stage(bulk_envelope(10_000 + live, 1)).unwrap();
        }
        let (position, classification, dependencies, frontier, plan) = bulk_boundary(10_000);
        pipeline
            .capture(position, classification, dependencies, frontier, plan)
            .unwrap();
        let stats = pipeline.retention_stats();
        assert_eq!(stats.cold_ledger_cumulative, history);
        rows.push((
            history,
            per_generation,
            peak_resident,
            stats.unsettled_transactions,
        ));
        println!(
            "p5 residency row: history {history} confirmed identities, {per_generation} \
             identities/generation, 8 live unsettled — peak resident confirmed {} B (~{} \
             B/identity of the WORKING SET), post-rotation resident {} B, sketch {} B \
             (~{:.3} B/identity of history), cold lookups {} (misses {}), restaged {}",
            peak_resident,
            peak_resident / per_generation,
            stats.confirmed_residency_bytes,
            stats.cold_bloom_bits / 8,
            stats.cold_bloom_bits as f64 / 8.0 / history as f64,
            stats.cold_lookups,
            stats.cold_misses,
            stats.restaged_total,
        );
        // THE FIXED LIVE OBLIGATION: the unsettled window is
        // IDENTICAL at every scale.
        assert_eq!(stats.unsettled_transactions, 1, "the live window is fixed");
    }
    // THE FLATNESS PAIR: at the FIXED cadence (1,000 identities per
    // generation), the 10x history step leaves the peak resident set
    // within the estimate's documented variance — the lifetime count
    // contributes NOTHING.
    let ratio = rows[1].2 as f64 / rows[0].2 as f64;
    assert!(
        ratio > 0.5 && ratio < 2.0,
        "the peak residency at fixed cadence is flat across 10x history: {ratio:.2}"
    );
    // THE PROPORTIONALITY: at every scale the peak resident set
    // tracks the per-generation population (the working set) within
    // the per-identity estimate band — never the history.
    for &(history, per_generation, peak, _) in &rows {
        let per_identity = peak / per_generation.max(1);
        assert!(
            (140..=340).contains(&per_identity),
            "history {history}: the peak residency tracks the working set \
             ({per_identity} B/identity of the {per_generation}-identity generation)"
        );
        // The lifetime count contributes nothing: the peak is the
        // generation's population alone (the band above), and at the
        // fixed cadence the 10x step moved it not at all (the
        // flatness pair).
        let _ = history;
    }
}
