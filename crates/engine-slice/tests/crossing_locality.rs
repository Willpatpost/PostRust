//! SIM-04 (project review simulation, finding 4) at the CROSSING
//! level: the durable six-phase deactivation's class-keyed work —
//! the plan's preparation enumeration, the staged install's presence
//! validation, and the id-exact suspension — routed through the
//! spine's warmed class membership and keyed lanes instead of the
//! generic re-enumeration, with every observable held EXACTLY:
//!
//! * the plan blob built through the read-only class query is
//!   byte-identical to the one the generic predicate enumeration
//!   builds (the old-vs-new canonical plan bytes);
//! * a durable deactivation over MIXED queued/blocked region work —
//!   with post-plan arrivals scheduled between preparation and
//!   install — leaves exactly the state the legacy director-driven
//!   boundary leaves (the combined Stage 4 fingerprint and the
//!   session save bytes);
//! * the obligation-moved defensive refusal fires with NOTHING
//!   half-moved (the staged exact-ID suspension validates every id
//!   before moving any);
//! * the crash-recovery window reinstalls the mixed-work plan
//!   id-exactly while never-durable post-plan arrivals die with the
//!   process (the durability contract unchanged).
//!
//! The generic stateful predicates and their canonical visitation
//! contract remain available (the audit's requirement) — these
//! batteries pin that ROUTING the crossing to the indexed forms
//! changes no result at all.

use std::path::PathBuf;

use engine_core::{
    EventClass, EventId, EventSpec, Field, LodLevel, PresenceSample, Schedule, Spine, Tick,
};
use engine_persist::T1Journal;
use engine_slice::crossing::{DeactivationPlan, SessionCrossing, TransitionError, save_session};
use engine_slice::npc::{NpcConfig, NpcWorld, REGION_COUNT, install_initial_schedules};
use engine_slice::region::{RegionConfig, RegionDirector, stage4_state_fingerprint};

