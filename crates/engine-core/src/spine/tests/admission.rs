use super::*;

// ---------------------------- T08 admission-bound tests (Option A)
//
// Every battery names its oracle and asserts EXACT accepted
// execution sequences or EXACT typed outcomes — integers, never
// wall-clock (the E-8 discipline; §7.12): every decision the
// caps make is a pure function of canonical state + config.

/// The before-mutations proof's observable snapshot: the dense
/// frontier, both lanes, the blocked and held sets, every
/// fingerprinted Stats counter, and every observational
/// HousekeepingStats counter (all `Copy + PartialEq`).
fn admission_state<W: World>(
    spine: &Spine<W>,
) -> (u64, usize, usize, usize, usize, Stats, HousekeepingStats) {
    (
        spine.next_seq,
        spine.near_queue.len(),
        spine.far_queue.len(),
        spine.blocked.len(),
        spine.held.len(),
        spine.stats(),
        spine.housekeeping_stats(),
    )
}

/// §7.1 — THE FAN-OUT REFUSAL (D): a declaration longer than the
/// cap is refused typed BEFORE the identity is allocated (the
/// refused spec leaves zero trace — no seq consumed, no queue
/// push, no `unfinished` insert, no counter moves, no map
/// mutation), a declaration at exactly the cap is admitted, and
/// DUPLICATED ids are admitted at the raw-length check (three
/// raw entries, two unique — the registration dedup counts each
/// prerequisite once).
#[test]
fn dependency_declarations_are_capped_before_seq_allocation() {
    let mut spine = Spine::new(NoopWorld, 100);
    spine.set_admission_bounds(admission(2, 4096, 1024));
    let a = spine.schedule(spec(0, Field::Near, 50, 0)).unwrap();
    let b = spine.schedule(spec(0, Field::Near, 50, 0)).unwrap();
    let c = spine.schedule(spec(0, Field::Near, 50, 0)).unwrap();
    // Three raw dependencies at D=2: the typed refusal.
    let state_before = admission_state(&spine);
    let map_before = spine.declared_fan_in.clone();
    assert_eq!(
        spine.schedule(dep_spec(1, Field::Near, 1, 0, vec![a, b, c])),
        Err(ScheduleError::DependencyFanOutExceeded {
            observed: 3,
            cap: 2
        })
    );
    assert_eq!(
        admission_state(&spine),
        state_before,
        "the refused spec leaves zero trace"
    );
    assert_eq!(spine.declared_fan_in, map_before);
    declared_fan_in_matches_revalidation(&spine);
    // At exactly D: admitted — the dense frontier untouched by
    // the refusal (seq 3, not 4).
    let admitted = spine
        .schedule(dep_spec(1, Field::Near, 1, 0, vec![a, b]))
        .unwrap();
    assert_eq!(admitted.seq, 3);
    // Duplicates — the lanes.rs fixture's `[first, last, first]`
    // shape: three raw entries, two unique. The RAW-length check
    // is the mechanism (§3.1: raw ≥ unique, O(1)), so at D=2 the
    // three raw entries are refused exactly like the first case;
    // at D=3 the same spec is admitted and each unique
    // prerequisite counts ONCE in the map (the registration
    // dedup — the design §7.1's duplicate example read "admitted
    // at D=2", which contradicts the raw check its own
    // parenthetical names; the mechanism wins and the example's
    // cap is corrected here, recorded in the lane notes).
    assert_eq!(
        spine.schedule(dep_spec(1, Field::Near, 1, 0, vec![a, a, b])),
        Err(ScheduleError::DependencyFanOutExceeded {
            observed: 3,
            cap: 2
        }),
        "the raw length is what D checks — duplicates do not shrink it"
    );
    spine.set_admission_bounds(admission(3, 4096, 1024));
    let duplicated = spine
        .schedule(dep_spec(1, Field::Near, 1, 0, vec![a, a, b]))
        .unwrap();
    assert_eq!(duplicated.seq, 4);
    assert_eq!(spine.declared_fan_in.get(&a.seq), Some(&2));
    assert_eq!(spine.declared_fan_in.get(&b.seq), Some(&2));
    assert!(!spine.declared_fan_in.contains_key(&c.seq));
    declared_fan_in_matches_revalidation(&spine);
    assert_release_charge_identity(&spine);
    // Configuration alone is fingerprint-invisible (the
    // retention-policy class).
    let fingerprint_before = spine.engine_fingerprint();
    spine.set_admission_bounds(admission(5, 8, 3));
    assert_eq!(spine.engine_fingerprint(), fingerprint_before);
    assert_eq!(spine.admission_bounds(), admission(5, 8, 3));
}

/// §7.2 part 1 — THE FAN-IN REFUSAL (F): the (F+1)-th declarer on
/// one prerequisite is refused typed before mutation, the first F
/// admitted, the before-mutations proof as in §7.1, and the cap
/// is PER-PREREQUISITE (a fresh prerequisite admits at the same
/// configured bound).
#[test]
fn prerequisite_fan_in_is_capped_before_seq_allocation() {
    let mut spine = Spine::new(NoopWorld, 100);
    spine.set_admission_bounds(admission(64, 4, 1024));
    let prereq = spine.schedule(spec(0, Field::Near, 50, 9999)).unwrap();
    for i in 0..4u64 {
        assert!(
            spine
                .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
                .is_ok()
        );
    }
    assert_eq!(spine.declared_fan_in.get(&prereq.seq), Some(&4));
    // The fifth declarer: the typed refusal, pre-mutation.
    let state_before = admission_state(&spine);
    let map_before = spine.declared_fan_in.clone();
    assert_eq!(
        spine.schedule(dep_spec(1, Field::Near, 1, 4, vec![prereq])),
        Err(ScheduleError::PrerequisiteFanInExceeded {
            prerequisite: prereq,
            observed: 5,
            cap: 4
        })
    );
    assert_eq!(
        admission_state(&spine),
        state_before,
        "the refused spec leaves zero trace"
    );
    assert_eq!(spine.declared_fan_in, map_before);
    declared_fan_in_matches_revalidation(&spine);
    assert_release_charge_identity(&spine);
    // The cap is per-prerequisite: a fresh one admits.
    let other = spine.schedule(spec(0, Field::Near, 50, 0)).unwrap();
    assert!(
        spine
            .schedule(dep_spec(2, Field::Near, 1, 5, vec![other]))
            .is_ok()
    );
    assert_eq!(spine.declared_fan_in.get(&other.seq), Some(&1));
    declared_fan_in_matches_revalidation(&spine);
}

