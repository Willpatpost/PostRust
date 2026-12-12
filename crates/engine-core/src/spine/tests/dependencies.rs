use super::*;

// ------------------------------------- B01 accounting tests (P2 L3)

/// THE ADVERSARIAL FAN-IN PARKING STORM (B01's mass due-blocked
/// moves): 600 due events blocked on one far-future prerequisite
/// at budget 100 (housekeeping allowance 150 per phase). The bound
/// rate-limits parking to the allowance — 150 parks per drain
/// phase, 300 per tick across the guaranteed and redistribution
/// phases, never 600 in one drain as today — with the un-parked
/// events staying QUEUED under their original `(due, seq)` (never
/// dropped, each later retry a counted unit), the exhaustion
/// observable in the non-fingerprinted lane report and totals
/// while the execution budget never binds (zero executions, zero
/// `budget_exhausted_ticks` — the clean discrimination between
/// the two exhaustion classes), and every event still parking
/// exactly once across the deferral, with no deadlock.
#[test]
fn adversarial_parking_storm_is_housekeeping_bounded() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        100,
    );
    let prereq = spine.schedule(spec(0, Field::Near, 100, 9999)).unwrap();
    for i in 0..600u64 {
        spine
            .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
            .unwrap();
    }
    // Tick 1: exactly the two phases' allowances park (150 + 150);
    // the other 300 stay queued due — today's unbounded drain
    // parks all 600 in the first phase.
    spine.run_tick();
    assert_eq!(spine.blocked_count(), 150 + 150);
    assert_eq!(
        spine.pending_count(),
        301,
        "the 300 un-drained waiters stay queued (plus the not-yet-due prerequisite), never dropped"
    );
    assert_eq!(spine.stats().executed, 0);
    assert_eq!(
        spine.stats().budget_exhausted_ticks,
        0,
        "the execution budget never bound — the housekeeping class discriminates"
    );
    assert!(spine.lane_report().housekeeping_exhausted);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 1);
    remaining_counts_match_full_revalidation(&spine);
    // Tick 2: the parking completes (the final phase parks into an
    // emptying queue); the (due, seq) order was untouched, so the
    // parking proceeded in ascending seq.
    spine.run_tick();
    assert_eq!(
        spine.blocked_count(),
        600,
        "the deferral parks everyone eventually"
    );
    assert_eq!(
        spine.pending_count(),
        1,
        "only the not-yet-due prerequisite remains queued"
    );
    assert_eq!(
        spine.stats().blocked_transitions,
        600,
        "each event parked exactly once — retries park, never re-park"
    );
    assert_eq!(spine.stats().executed, 0);
    remaining_counts_match_full_revalidation(&spine);
    // Ticks 3-9: the blocked set is passive — no due queued work,
    // no housekeeping, no exhaustion signal, per-tick report reset.
    spine.run_ticks(7);
    assert_eq!(
        spine.lane_totals().housekeeping_exhausted_ticks,
        2,
        "ticks 1-2 only"
    );
    assert!(!spine.lane_report().housekeeping_exhausted);
    // The release at the prerequisite's due: one atomic storm,
    // then the deferred executions under the execution cap alone
    // (popping an executable event is the execution's own cost,
    // not housekeeping) — progress to completion, no deadlock.
    spine.run_to_completion(120);
    assert_eq!(spine.stats().executed, 601);
    let mut expected = vec![9999u64];
    expected.extend(0..600);
    assert_eq!(
        spine.world().executed,
        expected,
        "canonical (due, seq) order preserved through the deferral"
    );
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 3);
}