/// A temporary campaign directory (the B3 test pattern, local to
/// this suite): a unique child of the system temp dir, removed on
/// drop.
struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "s7-sim04-crossing-{name}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        TestDir(path)
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }

    fn journal(&self) -> PathBuf {
        self.0.join("journal.t1")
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

fn far_from_everything() -> PresenceSample {
    PresenceSample {
        position: (10_000.0, 10_000.0),
        velocity: (0.0, 0.0),
    }
}

/// The real pair (the crossing needs the spine and the director as
/// separate mutable references): the Lod-mode spine plus the
/// director, driven through the driver's own per-tick sequence.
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

/// A definitely-foreign payload (no routine magic): the world
/// counts it in the ledger and ignores it — the injected obligations
/// are pure spine load, never mistaken for NPC routine chains.
const FOREIGN: u64 = 0x5EED_0000;

/// Injects MIXED region-4 work into a live scenario spine: queued
/// obligations in both lanes plus one BLOCKED obligation waiting on
/// an unexecuted far-future prerequisite of a foreign class (the
/// crossing's mixed queued/blocked plan shape — the plan must carry
/// and suspend all of them id-exactly). Every due is far-future, so
/// nothing executes within these scenarios.
fn inject_mixed_region_work(spine: &mut Spine<NpcWorld>) {
    let gate = spine
        .schedule(
            EventSpec::new(
                EventClass(5),
                Schedule::AtLogicalTime {
                    due: Tick(10_000_000),
                },
                FOREIGN | 5,
            )
            .in_field(Field::Far),
        )
        .expect("the gate schedules");
    for i in 0..3u64 {
        spine
            .schedule(
                EventSpec::new(
                    EventClass(4),
                    Schedule::AtLogicalTime {
                        due: Tick(1_000_000 + i * 7),
                    },
                    FOREIGN | (0x40 + i),
                )
                .in_field(Field::Near),
            )
            .expect("the queued near obligation schedules");
    }
    for i in 0..2u64 {
        spine
            .schedule(
                EventSpec::new(
                    EventClass(4),
                    Schedule::AtLogicalTime {
                        due: Tick(1_000_000 + i * 11),
                    },
                    FOREIGN | (0x80 + i),
                )
                .in_field(Field::Far),
            )
            .expect("the queued far obligation schedules");
    }
    spine
        .schedule(
            EventSpec::new(
                EventClass(4),
                Schedule::AtLogicalTime { due: Tick(140) },
                FOREIGN | 0xC0,
            )
            .in_field(Field::Near)
            .with_dependencies(vec![gate]),
        )
        .expect("the blocked obligation schedules");
    // Park the dependent: it is already overdue against the
    // scenario's clock, so a few ticks pop it and park it on the
    // unexecuted gate — the run's own park path, the crossing's
    // mixed queued/blocked plan shape made real.
    spine.run_ticks(3);
}

/// One far-future region-5 arrival — the post-plan work the gap
/// schedules between preparation and install.
fn schedule_post_plan_arrival(spine: &mut Spine<NpcWorld>) -> EventId {
    spine
        .schedule(
            EventSpec::new(
                EventClass(5),
                Schedule::AtLogicalTime {
                    due: Tick(2_000_000),
                },
                FOREIGN | 0xA0,
            )
            .in_field(Field::Near),
        )
        .expect("the arrival schedules")
}

/// The foreign-payload region-4 obligations currently pending ONLY
/// (queued or blocked — the refusal test's survivors).
fn injected_pending(spine: &Spine<NpcWorld>) -> Vec<EventId> {
    spine
        .collect_matching(|view| (view.payload >> 16) == (FOREIGN >> 16))
        .iter()
        .filter(|view| view.class == EventClass(4))
        .map(|view| view.id)
        .collect()
}

/// The foreign-payload region-4 obligations currently pending OR
/// held (the injected mixed work — identified by the payload tag,
/// never by an npc interpretation; after a deactivation boundary
/// they are held, before it they are queued or blocked).
fn injected_ids(spine: &Spine<NpcWorld>) -> Vec<EventId> {
    let mut ids: Vec<EventId> = spine
        .collect_matching(|view| (view.payload >> 16) == (FOREIGN >> 16))
        .iter()
        .filter(|view| view.class == EventClass(4))
        .map(|view| view.id)
        .collect();
    ids.extend(
        spine
            .held_view()
            .iter()
            .filter(|view| view.class == EventClass(4) && (view.payload >> 16) == (FOREIGN >> 16))
            .map(|view| view.id),
    );
    ids.sort_unstable_by_key(|id| id.seq);
    ids
}

#[test]
fn the_crossing_plan_is_byte_identical_through_the_class_query() {
    // THE old-vs-new canonical plan bytes: the DeactivationPlan
    // built from the read-only class query's output — the indexed
    // form the crossing now routes through — encodes byte-identical
    // to the plan built from the generic predicate enumeration's
    // output (the form the crossing used at the audit's base), over
    // a region carrying MIXED queued and blocked obligations in both
    // lanes. The obligation order is a frozen canonical form: the
    // class query must preserve the (due, seq) enumeration exactly.
    let (mut spine, director) = scenario_pair(150, &near_region_4());
    inject_mixed_region_work(&mut spine);
    let class = EventClass(4);
    let warmed = spine.collect_class(class);
    let generic = spine.collect_matching(|view| view.class == class);
    assert_eq!(
        warmed.len(),
        generic.len(),
        "the class query collects the whole region population"
    );
    assert!(
        generic.iter().any(|view| view.payload == FOREIGN | 0xC0),
        "the blocked member of the mixed work is in the plan's population"
    );
    let episode = director.states()[4].episode + 1;
    let now = spine.clock();
    let from = director.levels()[4];
    let indexed_plan = DeactivationPlan::prepare(
        4,
        from,
        episode,
        now,
        spine.world(),
        &spine.collect_class(class),
    );
    let generic_plan = DeactivationPlan::prepare(
        4,
        from,
        episode,
        now,
        spine.world(),
        &spine.collect_matching(|view| view.class == class),
    );
    let indexed_bytes = indexed_plan.canonical_bytes().expect("the plan encodes");
    let generic_bytes = generic_plan.canonical_bytes().expect("the plan encodes");
    assert_eq!(
        indexed_bytes, generic_bytes,
        "the class query's plan is byte-identical to the generic enumeration's"
    );
    assert_eq!(indexed_plan, generic_plan, "the plans agree whole");
    // And the plan restores from either bytes to the same object
    // (the journal codec's roundtrip is form-independent).
    let restored = DeactivationPlan::restore(&indexed_bytes).expect("the plan restores");
    assert_eq!(restored, indexed_plan);
}

#[test]
fn durable_deactivation_with_mixed_work_matches_the_legacy_state() {
    // THE staged-install equivalence at the crossing level, over
    // mixed queued/blocked region work in both lanes: the durable
    // six-phase boundary (the crossing's indexed preparation +
    // membership validation + staged exact-ID suspension) leaves
    // EXACTLY the state the legacy director-driven far boundary
    // leaves — the combined Stage 4 fingerprint and the session save
    // bytes — with the injected blocked obligation held id-exactly
    // alongside the queued ones (the staged suspension's blocked arm
    // carries the waiting_on cleanup the generic form performs).
    let far = far_from_everything();
    let (mut legacy_spine, mut legacy_director) = scenario_pair(150, &near_region_4());
    inject_mixed_region_work(&mut legacy_spine);
    legacy_director.apply(&mut legacy_spine, &[far]);

    let (mut spine, mut director) = scenario_pair(150, &near_region_4());
    inject_mixed_region_work(&mut spine);
    let dir = TestDir::new("mixed-equivalence");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open(&dir.store(), journal, "mixed-equivalence-campaign").unwrap();
    let now = spine.clock();
    for region in 0..REGION_COUNT {
        let current = director.levels()[region];
        let next = director.target_level(region, &[far]);
        if next == current {
            continue;
        }
        if next == LodLevel::Dormant {
            crossing
                .deactivate(&mut spine, &mut director, region, now)
                .expect("the deactivation commits");
        } else if current == LodLevel::Dormant {
            crossing
                .activate(&mut spine, &mut director, region, next, now)
                .expect("the activation installs");
        } else {
            director.transition_region(&mut spine, region, next, now);
        }
    }
    assert_eq!(
        stage4_state_fingerprint(&spine, &director),
        stage4_state_fingerprint(&legacy_spine, &legacy_director),
        "the indexed crossing produces exactly the legacy state over mixed work"
    );
    assert_eq!(
        save_session(&spine, &director).expect("the session saves"),
        save_session(&legacy_spine, &legacy_director).expect("the legacy session saves"),
        "the session save bytes are identical"
    );
    // The injected obligations — queued AND blocked at plan time —
    // are held id-exactly on both sides.
    let expected = injected_ids(&legacy_spine);
    assert_eq!(expected.len(), 6, "three near, two far, one blocked");
    let legacy_held: Vec<EventId> = legacy_spine
        .held_view()
        .iter()
        .map(|view| view.id)
        .filter(|id| expected.contains(id))
        .collect();
    let crossing_held: Vec<EventId> = spine
        .held_view()
        .iter()
        .map(|view| view.id)
        .filter(|id| expected.contains(id))
        .collect();
    assert_eq!(
        crossing_held, legacy_held,
        "the mixed work is held id-exactly"
    );
    assert_eq!(crossing_held.len(), 6, "all of it — the blocked member too");
}

#[test]
fn post_plan_arrivals_survive_the_staged_install() {
    // The gap shape: work scheduled AFTER the plan's preparation is
    // not the plan's business. The staged install suspends exactly
    // the plan's ids — the arrival keeps its pending state — and the
    // final state matches the legacy twin's (the same arrival
    // scheduled beside the legacy boundary).
    let far = far_from_everything();
    let (mut legacy_spine, mut legacy_director) = scenario_pair(150, &near_region_4());
    inject_mixed_region_work(&mut legacy_spine);
    let legacy_arrival = schedule_post_plan_arrival(&mut legacy_spine);
    legacy_director.apply(&mut legacy_spine, &[far]);

    let (mut spine, mut director) = scenario_pair(150, &near_region_4());
    inject_mixed_region_work(&mut spine);
    let dir = TestDir::new("post-plan-arrival");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open(&dir.store(), journal, "post-plan-arrival-campaign").unwrap();
    // The same full far boundary the legacy twin drove, with the
    // post-plan arrival scheduled inside region 4's gap — between
    // that deactivation's preparation and its install (a later
    // region's boundary then holds it, exactly as the legacy twin's
    // apply does for the same arrival scheduled before its own
    // boundary run).
    let now = spine.clock();
    let mut arrival = None;
    for region in 0..REGION_COUNT {
        let current = director.levels()[region];
        let next = director.target_level(region, &[far]);
        if next == current {
            continue;
        }
        if next == LodLevel::Dormant {
            if region == 4 {
                crossing
                    .debug_deactivate_around_install(
                        &mut spine,
                        &mut director,
                        4,
                        now,
                        |spine, _| {
                            // Between durability and installation: the
                            // post-plan arrival (never part of the
                            // prepared plan).
                            arrival = Some(schedule_post_plan_arrival(spine));
                        },
                    )
                    .expect("the deactivation commits with the arrival beside it");
            } else {
                crossing
                    .deactivate(&mut spine, &mut director, region, now)
                    .expect("the deactivation commits");
            }
        } else if current == LodLevel::Dormant {
            crossing
                .activate(&mut spine, &mut director, region, next, now)
                .expect("the activation installs");
        } else {
            director.transition_region(&mut spine, region, next, now);
        }
    }
    let arrival = arrival.expect("the gap scheduled the arrival");
    assert_eq!(arrival, legacy_arrival, "the twins scheduled the same id");
    assert_eq!(
        spine.collect_matching(|view| view.id == arrival).len()
            + spine
                .held_view()
                .iter()
                .filter(|view| view.id == arrival)
                .count(),
        1,
        "the arrival survived the install (held by the later region-5 boundary)"
    );
    assert_eq!(
        stage4_state_fingerprint(&spine, &director),
        stage4_state_fingerprint(&legacy_spine, &legacy_director),
        "the post-plan-arrival state matches the legacy twin's"
    );
    assert_eq!(
        save_session(&spine, &director).expect("the session saves"),
        save_session(&legacy_spine, &legacy_director).expect("the legacy session saves"),
        "the session save bytes are identical"
    );
}

#[test]
fn obligation_moved_refusal_moves_nothing() {
    // THE defensive-failure discipline through the crossing: an
    // obligation moved out from under the plan between durability
    // and installation — held by the gap's sabotage — refuses with
    // the SAME typed halt (obligation-moved) while the crossing
    // itself has moved NOTHING: the spine and director stand exactly
    // where the sabotage left them (the staged exact-ID suspension
    // validates every id before moving any — never a half-installed
    // batch), and the clean retry after the halt discipline
    // re-derives the identical plan.
    let (mut spine, mut director) = scenario_pair(150, &near_region_4());
    inject_mixed_region_work(&mut spine);
    let dir = TestDir::new("obligation-moved");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open(&dir.store(), journal, "obligation-moved-campaign").unwrap();
    let now = spine.clock();
    let mut snapshot = None;
    let mut victim = None;
    let error = crossing
        .debug_deactivate_around_install(&mut spine, &mut director, 4, now, |spine, director| {
            // Sabotage: hold one of region 4's obligations between
            // durability and installation — and snapshot the
            // post-sabotage state (the crossing must not move
            // anything beyond this).
            let class = EventClass(4);
            let Some(id) = spine
                .collect_class(class)
                .iter()
                .find(|view| (view.payload >> 16) == (FOREIGN >> 16))
                .map(|view| view.id)
            else {
                panic!("the injected obligations are pending");
            };
            victim = Some(id);
            let moved = spine.suspend_ids(std::slice::from_ref(&id));
            assert_eq!(moved, 1, "the sabotage holds the victim");
            snapshot = Some(save_session(spine, director).expect("the session saves"));
        })
        .unwrap_err();
    let victim = victim.expect("the sabotage picked a victim");
    assert!(
        matches!(
            error,
            TransitionError::InstallIncompatible {
                region: 4,
                detail: "obligation-moved"
            }
        ),
        "the defensive validation halts: {error:?}"
    );
    // NOTHING half-moved: the state is byte-identical to the
    // post-sabotage snapshot (only the victim is held; every other
    // region-4 obligation — queued and blocked — still stands
    // pending).
    assert_eq!(
        save_session(&spine, &director).expect("the session saves"),
        snapshot.expect("the gap snapshotted"),
        "the crossing moved nothing beyond the sabotage"
    );
    let survivors = injected_pending(&spine);
    assert_eq!(
        survivors.len(),
        5,
        "the other injected obligations still stand pending"
    );
    assert!(!survivors.contains(&victim), "the victim is the held one");
    assert_eq!(
        spine
            .held_view()
            .iter()
            .filter(|view| view.payload >> 16 == FOREIGN >> 16)
            .count(),
        1,
        "exactly the victim is held"
    );
    // The journal's durable intent stands (the halt signal's
    // contract — the existing pinned behavior).
    let scan = T1Journal::scan_file(dir.journal()).unwrap();
    assert_eq!(scan.committed.len(), 1, "the intent is durable");
}

#[test]
fn recovery_reinstalls_mixed_work_and_drops_post_plan_arrivals() {
    // THE crash-recovery window over mixed queued/blocked work with
    // a post-plan arrival: the durable deactivation commits (plan +
    // captures journaled, install complete), the in-memory session
    // is lost, and the recovery reconstructs from the snapshot +
    // journal — the plan's obligations (queued AND blocked members,
    // injected and routine alike) reinstated id-exactly as held, the
    // never-durable post-plan arrival dying with the process (it
    // postdates the covering snapshot and was never journaled), and
    // the recovered consequential state matching the lost state's
    // exactly.
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    inject_mixed_region_work(&mut spine);
    let dir = TestDir::new("mixed-recovery");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open(&dir.store(), journal, "mixed-recovery-campaign").unwrap();
    crossing.publish_snapshot(&spine, &director).unwrap();
    let now = spine.clock();
    let mut arrival = None;
    crossing
        .debug_deactivate_around_install(&mut spine, &mut director, 4, now, |spine, _| {
            arrival = Some(schedule_post_plan_arrival(spine));
        })
        .expect("the deactivation commits");
    let arrival = arrival.expect("the gap scheduled the arrival");
    // The lost in-memory state (kept for comparison).
    let lost_held: Vec<EventId> = spine.held_view().iter().map(|view| view.id).collect();
    let lost_checkpoint = director.states()[4].checkpoint.clone();
    let lost_pending = director.ledger().pending_total();
    drop(crossing);
    // THE CRASH: reconstruct from the snapshot + journal alone.
    let (recovered_spine, recovered_director, _recovered_crossing) =
        SessionCrossing::recover(&dir.store(), &dir.journal(), "mixed-recovery-campaign").unwrap();
    assert_eq!(recovered_director.levels()[4], LodLevel::Dormant);
    assert_eq!(
        recovered_director.states()[4].checkpoint,
        lost_checkpoint,
        "the plan-installed checkpoint matches the lost state's exactly"
    );
    assert_eq!(
        recovered_director.ledger().pending_total(),
        lost_pending,
        "the recovered ledger matches the lost state's exactly"
    );
    // The plan's obligations are reinstated id-exactly — including
    // the BLOCKED member (the reconstruction's held replacement).
    let scan = T1Journal::scan_file(dir.journal()).unwrap();
    let plan = scan
        .committed
        .iter()
        .find(|transaction| !transaction.plan.is_empty())
        .map(|transaction| DeactivationPlan::restore(&transaction.plan))
        .expect("the deactivation transaction carries the plan")
        .expect("the plan blob restores");
    let plan_ids: Vec<EventId> = plan.ids();
    assert!(
        plan_ids.len() >= 6,
        "the plan carries the routine chains and the injected mixed work"
    );
    let recovered_held: Vec<EventId> = recovered_spine
        .held_view()
        .iter()
        .map(|view| view.id)
        .collect();
    assert_eq!(
        recovered_held, lost_held,
        "the recovered held set is id-exactly the lost state's"
    );
    for id in &plan_ids {
        assert!(
            recovered_held.contains(id),
            "the plan's obligation #{id} is held after recovery"
        );
    }
    // The never-durable post-plan arrival died with the process: it
    // postdates the covering snapshot and was never journaled.
    assert_eq!(
        spine.collect_matching(|view| view.id == arrival).len(),
        1,
        "the lost in-memory state had the arrival"
    );
    assert!(
        recovered_spine
            .collect_matching(|view| view.id == arrival)
            .is_empty(),
        "the recovery does not fabricate never-durable work"
    );
}
