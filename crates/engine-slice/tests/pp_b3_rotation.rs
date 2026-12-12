//! PP-B3 — the durable T1 journal rotation over the REAL crossing
//! machinery (commit 3's acceptance surface): the §4.4 survival
//! classification against the CHAIN-VERIFIED anchor (the newest
//! session snapshot's lane-summary boundary, never the caller's
//! unpublished state) and the chain-derived confirmed set — a
//! transaction retires only when canceled or when every identity is
//! confirmed AND materialized-and-subsumed below the boundary;
//! everything outstanding survives. The mechanism's footprint: the
//! survivors re-anchored in a fresh journal (the identities
//! content-derived, so dedup and replay semantics hold), the legacy
//! journal byte-untouched, the atomic pointer flip, the crossing's
//! pipeline swapped to the new journal, and the recovery following
//! the pointer from the LEGACY path — the outstanding plan replaying
//! through the rotated active journal. And the backup accounting:
//! the capture locks and copies THE ACTIVE journal, never the stale
//! legacy.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

use engine_core::{LodLevel, PresenceSample, SaveError, Spine};
use engine_persist::{
    AwardCheckpoint, CancellationReason, CanonicalMedium, ClassifiedSpan, ConsequenceEnvelope,
    ConsequenceId, CounterValues, Coverage, DurabilityClass, FrontierEntry, GENERATIONS_IO_FAULT,
    JournalError, LocalFileMedium, MediumError, OccurrenceSpan, POINTER_DIR_SYNC_FAULT,
    PipelineError, PointerDurability, SignalLane, SourceBaseline, SourcePosition, T1Journal,
    TransactionId, TransactionInput, active_journal_path, read_journal_generations,
};
#[cfg(feature = "sqlite")]
use engine_slice::backup::{backup_campaign, verify_backup};
use engine_slice::crossing::{
    ROTATION_REBIND_PROBE_FAULT, ROTATION_SWAP_FAULT, SessionCrossing, TransitionError,
};
use engine_slice::npc::{NpcConfig, NpcWorld, REGION_COUNT, install_initial_schedules};
use engine_slice::region::{RegionConfig, RegionDirector};
#[cfg(feature = "sqlite")]
use engine_slice::store::StoreLocation;

mod common;

// ------------------------------------------------------------- fixtures

/// A temporary campaign directory (the established suite pattern):
/// a unique child of the system temp dir, removed on drop.
struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = common::temp_root(&format!("s7-pp-b3-rotation-{name}"));
        TestDir(path)
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }

    fn journal(&self) -> PathBuf {
        self.0.join("journal.t1")
    }

    #[cfg(feature = "sqlite")]
    fn db(&self) -> PathBuf {
        self.0.join("campaign.db")
    }

    #[cfg(feature = "sqlite")]
    fn output(&self) -> PathBuf {
        self.0.join("backup")
    }

    /// The campaign root's active-path pointer (the single
    /// authoritative location — the review corrective F1).
    fn active_pointer(&self) -> PathBuf {
        let journal = self.journal();
        let name = journal.file_name().unwrap().to_str().unwrap();
        journal.with_file_name(format!("{name}.active"))
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn near_region_4() -> PresenceSample {
    PresenceSample {
        position: (-100.0, 0.0),
        velocity: (0.0, 0.0),
    }
}

fn far_from_region_4() -> PresenceSample {
    PresenceSample {
        position: (100.0, 0.0),
        velocity: (0.0, 0.0),
    }
}

/// The real pair (the B2 fixture): 150 ticks under the near presence
/// — region 4 live, five far regions dormant since tick 0.
fn scenario_pair(ticks: u64, presence: &PresenceSample) -> (Spine<NpcWorld>, RegionDirector) {
    let config = NpcConfig {
        region_lods_enabled: true,
        ..NpcConfig::default()
    };
    let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
    install_initial_schedules(&mut spine, &config);
    let mut director = RegionDirector::new(RegionConfig::default()).unwrap();
    for _ in 0..ticks {
        director.apply(&mut spine, std::slice::from_ref(presence));
        spine.run_tick();
    }
    (spine, director)
}

/// The durable boundary (the B2 fixture), COLLECTING the journaled
/// transaction identities — the rotation's classification evidence.
fn durable_boundary_receipts(
    crossing: &mut SessionCrossing,
    spine: &mut Spine<NpcWorld>,
    director: &mut RegionDirector,
    presence: &PresenceSample,
    journaled: &mut Vec<TransactionId>,
) {
    let now = spine.clock();
    for region in 0..REGION_COUNT {
        let current = director.levels()[region];
        let next = director.target_level(region, std::slice::from_ref(presence));
        if next == current {
            continue;
        }
        if next == LodLevel::Dormant {
            if let Some(receipt) = crossing
                .deactivate(spine, director, region, now)
                .expect("the deactivation commits")
            {
                journaled.push(receipt.journal.id);
            }
        } else if current == LodLevel::Dormant {
            crossing
                .activate(spine, director, region, next, now)
                .expect("the activation installs");
        } else {
            director.transition_region(spine, region, next, now);
        }
    }
}

fn run_ticks_near(
    spine: &mut Spine<NpcWorld>,
    director: &mut RegionDirector,
    presence: &PresenceSample,
    ticks: u64,
) {
    for _ in 0..ticks {
        director.apply(spine, std::slice::from_ref(presence));
        spine.run_tick();
    }
}

/// One foreign pre-seeded transaction (a far-region identity, an
/// empty plan — the recovery's plan-less claim class), canceled
/// before the crossing opens: the classifier's inert branch.
fn foreign_input() -> TransactionInput {
    let identity = ConsequenceId::new(5, 99, 1);
    let envelope = ConsequenceEnvelope::capture(
        identity,
        vec![ClassifiedSpan {
            span: OccurrenceSpan::new(0, 2).unwrap(),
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
            tick: 400,
        },
    )
    .unwrap();
    TransactionInput {
        envelopes: vec![envelope],
        position: SourcePosition {
            head: None,
            tick: 400,
        },
        classification: DurabilityClass::DurableEligible,
        dependencies: Vec::new(),
        frontier: vec![FrontierEntry {
            region: 5,
            episode: 99,
        }],
        plan: Vec::new(),
    }
}

/// (nov29audit PERSIST-01) One corrupt-region pre-seeded
/// transaction — the defect's exact shape: a decodable envelope
/// identity whose region is out of layout (`>= REGION_COUNT`), the
/// raw u32 the journal decode carries to the rotation's
/// `boundary[region]` index. The plan is empty (the foreign-claim
/// class) and the frontier stays in-layout, so the corruption is
/// EXACTLY the envelope identity. The construction is fallible: at
/// the tip the envelope surface itself refuses the out-of-layout
/// region (the class-once `validate` gate); at the defect base the
/// identity encodes and becomes durable.
fn out_of_layout_region_input(region: u32) -> Result<TransactionInput, SaveError> {
    let identity = ConsequenceId::new(region, 1, 1);
    let envelope = ConsequenceEnvelope::capture(
        identity,
        vec![ClassifiedSpan {
            span: OccurrenceSpan::new(0, 2).unwrap(),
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
            tick: 400,
        },
    )?;
    Ok(TransactionInput {
        envelopes: vec![envelope],
        position: SourcePosition {
            head: None,
            tick: 400,
        },
        classification: DurabilityClass::DurableEligible,
        dependencies: Vec::new(),
        frontier: vec![FrontierEntry {
            region: 4,
            episode: 1,
        }],
        plan: Vec::new(),
    })
}

// ------------------------------------------------------------- the matrix

#[test]
fn the_rotation_retires_the_subsumed_and_preserves_the_outstanding() {
    // THE full lifecycle: a foreign canceled transaction (retired —
    // inert by construction), a confirmed-materialized-subsumed
    // transaction (retired — every identity confirmed on the chain
    // AND below the checkpoint's verified lane boundary), and an
    // outstanding unconfirmed transaction (retained). The rotation
    // re-anchors the survivor into a fresh journal, leaves the
    // legacy byte-identical, flips the pointer, swaps the crossing's
    // pipeline (new appends land in the new journal), and the
    // recovery — handed the LEGACY path — follows the pointer and
    // replays the outstanding plan.
    let dir = TestDir::new("lifecycle");
    let near = near_region_4();
    let far = far_from_region_4();
    // The pre-seeded journal: the foreign transaction + its
    // cancellation.
    let legacy = dir.journal();
    let foreign_id = {
        let mut journal = T1Journal::open(&legacy).unwrap();
        let receipt = journal.append_transaction(&mut foreign_input()).unwrap();
        journal
            .append_cancellation(
                receipt.id,
                CancellationReason::ApplicationPolicy,
                b"superseded",
            )
            .unwrap();
        receipt.id
    };
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&legacy).unwrap();
    let mut crossing = SessionCrossing::open(&dir.store(), journal, "rotation-campaign").unwrap();
    // S1 — the pre-checkpoint publication (the checkpoint's range).
    crossing.publish_snapshot(&spine, &director).unwrap();
    // T1 — the first far boundary: region 4's captures journaled,
    // unconfirmed.
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t1 = journaled
        .last()
        .copied()
        .expect("the first far boundary journals");
    // Confirm + materialize: C1 confirms the captures; the near
    // boundary reactivates region 4 — the captures apply; the near
    // run accrues the post-reactivation crossing work.
    let engine_persist::CommitOutcome::Confirmed(_) = crossing.commit_canonical().unwrap() else {
        panic!("the captures confirm")
    };
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    // THE ANCHOR: the checkpoint — the compaction summarizes the
    // applied-and-confirmed identities below the lane boundary, and
    // SK+MK publish the verified anchor on the chain.
    crossing
        .publish_checkpoint(&mut spine, &mut director, 10)
        .expect("the checkpoint publishes the anchor");
    // THE COVERING PUBLICATION (the frontier guard's discipline, the
    // C protocol's manual form): the outstanding plans' obligations
    // are allocated by the boundary accruals — beyond the anchor
    // SK's allocation frontier. The covering snapshot (a few ticks
    // past the anchor to differentiate the content hash, then the
    // publication) puts T2's identities within the recovered
    // frontier; T3 gets its own covering publication below.
    run_ticks_near(&mut spine, &mut director, &near, 5);
    crossing.publish_snapshot(&spine, &director).unwrap();
    // T2 — the second far boundary: a NEW outstanding unconfirmed
    // transaction over the post-reactivation accrual.
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t2 = journaled
        .last()
        .copied()
        .expect("the second far boundary journals");
    assert_ne!(t1, t2);
    let legacy_bytes = std::fs::read(&legacy).unwrap();

    // THE ROTATION.
    let rotation = crossing.rotate_journal().expect("the rotation completes");

    // THE classification: the subsumed retires, the canceled retires,
    // the outstanding survives.
    assert_eq!(
        rotation.retained,
        vec![t2],
        "the outstanding transaction survives"
    );
    assert_eq!(
        rotation.retired.len(),
        2,
        "the subsumed and the canceled retire: {:?}",
        rotation.retired
    );
    assert!(
        rotation.retired.contains(&t1),
        "the subsumed transaction retires"
    );
    assert!(
        rotation.retired.contains(&foreign_id),
        "the canceled transaction retires"
    );
    // THE mechanism's footprint: the new journal carries exactly the
    // survivor; the legacy is byte-identical; the pointer flipped.
    let scan = T1Journal::scan_file(&rotation.new_path).unwrap();
    assert_eq!(scan.committed.len(), 1);
    assert_eq!(scan.committed[0].id, t2);
    assert!(scan.cancellations.is_empty());
    assert_eq!(
        std::fs::read(&legacy).unwrap(),
        legacy_bytes,
        "the legacy journal is untouched"
    );
    assert_eq!(active_journal_path(&legacy).unwrap(), rotation.new_path);
    // THE SWAP: post-rotation appends land in the NEW journal only.
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    // T3's covering publication (same discipline): the post-rotation
    // accrual's identities below the recovered frontier.
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t3 = journaled
        .last()
        .copied()
        .expect("the third far boundary journals");
    let scan = T1Journal::scan_file(&rotation.new_path).unwrap();
    assert_eq!(
        scan.committed.len(),
        2,
        "the new appends land in the new journal"
    );
    assert_eq!(scan.committed[1].id, t3);
    let legacy_scan = T1Journal::scan_file(&legacy).unwrap();
    assert_eq!(
        legacy_scan.committed.len(),
        3,
        "the legacy journal stands at its pre-rotation state"
    );
    drop(crossing);

    // THE RECOVERY follows the pointer: handed the LEGACY path, the
    // recovery resolves the active journal and replays the
    // outstanding plans (T2 and T3 — region 4's deactivations).
    let (recovered_spine, recovered_director, recovered_crossing) =
        SessionCrossing::recover(&dir.store(), &legacy, "rotation-campaign")
            .expect("the recovery follows the pointer");
    assert_eq!(
        recovered_director.levels()[4],
        LodLevel::Dormant,
        "the outstanding plan replayed through the rotated journal"
    );
    assert_eq!(
        recovered_crossing.pipeline_journal_path(),
        rotation.new_path,
        "the recovered crossing holds the ACTIVE journal"
    );
    drop(recovered_crossing);
    let _ = recovered_spine;
}

#[test]
#[cfg(feature = "sqlite")]
fn the_backup_captures_the_active_journal_after_a_rotation() {
    // THE backup accounting (the GO's requirement): after a
    // rotation, the capture locks and copies THE ACTIVE journal —
    // the pointer's target — never the stale legacy; the manifest's
    // source-journal provenance names it; the set verifies and
    // restores (the scratch recovery reads the captured journal at
    // the legacy path with no pointer — the pre-rotation
    // compatibility).
    let dir = TestDir::new("backup");
    let near = near_region_4();
    let far = far_from_region_4();
    let db = dir.db();
    let legacy = dir.journal();
    // The pre-seeded canceled foreign transaction: the rotation must
    // drop it, so the ACTIVE journal's bytes genuinely differ from
    // the legacy (with nothing retired the re-anchored survivor set
    // is byte-identical — the deterministic header, chain root, and
    // sequences; the backup test needs the difference to be
    // observable).
    let _foreign_id = {
        let mut journal = T1Journal::open(&legacy).unwrap();
        let receipt = journal.append_transaction(&mut foreign_input()).unwrap();
        journal
            .append_cancellation(
                receipt.id,
                CancellationReason::ApplicationPolicy,
                b"superseded",
            )
            .unwrap();
        receipt.id
    };
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&legacy).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(db.clone()),
        journal,
        "rotation-backup",
    )
    .unwrap();
    // The anchor (any published snapshot) + one outstanding
    // unconfirmed transaction.
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t1 = journaled
        .last()
        .copied()
        .expect("the far boundary journals");
    let rotation = crossing.rotate_journal().expect("the rotation completes");
    assert_eq!(
        rotation.retained,
        vec![t1],
        "nothing is subsumed without a lane boundary — the unconfirmed transaction survives"
    );
    drop(crossing);

    // THE BACKUP: the capture resolves the pointer and binds the
    // ACTIVE journal.
    let out = dir.output();
    backup_campaign(&db, &legacy, &out).expect("the backup captures the rotated campaign");
    let captured = std::fs::read(out.join("journal.t1")).unwrap();
    let active_bytes = std::fs::read(&rotation.new_path).unwrap();
    assert_eq!(
        captured, active_bytes,
        "the captured journal is the ACTIVE one"
    );
    assert_ne!(
        captured,
        std::fs::read(&legacy).unwrap(),
        "never the stale legacy"
    );
    verify_backup(&out).expect("the set verifies and restores");
}