/// THE ADVERSARIAL FAN-OUT RELEASE STORM (B01's thundering herd on
/// one prerequisite): 600 parked waiters released by a single
/// execution against a 150-unit allowance. The release itself
/// completes ATOMICALLY (E-10 synchrony — every registered waiter
/// receives its remaining-count decrement; a half-released herd
/// would strand the derived invariant), the drain then stops on
/// the exhausted allowance with the unblocked waiters still queued
/// under their original `(due, seq)`, and the deferred waiters
/// execute over subsequent ticks in canonical order. On a pure
/// release storm the execution budget co-fires (a 600-storm at
/// budget 100 fills the cap through redistribution even as each
/// phase's drain stops) — the clean hk-vs-budget discrimination is
/// the parking storm's zero-execution shape above.
#[test]
fn adversarial_release_storm_is_atomic_bounded_and_deferred() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        100,
    );
    let prereq = spine.schedule(spec(0, Field::Near, 10, 9999)).unwrap();
    for i in 0..600u64 {
        spine
            .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
            .unwrap();
    }
    // Ticks 1-2: the parking storm rate-limits (300 + 300); by
    // tick 2 all 600 are parked.
    spine.run_ticks(2);
    assert_eq!(spine.blocked_count(), 600);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 2);
    remaining_counts_match_full_revalidation(&spine);
    // Ticks 3-9: quiet (the blocked set is passive).
    spine.run_ticks(7);
    // Tick 10: the prerequisite pops (the only due queued work)
    // and executes; its atomic release touches all 600 waiters —
    // and executes; its atomic release touches all 600 waiters —
    // 600 housekeeping units against the 150 allowance — so the
    // guaranteed phase stops before popping a single unblocked
    // waiter; the redistribution phase (a fresh allowance) then
    // drains 99 under the execution cap. Nothing was dropped and
    // nobody stayed blocked.
    spine.run_tick();
    assert_eq!(spine.stats().executed, 1 + 99);
    assert_eq!(
        spine.blocked_count(),
        0,
        "the storm unblocked completely — the release is atomic"
    );
    assert_eq!(
        spine.pending_count(),
        501,
        "the unblocked waiters the allowance deferred stay queued (600 minus the 99 drained)"
    );
    assert!(spine.lane_report().housekeeping_exhausted);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 3);
    remaining_counts_match_full_revalidation(&spine);
    // Ticks 11-16: the deferred waiters execute under the
    // execution cap alone, in ascending (due, seq) order (the
    // last tick drains the final one).
    spine.run_ticks(6);
    assert_eq!(spine.stats().executed, 601);
    let mut expected = vec![9999u64];
    expected.extend(0..600);
    assert_eq!(spine.world().executed, expected);
    assert!(
        !spine.lane_report().housekeeping_exhausted,
        "clean ticks are not exhausted"
    );
}

/// THE HEALTHY RATIO NEVER TRIPS: the E-8 sustained shape — a
/// dependency graph whose housekeeping stays near one unit per
/// event against an execution budget the events saturate — drains
/// exactly as before (the design's acceptance: same executions,
/// same dues). 1000 waiters on one prerequisite at budget 1100
/// (allowance 1650): all 1000 park in one tick, and the release
/// plus all 1000 executions complete within the SAME tick — the
/// pre-B01 behavior, bit for bit.
#[test]
fn healthy_ratio_never_trips_the_allowance() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        1100,
    );
    let prereq = spine.schedule(spec(0, Field::Near, 2, 9999)).unwrap();
    for i in 0..1000u64 {
        spine
            .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
            .unwrap();
    }
    spine.run_tick();
    assert_eq!(
        spine.blocked_count(),
        1000,
        "a healthy tick parks everything — no rate limit"
    );
    assert!(!spine.lane_report().housekeeping_exhausted);
    assert_eq!(spine.stats().executed, 0);
    spine.run_tick();
    assert_eq!(
        spine.stats().executed,
        1001,
        "the release and all executions complete in one tick, as before"
    );
    assert_eq!(spine.blocked_count(), 0);
    assert_eq!(spine.stats().budget_exhausted_ticks, 0);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 0);
    remaining_counts_match_full_revalidation(&spine);
}