/// §7.2 part 2 — THE BOUND PROVEN: with F configured small (8)
/// and a herd admitted up to it, the prerequisite's execution
/// visits EXACTLY F waiters — the admission bound, not the
/// allowance, is the atomic release's ceiling, and no overshoot
/// beyond F appears anywhere in the per-tick worst (the audit's
/// per-tick maximum work, pinned as exact integers, never
/// wall-clock).
#[test]
fn the_fan_in_cap_bounds_the_atomic_release_exactly() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        10,
    );
    spine.set_admission_bounds(admission(64, 8, 1024));
    let prereq = spine.schedule(spec(0, Field::Near, 10, 9999)).unwrap();
    for i in 0..8u64 {
        assert!(
            spine
                .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
                .is_ok()
        );
    }
    assert!(matches!(
        spine.schedule(dep_spec(1, Field::Near, 1, 8, vec![prereq])),
        Err(ScheduleError::PrerequisiteFanInExceeded { .. })
    ));
    // All eight park inside tick 1's allowance (8 < 15).
    spine.run_ticks(9);
    assert_eq!(spine.blocked_count(), 8);
    declared_fan_in_matches_revalidation(&spine);
    assert_release_charge_identity(&spine);
    // Tick 10: the prerequisite executes; its atomic release
    // visits exactly F waiters — the E-10 release stays
    // all-or-nothing, bounded by admission rather than suspended.
    spine.run_tick();
    let counters = spine.housekeeping_stats();
    assert_eq!(counters.waiter_visits, 8, "waiter_visits == F exactly");
    assert_eq!(counters.release_unblocks, 8);
    assert_eq!(counters.release_decrements, 0);
    assert_eq!(counters.release_not_blocked, 0);
    assert_release_charge_identity(&spine);
    // The per-tick worst: tick 1's eight parks and tick 10's
    // eight release visits — no overshoot beyond F anywhere.
    assert_eq!(counters.worst_tick_housekeeping, 8);
    // The whole herd executes in the release tick (budget 10 ≥
    // 1 + 8) in canonical (due, seq) order.
    assert_eq!(spine.stats().executed, 9);
    let mut expected = vec![9999u64];
    expected.extend(0..8);
    assert_eq!(spine.world().executed, expected);
    assert_eq!(spine.blocked_count(), 0);
    assert!(!spine.declared_fan_in.contains_key(&prereq.seq));
    declared_fan_in_matches_revalidation(&spine);
}

/// §7.3 — DECLARATIONS ON EXECUTED PREREQUISITES ARE FREE: at
/// F=1, declarers on an already-executed event are admitted
/// without refusal, execute directly (never park), and leave the
/// map empty — including the follow-up-on-just-executing-producer
/// shape, whose admission the `execute_now` ordering (the entry
/// dies beside the `unfinished.remove`, before the handler runs)
/// makes free by construction.
#[test]
fn declarations_on_executed_prerequisites_are_free() {
    // The plain shape: schedule-side declarers on an executed event.
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        100,
    );
    spine.set_admission_bounds(admission(64, 1, 1024));
    let producer = spine.schedule(spec(0, Field::Near, 1, 9999)).unwrap();
    spine.run_tick();
    assert!(spine.is_executed(producer));
    for i in 0..10u64 {
        assert!(
            spine
                .schedule(dep_spec(1, Field::Near, 2, i, vec![producer]))
                .is_ok(),
            "declarations on an executed prerequisite are free"
        );
    }
    assert!(spine.declared_fan_in.is_empty());
    declared_fan_in_matches_revalidation(&spine);
    spine.run_tick();
    assert_eq!(
        spine.stats().executed,
        11,
        "every declarer executed directly — none parked"
    );
    assert_eq!(spine.blocked_count(), 0);
    assert_eq!(spine.housekeeping_stats().parks, 0);

    // The follow-up-on-producer shape: a handler whose follow-up
    // depends on the event currently executing (the :3997-3999
    // shape) — the executing event's entry is already gone when
    // the emission's declaration is checked, and the chain of
    // such follow-ups never parks.
    struct ProducerChainWorld;
    impl World for ProducerChainWorld {
        fn execute(&mut self, event: &Event, ctx: &mut ExecCtx) {
            if event.payload > 0 {
                ctx.follow_up(1, EventClass::new(2), event.payload - 1, vec![event.id]);
            }
        }
        fn fingerprint(&self, fp: &mut Fingerprinter) {
            fp.write_str("engine-core/spine/t08-producer-chain/1");
        }
    }
    let mut chained = Spine::new(ProducerChainWorld, 100);
    chained.set_admission_bounds(admission(64, 1, 1024));
    chained
        .schedule(spec(3, Field::Near, 1, 3))
        .expect("the chain root schedules");
    chained.run_ticks(5);
    assert_eq!(
        chained.stats().executed,
        4,
        "the root plus three chained follow-ups"
    );
    assert_eq!(chained.blocked_count(), 0);
    assert_eq!(chained.housekeeping_stats().parks, 0);
    assert!(chained.declared_fan_in.is_empty());
    declared_fan_in_matches_revalidation(&chained);
    assert_release_charge_identity(&chained);
}