// ---------------------------------------- the review corrective (F1)

#[test]
#[cfg(feature = "sqlite")]
fn three_successive_rotations_keep_one_authoritative_active_path() {
    // THE REPEATED ROTATION (the review corrective F1): every
    // rotation publishes its pointer at THE CAMPAIGN ROOT — never
    // beside the rotated file — so no matter how many generations
    // rotate there is exactly ONE authoritative active-path
    // location, and the recovery (handed the root) resolves the
    // newest journal. Three rotations with pending work between
    // them — the outstanding survivors accumulate, every rotation
    // re-anchors them whole; the prior generations are retained
    // (rotation never deletes; the reclamation's audited retirement
    // owns that); then the process restart: the recovery follows
    // the root pointer to the THIRD generation, replays the
    // outstanding plans, accepts additional journal appends, and
    // the backup captures the third generation's bytes.
    let dir = TestDir::new("three-rotations");
    let near = near_region_4();
    let far = far_from_region_4();
    let db = dir.db();
    let legacy = dir.journal();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&legacy).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(db.clone()),
        journal,
        "three-rotations",
    )
    .unwrap();
    // THE ANCHOR + the first outstanding transaction.
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t1 = journaled
        .last()
        .copied()
        .expect("the far boundary journals");
    // THE COVERING PUBLICATION (the frontier guard's discipline):
    // this fixture's far boundaries allocate their plans' obligations
    // DURING the boundary's own accrual — beyond any pre-boundary
    // snapshot — so the covering publication lands AFTER the
    // boundary (the plan's installed state inside it; the recovery
    // carries the outstanding plans' effects through the snapshot
    // instead of replaying them — the pointer-resolution property
    // under test is unchanged).
    crossing.publish_snapshot(&spine, &director).unwrap();

    // ROTATION 1: the pointer lands at the ROOT.
    let rotation1 = crossing.rotate_journal().expect("the first rotation");
    assert_eq!(rotation1.retained, vec![t1]);
    assert_eq!(
        active_journal_path(&legacy).unwrap(),
        rotation1.new_path,
        "the pointer lands at the campaign root"
    );

    // PENDING WORK between the rotations: the reactivation, the
    // accrual, and a NEW far boundary — journaled into the first
    // generation (the active journal).
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t2 = journaled
        .last()
        .copied()
        .expect("the second boundary journals");
    assert_ne!(t1, t2);
    // T2's covering publication (the same discipline).
    crossing.publish_snapshot(&spine, &director).unwrap();

    // ROTATION 2: the pointer RE-LANDS at the root (never beside
    // the rotated first generation); the outstanding survivors
    // accumulate — both re-anchor whole.
    let rotation2 = crossing.rotate_journal().expect("the second rotation");
    assert_eq!(rotation2.retained.len(), 2, "t1 and t2 both survive");
    assert!(rotation2.retained.contains(&t1));
    assert!(rotation2.retained.contains(&t2));
    assert_eq!(
        active_journal_path(&legacy).unwrap(),
        rotation2.new_path,
        "the root pointer names the second generation"
    );
    assert_ne!(rotation2.new_path, rotation1.new_path);

    // More pending work + ROTATION 3.
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t3 = journaled
        .last()
        .copied()
        .expect("the third boundary journals");
    // T3's covering publication (the same discipline).
    crossing.publish_snapshot(&spine, &director).unwrap();
    let rotation3 = crossing.rotate_journal().expect("the third rotation");
    assert_eq!(rotation3.retained.len(), 3, "t1, t2, and t3 all survive");
    assert!(rotation3.retained.contains(&t3));
    assert_eq!(
        active_journal_path(&legacy).unwrap(),
        rotation3.new_path,
        "the root pointer names the third generation"
    );

    // THE PRIOR GENERATIONS retained — the root file and both
    // rotated generations stand.
    assert!(legacy.is_file());
    assert!(rotation1.new_path.is_file());
    assert!(rotation2.new_path.is_file());
    drop(crossing);

    // THE RESTART: handed the ROOT, the recovery resolves the THIRD
    // generation and replays the outstanding plans (region 4's
    // deactivations).
    let (mut recovered_spine, mut recovered_director, mut recovered_crossing) =
        SessionCrossing::recover_at(
            &StoreLocation::Database(db.clone()),
            &legacy,
            "three-rotations",
        )
        .expect("the recovery follows the root pointer through three generations");
    assert_eq!(
        recovered_director.levels()[4],
        LodLevel::Dormant,
        "the outstanding plans replayed through the third generation"
    );
    assert_eq!(
        recovered_crossing.pipeline_journal_path(),
        rotation3.new_path,
        "the recovered crossing holds the THIRD generation"
    );

    // THE POST-RESTART CYCLE: the reactivation installs over the
    // recovered checkpoint; the accrual runs; the far boundary
    // deactivates. NOTE (the covering-publication interim): the
    // recovery above carries the outstanding plans' effects through
    // the covering SNAPSHOT (the D-guard's within-frontier route —
    // the plan-installed state inside it), not through the replay —
    // so the recovered scratch is the snapshot's (zeroed by the
    // install), and the post-restart far boundary is an ORDINARY
    // durable boundary (the accrual re-crosses the threshold, one
    // new transaction journals) — not the replay route's
    // empty-scratch shape (whose envelope reconstruction re-seeds
    // the scratch and suppresses re-journaling). Both are
    // legitimate recoveries; the pointer-resolution and re-anchoring
    // properties under test are identical.
    let mut post_restart = Vec::new();
    durable_boundary_receipts(
        &mut recovered_crossing,
        &mut recovered_spine,
        &mut recovered_director,
        &near,
        &mut post_restart,
    );
    assert_eq!(
        recovered_director.levels()[4],
        LodLevel::Full,
        "the reactivation installs over the recovered checkpoint"
    );
    run_ticks_near(&mut recovered_spine, &mut recovered_director, &near, 100);
    // The post-restart boundary's covering publication (the same
    // discipline — the backup's verification below recovers over the
    // captured set).
    recovered_crossing
        .publish_snapshot(&recovered_spine, &recovered_director)
        .unwrap();
    durable_boundary_receipts(
        &mut recovered_crossing,
        &mut recovered_spine,
        &mut recovered_director,
        &far,
        &mut post_restart,
    );
    assert_eq!(
        recovered_director.levels()[4],
        LodLevel::Dormant,
        "the post-restart far boundary re-derives against the snapshot"
    );
    assert_eq!(
        post_restart.len(),
        1,
        "the snapshot-route recovery's post-restart far boundary is an \
         ordinary durable boundary (the replay route's empty-scratch \
         shape is the replay-specific scratch seeding)"
    );

    // THE POST-RESTART JOURNAL EVOLUTION: the fourth rotation through
    // the RECOVERED crossing — the outstanding survivors re-anchor
    // into a fresh journal (real journal content written by the
    // restarted session) and the pointer RE-LANDS at the campaign
    // root: the journal family advances, still ONE authoritative
    // location.
    let rotation4 = recovered_crossing
        .rotate_journal()
        .expect("the post-restart rotation completes");
    assert_eq!(
        rotation4.retained.len(),
        4,
        "the outstanding survivors plus the post-restart boundary re-anchor through the restarted session"
    );
    assert!(rotation4.retained.contains(&t1));
    assert_eq!(
        active_journal_path(&legacy).unwrap(),
        rotation4.new_path,
        "the root pointer names the fourth generation"
    );
    assert_ne!(rotation4.new_path, rotation3.new_path);
    let scan = T1Journal::scan_file(&rotation4.new_path).unwrap();
    assert_eq!(
        scan.committed.len(),
        4,
        "the re-anchored survivors plus the post-restart boundary land in the fourth generation"
    );
    drop(recovered_crossing);
    drop(recovered_spine);
    drop(recovered_director);

    // THE BACKUP captures the ACTIVE (fourth) generation's bytes.
    let out = dir.output();
    backup_campaign(&db, &legacy, &out).expect("the backup captures the rotated campaign");
    let captured = std::fs::read(out.join("journal.t1")).unwrap();
    assert_eq!(
        captured,
        std::fs::read(&rotation4.new_path).unwrap(),
        "the captured journal is the fourth generation — the newest active path"
    );
    verify_backup(&out).expect("the set verifies and restores");
}