/// The derived counter's edge cases (the design's list): repeated
/// dependency ids count ONCE (the registration dedup — a naive
/// per-list count would strand the waiter at a value its single
/// prerequisite execution could never reach); a HELD dependency is
/// unfinished, not executed, so it keeps the count above zero
/// (held is not execution — the complement rule); and a dependency
/// that executed while the waiter was still QUEUED is simply
/// absent from the count (registration, and counting, happen only
/// at park).
#[test]
fn duplicate_and_held_dependencies_count_correctly() {
    let mut spine = Spine::new(NoopWorld, 100);
    let dup_a = spine.schedule(spec(0, Field::Near, 5, 0)).unwrap();
    let dup_b = spine.schedule(spec(0, Field::Near, 6, 0)).unwrap();
    let held = spine.schedule(spec(0, Field::Near, 50, 0)).unwrap();
    let late = spine.schedule(spec(0, Field::Near, 20, 0)).unwrap();
    // Deps [X, X, Y]: the duplicate counts once — 2, not 3.
    let dup_waiter = spine
        .schedule(dep_spec(1, Field::Near, 1, 0, vec![dup_a, dup_a, dup_b]))
        .unwrap();
    // Deps [X, H] with H suspended before the waiter parks: held
    // is unmet — 2.
    let held_waiter = spine
        .schedule(dep_spec(2, Field::Near, 1, 0, vec![dup_a, held]))
        .unwrap();
    // Deps [Y, L] with Y executing at tick 6 while this waiter
    // (due 7) is still queued: only L counts at park — 1.
    let queued_waiter = spine
        .schedule(dep_spec(3, Field::Near, 7, 0, vec![dup_b, late]))
        .unwrap();
    assert_eq!(spine.suspend_matching(|view| view.id == held), 1);

    // Tick 1: the two due-1 waiters park.
    spine.run_tick();
    assert_eq!(spine.blocked_count(), 2);
    assert_eq!(spine.remaining_deps.get(&dup_waiter.seq), Some(&2));
    assert_eq!(spine.remaining_deps.get(&held_waiter.seq), Some(&2));
    remaining_counts_match_full_revalidation(&spine);

    // Tick 5: X executes — ONE decrement per waiter (X's waiter
    // list holds each waiter once, the dedup), never two for the
    // duplicated id.
    spine.run_ticks(4);
    assert_eq!(spine.remaining_deps.get(&dup_waiter.seq), Some(&1));
    assert_eq!(
        spine.remaining_deps.get(&held_waiter.seq),
        Some(&1),
        "held is not executed — the waiter stays blocked at a positive count"
    );
    assert_eq!(spine.blocked_count(), 2);
    remaining_counts_match_full_revalidation(&spine);

    // Tick 6: Y executes — the duplicate-dep waiter reaches zero
    // and unblocks (a naive count of 3 would have stranded it at
    // 1 forever: the deadlock the dedup prevents), then executes
    // in the same drain. The queued waiter is not yet due.
    spine.run_tick();
    assert_eq!(spine.remaining_deps.get(&dup_waiter.seq), None);
    assert_eq!(spine.blocked_count(), 1);
    assert_eq!(
        spine.stats().executed,
        3,
        "X, Y, and the unblocked duplicate-dep waiter"
    );

    // Tick 7: the queued waiter parks counting ONLY the still
    // unmet L (Y executed while the waiter was queued — absent
    // from the count).
    spine.run_tick();
    assert_eq!(
        spine.remaining_deps.get(&queued_waiter.seq),
        Some(&1),
        "a dependency executed while the waiter was queued is absent from the count"
    );
    remaining_counts_match_full_revalidation(&spine);

    // Tick 20: L executes — the queued waiter releases. Then
    // resume H and let it execute at its due — the held-dep waiter
    // releases through the O(1) path.
    spine.run_ticks(13);
    assert_eq!(spine.remaining_deps.get(&queued_waiter.seq), None);
    assert_eq!(spine.resume_matching(|view| view.id == held), 1);
    spine.run_ticks(30);
    assert_eq!(spine.remaining_deps.get(&held_waiter.seq), None);
    assert_eq!(spine.blocked_count(), 0);
    assert_eq!(spine.stats().executed, 7);
    assert!(spine.is_executed(held_waiter));
}