/// §7.4 — HELD AND CROSS-LANE COUNTING: declarers in BOTH lanes
/// count on the same prerequisite (the caps are lane-blind), a
/// held declarer counts (a prerequisite's entry survives
/// suspension of its declarers — suspension invariance), a
/// declarer resumed from held re-parks through the normal path
/// with the count unchanged throughout, and the prerequisite's
/// execution clears the entry (later declarations free).
#[test]
fn held_and_cross_lane_declarers_count_with_suspension_invariance() {
    let mut spine = Spine::new(NoopWorld, 100);
    spine.set_admission_bounds(admission(64, 3, 1024));
    let prereq = spine.schedule(spec(0, Field::Near, 50, 0)).unwrap();
    let near_declarer = spine
        .schedule(dep_spec(1, Field::Near, 1, 0, vec![prereq]))
        .unwrap();
    // The far-lane declarer (the cross-lane half of the count).
    spine
        .schedule(dep_spec(1, Field::Far, 1, 1, vec![prereq]))
        .unwrap();
    let held_declarer = spine
        .schedule_held(dep_spec(2, Field::Near, 200, 2, vec![prereq]))
        .unwrap();
    assert_eq!(spine.declared_fan_in.get(&prereq.seq), Some(&3));
    declared_fan_in_matches_revalidation(&spine);
    // Suspending the queued near declarer keeps its count — a
    // held declarer is unfinished, and declarations are counted,
    // not registrations (the suspension invariant).
    assert_eq!(spine.suspend_matching(|view| view.id == near_declarer), 1);
    assert_eq!(
        spine.declared_fan_in.get(&prereq.seq),
        Some(&3),
        "suspension does not drop declarations"
    );
    declared_fan_in_matches_revalidation(&spine);
    // Resume re-parks through the normal path; the count is
    // unchanged throughout.
    assert_eq!(spine.resume_matching(|view| view.id == near_declarer), 1);
    assert_eq!(spine.declared_fan_in.get(&prereq.seq), Some(&3));
    // The held declarer resumes the same way (its due is far;
    // it queues, still unfinished, still counted).
    assert_eq!(spine.resume_matching(|view| view.id == held_declarer), 1);
    assert_eq!(spine.declared_fan_in.get(&prereq.seq), Some(&3));
    declared_fan_in_matches_revalidation(&spine);
    // Tick 1: the far declarer parks; the two resumed declarers
    // re-parked through the resume path (their prerequisite is
    // unmet) — cross-lane declarations on one prerequisite, all
    // three counted throughout.
    spine.run_tick();
    assert_eq!(spine.blocked_count(), 3);
    assert_eq!(spine.declared_fan_in.get(&prereq.seq), Some(&3));
    declared_fan_in_matches_revalidation(&spine);
    // The cap binds at three: the fourth declarer is refused.
    assert!(matches!(
        spine.schedule(dep_spec(3, Field::Near, 1, 3, vec![prereq])),
        Err(ScheduleError::PrerequisiteFanInExceeded { .. })
    ));
    // The prerequisite's execution clears the entry: all three
    // declarers release (the two due-1 ones execute; the due-200
    // one re-queues for its own far due), and later declarations
    // on the prerequisite are free.
    spine.run_ticks(60);
    assert_eq!(
        spine.stats().executed,
        3,
        "the prerequisite and the two due-1 declarers (the due-200 one waits)"
    );
    assert!(!spine.declared_fan_in.contains_key(&prereq.seq));
    declared_fan_in_matches_revalidation(&spine);
    assert!(
        spine
            .schedule(dep_spec(3, Field::Near, 300, 4, vec![prereq]))
            .is_ok(),
        "declarations on the executed prerequisite are free again"
    );
    assert!(spine.declared_fan_in.is_empty());
}

/// §7.6 — THE `reconstruct_held` TRANSFER: the replacement
/// identity's declarations are recounted through the
/// replacement path's full rebuild — the removed chains'
/// declarations leave with them, the replacements' specs count
/// as installed — and the revalidation helper stays green across
/// the reconstruction (rebuild-equals-maintained).
#[test]
fn reconstruction_transfers_declarations_through_the_recount() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    spine.set_admission_bounds(admission(64, 8, 1024));
    let prereq = spine.schedule(spec(0, Field::Near, 50, 0)).unwrap();
    let other = spine.schedule(spec(0, Field::Near, 60, 0)).unwrap();
    // A queued class-2 victim declaring `prereq`, replaced by a
    // held event whose spec declares `other`.
    let victim = spine
        .schedule(dep_spec(2, Field::Near, 5, 0, vec![prereq]))
        .unwrap();
    assert_eq!(spine.declared_fan_in.get(&prereq.seq), Some(&1));
    declared_fan_in_matches_revalidation(&spine);
    let replacement = Event {
        id: victim,
        class: EventClass::new(2),
        schedule: Schedule::AtLogicalTime { due: Tick(7) },
        payload: 9,
        field: Field::Near,
        depends_on: vec![other],
    };
    assert_eq!(
        spine.try_reconstruct_held(|view| view.class == EventClass::new(2), vec![replacement]),
        Ok(1)
    );
    // The victim's declaration of `prereq` left with it; the
    // replacement's declaration of `other` arrived.
    assert!(!spine.declared_fan_in.contains_key(&prereq.seq));
    assert_eq!(spine.declared_fan_in.get(&other.seq), Some(&1));
    declared_fan_in_matches_revalidation(&spine);
    assert_release_charge_identity(&spine);
    // The recount's admission consequence: with F=1 a further
    // declarer on `other` (one counted) is refused, while a
    // declarer on `prereq` (zero counted) is free again.
    spine.set_admission_bounds(admission(64, 1, 1024));
    assert!(matches!(
        spine.schedule(dep_spec(3, Field::Near, 1, 0, vec![other])),
        Err(ScheduleError::PrerequisiteFanInExceeded { .. })
    ));
    assert!(
        spine
            .schedule(dep_spec(3, Field::Near, 1, 1, vec![prereq]))
            .is_ok()
    );
    declared_fan_in_matches_revalidation(&spine);
}

/// §7.7 — SAVE/RESTORE: a mid-herd save restores byte-identically,
/// the rebuilt `declared_fan_in` map equals the maintained map
/// (revalidation), the restored spine — config at DEFAULTS —
/// continues the herd to completion with the canonical order
/// preserved, and the config-reset behavior is documented live:
/// a declaration the saving spine's bounds would refuse is
/// admitted after restore (world-content divergence observable),
/// while configuration alone never moves a fingerprint.
#[test]
fn save_restore_rebuilds_declared_fan_in_and_resumes_at_default_bounds() {
    fn build() -> Spine<SaveableNoopWorld> {
        let mut spine = Spine::new(SaveableNoopWorld, 100);
        spine.set_admission_bounds(admission(64, 8, 1024));
        let prereq = spine
            .schedule(spec(0, Field::Near, 10, 0))
            .expect("the prerequisite schedules");
        for i in 0..5u64 {
            spine
                .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
                .expect("the herd schedules");
        }
        spine
    }
    // The mid-herd boundary: five declarers parked on the
    // far-due prerequisite.
    let mut spine = build();
    spine.run_tick();
    assert_eq!(spine.blocked_count(), 5);
    declared_fan_in_matches_revalidation(&spine);
    let maintained = spine.declared_fan_in.clone();
    let bytes = spine.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(restored.save_bytes(), bytes, "byte-identical round trip");
    assert_eq!(
        restored.declared_fan_in, maintained,
        "the rebuilt map equals the maintained map"
    );
    declared_fan_in_matches_revalidation(&restored);
    assert_eq!(
        restored.admission_bounds(),
        HousekeepingAdmission::default(),
        "configuration never rides the wire — the restored spine resumes at the defaults"
    );
    // The continuation: the restored spine drains the herd with
    // the canonical order preserved, byte-identical to the
    // uninterrupted control (the :6224/:6490 disciplines).
    let mut control = build();
    control.run_tick();
    spine.run_ticks(12);
    restored.run_ticks(12);
    control.run_ticks(12);
    assert_eq!(spine.stats().executed, 6);
    assert_eq!(restored.stats().executed, 6);
    assert_eq!(restored.save_bytes(), spine.save_bytes());
    assert_eq!(restored.engine_fingerprint(), spine.engine_fingerprint());
    assert_eq!(restored.engine_fingerprint(), control.engine_fingerprint());
    declared_fan_in_matches_revalidation(&restored);
    // The config-reset behavior, live: from the SAME restored
    // bytes, the spine re-configured to the saving process's F=5
    // refuses the sixth declarer (five already counted) while
    // the defaults-admitted twin takes it — the divergence is
    // observable in world content, never in spine fingerprints
    // of identical logical state.
    let mut reconfigured: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    reconfigured.set_admission_bounds(admission(64, 5, 1024));
    let mut defaulted: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    // Config alone never moves a fingerprint: the two restored
    // twins — one re-configured, one at the defaults — hash
    // identically over their IDENTICAL logical state.
    assert_eq!(
        reconfigured.engine_fingerprint(),
        defaulted.engine_fingerprint(),
        "identical restored state under different configs fingerprints identically"
    );
    let prereq = EventId { seq: 0 };
    assert!(matches!(
        reconfigured.schedule(dep_spec(2, Field::Near, 1, 5, vec![prereq])),
        Err(ScheduleError::PrerequisiteFanInExceeded { .. })
    ));
    assert!(
        defaulted
            .schedule(dep_spec(2, Field::Near, 1, 5, vec![prereq]))
            .is_ok(),
        "the restored spine sits at the defaults — the sixth declarer is admitted"
    );
    // The divergence is observable in world content — the
    // admitted sixth declarer is real state the refused twin
    // never gained (which is exactly why it shows in the
    // fingerprint: the states genuinely differ, the CONFIG never
    // did).
    assert_eq!(reconfigured.stats().scheduled, 6);
    assert_eq!(defaulted.stats().scheduled, 7);
}