#[test]
fn an_interrupted_later_flip_selects_the_previous_authoritative_journal() {
    // THE INTERRUPTED LATER FLIP (the review corrective F1's crash
    // window): a death between the second rotation's journal
    // publication and its pointer flip leaves the durable state
    // pointing at the FIRST generation — the pre-flip state. The
    // recovery, handed the ROOT, resolves the first generation: a
    // SUPERSET of the second's survivors (rotation re-anchors
    // survivors, never removes them from the prior generation), so
    // the outstanding plans replay correctly and the second
    // generation's file is inert — orphaned, nothing resolves it. A
    // subsequent rotation re-points the root: one authoritative
    // location, always.
    let dir = TestDir::new("interrupted-flip");
    let near = near_region_4();
    let far = far_from_region_4();
    let legacy = dir.journal();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&legacy).unwrap();
    let mut crossing = SessionCrossing::open(&dir.store(), journal, "interrupted-flip").unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t1 = journaled
        .last()
        .copied()
        .expect("the far boundary journals");
    // THE COVERING PUBLICATION (the frontier guard's discipline):
    // the boundary's own accrual allocates the plan's obligations
    // beyond the anchor — the post-boundary snapshot carries the
    // plan's installed state (the recovery route the D interim
    // mandates for this fixture shape).
    crossing.publish_snapshot(&spine, &director).unwrap();
    // ROTATION 1.
    let rotation1 = crossing.rotate_journal().expect("the first rotation");
    assert_eq!(rotation1.retained, vec![t1]);
    assert_eq!(active_journal_path(&legacy).unwrap(), rotation1.new_path);
    // PENDING WORK into the first generation.
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let t2 = journaled
        .last()
        .copied()
        .expect("the second boundary journals");
    // T2's covering publication (the same discipline).
    crossing.publish_snapshot(&spine, &director).unwrap();
    // ROTATION 2 — completed in-process (its journal file stands on
    // disk, its survivors re-anchored).
    let rotation2 = crossing.rotate_journal().expect("the second rotation");
    assert_eq!(
        rotation2.retained.len(),
        2,
        "both outstanding plans re-anchor into the second generation"
    );
    assert!(rotation2.retained.contains(&t2));
    assert_eq!(
        active_journal_path(&legacy).unwrap(),
        rotation2.new_path,
        "the completed second rotation points the root at its journal"
    );
    // THE INTERRUPTED FLIP: the durable pre-flip state — the root
    // pointer still names the FIRST generation (the crash window
    // between the second journal's publication and its flip,
    // reconstructed by hand).
    let first_name = rotation1.new_path.file_name().unwrap().to_str().unwrap();
    std::fs::write(dir.active_pointer(), first_name).unwrap();
    assert_eq!(
        active_journal_path(&legacy).unwrap(),
        rotation1.new_path,
        "the hand-rewritten pointer reconstructs the pre-flip durable state"
    );
    drop(crossing);

    // THE RECOVERY resolves the FIRST generation — the superset: the
    // outstanding plans replay, and the second generation's file is
    // inert.
    let (recovered_spine, recovered_director, mut recovered_crossing) =
        SessionCrossing::recover(&dir.store(), &legacy, "interrupted-flip")
            .expect("the recovery resolves the previous authoritative journal");
    assert_eq!(
        recovered_director.levels()[4],
        LodLevel::Dormant,
        "the outstanding plans replay from the first generation"
    );
    assert_eq!(
        recovered_crossing.pipeline_journal_path(),
        rotation1.new_path,
        "the previous authoritative journal is selected"
    );
    assert!(
        rotation2.new_path.is_file(),
        "the orphaned second generation stands (inert)"
    );
    drop(recovered_spine);
    drop(recovered_director);

    // A SUBSEQUENT ROTATION re-points the root — the single
    // authoritative location continues.
    let rotation3 = recovered_crossing
        .rotate_journal()
        .expect("the post-recovery rotation completes");
    assert_eq!(
        active_journal_path(&legacy).unwrap(),
        rotation3.new_path,
        "the root pointer re-lands at the campaign root"
    );
    assert_ne!(rotation3.new_path, rotation2.new_path);
}

// ------------------------------------- the review corrective R4's windows

/// The child-process plumbing (the R4 fault-injection regressions):
/// the fault statics are process-global and the harness runs this
/// file's tests in parallel, so every fault-armed scenario runs in
/// its OWN spawned process — the parent verifies the durable
/// outcomes firsthand.
const ROTATION_CHILD_STORE_ENV: &str = "S7_PP_B3_ROTATION_CHILD_STORE";
const ROTATION_CHILD_JOURNAL_ENV: &str = "S7_PP_B3_ROTATION_CHILD_JOURNAL";
/// The rebind child's probe selector (the PERSIST-01 fault
/// injection): 1 = the medium reopen, 2 = the founding-revision
/// discovery, 3 = the installed-binding read.
const ROTATION_CHILD_REBIND_PROBE_ENV: &str = "S7_PP_B3_ROTATION_CHILD_REBIND_PROBE";