/// THE ONE EXISTING-BATTERY DIVERGENCE, CHARACTERIZED: the
/// lanes.rs `shared_prerequisites_release_fanout_once_in_order`
/// fixture's shape — 2048 waiters with duplicated prerequisite ids
/// at budget 127 / reserve 63 — is a 2048:127 housekeeping-to-
/// budget ratio, adversarial by the design's own definition and
/// exactly the shape B01 exists to bound. Under the allowance the
/// parking is rate-limited (567 of 2048 parked within two ticks —
/// the pre-B01 battery pinned 2048 here, the one conscious test
/// update the lane's landing requires), while the fixture's INTENT
/// assertions all hold: the prerequisites execute at their dues,
/// the release fires once with duplicates deduplicated, the
/// deferred waiters execute in canonical `(due, seq)` order to
/// completion, and suspend/resume mid-storm survives.
#[test]
fn release_fanout_stays_once_and_in_order_under_the_allowance() {
    let mut spine = Spine::with_reservation(
        RecordingWorld {
            executed: Vec::new(),
        },
        127,
        63,
    );
    let first = spine.schedule(spec(0, Field::Far, 2, 0)).unwrap();
    let last = spine.schedule(spec(0, Field::Far, 4, 1)).unwrap();
    for payload in 2..2050u64 {
        spine
            .schedule(dep_spec(
                1,
                Field::Near,
                1,
                payload,
                vec![first, last, first],
            ))
            .unwrap();
    }
    spine.run_ticks(2);
    // THE RATE LIMIT (the diverged assertion): not all 2048 parked
    // within two ticks. Conservation is exact — nothing dropped
    // (2050 scheduled minus the one executed prerequisite):
    assert_eq!(spine.blocked_count() + spine.pending_count(), 2049);
    assert!(spine.blocked_count() < 2048);
    assert!(spine.lane_totals().housekeeping_exhausted_ticks >= 1);
    // The two ticks' execution semantics are unchanged:
    assert_eq!(
        spine.world().executed,
        vec![0],
        "the first prerequisite executed at its due, tick 2"
    );
    remaining_counts_match_full_revalidation(&spine);
    // The fixture's own churn: suspend and resume one waiter
    // mid-storm (the blocked arm — the derived counter drops with
    // the blocked entry and recounts at resume).
    assert_eq!(spine.suspend_matching(|v| v.payload == 27), 1);
    assert_eq!(spine.resume_matching(|v| v.payload == 27), 1);
    remaining_counts_match_full_revalidation(&spine);
    // The intent: every obligation executes exactly once, the
    // waiters in canonical order — `[first, last, first]` released
    // once, duplicates deduplicated.
    spine.run_to_completion(40);
    assert_eq!(
        spine.world().executed,
        (0..2050u64).collect::<Vec<_>>(),
        "release fan-out once, in (due, seq) order, to completion"
    );
    assert_eq!(spine.blocked_count(), 0);
    assert_eq!(spine.pending_count(), 0);
}

/// THE SAVE/RESTORE EQUIVALENCE: a spine with a PARTIALLY released
/// blocked event (its derived count mid-decrement) saves, restores,
/// and re-saves byte-identically (the counter is derived, never
/// serialized — the wire format untouched by construction), the
/// restored spine rebuilds the SAME integer, and the two
/// continuations agree on every fingerprint and save byte.
#[test]
fn save_restore_rebuilds_remaining_counts_byte_identically() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    let dep_early = spine.schedule(spec(0, Field::Near, 3, 0)).unwrap();
    let dep_late = spine.schedule(spec(0, Field::Near, 5, 0)).unwrap();
    let waiter = spine
        .schedule(dep_spec(1, Field::Near, 1, 0, vec![dep_early, dep_late]))
        .unwrap();
    // Tick 1: the waiter parks on both (count 2). Tick 3: the
    // early dependency executes — a PARTIAL release, count 1.
    spine.run_ticks(3);
    assert_eq!(spine.remaining_deps.get(&waiter.seq), Some(&1));
    assert_eq!(spine.blocked_count(), 1);
    remaining_counts_match_full_revalidation(&spine);
    let bytes = spine.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(
        restored.save_bytes(),
        bytes,
        "the derived counter never reaches the wire"
    );
    assert_eq!(
        restored.remaining_deps.get(&waiter.seq),
        Some(&1),
        "the same integer rebuilt from canonical state"
    );
    remaining_counts_match_full_revalidation(&restored);
    // The continuations agree: the late dependency releases the
    // waiter on both, and the final states are indistinguishable.
    spine.run_ticks(10);
    restored.run_ticks(10);
    assert_eq!(spine.stats().executed, 3);
    assert_eq!(restored.stats().executed, 3);
    assert_eq!(spine.engine_fingerprint(), restored.engine_fingerprint());
    assert_eq!(spine.state_fingerprint(), restored.state_fingerprint());
    assert_eq!(spine.save_bytes(), restored.save_bytes());
}