/// §7.8 — THE FOLLOW-UP CROP (K): a handler emitting K+1 follow-ups
/// gets exactly K admitted (the world's stream reflects exactly K
/// children), `follow_ups_cropped` counts the excess,
/// `invalid_dropped` stays zero (the classes discriminate — a
/// crop is a config outcome, not a dependency-shape refusal), the
/// scratch buffer's steady-state element capacity stays ≤ K, and
/// a handler emitting within the cap crops nothing.
#[test]
fn follow_ups_beyond_the_admission_cap_are_cropped_counted_and_fail_visible() {
    /// The emitter's payload IS its emission count (6 → six
    /// attempts at K=4: four admitted, two cropped; 3 → three
    /// attempts: within the cap, zero crops).
    struct FanoutWorld {
        executions: Vec<u64>,
    }
    impl World for FanoutWorld {
        fn execute(&mut self, event: &Event, ctx: &mut ExecCtx) {
            self.executions.push(event.payload);
            if event.class == EventClass::new(3) {
                for i in 0..event.payload {
                    ctx.follow_up(1, EventClass::new(2), 100 + i, Vec::new());
                }
            }
        }
        fn fingerprint(&self, fp: &mut Fingerprinter) {
            fp.write_str("engine-core/spine/t08-fanout/1");
            fp.write_usize(self.executions.len());
        }
    }
    let mut spine = Spine::new(
        FanoutWorld {
            executions: Vec::new(),
        },
        100,
    );
    spine.set_admission_bounds(admission(64, 4096, 4));
    // Two six-attempt emitters at K=4: eight children admitted,
    // four cropped.
    for _ in 0..2u64 {
        spine
            .schedule(spec(3, Field::Near, 1, 6))
            .expect("the emitter schedules");
    }
    spine.run_ticks(4);
    assert_eq!(
        spine.stats().executed,
        10,
        "two emitters plus eight admitted children"
    );
    let counters = spine.housekeeping_stats();
    assert_eq!(
        counters.follow_ups_cropped, 4,
        "six attempted minus four admitted, twice"
    );
    assert_eq!(
        spine.stats().invalid_dropped,
        0,
        "the crop is a config outcome, never a dependency-shape refusal"
    );
    assert_eq!(spine.pending_count(), 0);
    // The world's stream reflects exactly the K admitted children
    // per emitter, in emission order.
    let children: Vec<u64> = spine
        .world()
        .executions
        .iter()
        .copied()
        .filter(|&payload| payload >= 100)
        .collect();
    assert_eq!(
        children,
        vec![100, 101, 102, 103, 100, 101, 102, 103],
        "exactly K children per emitter, the excess never scheduled"
    );
    // The scratch buffer's steady-state element capacity is
    // bounded by K (the crop happens at emission, before the
    // buffer ever holds the excess).
    assert!(
        spine.scratch_follow_ups.capacity() <= 4,
        "the scratch capacity {} stays at or under K",
        spine.scratch_follow_ups.capacity()
    );
    // A handler emitting WITHIN the cap crops nothing: a
    // three-attempt emitter at the same K=4 (due the next tick —
    // the clock sits at 4 after the first phase).
    spine
        .schedule(spec(3, Field::Near, 5, 3))
        .expect("a within-cap emitter schedules");
    spine.run_ticks(3);
    assert_eq!(
        spine.housekeeping_stats().follow_ups_cropped,
        4,
        "the within-cap emission cropped nothing"
    );
    assert_eq!(spine.stats().executed, 14);
    assert_eq!(spine.stats().invalid_dropped, 0);
    assert_release_charge_identity(&spine);
}