/// The R4 child (the pre-flip manifest I/O failure): the campaign,
/// the armed ownership-record fault, the refused rotation, and the
/// post-failure boundary — proving the caller stays operational on
/// the still-authoritative journal.
#[test]
fn pp_b3_rotation_child_manifest_fault() {
    let Ok(store) = std::env::var(ROTATION_CHILD_STORE_ENV) else {
        return;
    };
    let journal_path = std::env::var(ROTATION_CHILD_JOURNAL_ENV).unwrap();
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&journal_path).unwrap();
    let mut crossing =
        SessionCrossing::open(Path::new(&store), journal, "child-manifest-fault").unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    // T1's covering publication (the frontier guard's discipline —
    // see the matching comment below).
    crossing.publish_snapshot(&spine, &director).unwrap();
    // THE INJECTED PRE-FLIP FAILURE: the ownership record's I/O
    // error — with the record maintained BEFORE the flip, the error
    // returns with the authority unchanged.
    GENERATIONS_IO_FAULT.store(true, Ordering::SeqCst);
    let error = crossing
        .rotate_journal()
        .expect_err("the ownership-record I/O failure refuses the rotation");
    assert!(
        matches!(
            error,
            TransitionError::JournalFailed(PipelineError::Journal(JournalError::Io { .. }))
        ),
        "the injected manifest I/O error surfaces: {error:?}"
    );
    // THE AUTHORITY UNCHANGED and the crossing still holds it; a
    // subsequent boundary journals into the still-authoritative
    // journal (never a stale-journal divergence).
    assert_eq!(
        active_journal_path(Path::new(&journal_path)).unwrap(),
        Path::new(&journal_path)
    );
    assert_eq!(crossing.pipeline_journal_path(), Path::new(&journal_path));
    // THE COVERING PUBLICATION before the post-failure far boundary
    // (the frontier guard's discipline; T1's covering publication
    // above already carries its installed state): the accrual's
    // identities below the recovered frontier for the parent's
    // recovery.
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
}

#[test]
fn a_manifest_io_failure_before_the_flip_leaves_the_authority_unchanged() {
    // THE R4 PRE-FLIP FAILURE (the review corrective R4): a real
    // I/O error at the ownership-manifest boundary — injected
    // deterministically in a spawned child (the fault statics are
    // process-global; the harness runs this file's tests in
    // parallel) — returns BEFORE the authoritative pointer changes:
    // the child's post-failure boundary lands in the
    // still-authoritative journal, and the parent verifies the
    // pointer unchanged, the recovery resolving the same journal
    // with the plans replayed exactly once, and a retry rotation
    // succeeding.
    let dir = TestDir::new("manifest-io-failure");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "pp_b3_rotation_child_manifest_fault"])
        .env(ROTATION_CHILD_STORE_ENV, dir.store())
        .env(ROTATION_CHILD_JOURNAL_ENV, dir.journal())
        .status()
        .expect("the child spawns");
    assert_eq!(
        status.code(),
        Some(0),
        "the child's assertion chain passed: the injected manifest I/O failure refused the rotation with the authority unchanged, the crossing still operational on the authoritative journal"
    );
    // THE AUTHORITY UNCHANGED: no pointer — the root IS the active
    // journal — and the child's post-failure T1 evidence landed in
    // it.
    assert_eq!(active_journal_path(&dir.journal()).unwrap(), dir.journal());
    let scan = T1Journal::scan_file(dir.journal()).unwrap();
    assert!(
        scan.committed.len() >= 2,
        "the far boundary plus the post-failure boundary journaled into the still-authoritative journal"
    );
    // THE RECOVERY resolves the same journal; the plans replay
    // exactly once; a retry rotation succeeds.
    let (_spine, recovered_director, mut crossing) =
        SessionCrossing::recover(&dir.store(), &dir.journal(), "child-manifest-fault")
            .expect("the recovery resolves the unchanged authority");
    assert_eq!(
        recovered_director.levels()[4],
        LodLevel::Dormant,
        "the outstanding plans replayed exactly once"
    );
    let rotation = crossing
        .rotate_journal()
        .expect("the retry rotation succeeds once the fault clears");
    assert_eq!(
        active_journal_path(&dir.journal()).unwrap(),
        rotation.new_path
    );
    assert_eq!(
        rotation.pointer_durability,
        PointerDurability::Established,
        "the retry rotation's flip is durably established"
    );
}

/// (P5) The manifest-fault IN-PROCESS-RETRY child: the campaign, the
/// armed ownership-record fault, the refused rotation (the ledger
/// WAS appended — the authorship precedes the ownership record),
/// then — WITHOUT any recovery or reopen, the SAME crossing — the
/// disarmed retry. The retry must REUSE the head publication (the
/// head-adjacency rule): exactly ONE ledger record across both
/// attempts, the head unchanged by the retry. (The fault static is
/// process-local; the arming lives in the spawned child exactly as
/// the manifest-fault child above — never racing the parallel
/// battery.)
#[test]
fn pp_b3_rotation_child_manifest_fault_in_process_retry() {
    let Ok(store) = std::env::var(ROTATION_CHILD_STORE_ENV) else {
        return;
    };
    let journal_path = std::env::var(ROTATION_CHILD_JOURNAL_ENV).unwrap();
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&journal_path).unwrap();
    let mut crossing =
        SessionCrossing::open(Path::new(&store), journal, "child-manifest-retry").unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    // THE CONFIRMATION CYCLE: the boundary's captures confirm on the
    // chain (the non-empty delta — the rotation's ledger
    // publication must exist for the interrupted-retry window to be
    // under test).
    match crossing.commit_canonical() {
        Ok(engine_persist::CommitOutcome::Confirmed(_)) => {}
        Ok(other) => panic!("the boundary's captures confirm, got {other:?}"),
        Err(error) => panic!("the boundary's captures confirm, got {error:?}"),
    }
    crossing.publish_snapshot(&spine, &director).unwrap();
    let records_before = {
        let mut medium = LocalFileMedium::open(Path::new(&store)).unwrap();
        medium.validate().unwrap().records
    };
    // THE INJECTED PRE-FLIP FAILURE (after the ledger append): the
    // ownership record's I/O error.
    GENERATIONS_IO_FAULT.store(true, Ordering::SeqCst);
    let error = crossing
        .rotate_journal()
        .expect_err("the ownership-record I/O failure refuses the rotation");
    assert!(
        matches!(
            error,
            TransitionError::JournalFailed(PipelineError::Journal(JournalError::Io { .. }))
        ),
        "the injected manifest I/O error surfaces: {error:?}"
    );
    // THE IN-PROCESS RETRY: the SAME crossing, the fault disarmed —
    // no recovery, no reopen. The head-adjacency reuse must return
    // the first publication (never a second chained record).
    GENERATIONS_IO_FAULT.store(false, Ordering::SeqCst);
    let rotation = crossing
        .rotate_journal()
        .expect("the in-process retry completes");
    let publication = rotation
        .confirmed_ledger
        .expect("the retry reports the reused boundary");
    let records_after = {
        let mut medium = LocalFileMedium::open(Path::new(&store)).unwrap();
        medium.validate().unwrap().records
    };
    assert_eq!(
        records_after,
        records_before + 1,
        "exactly ONE ledger record across BOTH attempts (no double publication)"
    );
    let head = {
        let mut medium = LocalFileMedium::open(Path::new(&store)).unwrap();
        medium.head().unwrap().unwrap()
    };
    assert_eq!(
        head, publication.revision,
        "the head IS the reused first publication — the retry appended nothing"
    );
    assert_eq!(
        active_journal_path(Path::new(&journal_path)).unwrap(),
        rotation.new_path,
        "the retry's flip landed"
    );
}