/// THE LIFECYCLE EQUIVALENCE UNDER CHURN: across a scenario that
/// parks, partially releases, suspends a blocked event (dropping
/// its counter with its registrations), resumes it (re-parking
/// with a RECOUNTED counter), and replaces an unrelated queued
/// obligation through the held reconstruction (whose full rebuild
/// recomputes every surviving count), the derived counts equal the
/// full-list revalidation after every step — the O(1) check is
/// interchangeable with the O(deps) scan it replaced — and the
/// completing release drives the waiter home through the O(1)
/// path.
#[test]
fn derived_counts_survive_suspend_resume_and_reconstruction() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    let a = spine.schedule(spec(0, Field::Near, 30, 0)).unwrap();
    let b = spine.schedule(spec(0, Field::Near, 10, 0)).unwrap();
    let w = spine
        .schedule(dep_spec(1, Field::Near, 1, 0, vec![a, b]))
        .unwrap();
    spine.run_tick();
    assert_eq!(spine.remaining_deps.get(&w.seq), Some(&2));
    remaining_counts_match_full_revalidation(&spine);
    // Tick 10: b executes — a partial release (count 1).
    spine.run_ticks(9);
    assert_eq!(spine.remaining_deps.get(&w.seq), Some(&1));
    // Suspend the BLOCKED waiter: its counter dies with the
    // blocked entry; resume re-parks it with a fresh count against
    // the CURRENT unfinished set (only a remains unmet).
    assert_eq!(spine.suspend_matching(|view| view.id == w), 1);
    assert_eq!(
        spine.remaining_deps.get(&w.seq),
        None,
        "the counter died with the blocked entry"
    );
    assert_eq!(spine.blocked_count(), 0);
    assert_eq!(spine.resume_matching(|view| view.id == w), 1);
    assert_eq!(
        spine.remaining_deps.get(&w.seq),
        Some(&1),
        "re-park recounts: only a remains unmet"
    );
    remaining_counts_match_full_revalidation(&spine);
    // The held reconstruction's full rebuild: removing an
    // unrelated queued obligation (reinstalled as held under its
    // own identity) re-registers every surviving blocked event and
    // recomputes every derived count against the current
    // unfinished set — w's count is value-identical.
    let unrelated = spine.schedule(spec(2, Field::Near, 40, 0)).unwrap();
    let replacement = Event {
        id: unrelated,
        class: EventClass::new(2),
        schedule: Schedule::AtLogicalTime { due: Tick(40) },
        payload: 7,
        field: Field::Near,
        depends_on: Vec::new(),
    };
    assert_eq!(
        spine.try_reconstruct_held(|view| view.class == EventClass::new(2), vec![replacement]),
        Ok(1)
    );
    assert_eq!(spine.remaining_deps.get(&w.seq), Some(&1));
    remaining_counts_match_full_revalidation(&spine);
    // Tick 30: a executes — the completing release zeroes the
    // count, unblocks, and the waiter executes through the O(1)
    // path. The held replacement never runs.
    spine.run_ticks(20);
    assert_eq!(spine.remaining_deps.get(&w.seq), None);
    assert_eq!(spine.blocked_count(), 0);
    assert!(spine.is_executed(w));
    assert_eq!(
        spine.stats().executed,
        3,
        "b, a, and w — the replacement stays held"
    );
}

/// THE OBSERVABILITY SURFACE: the housekeeping-exhaustion signal
/// lives in the non-fingerprinted observational class only —
/// `LaneReport` (per-tick, reset every tick) and `LaneTotals`
/// (cumulative) — never in fingerprinted Stats and never on the
/// wire (restore resumes both at defaults). A zero-cap phase (the
/// far guaranteed phase under a full near reservation) can never
/// report exhaustion: its drain never runs, exactly as today.
#[test]
fn housekeeping_exhaustion_is_observational_only() {
    // Defaults on a fresh spine.
    let mut spine = Spine::with_reservation(NoopWorld, 10, 10);
    assert!(!spine.lane_report().housekeeping_exhausted);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 0);
    // Far work due under a full near reservation: the far
    // guaranteed phase has cap 0 (allowance 0 — the drain never
    // runs, the cap-0 no-op preserved), and the redistribution
    // phase that drains it is healthy — backlog is reported as
    // backlog, never as housekeeping exhaustion.
    spine.schedule(spec(0, Field::Far, 1, 0)).unwrap();
    spine.run_tick();
    assert_eq!(
        spine.stats().executed,
        1,
        "the redistribution phase drains the far work"
    );
    assert!(!spine.lane_report().housekeeping_exhausted);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 0);

    // A parking storm at budget 2 (allowance 3 per phase): three
    // parks trip the guaranteed phase, the fourth parks in the
    // redistribution phase — the tick is flagged, the next
    // (quiet) tick is not, and the cumulative total persists.
    let mut storm = Spine::new(SaveableNoopWorld, 2);
    let prereq = storm.schedule(spec(0, Field::Near, 50, 0)).unwrap();
    for _ in 0..4u64 {
        storm
            .schedule(dep_spec(1, Field::Near, 1, 0, vec![prereq]))
            .unwrap();
    }
    storm.run_tick();
    assert_eq!(
        storm.blocked_count(),
        4,
        "3 + 1 parks across the two phases"
    );
    assert!(storm.lane_report().housekeeping_exhausted);
    assert_eq!(storm.lane_totals().housekeeping_exhausted_ticks, 1);
    assert_eq!(storm.stats().budget_exhausted_ticks, 0);
    storm.run_tick();
    assert!(
        !storm.lane_report().housekeeping_exhausted,
        "the per-tick flag resets"
    );
    assert_eq!(storm.lane_totals().housekeeping_exhausted_ticks, 1);
    // The observational class never reaches a fingerprint or the
    // wire: identical logical state under different exhaustion
    // history fingerprints identically (the digest pins and the
    // determinism battery are the end-to-end witnesses).
    let bytes = storm.save_bytes();
    let restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(
        restored.lane_totals().housekeeping_exhausted_ticks,
        0,
        "restore resumes the observational class at defaults"
    );
    assert_eq!(restored.engine_fingerprint(), storm.engine_fingerprint());
}

