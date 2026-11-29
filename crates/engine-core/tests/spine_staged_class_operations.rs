//! SIM-04 (project review simulation, finding 4): the durable
//! crossing's class-keyed operations — the SOURCE-DERIVED desired
//! contracts, asserted at the public spine surface:
//!
//! * a **read-only class query** ([`Spine::collect_class`]) that
//!   answers the six-phase protocol's preparation enumeration from
//!   the warmed class membership and keyed lanes, preserving the
//!   generic form's canonical `(due, seq)` output EXACTLY (the
//!   plan blob's obligation order is a frozen canonical form);
//! * an **explicit preparation boundary** ([`Spine::warm_class_index`])
//!   that warms the lazily maintained index ahead of the crossing's
//!   phases — idempotent and wire-invisible;
//! * a **membership probe**
//!   ([`Spine::class_membership_pending`]) that validates a staged
//!   plan's obligations against the warmed membership by their
//!   canonical `(due, seq)` keys — never re-enumerating the region;
//! * a **staged exact-ID suspension** ([`Spine::suspend_ids_staged`])
//!   that validates EVERY requested id and its pending membership
//!   BEFORE moving any of them (the capture-refusal discipline:
//!   a refusal moves nothing, never a half-installed batch), then
//!   moves exactly the requested ids through keyed lookups.
//!
//! Every equivalence here is EXACT: the read-only query's output,
//! the staged suspension's held set, the canonical save bytes, the
//! statistics, and the post-resumption behavior are asserted equal
//! to the GENERIC forms' ([`Spine::collect_matching`],
//! [`Spine::suspend_ids`]) on twin spines built by identical
//! construction sequences — the generic stateful predicates and
//! their canonical visitation contract stay available and
//! untouched (the audit's requirement), and these batteries pin
//! that routing the crossing to the indexed forms changes no
//! observable at all.

use engine_core::{Decoder, Encoder, SaveError, SaveWorld};
use engine_core::{
    Diagnostics, Event, EventClass, EventId, EventSpec, ExecCtx, Field, Fingerprinter, Level,
    ObligationLocation, ObligationView, Schedule, Spine, Tick, World,
};

/// The target class the fixtures center (the "region" the staged
/// plan names — opaque to the spine, the crossing's own mapping).
const TARGET: EventClass = EventClass(7);

/// Minimal recording world: records payloads in execution order.
/// No follow-ups — these tests exercise the class-keyed suspension
/// mechanics only (the `suspension.rs` fixture shape).
struct RecordingWorld {
    executed: Vec<u64>,
}

impl RecordingWorld {
    fn new() -> Self {
        RecordingWorld {
            executed: Vec::new(),
        }
    }
}

impl World for RecordingWorld {
    fn execute(&mut self, event: &Event, _ctx: &mut ExecCtx) {
        self.executed.push(event.payload);
    }

    fn fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str("engine-core-staged-class-operations/world/1");
        fp.write_usize(self.executed.len());
        for payload in &self.executed {
            fp.write_u64(*payload);
        }
    }
}

impl SaveWorld for RecordingWorld {
    const SAVE_DOMAIN: &'static str = "engine-core-staged-class-operations/world/1";

    fn save(&self, enc: &mut Encoder) {
        enc.write_count(self.executed.len());
        for payload in &self.executed {
            enc.write_u64(*payload);
        }
    }

    fn restore(dec: &mut Decoder) -> Result<Self, SaveError> {
        const SECTION: &str = "staged-class-operations";
        let count = dec.read_count(1_000_000, SECTION, "recorded")?;
        let count = usize::try_from(count).expect("the count fits usize");
        let mut executed = Vec::with_capacity(count);
        for _ in 0..count {
            executed.push(dec.read_u64()?);
        }
        Ok(RecordingWorld { executed })
    }
}

/// A logical-time spec with an explicit class, lane, and payload.
fn spec(class: EventClass, field: Field, due: u64, payload: u64) -> EventSpec {
    EventSpec::new(class, Schedule::AtLogicalTime { due: Tick(due) }, payload).in_field(field)
}