/// (P5) THE MANIFEST-FAULT IN-PROCESS-RETRY CONVERGENCE — the shadow
/// review's Phase B.2 pre-landing finding, closed and pinned at the
/// session level: a rotation failing AFTER the ledger append and
/// retried by the SAME session (the exact window the reverted
/// implementation would have double-published in — the position-tied
/// key recomputes against the moved head and the keyed descent
/// misses) must converge onto the cleanly-rotated twin's exact chain
/// state: the same ledger revision, the same head, byte-identical
/// records, identical object sets.
#[test]
fn a_manifest_fault_in_process_retry_converges_onto_the_clean_twin() {
    let dir = TestDir::new("manifest-retry-convergence");
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "pp_b3_rotation_child_manifest_fault_in_process_retry",
        ])
        .env(ROTATION_CHILD_STORE_ENV, dir.store())
        .env(ROTATION_CHILD_JOURNAL_ENV, dir.journal())
        .status()
        .expect("the child spawns");
    assert_eq!(
        status.code(),
        Some(0),
        "the child's interrupted rotation and in-process retry completed with the reuse asserted"
    );

    // THE TWIN: the same campaign (the same founding and
    // content-derived identities), rotated CLEANLY once — the
    // intended chain state.
    let twin = TestDir::new("manifest-retry-convergence-twin");
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(twin.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open(&twin.store(), journal, "child-manifest-retry").unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    match crossing.commit_canonical() {
        Ok(engine_persist::CommitOutcome::Confirmed(_)) => {}
        Ok(other) => panic!("the twin's captures confirm, got {other:?}"),
        Err(error) => panic!("the twin's captures confirm, got {error:?}"),
    }
    crossing.publish_snapshot(&spine, &director).unwrap();
    let twin_rotation = crossing
        .rotate_journal()
        .expect("the twin's rotation completes");
    let twin_ledger = twin_rotation
        .confirmed_ledger
        .expect("the twin's rotation authored its confirmed ledger");
    drop(crossing);
    drop(spine);
    drop(director);

    // THE CONVERGENCE: identical object sets, the same head,
    // byte-identical head records — the interrupted-and-retried
    // session and the clean twin published the same bytes.
    let objects = |store: &Path| -> std::collections::BTreeSet<String> {
        std::fs::read_dir(store.join("objects"))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(
        objects(&dir.store()),
        objects(&twin.store()),
        "the in-process retry converges on the twin's storage state"
    );
    {
        let mut medium = LocalFileMedium::open(dir.store()).unwrap();
        let mut twin_medium = LocalFileMedium::open(twin.store()).unwrap();
        assert_eq!(
            medium.validate().unwrap().records,
            twin_medium.validate().unwrap().records,
            "the same record count (one ledger revision each)"
        );
        let head = medium.head().unwrap().unwrap();
        let twin_head = twin_medium.head().unwrap().unwrap();
        assert_eq!(head, twin_head);
        assert_eq!(
            medium.read_record(&head).unwrap().canonical_bytes(),
            twin_medium
                .read_record(&twin_head)
                .unwrap()
                .canonical_bytes(),
            "the ledger revision is byte-identical to the twin's"
        );
        assert_eq!(head, twin_ledger.revision);
    }
}

/// The R5 child (the post-flip pointer-durability failure): the
/// campaign, the armed pointer-dir-sync fault, the refused rotation
/// with the crossing FAILING CLOSED, the failing repair and the
/// armed-fault recovery both refusing, and the disarmed repair
/// re-opening the crossing — proving no authoritative T1 write
/// precedes a durably established pointer.
#[test]
fn pp_b3_rotation_child_dir_sync_fault() {
    let Ok(store) = std::env::var(ROTATION_CHILD_STORE_ENV) else {
        return;
    };
    let journal_path = std::env::var(ROTATION_CHILD_JOURNAL_ENV).unwrap();
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&journal_path).unwrap();
    let mut crossing =
        SessionCrossing::open(Path::new(&store), journal, "child-dir-sync-fault").unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    // THE INJECTED POST-FLIP DURABILITY FAILURE: the pointer flip
    // succeeds (the live authority IS the new journal) but the
    // directory sync fails — an UNRESOLVED durability is never a
    // durably completed transition; the rotation refuses and the
    // crossing FAILS CLOSED.
    POINTER_DIR_SYNC_FAULT.store(true, Ordering::SeqCst);
    let detail = match crossing.rotate_journal() {
        Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
        Err(other) => panic!("the unresolved durability refuses the rotation, got {other:?}"),
        Ok(_) => panic!("an unresolved pointer durability is never a completed rotation"),
    };
    assert_eq!(detail, "rotation/pointer-durability");
    // THE LIVE AUTHORITY CHANGED: the pointer names the new journal.
    let active = active_journal_path(Path::new(&journal_path)).unwrap();
    assert_ne!(active, Path::new(&journal_path));
    // THE FAIL-CLOSED STATE: no new authoritative T1 transaction may
    // commit while the pointer durability remains unresolved.
    for detail in [
        match crossing.publish_snapshot(&spine, &director) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the closed publication refuses, got {other:?}"),
            Ok(_) => panic!("no authoritative write precedes the established pointer"),
        },
        match crossing.commit_canonical() {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the closed commit refuses, got {other:?}"),
            Ok(_) => panic!("no authoritative write precedes the established pointer"),
        },
    ] {
        assert_eq!(detail, "rotation/pointer-durability");
    }
    let now = spine.clock();
    match crossing.deactivate(&mut spine, &mut director, 4, now) {
        Err(TransitionError::InstallIncompatible { detail, .. }) => {
            assert_eq!(detail, "rotation/pointer-durability");
        }
        Err(other) => panic!("the closed deactivation refuses, got {other:?}"),
        Ok(_) => panic!("no authoritative T1 capture precedes the established pointer"),
    }
    // THE FAILING REPAIR (the fault still armed): the
    // re-establishment refuses, the fail-closed state intact.
    let error = crossing
        .reestablish_pointer_durability()
        .expect_err("the armed fault refuses the re-establishment");
    assert!(
        matches!(
            error,
            TransitionError::JournalFailed(PipelineError::Journal(JournalError::Io { .. }))
        ),
        "the injected re-sync failure surfaces: {error:?}"
    );
    match crossing.publish_snapshot(&spine, &director) {
        Err(TransitionError::InstallIncompatible { detail, .. }) => {
            assert_eq!(detail, "rotation/pointer-durability");
        }
        Err(other) => panic!("the still-closed publication refuses, got {other:?}"),
        Ok(_) => panic!("the failed repair leaves the crossing closed"),
    }
    // THE ARMED-FAULT RECOVERY REFUSES: a fresh recovery cannot
    // silently clear the unresolved condition merely by reading the
    // visible pointer — the durability verification fails closed.
    let error = match SessionCrossing::recover(
        Path::new(&store),
        Path::new(&journal_path),
        "child-dir-sync-fault",
    ) {
        Err(error) => error,
        Ok(_) => panic!("the armed fault refuses the recovery's durability verification"),
    };
    assert!(
        matches!(
            error,
            TransitionError::JournalFailed(PipelineError::Journal(JournalError::Io { .. }))
        ),
        "the recovery fails closed on the unresolved durability: {error:?}"
    );
    // THE SUCCESSFUL REPAIR (the fault disarmed): the durability
    // re-established, the crossing re-opened — and the new T1
    // write lands in the new authoritative generation.
    POINTER_DIR_SYNC_FAULT.store(false, Ordering::SeqCst);
    crossing
        .reestablish_pointer_durability()
        .expect("the repair re-establishes the pointer durability");
    assert_eq!(crossing.pipeline_journal_path(), active);
    // THE COVERING PUBLICATIONS (the frontier guard's discipline —
    // the post-boundary snapshots carry the plans' installed state
    // for the parent's recovery; T1's own covering publication is
    // impossible here: the crossing was fail-closed from its
    // boundary onward until the repair, and the recovery's newest
    // snapshot post-dates T1's plan either way).
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
}

#[test]
fn a_pointer_dir_sync_failure_after_the_flip_fails_closed_until_reestablished() {
    // THE R5 POST-FLIP DURABILITY FAILURE (the review corrective
    // R5): a real failure of the pointer directory sync after the
    // rename — injected deterministically in a spawned child — is
    // NEVER a durably completed transition: the child's crossing
    // fails closed (no authoritative T1 write while the pointer
    // durability remains unresolved), the armed repair and the
    // armed-fault recovery both refuse, and only the disarmed
    // repair re-opens the crossing — the child's post-repair T1
    // evidence landing in the new authoritative generation. The
    // parent verifies the durable state, the recovery (the
    // durability verified for real) resolving the same journal with
    // the plans replayed exactly once, and the repeat rotation
    // durably established.
    let dir = TestDir::new("dir-sync-failure");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "pp_b3_rotation_child_dir_sync_fault"])
        .env(ROTATION_CHILD_STORE_ENV, dir.store())
        .env(ROTATION_CHILD_JOURNAL_ENV, dir.journal())
        .status()
        .expect("the child spawns");
    assert_eq!(
        status.code(),
        Some(0),
        "the child's assertion chain passed: the unresolved durability failed closed, the armed repair and recovery refused, the disarmed repair re-opened the crossing with the post-repair T1 evidence in the new generation"
    );
    // THE PARENT'S DURABLE VERIFICATION: the pointer names the new
    // journal; the child's post-repair T1 evidence is in the new
    // generation and NOT in the stale one.
    let active = active_journal_path(&dir.journal()).unwrap();
    assert_ne!(active, dir.journal());
    let new_scan = T1Journal::scan_file(&active).unwrap();
    assert!(
        new_scan.committed.len() >= 2,
        "the survivor plus the post-repair boundary journaled into the new authoritative generation"
    );
    let old_scan = T1Journal::scan_file(dir.journal()).unwrap();
    let newest = new_scan.committed.last().unwrap().id;
    assert!(
        old_scan.committed.iter().all(|entry| entry.id != newest),
        "the stale journal receives nothing after the flip"
    );
    // THE RECOVERY (the durability verified for real — the fault
    // died with the child): the same journal resolved, the plans
    // replayed exactly once; the repeat rotation durably
    // established.
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director, mut crossing) =
        SessionCrossing::recover(&dir.store(), &dir.journal(), "child-dir-sync-fault")
            .expect("the recovery verifies the durability and resolves the new authority");
    assert_eq!(
        director.levels()[4],
        LodLevel::Dormant,
        "the outstanding plans replayed exactly once"
    );
    assert_eq!(crossing.pipeline_journal_path(), active);
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let rotation = crossing
        .rotate_journal()
        .expect("the repeat rotation succeeds after the verified recovery");
    assert_eq!(
        active_journal_path(&dir.journal()).unwrap(),
        rotation.new_path
    );
    assert_eq!(
        rotation.pointer_durability,
        PointerDurability::Established,
        "the repeat rotation's flip is durably established"
    );
}