// ----------------------- CA-03 housekeeping class-counter tests (F03)

/// THE CLASS-SEPARATE PUBLICATION (CA-03): the drain's bookkeeping,
/// counted by class instead of the one blended number — a park's
/// dependency-registration fan-out, a parent release's waiter-list
/// visits, and the partial-release decrements against full
/// unblocks. The scenario pins every counter exactly: two
/// single-dependency near waiters, one single-dependency far
/// waiter, and one two-dependency waiter (the partial-release
/// arm) on two prerequisites across both lanes.
#[test]
fn housekeeping_counters_separate_parks_registrations_and_releases() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        100,
    );
    let p = spine
        .schedule(spec(0, Field::Near, 3, 0))
        .expect("schedule");
    let p2 = spine.schedule(spec(0, Field::Far, 4, 1)).expect("schedule");
    spine
        .schedule(dep_spec(0, Field::Near, 1, 10, vec![p]))
        .expect("schedule");
    spine
        .schedule(dep_spec(0, Field::Near, 1, 11, vec![p]))
        .expect("schedule");
    spine
        .schedule(dep_spec(0, Field::Far, 1, 12, vec![p]))
        .expect("schedule");
    spine
        .schedule(dep_spec(0, Field::Near, 1, 13, vec![p, p2]))
        .expect("schedule");
    // Five ticks: the far-lane prerequisite executes in the
    // tick-4 redistribution phase, so the waiter it completes
    // runs at tick 5 (the three-phase policy's documented shape
    // under a full near reservation).
    spine.run_ticks(5);
    assert_eq!(spine.stats().executed, 6, "every event runs");
    let counters = spine.housekeeping_stats();
    // Four blocked moves parked across the tick-1 drains (three
    // near, one far).
    assert_eq!(counters.parks, 4, "each blocked move parks once");
    // Five dependency edges: four waiters × one edge, plus the
    // two-dependency waiter's second edge — the fan-out the one
    // blended park charge never scaled with.
    assert_eq!(counters.dependency_registrations, 5);
    // Five release visits: four on the first prerequisite's
    // execution (three unblocks, one decrement for the
    // two-dependency waiter), one on the second's (the completing
    // unblock).
    assert_eq!(counters.waiter_visits, 5);
    assert_eq!(counters.release_decrements, 1, "the partial release");
    assert_eq!(counters.release_unblocks, 4);
    // The no-partial-release invariant (the resumable-cursor
    // contract's proof surface): every visit resolves to exactly
    // one counted outcome — the CLOSED CHARGE IDENTITY since the
    // `NotBlocked` arm was charged (T08 §5.1): all three release
    // classes count, so the loop's true iteration count can
    // never hide behind an uncharged class.
    assert_eq!(
        counters.release_not_blocked, 0,
        "the no-op arm is defensively unreachable through the public API"
    );
    assert_eq!(
        counters.waiter_visits,
        counters.release_decrements + counters.release_unblocks + counters.release_not_blocked,
        "no release visit is lost mid-loop (the atomic-release charge identity)"
    );
    // Worst per-tick blended total: tick 1 parks four (4 units);
    // tick 3 executes the prerequisite whose atomic release
    // visits four waiters (4 units); tick 4's release-and-execute
    // is 2 — the worst is 4.
    assert_eq!(counters.worst_tick_housekeeping, 4);
    assert_eq!(
        counters.exhaustion_backlog_peak, 0,
        "no exhaustion in the healthy shape"
    );
}