/// The target class's key tuples in the generic enumeration's
/// canonical order — the comparison key for every output-equality
/// assertion (id, due, lane, and location are the whole observable
/// identity of a collected obligation).
fn view_keys(views: &[ObligationView<'_>]) -> Vec<(u64, u64, Field, ObligationLocation)> {
    views
        .iter()
        .map(|view| (view.id.seq, view.due.0, view.field, view.location))
        .collect()
}

/// The mixed-population fixture — the audit's crossing scenario in
/// miniature: the target class owns queued members in BOTH lanes and
/// one BLOCKED member (parked at its own due on an unmet cross-class
/// dependency — the crossing's mixed queued/blocked plan shape),
/// beside unrelated classes' queued work. Nothing executes inside
/// the fixture (the dependent parks instead; every other due is
/// far-future), so the statistics stand at zero executions.
fn mixed_fixture() -> Spine<RecordingWorld> {
    let mut spine = Spine::with_reservation(RecordingWorld::new(), 100, 50);
    // An unexecuted prerequisite for the blocked target member.
    let gate = spine
        .schedule(spec(EventClass(2), Field::Near, 9_000, 900))
        .expect("fixture scheduling is valid");
    // The target class: queued near, queued far, and one dependent
    // that parks blocked on the gate when it comes due.
    for i in 0..6u64 {
        spine
            .schedule(spec(TARGET, Field::Near, 5_000 + i * 3, 100 + i))
            .expect("fixture scheduling is valid");
    }
    for i in 0..4u64 {
        spine
            .schedule(spec(TARGET, Field::Far, 5_000 + i * 5, 200 + i))
            .expect("fixture scheduling is valid");
    }
    spine
        .schedule(spec(TARGET, Field::Near, 2, 300).with_dependencies(vec![gate]))
        .expect("fixture scheduling is valid");
    // Unrelated queued work in both lanes.
    for i in 0..10u64 {
        let class = EventClass(u16::try_from(3 + i % 4).expect("class fits u16"));
        spine
            .schedule(spec(
                class,
                if i.is_multiple_of(2) {
                    Field::Near
                } else {
                    Field::Far
                },
                4_000 + i,
                400 + i,
            ))
            .expect("fixture scheduling is valid");
    }
    // Park the dependent: it comes due at tick 2 with its
    // prerequisite (due 9_000) unexecuted — the run's own park path
    // blocks it, exactly the cross-region shape the crossing
    // suspends from the blocked set.
    spine.run_ticks(3);
    spine
}

/// The id list a staged plan would carry — the target class's
/// currently-pending obligations, id-exactly (the preparation
/// query's output is the plan's obligation set).
fn plan_ids(spine: &Spine<RecordingWorld>) -> Vec<EventId> {
    spine
        .collect_matching(|view| view.class == TARGET)
        .iter()
        .map(|view| view.id)
        .collect()
}

#[test]
fn class_query_matches_the_generic_enumeration_exactly() {
    // THE output-equivalence contract: the read-only class query's
    // answer is EXACTLY the generic predicate enumeration's — same
    // obligations, same canonical (due, seq) order, same lanes and
    // locations — on the warm (indexed) spine AND on the cold
    // (never-warmed) spine whose scan fallback must agree too.
    let shapes: Vec<(&str, Spine<RecordingWorld>)> = vec![
        ("mixed", mixed_fixture()),
        ("empty-class", {
            let mut spine = mixed_fixture();
            let ids: Vec<EventId> = spine
                .collect_matching(|view| view.class == TARGET)
                .iter()
                .map(|view| view.id)
                .collect();
            for id in ids {
                let _ = spine.suspend_ids(std::slice::from_ref(&id));
            }
            spine
        }),
        ("only-blocked", {
            let mut spine = mixed_fixture();
            let ids: Vec<EventId> = spine
                .collect_matching(|view| {
                    view.class == TARGET && view.location == ObligationLocation::Queued
                })
                .iter()
                .map(|view| view.id)
                .collect();
            for id in ids {
                let _ = spine.suspend_ids(std::slice::from_ref(&id));
            }
            spine
        }),
        ("post-arrival", {
            let mut spine = mixed_fixture();
            spine
                .schedule(spec(TARGET, Field::Near, 4_500, 999))
                .expect("the arrival schedules");
            spine
        }),
    ];
    for (label, spine) in shapes {
        // The COLD spine first: the scan fallback must agree with
        // the generic form byte-for-byte before anything warms.
        // (The key tuples are copied out — owned — before the spine
        // moves into its warmed continuation below.)
        let generic_cold_keys = view_keys(&spine.collect_matching(|view| view.class == TARGET));
        let indexed_cold_keys = view_keys(&spine.collect_class(TARGET));
        assert_eq!(
            indexed_cold_keys, generic_cold_keys,
            "{label}: the cold (unwarmed) class query matches the generic enumeration"
        );
        // Then the WARM spine: the membership-driven form must agree
        // with the generic form on the SAME state.
        let mut warmed = spine;
        warmed.warm_class_index();
        let generic_warm_keys = view_keys(&warmed.collect_matching(|view| view.class == TARGET));
        let indexed_warm_keys = view_keys(&warmed.collect_class(TARGET));
        assert_eq!(
            indexed_warm_keys, generic_warm_keys,
            "{label}: the warmed class query matches the generic enumeration"
        );
        // And the warm and cold answers agree with each other.
        assert_eq!(
            indexed_warm_keys, indexed_cold_keys,
            "{label}: warming changes no collected obligation"
        );
        // The save→restore boundary: a restored spine resumes cold
        // (the index is wire-invisible), and its query still agrees.
        let bytes = warmed.save_bytes();
        let restored: Spine<RecordingWorld> = Spine::restore(&bytes, Diagnostics::new(Level::Off))
            .expect("the fixture spine restores");
        assert_eq!(
            view_keys(&restored.collect_class(TARGET)),
            indexed_warm_keys,
            "{label}: the restored spine's class query matches the live spine's"
        );
    }
}

#[test]
fn class_query_emits_canonical_due_seq_order() {
    // The named contract, directly: the query's output is strictly
    // ascending in the spine's priority key `(due, seq)` — the plan
    // blob's obligation order is canonical by definition, so the
    // indexed form may not perturb it.
    let mut spine = mixed_fixture();
    spine.warm_class_index();
    let collected = spine.collect_class(TARGET);
    let keys: Vec<(u64, u64)> = collected
        .iter()
        .map(|view| (view.due.0, view.id.seq))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(keys, sorted, "the class query emits (due, seq) ascending");
    assert_eq!(
        keys.len(),
        spine.collect_matching(|view| view.class == TARGET).len(),
        "the class query collects every pending member of the class"
    );
}

#[test]
fn class_query_is_read_only() {
    // The six-phase protocol's phase-2 discipline: the preparation
    // query mutates NOTHING — no suspension, no accounting, no
    // fingerprint movement, no wire-visible change — warm or cold.
    let mut spine = mixed_fixture();
    let before = spine.save_bytes();
    let engine_before = spine.engine_fingerprint();
    let lanes_before = spine.lane_state_fingerprint();
    let held_before = spine.held_fingerprint();
    let stats_before = spine.stats();
    spine.warm_class_index();
    let _ = spine.collect_class(TARGET);
    let _ = spine.collect_class(EventClass(404));
    assert_eq!(spine.save_bytes(), before, "the save bytes are unchanged");
    assert_eq!(spine.engine_fingerprint(), engine_before);
    assert_eq!(spine.lane_state_fingerprint(), lanes_before);
    assert_eq!(spine.held_fingerprint(), held_before);
    assert_eq!(spine.stats().scheduled, stats_before.scheduled);
    assert_eq!(spine.stats().executed, stats_before.executed);
    assert_eq!(spine.held_count(), 0, "nothing was suspended");
}

#[test]
fn warm_boundary_is_idempotent_and_wire_invisible() {
    // The explicit preparation boundary: warming twice is the same
    // state as warming once, the warm never reaches the wire, and
    // the warmed spine's answers are the cold spine's (the index is
    // a derived structure, not state).
    let mut spine = mixed_fixture();
    let cold_bytes = spine.save_bytes();
    spine.warm_class_index();
    spine.warm_class_index();
    assert_eq!(spine.save_bytes(), cold_bytes, "warming is wire-invisible");
    let cold_answer = {
        let twin = mixed_fixture();
        view_keys(&twin.collect_class(TARGET))
    };
    assert_eq!(
        view_keys(&spine.collect_class(TARGET)),
        cold_answer,
        "the warmed answer is the cold answer"
    );
    // A warmed-then-restored spine still restores to the cold form
    // and answers identically after its own re-warm.
    let mut restored: Spine<RecordingWorld> =
        Spine::restore(&spine.save_bytes(), Diagnostics::new(Level::Off))
            .expect("the warmed spine restores");
    restored.warm_class_index();
    assert_eq!(
        view_keys(&restored.collect_class(TARGET)),
        cold_answer,
        "the restored+rewarmed answer is the cold answer"
    );
}

#[test]
fn membership_probe_is_exact_against_the_enumeration() {
    // The staged plan's presence validation, as a contract on ONE
    // key: every (due, seq) the enumeration currently holds is a
    // member; every other shape — a held id, an executed id, an
    // absent id, a foreign class's id, the right id under a wrong
    // due — is not (the obligation-moved refusal's exact trigger).
    let mut spine = mixed_fixture();
    spine.warm_class_index();
    // Copy the member keys out first (the probe loop below suspends
    // one of them, which needs the spine mutably).
    let member_keys: Vec<(EventId, Tick)> = spine
        .collect_class(TARGET)
        .iter()
        .map(|view| (view.id, view.due))
        .collect();
    let blocked_keys: Vec<(EventId, Tick)> = spine
        .collect_class(TARGET)
        .iter()
        .filter(|view| view.location == ObligationLocation::Blocked)
        .map(|view| (view.id, view.due))
        .collect();
    assert_eq!(member_keys.len(), 11, "the fixture holds target members");
    assert_eq!(
        blocked_keys.len(),
        1,
        "the fixture holds one blocked member"
    );
    for (id, due) in &member_keys {
        assert!(
            spine.class_membership_pending(TARGET, *due, *id),
            "the pending member ({}, #{}) probes true",
            due.0,
            id.seq
        );
        let wrong_due = Tick(due.0 + 1);
        assert!(
            !spine.class_membership_pending(TARGET, wrong_due, *id),
            "the right id under a wrong due probes false (the key is exact)"
        );
    }
    for (id, due) in &blocked_keys {
        assert!(
            spine.class_membership_pending(TARGET, *due, *id),
            "a blocked member probes true (the plan may suspend it)"
        );
    }
    // A held id (suspended out of the pending membership) — pick a
    // QUEUED member so the blocked member stays for the check above.
    let (held_victim, held_due) = member_keys
        .iter()
        .find(|(id, _)| !blocked_keys.iter().any(|(blocked, _)| blocked == id))
        .copied()
        .expect("a queued member exists");
    assert_eq!(spine.suspend_ids(std::slice::from_ref(&held_victim)), 1);
    assert!(
        !spine.class_membership_pending(TARGET, held_due, held_victim),
        "a held id probes false (held is not pending)"
    );
    // An executed id.
    let mut ticking = mixed_fixture();
    ticking.warm_class_index();
    let early = ticking
        .schedule(spec(TARGET, Field::Near, 1, 5_555))
        .expect("the early member schedules");
    ticking.run_ticks(3);
    assert!(
        !ticking.class_membership_pending(TARGET, Tick(1), early),
        "an executed id probes false"
    );
    // An absent id.
    assert!(
        !spine.class_membership_pending(TARGET, Tick(5_000), EventId { seq: u64::MAX }),
        "an absent id probes false"
    );
    // A foreign class's pending member.
    let foreign: Vec<(EventId, Tick)> = spine
        .collect_matching(|view| view.class == EventClass(3))
        .iter()
        .map(|view| (view.id, view.due))
        .collect();
    assert!(!foreign.is_empty(), "the fixture holds foreign members");
    assert!(
        !spine.class_membership_pending(TARGET, foreign[0].1, foreign[0].0),
        "a foreign class's member probes false for the target class"
    );
}

#[test]
fn staged_suspend_moves_exactly_what_the_generic_form_moves() {
    // THE staged-install equivalence: on twin spines built by the
    // identical sequence, the staged exact-ID suspension and the
    // generic id form move the SAME obligations to the SAME held
    // set, leaving the SAME canonical state — save bytes (which
    // cover both lanes, the blocked and held sets, and every
    // statistics counter), the held views, and the fingerprints all
    // identical — and the full resume leg agrees afterwards (the
    // blocked member's waiting_on cleanup parity: the resumed
    // twin re-parks identically and both run to the same outcome).
    let mut generic = mixed_fixture();
    let mut indexed = mixed_fixture();
    assert_eq!(generic.save_bytes(), indexed.save_bytes());
    let ids = plan_ids(&generic);
    assert_eq!(ids.len(), 11, "six near, four far, one blocked");
    let generic_moved = generic.suspend_ids(&ids);
    let indexed_moved = indexed
        .suspend_ids_staged(&ids)
        .expect("every requested id is pending");
    assert_eq!(generic_moved, indexed_moved, "both forms move the count");
    assert_eq!(generic_moved, 11);
    assert_eq!(generic.save_bytes(), indexed.save_bytes());
    let generic_held: Vec<(u64, u64)> = generic
        .held_view()
        .iter()
        .map(|view| (view.id.seq, view.due.0))
        .collect();
    let indexed_held: Vec<(u64, u64)> = indexed
        .held_view()
        .iter()
        .map(|view| (view.id.seq, view.due.0))
        .collect();
    assert_eq!(indexed_held, generic_held, "the held sets agree");
    assert_eq!(generic.held_count(), indexed.held_count());
    assert_eq!(generic.engine_fingerprint(), indexed.engine_fingerprint());
    assert_eq!(
        generic.lane_state_fingerprint(),
        indexed.lane_state_fingerprint()
    );
    assert_eq!(generic.held_fingerprint(), indexed.held_fingerprint());
    // The resume leg: everything back, the blocked member re-parks
    // through the SAME registration state, and both twins run to
    // completion identically (the waiting_on parity proof).
    assert_eq!(
        generic.resume_matching(|_| true),
        indexed.resume_matching(|_| true)
    );
    assert_eq!(generic.save_bytes(), indexed.save_bytes());
    generic.run_ticks(10_000);
    indexed.run_ticks(10_000);
    assert_eq!(generic.save_bytes(), indexed.save_bytes());
    assert_eq!(
        generic.engine_fingerprint(),
        indexed.engine_fingerprint(),
        "the resumed twins execute to the identical outcome"
    );
    assert_eq!(generic.world().executed, indexed.world().executed);
}

#[test]
fn staged_suspend_validates_all_ids_before_moving_any() {
    // THE capture-refusal discipline, at the spine surface: the
    // staged operation validates EVERY requested id — and its
    // pending membership — BEFORE moving any of them. A list with
    // one invalid id refuses with that id, having moved NOTHING:
    // the held set, the lanes, the blocked set, the statistics, and
    // the canonical bytes all stand exactly where they stood. Each
    // refusal shape is the crossing's own defensive-failure class
    // (the obligation that left the plan's membership between
    // preparation and install).
    for case in ["held", "executed", "absent", "duplicate", "first-invalid"] {
        let mut spine = mixed_fixture();
        spine.warm_class_index();
        let ids = plan_ids(&spine);
        let (list, refusal, retry_count) = match case {
            "held" => {
                let victim = ids[0];
                assert_eq!(spine.suspend_ids(std::slice::from_ref(&victim)), 1);
                let mut list = ids.clone();
                list.push(victim);
                // The victim is held now, so the clean retry set is
                // the plan's ids WITHOUT it.
                let retry: Vec<EventId> = ids.iter().copied().filter(|id| *id != victim).collect();
                (list, victim, retry)
            }
            "executed" => {
                let early = spine
                    .schedule(spec(TARGET, Field::Near, 1, 5_555))
                    .expect("the early member schedules");
                spine.run_ticks(3);
                let mut list = ids.clone();
                list.push(early);
                (list, early, ids)
            }
            "absent" => {
                let ghost = EventId { seq: u64::MAX };
                let mut list = ids.clone();
                list.push(ghost);
                (list, ghost, ids)
            }
            "duplicate" => {
                let mut list = ids.clone();
                list.push(ids[2]);
                (list, ids[2], ids)
            }
            "first-invalid" => {
                // The invalid id FIRST: the refusal names it before
                // any valid id is considered (fail-visible at the
                // earliest divergence, never a partial batch).
                let ghost = EventId { seq: u64::MAX - 1 };
                let mut list = vec![ghost];
                list.extend(ids.iter().copied());
                (list, ghost, ids)
            }
            _ => unreachable!("the case set is closed"),
        };
        let before_bytes = spine.save_bytes();
        let before_held = spine.held_count();
        let before_pending = spine.pending_count();
        let before_blocked = spine.blocked_count();
        let before_stats = spine.stats();
        let error = spine
            .suspend_ids_staged(&list)
            .expect_err("the staged suspension refuses the invalid list");
        assert_eq!(
            error, refusal,
            "{case}: the refusal names the first invalid id (nothing moved)"
        );
        assert_eq!(spine.save_bytes(), before_bytes, "{case}: nothing moved");
        assert_eq!(spine.held_count(), before_held, "{case}: nothing held");
        assert_eq!(spine.pending_count(), before_pending, "{case}: lanes stand");
        assert_eq!(
            spine.blocked_count(),
            before_blocked,
            "{case}: blocked stand"
        );
        assert_eq!(
            spine.stats().scheduled,
            before_stats.scheduled,
            "{case}: the statistics stand"
        );
        // The refused spine still serves the full staged suspension
        // of the VALID set afterwards — a refusal is a clean abort,
        // never a poisoned state.
        let moved = spine
            .suspend_ids_staged(&retry_count)
            .expect("the valid set still suspends after a refusal");
        let expected = u32::try_from(retry_count.len()).expect("the count fits u32");
        assert_eq!(
            moved, expected,
            "{case}: the clean retry moves the whole valid set"
        );
    }
}

#[test]
fn staged_suspend_survives_post_plan_arrivals() {
    // The crossing's gap shape: work scheduled AFTER the plan's
    // preparation (between collection and install) is NOT the
    // plan's business — the staged suspension moves exactly the
    // plan's ids, the arrivals keep their pending state, and the
    // result matches the generic form's on the identical twin.
    let mut generic = mixed_fixture();
    let mut indexed = mixed_fixture();
    let ids = plan_ids(&generic);
    // The post-plan arrivals: same class and foreign classes, both
    // lanes — scheduled on both twins identically after collection.
    for spine in [&mut generic, &mut indexed] {
        spine
            .schedule(spec(TARGET, Field::Far, 6_000, 700))
            .expect("the same-class arrival schedules");
        spine
            .schedule(spec(EventClass(9), Field::Near, 6_100, 701))
            .expect("the foreign arrival schedules");
    }
    assert_eq!(generic.suspend_ids(&ids), 11);
    assert_eq!(
        indexed
            .suspend_ids_staged(&ids)
            .expect("the plan ids are all pending"),
        11
    );
    assert_eq!(generic.save_bytes(), indexed.save_bytes());
    // The arrivals survived on both twins, still pending.
    for spine in [&generic, &indexed] {
        let arrivals: Vec<u64> = spine
            .collect_matching(|view| view.payload == 700 || view.payload == 701)
            .iter()
            .map(|view| view.payload)
            .collect();
        assert_eq!(arrivals, vec![700, 701], "the arrivals stand queued");
    }
    assert_eq!(generic.engine_fingerprint(), indexed.engine_fingerprint());
}

#[test]
fn staged_suspend_on_an_empty_set_moves_nothing() {
    // The empty-scratch deactivation's shape: an empty plan
    // journals nothing and suspends nothing — the staged form's
    // empty set is a clean zero (the generic form's own answer).
    let mut generic = mixed_fixture();
    let mut indexed = mixed_fixture();
    assert_eq!(generic.suspend_ids(&[]), 0);
    assert_eq!(
        indexed
            .suspend_ids_staged(&[])
            .expect("the empty set is valid"),
        0
    );
    assert_eq!(generic.save_bytes(), indexed.save_bytes());
    assert_eq!(indexed.held_count(), 0);
}