/// R3 (D-EE-11) part 1 — THE TYPED ADMISSION CONTRACT: the
/// handler's follow-up submission beyond K refuses TYPED at the
/// producer — synchronous, at emission — so a handler whose
/// follow-ups are mandatory consequence-bearing gameplay events
/// (the world mutation already applied, the consequence emitted)
/// learns the refusal IN HAND and decides, instead of the
/// T08 shape where the only signals (the crop counter + the
/// Error-level diagnostic) publish after the handler returns.
/// The legacy `follow_up` arm of the same battery documents the
/// defect it cannot fix: the ignoring handler's two excess
/// mandatory consequences vanish with only the after-the-fact
/// counter (byte-identical to the T08 landing — the compat bar).
#[test]
fn follow_up_submission_beyond_the_cap_refuses_typed_at_the_producer() {
    /// The consequence-bearing world: a cause event whose
    /// mandatory consequences are one damage event per target —
    /// the world mutation (`applied`) and the emitted
    /// consequence are the same gameplay fact, so a consequence
    /// the engine refuses is a fact the handler MUST retain
    /// (pending, in world state) rather than lose.
    struct ConsequentialWorld {
        /// Damage applied (the mutation), in apply order.
        applied: Vec<u64>,
        /// Damage consequence events the spine executed.
        executed_consequences: Vec<u64>,
        /// Mandatory consequences not yet admitted — retained
        /// in WORLD state by the typed handler (the handler
        /// decides; the engine told it, synchronously).
        pending: Vec<u64>,
        /// What each typed submission returned, in order (the
        /// synchronous producer-facing signal under test).
        observations: Vec<FollowUpAdmission>,
        /// The reservation query at each execution's entry (the
        /// transactional contract: the K slots are known BEFORE
        /// the handler mutates).
        capacity_at_entry: Vec<u32>,
    }
    impl World for ConsequentialWorld {
        fn execute(&mut self, event: &Event, ctx: &mut ExecCtx) {
            self.capacity_at_entry
                .push(ctx.follow_up_admissions_remaining());
            match event.class {
                // The LEGACY cause (class 3): mutates for every
                // target, emits through the `()`-returning
                // `follow_up`, and cannot know which emissions
                // landed — the T08 defect, unchanged for compat.
                c if c == EventClass::new(3) => {
                    for i in 0..event.payload {
                        let target = 100 + i;
                        self.applied.push(target);
                        ctx.follow_up(1, EventClass::new(2), target, Vec::new());
                    }
                }
                // The NON-reserving typed cause (class 5): emits
                // unconditionally through `try_follow_up` and
                // records the typed outcome — the refusal is
                // synchronous, and the refused targets are
                // retained, never lost.
                c if c == EventClass::new(5) => {
                    for i in 0..event.payload {
                        let target = 300 + i;
                        let outcome = ctx.try_follow_up(1, EventClass::new(2), target, Vec::new());
                        self.observations.push(outcome);
                        match outcome {
                            FollowUpAdmission::Admitted => self.applied.push(target),
                            FollowUpAdmission::BeyondAdmissionCap { .. } => {
                                self.pending.push(target)
                            }
                        }
                    }
                }
                // The damage consequence (class 2): executes,
                // records, and pumps the retained pending work
                // through THIS execution's fresh K budget — the
                // transactional pattern loses nothing.
                c if c == EventClass::new(2) => {
                    self.executed_consequences.push(event.payload);
                    while ctx.follow_up_admissions_remaining() > 0 && !self.pending.is_empty() {
                        let target = self.pending.remove(0);
                        let outcome = ctx.try_follow_up(1, EventClass::new(2), target, Vec::new());
                        self.observations.push(outcome);
                        match outcome {
                            FollowUpAdmission::Admitted => self.applied.push(target),
                            // Unreachable with the capacity
                            // check (the reservation is exact).
                            FollowUpAdmission::BeyondAdmissionCap { .. } => {
                                self.pending.insert(0, target);
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        fn fingerprint(&self, fp: &mut Fingerprinter) {
            fp.write_str("engine-core/spine/r3-followups/1");
            for payload in &self.applied {
                fp.write_u64(*payload);
            }
            for payload in &self.executed_consequences {
                fp.write_u64(*payload);
            }
        }
    }
    let build = || {
        let mut spine = Spine::new(
            ConsequentialWorld {
                applied: Vec::new(),
                executed_consequences: Vec::new(),
                pending: Vec::new(),
                observations: Vec::new(),
                capacity_at_entry: Vec::new(),
            },
            100,
        );
        spine.set_admission_bounds(admission(64, 4096, 4));
        spine
            .schedule(spec(3, Field::Near, 1, 6))
            .expect("the legacy cause schedules");
        spine
            .schedule(spec(5, Field::Near, 1, 6))
            .expect("the typed cause schedules");
        spine
    };
    let mut spine = build();
    spine.run_to_completion(10);
    // The reservation query: every execution entered with the
    // full K budget (nothing else consumed slots).
    assert!(!spine.world().capacity_at_entry.is_empty());
    assert!(
        spine.world().capacity_at_entry.iter().all(|&c| c == 4),
        "the K slots are admission-time-known: every execution \
         enters with the full per-execution budget"
    );
    // The typed signal discriminated, in emission order: the
    // first four submissions admitted, the last two refused
    // typed with the cap.
    let typed: Vec<FollowUpAdmission> =
        spine.world().observations.iter().take(6).copied().collect();
    assert_eq!(
        typed,
        vec![
            FollowUpAdmission::Admitted,
            FollowUpAdmission::Admitted,
            FollowUpAdmission::Admitted,
            FollowUpAdmission::Admitted,
            FollowUpAdmission::BeyondAdmissionCap { cap: 4 },
            FollowUpAdmission::BeyondAdmissionCap { cap: 4 },
        ],
        "the submission beyond K refuses typed at the producer"
    );
    // The typed cause's six mandatory consequences ALL exist
    // (four direct, two retained-then-pumped): the handler that
    // reads its admissions loses nothing.
    assert_eq!(
        spine
            .world()
            .executed_consequences
            .iter()
            .filter(|&&p| (300..306).contains(&p))
            .count(),
        6,
        "the typed handler's mandatory consequences all executed"
    );
    // The legacy cause's two excess consequences are GONE — the
    // documented defect: the ignoring handler mutated for six
    // targets, only four consequences ever existed, and the only
    // signal published after the handler returned.
    assert_eq!(
        spine
            .world()
            .executed_consequences
            .iter()
            .filter(|&&p| (100..106).contains(&p))
            .copied()
            .collect::<Vec<_>>(),
        vec![100, 101, 102, 103],
        "the legacy handler's two excess mandatory consequences \
         vanished — the ()-returning form cannot tell it"
    );
    assert_eq!(spine.world().applied.len(), 12, "both causes mutated");
    // The engine telemetry is UNCHANGED by the typed contract:
    // two crops per cause (the legacy and the non-reserving
    // typed), published after the drain — the counter is the
    // driver's aggregate, never the producer's only signal.
    assert_eq!(spine.housekeeping_stats().follow_ups_cropped, 4);
    assert_eq!(spine.stats().invalid_dropped, 0);
    assert!(spine.world().pending.is_empty());
    assert_eq!(spine.pending_count(), 0);
    assert_release_charge_identity(&spine);
    declared_fan_in_matches_revalidation(&spine);
    // Determinism: the identical scenario driven twice yields
    // the identical world stream and engine fingerprint (the
    // typed outcome is a pure function of (K, emission index),
    // never wall-clock, never fingerprint state).
    let mut twin = build();
    twin.run_to_completion(10);
    assert_eq!(
        spine.world().executed_consequences,
        twin.world().executed_consequences
    );
    assert_eq!(spine.world().applied, twin.world().applied);
    assert_eq!(spine.engine_fingerprint(), twin.engine_fingerprint());
}

/// R3 (D-EE-11) part 2 — ARM 3, THE RUNTIME-BOUND BOUNDARY: a
/// graph admitted under looser caps, then a tighter runtime cap
/// at the next transition. The tightened F binds FUTURE
/// admissions (the ninth declarer refused at the new cap, the
/// observed count naming the admitted shape) but never re-bounds
/// the admitted herd: the prerequisite's release visits exactly
/// the admission-time fan-in (8, not the current F=2) — no
/// waiter stranded (the E-10 all-or-nothing release preserved),
/// nothing un-bounded (the release is a finite, deterministic
/// integer recorded in the graph). The claim correction, live:
/// the current-config ceiling B·F is exceeded by admitted
/// existing graphs; the per-tick bound is the admission-epoch
/// shape.
#[test]
fn runtime_admission_tightening_binds_future_admissions_never_stranding_admitted_work() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        100,
    );
    spine.set_admission_bounds(admission(64, 8, 1024));
    let prereq = spine.schedule(spec(0, Field::Near, 10, 9999)).unwrap();
    for i in 0..8u64 {
        assert!(
            spine
                .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
                .is_ok()
        );
    }
    spine.run_ticks(9);
    assert_eq!(spine.blocked_count(), 8);
    assert_eq!(spine.declared_fan_in.get(&prereq.seq), Some(&8));
    declared_fan_in_matches_revalidation(&spine);
    // The runtime tightening, mid-herd (the next transition).
    spine.set_admission_bounds(admission(64, 2, 1024));
    // FUTURE admissions bind at the new cap: the ninth declarer
    // is refused with the ADMITTED shape named as the observed
    // count — the typed refusal the tightened config surfaces.
    assert_eq!(
        spine.schedule(dep_spec(1, Field::Near, 1, 8, vec![prereq])),
        Err(ScheduleError::PrerequisiteFanInExceeded {
            prerequisite: prereq,
            observed: 9,
            cap: 2
        })
    );
    // Configuration alone changed no logical state (the
    // retention-policy class).
    assert_eq!(spine.stats().scheduled, 9, "the refused never exist");
    // Tick 10: the prerequisite executes. The release visits
    // exactly the ADMISSION-TIME fan-in — 8, not the current
    // F=2 — no waiter stranded, the E-10 all-or-nothing contract
    // preserved; the work stays bounded by the admitted shape
    // (finite, deterministic, observable), never un-bounded.
    spine.run_tick();
    let counters = spine.housekeeping_stats();
    assert_eq!(
        counters.waiter_visits, 8,
        "the admitted herd releases at its admission-time shape, \
         not the tightened current cap"
    );
    assert_eq!(counters.release_unblocks, 8);
    assert_eq!(counters.release_decrements, 0);
    assert_eq!(counters.release_not_blocked, 0);
    assert_release_charge_identity(&spine);
    assert_eq!(spine.blocked_count(), 0, "no waiter stranded");
    assert_eq!(counters.worst_tick_housekeeping, 8);
    // The whole admitted herd executed in canonical order — the
    // tightened cap changed nothing for the admitted graph.
    spine.run_to_completion(100);
    let mut expected = vec![9999u64];
    expected.extend(0..8);
    assert_eq!(spine.world().executed, expected);
    assert_eq!(spine.stats().executed, 9);
    assert_eq!(spine.housekeeping_stats().follow_ups_cropped, 0);
    declared_fan_in_matches_revalidation(&spine);
}

/// R3 (D-EE-11) part 3 — ARM 2, THE RESTORED LEGACY GRAPH
/// EXCEPTION: a save whose graph's fan-in (8) exceeds the
/// restored spine's re-configured F (4) restores byte-identically
/// (restore is fail-closed on corruption, never on config), and
/// its ONE-TIME legacy release performs bounded by the SAVED
/// graph's own F-shape — 8 visits, no waiter stranded — while
/// the tightened config refuses new declarations at 4. The
/// universal-ceiling claim corrected to the precise one: the
/// closed form holds at the admitted graph's own shape, and a
/// control twin at the defaults proves the tightened cap
/// changed nothing for the admitted graph.
#[test]
fn a_legacy_over_f_save_restores_and_releases_once_bounded_by_its_saved_fan_in() {
    fn build() -> Spine<SaveableNoopWorld> {
        let mut spine = Spine::new(SaveableNoopWorld, 100);
        spine.set_admission_bounds(admission(64, 8, 1024));
        let prereq = spine
            .schedule(spec(0, Field::Near, 10, 0))
            .expect("the prerequisite schedules");
        for i in 0..8u64 {
            spine
                .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
                .expect("the herd schedules");
        }
        spine
    }
    // The mid-herd boundary: eight declarers parked on the
    // far-due prerequisite, admitted at F=8.
    let mut spine = build();
    spine.run_tick();
    assert_eq!(spine.blocked_count(), 8);
    declared_fan_in_matches_revalidation(&spine);
    let maintained = spine.declared_fan_in.clone();
    let bytes = spine.save_bytes();
    // The restored spine, re-configured BELOW the saved graph's
    // fan-in — the admitted-existing-graph-exceeds-the-current-
    // caps shape (identical to a genuine pre-cap legacy save:
    // the wire never records configuration).
    let mut tightened: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(tightened.save_bytes(), bytes, "byte-identical round trip");
    assert_eq!(tightened.declared_fan_in, maintained);
    declared_fan_in_matches_revalidation(&tightened);
    tightened.set_admission_bounds(admission(64, 4, 1024));
    let prereq = EventId { seq: 0 };
    // New declarations refuse at the tightened cap, the observed
    // count naming the saved graph's shape.
    assert_eq!(
        tightened.schedule(dep_spec(2, Field::Near, 1, 8, vec![prereq])),
        Err(ScheduleError::PrerequisiteFanInExceeded {
            prerequisite: prereq,
            observed: 9,
            cap: 4
        })
    );
    assert_eq!(tightened.stats().scheduled, 9, "the refused never exist");
    // The control twin: the SAME bytes at the DEFAULTS.
    let mut defaulted: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    // Both drain the herd to completion: the tightened cap
    // changed NOTHING for the admitted graph — same executions,
    // same release, same fingerprint, same save bytes.
    tightened.run_to_completion(100);
    defaulted.run_to_completion(100);
    assert_eq!(tightened.stats().executed, 9);
    assert_eq!(defaulted.stats().executed, 9);
    assert_eq!(tightened.blocked_count(), 0);
    assert_eq!(defaulted.blocked_count(), 0);
    // THE ONE-TIME LEGACY RELEASE, bounded by the saved graph's
    // own F-shape: 8 visits under a current config of F=4 —
    // exceeding the current-config ceiling B·F, bounded by the
    // saved shape, never un-bounded, never stranding.
    let counters = tightened.housekeeping_stats();
    assert_eq!(
        counters.waiter_visits, 8,
        "the legacy release is bounded by the saved graph's F-shape"
    );
    assert_eq!(counters.release_unblocks, 8);
    assert_release_charge_identity(&tightened);
    assert_eq!(
        defaulted.housekeeping_stats().waiter_visits,
        8,
        "the defaults twin releases identically — the tightened cap \
         changed nothing for the admitted graph"
    );
    assert_eq!(
        tightened.engine_fingerprint(),
        defaulted.engine_fingerprint()
    );
    assert_eq!(tightened.save_bytes(), defaulted.save_bytes());
    assert_eq!(spine.stats().executed, 0, "the saving spine stays mid-herd");
    declared_fan_in_matches_revalidation(&tightened);
}

/// §7.9 — THE STORMS RE-PINNED AT A CONFIGURED FAN-IN: the
/// 600-storm's shape at F=256 admits the first 256 declarers and
/// refuses the remaining 344 typed AT ADMISSION (admission order
/// = schedule order), the release order and execution order of
/// the ADMITTED graph are the canonical integers (the refused
/// never exist), and at the DEFAULTS the same 600-declarer shape
/// admits all 600 (within-cap graphs unchanged — the compat bar).
#[test]
fn storms_re_pinned_at_a_configured_fan_in() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        100,
    );
    spine.set_admission_bounds(admission(64, 256, 1024));
    let prereq = spine.schedule(spec(0, Field::Near, 10, 9999)).unwrap();
    let mut refused = 0u64;
    let mut admitted = 0u64;
    for i in 0..600u64 {
        match spine.schedule(dep_spec(1, Field::Near, 1, i, vec![prereq])) {
            Ok(_) => admitted += 1,
            Err(ScheduleError::PrerequisiteFanInExceeded { .. }) => refused += 1,
            other => panic!("unexpected schedule outcome: {other:?}"),
        }
    }
    assert_eq!(
        admitted, 256,
        "the admission-order refusal point: exactly F"
    );
    assert_eq!(refused, 344);
    assert_eq!(
        spine.stats().scheduled,
        257,
        "the refused declarers never exist"
    );
    declared_fan_in_matches_revalidation(&spine);
    // The 256 admitted park inside one tick's allowances (256 ≤
    // 150 + 106 of the redistribution phase's 150).
    spine.run_ticks(9);
    assert_eq!(spine.blocked_count(), 256);
    declared_fan_in_matches_revalidation(&spine);
    // Tick 10: the prerequisite executes; the atomic release
    // visits exactly 256 — bounded by F, overshooting the
    // phase's 150-unit allowance exactly as the E-10 contract
    // records (the bound gates the next iteration).
    spine.run_tick();
    let counters = spine.housekeeping_stats();
    assert_eq!(counters.waiter_visits, 256);
    assert_eq!(counters.release_unblocks, 256);
    assert_eq!(counters.release_decrements, 0);
    assert_release_charge_identity(&spine);
    // The deferred waiters execute over subsequent ticks in
    // canonical (due, seq) order — the exact accepted sequence.
    spine.run_to_completion(100);
    let mut expected = vec![9999u64];
    expected.extend(0..256);
    assert_eq!(spine.world().executed, expected);
    assert_eq!(spine.stats().executed, 257);
    declared_fan_in_matches_revalidation(&spine);

    // At the DEFAULTS the same shape admits all 600 — within-cap
    // graphs unchanged (compat bar 0's live re-run).
    let mut wide = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        100,
    );
    let wide_prereq = wide.schedule(spec(0, Field::Near, 10, 9999)).unwrap();
    for i in 0..600u64 {
        assert!(
            wide.schedule(dep_spec(1, Field::Near, 1, i, vec![wide_prereq]))
                .is_ok()
        );
    }
    assert_eq!(wide.stats().scheduled, 601);
    declared_fan_in_matches_revalidation(&wide);
}

/// §7.9 part 2 — BLOCKED-ONLY GRAPHS AND CYCLES: cycles remain
/// structurally impossible (the unknown-dependency gate — forward
/// references refused typed, unchanged by the caps), and a
/// blocked-only graph under a held root with over-cap declarers
/// behaves exactly as before: the refused declarers never exist,
/// the admitted graph parks on the held root, and
/// `run_to_completion` stops on the no-progressible-work rule
/// without burning its tick budget on motionless time.
#[test]
fn over_cap_declarers_never_exist_and_cycles_stay_structurally_impossible() {
    let mut spine = Spine::new(NoopWorld, 100);
    // The cycle gate: a forward reference is an unknown
    // dependency, refused typed (unchanged).
    let ghost = EventId { seq: 99 };
    assert!(
        matches!(spine.schedule(dep_spec(1, Field::Near, 1, 0, vec![ghost])), Err(
            ScheduleError::UnknownDependency(id)
        ) if id == ghost)
    );
    // The blocked-only graph: a held root and six would-be
    // declarers at F=4.
    spine.set_admission_bounds(admission(64, 4, 1024));
    let root = spine.schedule_held(spec(0, Field::Near, 1000, 0)).unwrap();
    let mut refused = 0u64;
    for i in 0..6u64 {
        match spine.schedule(dep_spec(1, Field::Near, 1, i, vec![root])) {
            Ok(_) => {}
            Err(ScheduleError::PrerequisiteFanInExceeded { .. }) => refused += 1,
            other => panic!("unexpected schedule outcome: {other:?}"),
        }
    }
    assert_eq!(refused, 2);
    assert_eq!(
        spine.stats().scheduled,
        5,
        "one held root plus the four admitted declarers"
    );
    assert_eq!(spine.declared_fan_in.get(&root.seq), Some(&4));
    declared_fan_in_matches_revalidation(&spine);
    // The admitted declarers park on the held root (blocked-only:
    // no queued work remains after the parks).
    spine.run_tick();
    assert_eq!(spine.blocked_count(), 4);
    assert_eq!(spine.pending_count(), 0);
    declared_fan_in_matches_revalidation(&spine);
    assert_release_charge_identity(&spine);
    // run_to_completion stops on the no-progressible-work rule —
    // exactly the pre-cap behavior (motionless time is not
    // burned; the graph stays unfinished, observably). The
    // manual tick above already parked everyone and emptied the
    // queues, so zero further ticks run.
    assert_eq!(
        spine.run_to_completion(50),
        0,
        "the parks emptied the queues — no motionless time is burned"
    );
    assert_eq!(spine.stats().executed, 0);
    assert_eq!(spine.blocked_count(), 4);
    assert!(spine.has_unfinished_work());
}

/// §7.10 — 100k UNRELATED OBLIGATIONS AT FIXED BUDGET: 100,000
/// independent events, zero dependencies, at budget 200 — the
/// audit's fixed-budget case, proving the caps cost nothing when
/// unused: zero parks, zero registrations, zero refusals, zero
/// crops, the per-tick worst housekeeping at zero (far under the
/// 4.5·budget = 900 ceiling), and the backlog slope monotone
/// decreasing through the per-tick `LaneReport` fields (no
/// hand-sampling).
#[test]
fn one_hundred_thousand_unrelated_obligations_drain_within_the_closed_form() {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        200,
    );
    for i in 0..100_000u64 {
        spine
            .schedule(spec(0, Field::Near, 1, i))
            .expect("the unrelated population schedules");
    }
    assert_eq!(spine.stats().scheduled, 100_000);
    // The integer ceiling (§5.3): Σ phase caps ≤ 3·budget, each
    // phase's allowance 1.5× — 4.5·budget blended — with no
    // terminal overshoot to add (nothing ever releases: F is
    // never in play in this fixture).
    let ceiling = 3u64 * 200 + 3 * (200 / 2);
    assert_eq!(ceiling, 900, "4.5·budget at B=200");
    let mut ticks = 0u64;
    let mut previous_backlog = u64::MAX;
    while spine.has_unfinished_work() {
        spine.run_tick();
        ticks += 1;
        // The published per-tick worst never crosses the
        // whole-tick ceiling (§5.3: Σ phase caps ≤ 3·budget →
        // 4.5·budget blended; no overshoot — nothing to release).
        assert!(
            spine.housekeeping_stats().worst_tick_housekeeping <= ceiling,
            "tick {ticks}: the closed-form ceiling holds"
        );
        let report = spine.lane_report();
        assert!(
            report.housekeeping_backlog_near <= previous_backlog,
            "tick {ticks}: the slope is monotone decreasing ({} after {})",
            report.housekeeping_backlog_near,
            previous_backlog
        );
        previous_backlog = report.housekeeping_backlog_near;
        if ticks == 1 {
            assert_eq!(report.housekeeping_backlog_near, 99_800);
        }
    }
    assert!(ticks >= 500, "drains over at least 500 ticks ({ticks})");
    assert_eq!(ticks, 500);
    assert_eq!(spine.stats().executed, 100_000);
    assert_eq!(spine.world().executed.len(), 100_000);
    let counters = spine.housekeeping_stats();
    assert_eq!(counters.parks, 0, "unrelated ⇒ no caps touched");
    assert_eq!(counters.dependency_registrations, 0);
    assert_eq!(counters.worst_tick_dependency_registrations, 0);
    assert_eq!(counters.follow_ups_cropped, 0);
    assert_eq!(counters.worst_tick_housekeeping, 0);
    assert_eq!(counters.waiter_visits, 0);
    assert_eq!(spine.stats().budget_exhausted_ticks, 499);
    // The canonical execution order survived the whole drain.
    assert_eq!(spine.world().executed, (0..100_000u64).collect::<Vec<_>>());
}