/// THE PHASE-BOUNDARY PIN (CA-03's save/restore mandate): blocked
/// work in flight, saved mid-cadence at a drain-phase boundary,
/// restored, and continued — the continued run's canonical saves
/// are byte-identical to the uninterrupted control's, and the
/// RELEASE-side counters (visits, decrements, unblocks) reproduce
/// exactly on the restored spine while the park-side work is
/// reconstructed as restore-time registrations (the same map
/// mutation, the same counter, a different site — the documented
/// accounting).
#[test]
fn blocked_work_survives_phase_boundary_save_restore_with_identical_counters() {
    fn build() -> Spine<SaveableNoopWorld> {
        let mut spine = Spine::new(SaveableNoopWorld, 100);
        let p = spine
            .schedule(spec(0, Field::Near, 3, 0))
            .expect("schedule");
        let p2 = spine.schedule(spec(0, Field::Far, 4, 1)).expect("schedule");
        spine
            .schedule(dep_spec(0, Field::Near, 1, 10, vec![p]))
            .expect("schedule");
        spine
            .schedule(dep_spec(0, Field::Near, 1, 11, vec![p]))
            .expect("schedule");
        spine
            .schedule(dep_spec(0, Field::Far, 1, 12, vec![p]))
            .expect("schedule");
        spine
            .schedule(dep_spec(0, Field::Near, 1, 13, vec![p, p2]))
            .expect("schedule");
        spine
    }
    // The uninterrupted control.
    let mut control = build();
    control.run_ticks(5);
    // The split: one tick (all four waiters parked mid-drain),
    // save at the phase boundary, restore, continue.
    let mut split = build();
    split.run_tick();
    assert_eq!(split.blocked_count(), 4, "waiters parked at the boundary");
    let bytes = split.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(restored.save_bytes(), bytes, "the round trip is stable");
    // …and the restore-time reconstruction registers the same
    // five edges (counted at the registration site) while every
    // park-side and release-side counter starts at zero — the
    // counters never ride the wire, only the rebuild's own work
    // is counted as it happens.
    let reconstructed = restored.housekeeping_stats();
    assert_eq!(reconstructed.parks, 0);
    assert_eq!(reconstructed.dependency_registrations, 5);
    assert_eq!(reconstructed.waiter_visits, 0);
    assert_eq!(reconstructed.release_decrements, 0);
    assert_eq!(reconstructed.release_unblocks, 0);
    assert_eq!(reconstructed.worst_tick_housekeeping, 0);
    assert_eq!(reconstructed.exhaustion_backlog_peak, 0);
    assert_eq!(restored.blocked_count(), 4, "the blocked set survived");
    // …and the restore-time reconstruction registers the same
    // five edges (counted at the registration site).
    restored.run_ticks(4);
    assert_eq!(
        restored.save_bytes(),
        control.save_bytes(),
        "the interrupted run is byte-identical to the control"
    );
    let restored_counters = restored.housekeeping_stats();
    let control_counters = control.housekeeping_stats();
    // The release-side work reproduces exactly — the same waiter
    // lists, the same decrements and unblocks, after the rebuild.
    assert_eq!(
        restored_counters.waiter_visits,
        control_counters.waiter_visits
    );
    assert_eq!(
        restored_counters.release_decrements,
        control_counters.release_decrements
    );
    assert_eq!(
        restored_counters.release_unblocks,
        control_counters.release_unblocks
    );
    // The park-side work was reconstructed, not re-parked: the
    // restored spine registered the edges at restore time and
    // parked nothing.
    assert_eq!(restored_counters.parks, 0);
    assert_eq!(
        restored_counters.dependency_registrations, control_counters.dependency_registrations,
        "the reconstruction registers the same edges"
    );
}