/// The R4 child (the post-flip swap failure): the campaign, the
/// armed pipeline-rebuild fault, the refused swap, and the poison —
/// proving every further authoritative operation refuses.
#[test]
fn pp_b3_rotation_child_swap_fault() {
    let Ok(store) = std::env::var(ROTATION_CHILD_STORE_ENV) else {
        return;
    };
    let journal_path = std::env::var(ROTATION_CHILD_JOURNAL_ENV).unwrap();
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&journal_path).unwrap();
    let mut crossing =
        SessionCrossing::open(Path::new(&store), journal, "child-swap-fault").unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    // THE INJECTED POST-FLIP SWAP FAILURE.
    ROTATION_SWAP_FAULT.store(true, Ordering::SeqCst);
    let error = crossing
        .rotate_journal()
        .expect_err("the injected pipeline-rebuild failure refuses the swap");
    assert!(
        matches!(
            error,
            TransitionError::JournalFailed(PipelineError::Medium(MediumError::Io { .. }))
        ),
        "the injected swap failure surfaces: {error:?}"
    );
    // THE AUTHORITY HAS CHANGED: the pointer names the new journal.
    assert_ne!(
        active_journal_path(Path::new(&journal_path)).unwrap(),
        Path::new(&journal_path)
    );
    // THE POISON: every further authoritative operation refuses —
    // no T1 write may silently continue through the stale journal.
    for detail in [
        match crossing.publish_snapshot(&spine, &director) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the poisoned publication refuses, got {other:?}"),
            Ok(_) => panic!("a poisoned crossing never publishes"),
        },
        match crossing.commit_canonical() {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the poisoned commit refuses, got {other:?}"),
            Ok(_) => panic!("a poisoned crossing never confirms"),
        },
        match crossing.reclaim_checkpoint(Path::new(&journal_path), 1) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the poisoned reclamation refuses, got {other:?}"),
            Ok(_) => panic!("a poisoned crossing never reclaims"),
        },
    ] {
        assert_eq!(detail, "rotation/authority-lost");
    }
    let now = spine.clock();
    match crossing.deactivate(&mut spine, &mut director, 4, now) {
        Err(TransitionError::InstallIncompatible { detail, .. }) => {
            assert_eq!(detail, "rotation/authority-lost");
        }
        Err(other) => panic!("the poisoned deactivation refuses, got {other:?}"),
        Ok(_) => panic!("a poisoned crossing never journals a capture"),
    }
}

#[test]
fn a_pipeline_rebuild_failure_after_the_flip_poisons_the_crossing() {
    // THE R4 POST-FLIP POISON (the review corrective R4): a real
    // failure of the post-flip pipeline reconstruction — injected
    // deterministically in a spawned child — returns the error AND
    // leaves the crossing EXPLICITLY UNUSABLE for further
    // authoritative progression (every mutation refuses; the
    // in-memory writer never continues through the journal the
    // campaign root no longer selects), while the parent's recovery
    // resolves the new authoritative journal, replays the
    // outstanding plan exactly once, and a repeat rotation keeps
    // the lineage coherent.
    let dir = TestDir::new("swap-failure");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "pp_b3_rotation_child_swap_fault"])
        .env(ROTATION_CHILD_STORE_ENV, dir.store())
        .env(ROTATION_CHILD_JOURNAL_ENV, dir.journal())
        .status()
        .expect("the child spawns");
    assert_eq!(
        status.code(),
        Some(0),
        "the child's assertion chain passed: the injected swap failure refused, the poison refused every further authoritative operation, the pointer named the new journal"
    );
    // THE AUTHORITY HAS CHANGED: the pointer names the new journal.
    let active = active_journal_path(&dir.journal()).unwrap();
    assert_ne!(active, dir.journal());
    // THE RECOVERY resolves the NEW authoritative journal; the plan
    // replays exactly once.
    let (mut spine, mut director, mut crossing) =
        SessionCrossing::recover(&dir.store(), &dir.journal(), "child-swap-fault")
            .expect("the recovery resolves the new authority");
    assert_eq!(
        director.levels()[4],
        LodLevel::Dormant,
        "the outstanding plan replayed exactly once through the new authority"
    );
    assert_eq!(crossing.pipeline_journal_path(), active);
    // THE REPEAT ROTATION after the recovery: the lineage coherent.
    let near = near_region_4();
    let far = far_from_region_4();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &near,
        &mut journaled,
    );
    run_ticks_near(&mut spine, &mut director, &near, 100);
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    let rotation = crossing
        .rotate_journal()
        .expect("the repeat rotation succeeds after the recovery");
    assert_eq!(
        active_journal_path(&dir.journal()).unwrap(),
        rotation.new_path
    );
    {
        let lineage = read_journal_generations(&dir.journal()).unwrap();
        let root_name = dir
            .journal()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let active_name = active.file_name().unwrap().to_str().unwrap().to_owned();
        let new_name = rotation
            .new_path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        assert!(lineage.contains(&root_name));
        assert!(lineage.contains(&active_name));
        assert!(lineage.contains(&new_name));
    }
}

// ------------------------------- the PERSIST-01 rebind-probe suspension

/// The PERSIST-01 child (the post-flip rebind-probe failure): the
/// campaign, the armed one-shot probe fault (the mode names which of
/// the three fallible provider operations between the durably
/// established flip and the pipeline replacement fails — the reopen,
/// the founding-revision discovery, the installed-binding read), the
/// refused rotation with the provider RESUMED (the seam disarms
/// itself when it fires), and the suspended authority — proving the
/// retired generation's writer never resumes: the rotation returns
/// the injected error, the pointer names the successor, the
/// in-memory pipeline still holds the RETIRED journal, and every
/// authoritative operation — the journal-only mutation included —
/// refuses while the old journal stays byte-identical.
#[test]
fn pp_b3_rotation_child_rebind_probe_fault() {
    let Ok(store) = std::env::var(ROTATION_CHILD_STORE_ENV) else {
        return;
    };
    let journal_path = std::env::var(ROTATION_CHILD_JOURNAL_ENV).unwrap();
    let probe_mode: u8 = std::env::var(ROTATION_CHILD_REBIND_PROBE_ENV)
        .unwrap()
        .parse()
        .unwrap();
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(&journal_path).unwrap();
    let mut crossing =
        SessionCrossing::open(Path::new(&store), journal, "child-rebind-fault").unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    // The retired generation's exact pre-rotation bytes (the parent
    // re-verifies the durable state; this in-process pair is the
    // byte-identity witness).
    let legacy_before = std::fs::read(&journal_path).unwrap();
    // THE INJECTED POST-FLIP REBIND FAILURE (one-shot: the provider
    // "resumes" the moment it fires — every subsequent refusal is
    // the AUTHORITY gate, never the provider).
    ROTATION_REBIND_PROBE_FAULT.store(probe_mode, Ordering::SeqCst);
    let error = crossing
        .rotate_journal()
        .expect_err("the injected rebind-probe failure refuses the rotation");
    assert!(
        matches!(
            error,
            TransitionError::JournalFailed(PipelineError::Medium(MediumError::Io { .. }))
        ),
        "the injected probe failure surfaces: {error:?}"
    );
    // THE PROVIDER RESUMED: the one-shot seam disarmed itself.
    assert_eq!(
        ROTATION_REBIND_PROBE_FAULT.load(Ordering::SeqCst),
        0,
        "the one-shot fault consumed itself — the provider is resumed"
    );
    // THE AUTHORITY HAS CHANGED: the pointer names the successor.
    let active = active_journal_path(Path::new(&journal_path)).unwrap();
    assert_ne!(active, Path::new(&journal_path));
    // THE RETIRED HANDLE (the PERSIST-01 surface): the in-memory
    // pipeline still holds the OLD journal — the swap never
    // happened — so a healthy authority here would be a writer over
    // a generation the campaign root no longer selects.
    assert_eq!(crossing.pipeline_journal_path(), Path::new(&journal_path));
    // THE SUSPENSION: with the provider resumed, every authoritative
    // operation refuses — no T1 write may silently continue through
    // the retired journal.
    for detail in [
        match crossing.publish_snapshot(&spine, &director) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the suspended publication refuses, got {other:?}"),
            Ok(_) => panic!(
                "PERSIST-01: the retired-generation writer kept healthy authority — \
                 the publication was accepted over the journal the root no longer \
                 selects"
            ),
        },
        match crossing.commit_canonical() {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the suspended commit refuses, got {other:?}"),
            Ok(_) => panic!(
                "PERSIST-01: the retired-generation writer kept healthy authority — \
                 the commit was accepted over the journal the root no longer selects"
            ),
        },
        match crossing.reclaim_checkpoint(Path::new(&journal_path), 1) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the suspended reclamation refuses, got {other:?}"),
            Ok(_) => panic!(
                "PERSIST-01: the retired-generation writer kept healthy authority — \
                 the reclamation was accepted over the retired journal"
            ),
        },
    ] {
        assert_eq!(detail, "rotation/authority-lost");
    }
    let now = spine.clock();
    match crossing.deactivate(&mut spine, &mut director, 4, now) {
        Err(TransitionError::InstallIncompatible { detail, .. }) => {
            assert_eq!(detail, "rotation/authority-lost");
        }
        Err(other) => panic!("the suspended deactivation refuses, got {other:?}"),
        Ok(_) => panic!(
            "PERSIST-01: the retired-generation writer kept healthy authority — the \
             journal-only mutation was accepted into the generation fresh recovery \
             skips"
        ),
    }
    // THE RETIRED JOURNAL STAYS BYTE-IDENTICAL: nothing the crossing
    // attempted after the failed rotation reached it.
    assert_eq!(
        std::fs::read(&journal_path).unwrap(),
        legacy_before,
        "the retired journal is byte-identical to its pre-rotation state"
    );
}