/// §7.11 — THE COMPOSITE PER-TICK MAXIMUM: a storm (a parking
/// herd on one prerequisite), a release overshoot, and a
/// follow-up emitter in ONE world at small configured caps
/// (B=10, D=4, F=8, K=4): after every tick the published tick
/// housekeeping sits at or under the §2 ceiling evaluated at
/// (B, D, F, K) — `4.5·B + 4F` in blended units — the closed form
/// pinned as an integer bound on a real adversarial composition,
/// and the run completes with conservation exact.
#[test]
fn the_composite_per_tick_maximum_respects_the_closed_form_ceiling() {
    struct CompositeWorld;
    impl World for CompositeWorld {
        fn execute(&mut self, event: &Event, ctx: &mut ExecCtx) {
            if event.class == EventClass::new(3) {
                for i in 0..6u64 {
                    ctx.follow_up(1, EventClass::new(2), 100 + i, Vec::new());
                }
            }
        }
        fn fingerprint(&self, fp: &mut Fingerprinter) {
            fp.write_str("engine-core/spine/t08-composite/1");
        }
    }
    const BUDGET: u64 = 10;
    const FAN_IN: u64 = 8;
    let mut spine = Spine::new(CompositeWorld, BUDGET as u32);
    spine.set_admission_bounds(admission(4, FAN_IN, 4));
    // The herd: one far-due prerequisite, eight declarers (F=8),
    // the ninth refused.
    let prereq = spine.schedule(spec(0, Field::Near, 30, 9999)).unwrap();
    for i in 0..8u64 {
        assert!(
            spine
                .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
                .is_ok()
        );
    }
    assert!(matches!(
        spine.schedule(dep_spec(1, Field::Near, 1, 8, vec![prereq])),
        Err(ScheduleError::PrerequisiteFanInExceeded { .. })
    ));
    // The follow-up emitters: two six-attempt emitters at K=4.
    for _ in 0..2u64 {
        spine
            .schedule(spec(3, Field::Near, 1, 6))
            .expect("the emitter schedules");
    }
    assert_eq!(
        spine.stats().scheduled,
        11,
        "1 + 8 + 2 — the refused never exist"
    );
    // The integer ceiling (§5.3): Σ phase caps ≤ 3·B, each
    // phase's allowance 1.5×, plus the per-phase terminal
    // overshoot 4F — the closed form evaluated at the caps.
    let ceiling = 3 * BUDGET + 3 * (BUDGET / 2) + 4 * FAN_IN;
    assert_eq!(ceiling, 77);
    let mut ticks = 0u64;
    while spine.has_unfinished_work() {
        spine.run_tick();
        ticks += 1;
        assert!(
            spine.housekeeping_stats().worst_tick_housekeeping <= ceiling,
            "tick {ticks}: the published worst {} sits within the closed-form \
             ceiling {ceiling}",
            spine.housekeeping_stats().worst_tick_housekeeping
        );
        declared_fan_in_matches_revalidation(&spine);
        assert_release_charge_identity(&spine);
        // Conservation at every boundary (a refused or cropped
        // event simply never enters `scheduled`).
        let stats = spine.stats();
        assert_eq!(
            stats.scheduled,
            stats.executed
                + spine.pending_count() as u64
                + spine.blocked_count() as u64
                + spine.held_count() as u64,
            "tick {ticks}: conservation"
        );
    }
    assert_eq!(ticks, 30, "the prerequisite's due bounds the run");
    assert_eq!(
        spine.stats().executed,
        19,
        "prereq + 8 declarers + 2 emitters + 8 children"
    );
    assert_eq!(spine.housekeeping_stats().follow_ups_cropped, 4);
    assert_eq!(spine.stats().invalid_dropped, 0);
    assert_eq!(spine.housekeeping_stats().worst_tick_housekeeping, 8);
}