/// THE BOUNDED-STORM WITNESS (CA-03's worst-work and backlog
/// publication): ninety single-dependency waiters against a
/// far-due prerequisite at budget 10 — each drain phase's
/// allowance parks fifteen (hk cap 15), the two near phases park
/// thirty per tick, the exhaustion breaks publish the shrinking
/// queue (the queued series 61 → 31 → 1 across the three ticks it
/// takes to park the herd — the backlog slope made observable),
/// and the prerequisite's eventual execution performs the
/// documented ATOMIC OVERSHOOT: ninety release visits in one tick
/// against the fifteen-unit phase allowance, published as the
/// worst per-tick blended total (the E-10 contract — the release
/// is all-or-nothing, the bound gates the NEXT iteration).
#[test]
fn housekeeping_publishes_worst_tick_work_and_the_exhaustion_backlog() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        10,
    );
    let p = spine
        .schedule(spec(0, Field::Near, 100, 0))
        .expect("schedule");
    for payload in 1..=90u64 {
        spine
            .schedule(dep_spec(0, Field::Near, 1, payload, vec![p]))
            .expect("schedule");
    }
    spine.run_tick();
    let tick1 = spine.housekeeping_stats();
    assert_eq!(tick1.parks, 30, "the two near phases park fifteen each");
    assert_eq!(tick1.dependency_registrations, 30);
    assert_eq!(
        tick1.worst_tick_dependency_registrations, 30,
        "the registration slope's per-tick worst (T08 §5.2) — thirty per tick here"
    );
    // The per-tick backlog samples (T08 §5.4): the report fields
    // carry the slope the hand-sampled near_pending_count
    // assertions below already pin — 61 queued at the tick's last
    // break.
    assert_eq!(spine.lane_report().housekeeping_backlog_near, 61);
    assert_eq!(spine.lane_report().housekeeping_backlog_far, 0);
    // The queue-length bound includes the not-yet-due prerequisite
    // (91 queued events, 15 parked): 76 — the documented O(1)
    // upper bound on the due backlog, exact up to the one
    // far-due event.
    assert_eq!(
        tick1.exhaustion_backlog_peak, 76,
        "the backlog at the first break"
    );
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 1);
    assert_eq!(
        spine.near_pending_count(),
        61,
        "the backlog slope's first sample"
    );
    spine.run_tick();
    let tick2 = spine.housekeeping_stats();
    assert_eq!(tick2.parks, 60);
    assert_eq!(
        tick2.worst_tick_dependency_registrations, 30,
        "the per-tick worst, not the cumulative — each tick registers thirty"
    );
    assert_eq!(spine.lane_report().housekeeping_backlog_near, 31);
    assert_eq!(
        spine.near_pending_count(),
        31,
        "the slope: 31 queued after two ticks"
    );
    spine.run_tick();
    let tick3 = spine.housekeeping_stats();
    assert_eq!(tick3.parks, 90, "the whole herd parked");
    assert_eq!(tick3.worst_tick_dependency_registrations, 30);
    // Tick 3's LAST break is the guaranteed phase's (16 queued
    // at that break); the redistribution phase parks the rest
    // without breaking — no due work remains beyond the
    // far-due prerequisite — so the snapshot keeps the
    // mid-tick value, the documented O(1) upper bound.
    assert_eq!(spine.lane_report().housekeeping_backlog_near, 16);
    assert_eq!(
        tick3.exhaustion_backlog_peak, 76,
        "the peak stays the first break's"
    );
    assert_eq!(
        spine.near_pending_count(),
        1,
        "only the far-due prerequisite remains"
    );
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 3);
    // The prerequisite executes at tick 100: the whole herd
    // releases atomically (ninety visits — the overshoot), then
    // the budget admits ten per tick.
    spine.run_ticks(96);
    spine.run_tick();
    // The release tick's report: BOTH exhaustion classes fired
    // (the housekeeping break mid-drain at 90 re-queued, the
    // budget break at the tick's end after the redistribution
    // phase drained nine more) — the most recent break's
    // snapshot wins, so the fields carry the end-of-tick
    // remaining backlog, the slope's sample for this tick.
    let release_report = spine.lane_report();
    assert_eq!(release_report.housekeeping_backlog_near, 81);
    assert_eq!(release_report.housekeeping_backlog_far, 0);
    assert!(release_report.near_backlogged);
    assert_eq!(
        spine.stats().executed,
        10,
        "the prerequisite plus the nine the redistribution phase admitted within the budget"
    );
    spine.run_to_completion(200);
    assert_eq!(spine.stats().executed, 91, "the storm drains completely");
    let final_counters = spine.housekeeping_stats();
    assert_eq!(final_counters.parks, 90);
    assert_eq!(final_counters.dependency_registrations, 90);
    assert_eq!(
        final_counters.worst_tick_dependency_registrations, 30,
        "the worst per-tick registration slope across the whole run"
    );
    assert_eq!(final_counters.waiter_visits, 90);
    assert_eq!(final_counters.release_decrements, 0);
    assert_eq!(final_counters.release_unblocks, 90);
    assert_eq!(
        final_counters.worst_tick_housekeeping, 90,
        "the atomic release overshoot published as the worst tick"
    );
    assert_eq!(
        final_counters.exhaustion_backlog_peak, 90,
        "the released herd's re-queue is the largest exhaustion backlog"
    );
}