#[test]
fn a_post_flip_rebind_probe_failure_never_returns_the_retired_writer() {
    // THE PERSIST-01 SUSPENSION (the project-review persistence
    // audit): a transient provider failure at ANY of the three
    // post-flip rebind probes — the medium reopen, the
    // founding-revision discovery, the installed-binding read —
    // returns the rotation's error while the pointer already names
    // the successor, so the crossing must NEVER return a healthy
    // writer over the retired journal: the child proves every
    // authoritative operation (the journal-only mutation included)
    // refuses with the provider resumed and the old journal
    // byte-identical; the parent proves the fresh recovery selects
    // the successor generation and the lineage continues coherently.
    for (probe_mode, probe_name) in [(1u8, "reopen"), (2u8, "founding"), (3u8, "binding")] {
        let dir = TestDir::new(&format!("rebind-probe-{probe_name}"));
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "pp_b3_rotation_child_rebind_probe_fault"])
            .env(ROTATION_CHILD_STORE_ENV, dir.store())
            .env(ROTATION_CHILD_JOURNAL_ENV, dir.journal())
            .env(ROTATION_CHILD_REBIND_PROBE_ENV, probe_mode.to_string())
            .status()
            .expect("the child spawns");
        assert_eq!(
            status.code(),
            Some(0),
            "the child's assertion chain passed for the {probe_name} probe: the \
             injected failure refused the rotation, the resumed provider's every \
             authoritative operation refused, and the retired journal stayed \
             byte-identical"
        );
        // THE AUTHORITY HAS CHANGED: the pointer names the successor.
        let active = active_journal_path(&dir.journal()).unwrap();
        assert_ne!(active, dir.journal());
        // THE FRESH RECOVERY selects the SUCCESSOR generation — never
        // the retired writer's journal — and the outstanding plan
        // replays exactly once through it.
        let (mut spine, mut director, mut crossing) =
            SessionCrossing::recover(&dir.store(), &dir.journal(), "child-rebind-fault")
                .expect("the recovery resolves the successor generation");
        assert_eq!(
            director.levels()[4],
            LodLevel::Dormant,
            "the outstanding plan replayed exactly once through the successor"
        );
        assert_eq!(
            crossing.pipeline_journal_path(),
            active,
            "the recovery selects the successor generation — never the retired \
             writer's journal"
        );
        // THE LINEAGE CONTINUES: the recovered crossing accepts new
        // work and a repeat rotation keeps the family coherent.
        let near = near_region_4();
        let far = far_from_region_4();
        let mut journaled = Vec::new();
        durable_boundary_receipts(
            &mut crossing,
            &mut spine,
            &mut director,
            &near,
            &mut journaled,
        );
        run_ticks_near(&mut spine, &mut director, &near, 100);
        durable_boundary_receipts(
            &mut crossing,
            &mut spine,
            &mut director,
            &far,
            &mut journaled,
        );
        let rotation = crossing
            .rotate_journal()
            .expect("the repeat rotation succeeds after the recovery");
        assert_eq!(
            active_journal_path(&dir.journal()).unwrap(),
            rotation.new_path
        );
    }
}

/// (nov29audit PERSIST-01) THE durable-input bound's end-to-end
/// witness: a hand-crafted journal transaction whose envelope
/// identity carries a region at or beyond REGION_COUNT — the raw
/// u32 the journal decode hands the rotation's authenticated
/// `boundary[region]` index. The refusal must be TYPED at every
/// surface, never a panic on the maintenance path (where every
/// neighboring decision fails closed typed). At the defect base the
/// append ACCEPTS the out-of-layout identity and the classification
/// PANICS at `boundary[8]` — the red this test pins; at the tip the
/// envelope's own encode surface refuses (the class-once `validate`
/// gate), so the identity never becomes durable — and if that gate
/// ever regresses, the Ok arm below still demands the rotation's
/// own typed refusal at the index.
#[test]
fn an_out_of_layout_region_identity_never_panics_the_rotation_classification() {
    for region in [REGION_COUNT as u32, u32::MAX] {
        let dir = TestDir::new("region-bound");
        let legacy = dir.journal();
        // The pre-seed attempt: the envelope's construction and the
        // journal append are BOTH the encode surface — the typed
        // refusal may surface at either (the construction validates
        // first, the append re-validates on encode).
        let attempt = out_of_layout_region_input(region).and_then(|mut input| {
            let mut journal = T1Journal::open(&legacy).unwrap();
            match journal.append_transaction(&mut input) {
                Ok(_) => Ok(()),
                Err(JournalError::Format(save_error)) => Err(save_error),
                Err(other) => panic!("the unexpected journal refusal: {other:?}"),
            }
        });
        match attempt {
            Err(SaveError::Integrity("envelope/region-bound")) => {
                // TIP: the class-once gate — the out-of-layout
                // identity never becomes durable.
            }
            Err(other) => panic!("the wrong refusal surfaced: {other:?}"),
            Ok(()) => {
                // THE DEFECT BASE: the identity became durable. Drive
                // the real stack to the rotation — the classification
                // must refuse typed; at the base it PANICS at
                // `boundary[region]` (the red this test pins).
                let near = near_region_4();
                let far = far_from_region_4();
                let (mut spine, mut director) = scenario_pair(150, &near);
                let journal = T1Journal::open(&legacy).unwrap();
                let mut crossing =
                    SessionCrossing::open(&dir.store(), journal, "region-bound-campaign").unwrap();
                crossing.publish_snapshot(&spine, &director).unwrap();
                let mut journaled = Vec::new();
                durable_boundary_receipts(
                    &mut crossing,
                    &mut spine,
                    &mut director,
                    &far,
                    &mut journaled,
                );
                let engine_persist::CommitOutcome::Confirmed(_) =
                    crossing.commit_canonical().unwrap()
                else {
                    panic!("the captures confirm")
                };
                durable_boundary_receipts(
                    &mut crossing,
                    &mut spine,
                    &mut director,
                    &near,
                    &mut journaled,
                );
                run_ticks_near(&mut spine, &mut director, &near, 100);
                crossing
                    .publish_checkpoint(&mut spine, &mut director, 10)
                    .expect("the anchor checkpoint");
                let rotation = crossing.rotate_journal();
                assert!(
                    rotation.is_err(),
                    "the rotation refuses the out-of-layout region typed, never panics"
                );
            }
        }
    }
}

// --------------------------------------- (FA-25) the ownership list's
// pre-publication validation — one bound at a time, both together

/// The ownership record's wire overhead: the domain tag, the
/// version, and the count prefix (`encode_generations`'s own field
/// order).
#[cfg(feature = "sqlite")]
const GENERATIONS_WIRE_OVERHEAD: u64 =
    8 + engine_persist::rotation::JOURNAL_GENERATIONS_DOMAIN.len() as u64 + 4 + 8;

/// A crafted ownership record: the versioned wire form the rotation
/// itself writes, over the caller's name list (the battery's
/// compact boundary fixtures — no thousands of real rotations).
#[cfg(feature = "sqlite")]
fn craft_generations_record(names: &[String]) -> Vec<u8> {
    let mut enc = engine_core::Encoder::new();
    enc.write_str(engine_persist::rotation::JOURNAL_GENERATIONS_DOMAIN);
    enc.write_u32(engine_persist::rotation::JOURNAL_GENERATIONS_VERSION);
    enc.write_count(names.len());
    for name in names {
        enc.write_str(name);
    }
    enc.into_bytes()
}

/// The byte length the crafted record encodes to (the writer's own
/// arithmetic, mirrored).
#[cfg(feature = "sqlite")]
fn crafted_record_len(names: &[String]) -> u64 {
    GENERATIONS_WIRE_OVERHEAD + names.iter().map(|name| 8 + name.len() as u64).sum::<u64>()
}

/// The new-generation name length at the fixture's clock
/// reading (the name is `journal-<nanos>.t1`; the nanos only grow,
/// so the actual addition is this length or one byte more — never
/// less, which is the safe direction for an over-bound fixture).
#[cfg(feature = "sqlite")]
fn new_generation_name_len() -> usize {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("journal-{nanos}.t1").len()
}

/// A unique name list whose crafted record encodes to EXACTLY
/// `target` bytes (the prior active listed first, unique fixed-width
/// fill names, one length-adjusting tail name — every name within
/// the reader's own rules: unique, plain, bounded).
#[cfg(feature = "sqlite")]
fn craft_names_to_exact_total(target: u64, prior: &str) -> Vec<String> {
    let mut names: Vec<String> = vec![prior.to_owned()];
    let mut filled = GENERATIONS_WIRE_OVERHEAD + 8 + prior.len() as u64;
    while target - filled > 8 + 64 {
        names.push(format!("x{:0>63}", names.len()));
        filled += 8 + 64;
    }
    let mut remainder = target - filled;
    if remainder < 8 + 1 {
        // The fill overshot the tail name's minimum: back one fill
        // name off and absorb its wire cost into the tail.
        names.pop();
        remainder += 8 + 64;
    }
    assert!(
        (8 + 1..=8 + 255).contains(&remainder),
        "the tail name lands inside the reader's own name bound ({remainder})"
    );
    names.push(format!(
        "z{:0>width$}",
        "",
        width = (remainder - 9) as usize
    ));
    names
}

#[test]
#[cfg(feature = "sqlite")]
fn the_ownership_list_validates_before_publication_or_flip() {
    // (FA-25) THE WRITE-SIDE BOUNDS: the rotation's ownership-record
    // write encodes and publishes whatever the post-addition list
    // holds — its own READER refuses a list over 65,536 names or a
    // record over 1 MiB encoded, so the writer could publish a
    // record every later open refuses (the 65,537th rotation name,
    // or the 1 MiB + 1 encoded byte). The fixed contract: the
    // post-addition list is validated BEFORE the record is encoded
    // or published and BEFORE the pointer flips — the publication
    // ordering keeps every refusal a PRE-FLIP failure (the
    // authority unchanged, the record's old bytes on disk, the
    // campaign still backup-able, the next rotation free to run
    // once the list is legal again). The fixtures are COMPACT — the
    // crafted record sits at the boundary and ONE real rotation
    // crosses it; one bound at a time, then both together.
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("fa25-ownership-bounds");
    let legacy = dir.journal();
    let journal = T1Journal::open(&legacy).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "fa25-ownership-bounds",
    )
    .unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let mut journaled = Vec::new();
    durable_boundary_receipts(
        &mut crossing,
        &mut spine,
        &mut director,
        &far,
        &mut journaled,
    );
    crossing.publish_snapshot(&spine, &director).unwrap();

    // THE REFUSAL SHAPE, asserted once and reused: the typed limit,
    // the authority unchanged, the record's bytes unchanged.
    let owned_path = {
        let mut name = legacy.file_name().unwrap().to_os_string();
        name.push(engine_persist::rotation::JOURNAL_GENERATIONS_SUFFIX);
        legacy.with_file_name(name)
    };
    let prior_name = legacy.file_name().unwrap().to_str().unwrap().to_owned();
    let mut assert_refusal = |kind: &'static str, record: &[u8]| {
        std::fs::write(&owned_path, record).unwrap();
        let before = std::fs::read(&owned_path).unwrap();
        let error = crossing
            .rotate_journal()
            .expect_err("the over-bound ownership list refuses the rotation");
        match &error {
            TransitionError::JournalFailed(PipelineError::Journal(JournalError::Format(
                engine_core::SaveError::Limit {
                    section,
                    kind: observed_kind,
                    ..
                },
            ))) => {
                assert_eq!(section, &"journal-generations");
                assert_eq!(observed_kind, &kind, "the refusal names the crossed bound");
            }
            other => panic!("the refusal is the reader's own typed limit: {other:?}"),
        }
        // THE AUTHORITY UNCHANGED (the pre-flip failure): no pointer,
        // the legacy IS the active, and the record's bytes stand.
        assert_eq!(active_journal_path(&legacy).unwrap(), legacy);
        assert_eq!(
            std::fs::read(&owned_path).unwrap(),
            before,
            "the refused write left the record's old bytes"
        );
        // THE NEXT ORDINARY ROTATION refuses identically while the
        // list stands (the state, not a transient fault).
        assert!(
            crossing.rotate_journal().is_err(),
            "the next ordinary rotation refuses while the over-{kind} list stands"
        );
    };

    // ONE BOUND AT A TIME — the COUNT: a reader-legal record holding
    // 65,535 tiny names (the encoded file ~983 KB, under the 1 MiB
    // file bound); the rotation's two additions (the prior active
    // and the new generation) push the count to 65,537, one over.
    {
        let names: Vec<String> = (0..65_535).map(|index| format!("g{index:06}")).collect();
        assert!(
            crafted_record_len(&names)
                <= engine_persist::rotation::MAX_JOURNAL_GENERATIONS_FILE_BYTES
        );
        let record = craft_generations_record(&names);
        assert_refusal("count", &record);
    }

    // ONE BOUND AT A TIME — the FILE LENGTH: a reader-legal record
    // (well under the count bound) whose encoded length leaves one
    // byte less than the new generation's wire cost to the bound —
    // the rotation's one addition (the prior active is already
    // listed) lands the encoded file exactly one byte over 1 MiB.
    {
        let added = 8 + new_generation_name_len() as u64;
        let target = engine_persist::rotation::MAX_JOURNAL_GENERATIONS_FILE_BYTES - added + 1;
        let names = craft_names_to_exact_total(target, &prior_name);
        assert_eq!(
            crafted_record_len(&names),
            engine_persist::rotation::MAX_JOURNAL_GENERATIONS_FILE_BYTES - added + 1
        );
        let record = craft_generations_record(&names);
        // The reader accepts the crafted record (under both bounds).
        std::fs::write(&owned_path, &record).unwrap();
        assert_eq!(
            read_journal_generations(&legacy).unwrap().len(),
            names.len(),
            "the crafted record is reader-legal before the rotation"
        );
        assert_refusal("file-length", &record);
    }

    // BOTH TOGETHER: a reader-legal record at 65,535 names of mixed
    // 7/8-byte lengths — the count is one addition-pair from the
    // bound AND the encoded length is one addition-pair from 1 MiB,
    // so the rotation's two additions cross BOTH.
    {
        let total_names = 65_535usize;
        let n8 = 65_470usize;
        let mut names: Vec<String> = Vec::with_capacity(total_names);
        for index in 0..total_names {
            if index < n8 {
                names.push(format!("g{index:07}"));
            } else {
                names.push(format!("g{index:06}"));
            }
        }
        let len = crafted_record_len(&names);
        let additions = 8 + prior_name.len() as u64 + 8 + new_generation_name_len() as u64;
        assert!(
            len <= engine_persist::rotation::MAX_JOURNAL_GENERATIONS_FILE_BYTES
                && len + additions > engine_persist::rotation::MAX_JOURNAL_GENERATIONS_FILE_BYTES,
            "the both-bounds fixture crosses the file bound on addition ({len} + {additions})"
        );
        let record = craft_generations_record(&names);
        std::fs::write(&owned_path, &record).unwrap();
        assert_eq!(
            read_journal_generations(&legacy).unwrap().len(),
            total_names
        );
        assert_refusal("count", &record);
    }

    // THE CAMPAIGN STILL BACKS UP after the refusals (the authority
    // and the journal stand; the backup never reads the legacy
    // campaign's ownership record) — with the crossing dropped, the
    // offline boundary is establishable.
    drop(crossing);
    let out = dir.0.join("backup-after-refusal");
    backup_campaign(&dir.db(), &legacy, &out)
        .expect("the campaign backs up after the ownership-bound refusal");
    verify_backup(&out).expect("the post-refusal set verifies");
    // Rejoin the campaign for the final-legal witness below.
    let journal = T1Journal::open(active_journal_path(&legacy).unwrap()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "fa25-ownership-bounds",
    )
    .unwrap();

    // THE FINAL LEGAL SUCCESSFUL UPDATE + READBACK, one bound at a
    // time: the FILE bound first — a reader-legal record whose
    // encoded length leaves EXACTLY the new generation's wire cost
    // to the bound (the prior active is listed), so the rotation's
    // one addition lands the encoded file EXACTLY on 1 MiB: the
    // last legal update on that axis. The rotation completes, the
    // pointer flips, and the readback returns the complete record
    // at exactly the bound's byte length.
    {
        let added = 8 + new_generation_name_len() as u64;
        let target = engine_persist::rotation::MAX_JOURNAL_GENERATIONS_FILE_BYTES - added;
        let names = craft_names_to_exact_total(target, &prior_name);
        let record = craft_generations_record(&names);
        std::fs::write(&owned_path, &record).unwrap();
        let rotation = crossing
            .rotate_journal()
            .expect("the exactly-at-bound encoded length is the final legal update");
        assert_eq!(active_journal_path(&legacy).unwrap(), rotation.new_path);
        let owned = read_journal_generations(&legacy).unwrap();
        assert_eq!(owned.len(), names.len() + 1);
        assert_eq!(
            std::fs::metadata(&owned_path).unwrap().len(),
            engine_persist::rotation::MAX_JOURNAL_GENERATIONS_FILE_BYTES,
            "the readback record sits exactly at the encoded bound"
        );
        assert!(owned.contains(&prior_name));
    }
    // THE COUNT bound's final legal update: a reader-legal record at
    // 65,534 names — the rotation's two additions land the count
    // EXACTLY on the 65,536 bound. The rotation completes, the
    // pointer flips, and the readback returns the complete final
    // list.
    {
        let names: Vec<String> = (0..65_534).map(|index| format!("g{index:06}")).collect();
        let record = craft_generations_record(&names);
        std::fs::write(&owned_path, &record).unwrap();
        // The prior active at THIS rotation is the previous block's
        // generation (the campaign already rotated once above).
        let active_before = active_journal_path(&legacy).unwrap();
        let prior_before = active_before
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap()
            .to_owned();
        let rotation = crossing
            .rotate_journal()
            .expect("the exactly-at-bound ownership list is the final legal update");
        assert_eq!(active_journal_path(&legacy).unwrap(), rotation.new_path);
        let owned = read_journal_generations(&legacy).unwrap();
        assert_eq!(
            owned.len(),
            engine_persist::rotation::MAX_JOURNAL_GENERATIONS as usize,
            "the readback returns the complete final list"
        );
        assert!(owned.contains(&prior_before));
        assert!(owned.iter().any(|name| {
            name == rotation
                .new_path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap()
        }));
        // THE RETRY after a refusal: the record rewritten legal (the
        // operator's retirement), the next ordinary rotation runs.
        std::fs::write(&owned_path, craft_generations_record(&[])).unwrap();
        let rotation = crossing
            .rotate_journal()
            .expect("the next ordinary rotation runs once the list is legal again");
        assert_eq!(active_journal_path(&legacy).unwrap(), rotation.new_path);
        let owned = read_journal_generations(&legacy).unwrap();
        assert_eq!(owned.len(), 2, "the empty record grew by the two additions");
        drop(crossing);
    }
}
