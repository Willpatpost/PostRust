use super::*;

// -------------------------------- A22-core retention policy tests (P2 L7)

/// The consequence-freedom world-class capability (the fixtures'
/// shorthand — the test driver asserting its world is
/// permanently consequence-free: `NoopWorld`, `SaveableNoopWorld`,
/// and `SustainedWorld` never read execution history, which is
/// exactly the Class-1 contract; production callers construct it
/// at their own composition boundary, T07/CA-07).
fn eligibility() -> ConsequenceFreedom {
    ConsequenceFreedom::permanently_free()
}

/// THE OPT-OUT CONTRACT: no policy — the default — never
/// auto-compacts, and the policy's PRESENCE alone (configured but
/// never firing) changes no observable: fingerprints and save
/// bytes stay byte-identical to a never-configured spine. A
/// policy cleared after a firing freezes the cadence (future
/// ticks never fire) while the already-cut history stays
/// compacted, and a restored spine resumes with no policy and
/// default counters — configuration is never wire state.
#[test]
fn retention_policy_is_opt_in_and_its_presence_changes_nothing() {
    // The default: real work, never compacted, zero counters.
    let build = || {
        let mut spine = Spine::new(SaveableNoopWorld, 50);
        for t in 1..=6u64 {
            for i in 0..10u64 {
                spine
                    .schedule(spec(0, Field::Near, t, t * 100 + i))
                    .expect("schedule");
            }
        }
        spine
    };
    let mut plain = build();
    plain.run_ticks(6);
    assert_eq!(plain.history_kind(), HistoryKind::Full);
    assert_eq!(plain.retention_policy(), None);
    assert_eq!(plain.retention_stats(), RetentionStats::default());

    // The same scenario with a policy whose threshold the ledger
    // never reaches: identical fingerprints, identical saves —
    // configuration alone is not logical state.
    let mut configured = build();
    let fingerprint_before = configured.engine_fingerprint();
    configured.set_retention_policy(policy(10_000, 4_096), eligibility());
    assert_eq!(
        configured.engine_fingerprint(),
        fingerprint_before,
        "setting a policy touches no fingerprinted state"
    );
    configured.run_ticks(6);
    assert_eq!(configured.history_kind(), HistoryKind::Full);
    assert_eq!(configured.retention_stats(), RetentionStats::default());
    assert_eq!(configured.engine_fingerprint(), plain.engine_fingerprint());
    assert_eq!(configured.save_bytes(), plain.save_bytes());

    // Cleared after firing: the cadence freezes, the cut persists,
    // and the restored spine — carrying the compacted history —
    // resumes with no policy and default counters. Six ticks of
    // 10 executions against retain 10 / chunk 40 (threshold 50)
    // fire exactly once, at tick 6 (60 > 50, cutting 40).
    let mut frozen = build();
    frozen.set_retention_policy(policy(10, 40), eligibility());
    frozen.run_ticks(6);
    let fired = frozen.retention_stats();
    assert_eq!(fired.compactions, 1);
    assert_eq!(fired.summarized_total, 40);
    assert_eq!(fired.last_chunk, 40);
    assert_eq!(fired.max_chunk, 40);
    frozen.clear_retention_policy();
    let bytes = frozen.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(restored.retention_policy(), None);
    assert_eq!(restored.retention_stats(), RetentionStats::default());
    // More work after the clear and the restore: neither spine
    // fires again — the restored spine carries no policy, and the
    // cleared one keeps its word. Both stay compacted (history
    // already cut); the counters freeze at the firing values.
    for t in 7..=9u64 {
        for target in [&mut frozen, &mut restored] {
            for i in 0..10u64 {
                target
                    .schedule(spec(0, Field::Near, t, t * 100 + i))
                    .expect("schedule");
            }
        }
    }
    frozen.run_ticks(3);
    restored.run_ticks(3);
    assert_eq!(frozen.retention_stats(), fired);
    assert_eq!(restored.retention_stats(), RetentionStats::default());
    assert!(matches!(
        frozen.history_kind(),
        HistoryKind::Compacted { .. }
    ));
    assert!(matches!(
        restored.history_kind(),
        HistoryKind::Compacted { .. }
    ));
}

/// THE CADENCE, EXACT: 100 executions per tick against
/// retain 10 / chunk 300 (threshold 310). The ledger sawtooths
/// 100 → 200 → 300, fires at tick 4 (400 > 310, cutting exactly
/// one chunk of 300), and repeats — firings at ticks 4, 7, 10 —
/// with the retained ledger never above the hysteresis band's
/// top, the count identity (`summarized + retained == executed`)
/// holding at every boundary, and the no-policy twin — the same
/// schedule, the same ticks — indistinguishable in every
/// authoritative observable at every tick (the drain semantics
/// are policy-invisible: the checkpoint runs at the tick
/// boundary, after every drain phase, never mid-tick), while its
/// FULL ledger provides the verbatim suffix the retained tail
/// must equal.
#[test]
fn retention_policy_fires_at_the_documented_cadence() {
    let build = || {
        let mut spine = Spine::new(SaveableNoopWorld, 100);
        for t in 1..=10u64 {
            for i in 0..100u64 {
                spine
                    .schedule(spec(0, Field::Near, t, t * 100 + i))
                    .expect("schedule");
            }
        }
        spine
    };
    let mut spine = build();
    spine.set_retention_policy(policy(10, 300), eligibility());
    let mut twin = build();

    // The exact per-tick shape: (retained length, cumulative
    // firings). Ticks 1-3 grow inside the band; tick 4 crosses
    // the threshold and fires; the sawtooth repeats every 3 ticks.
    let expected: [(u64, u64); 10] = [
        (100, 0),
        (200, 0),
        (300, 0),
        (100, 1),
        (200, 1),
        (300, 1),
        (100, 2),
        (200, 2),
        (300, 2),
        (100, 3),
    ];
    for (index, &(len, firings)) in expected.iter().enumerate() {
        let tick = index + 1;
        spine.run_tick();
        twin.run_tick();
        assert_eq!(
            spine.ledger_retained().len() as u64,
            len,
            "tick {tick}: the retained length"
        );
        let stats = spine.retention_stats();
        assert_eq!(stats.compactions, firings, "tick {tick}: firing count");
        if firings > 0 {
            assert_eq!(stats.last_chunk, 300, "tick {tick}: the cut is one chunk");
            assert_eq!(stats.max_chunk, 300, "tick {tick}: the largest cut");
            assert_eq!(stats.summarized_total, firings * 300);
            // The compacted count identity at every boundary.
            let HistoryKind::Compacted {
                summarized_records,
                retained_records,
                ..
            } = spine.history_kind()
            else {
                panic!("tick {tick}: a firing has compacted the spine");
            };
            assert_eq!(
                summarized_records + retained_records,
                spine.stats().executed,
                "tick {tick}: count identity"
            );
            assert_eq!(retained_records, len);
            // The retained tail is the twin's verbatim suffix.
            let twin_ledger = twin.ledger();
            assert_eq!(
                spine.ledger_retained(),
                &twin_ledger[twin_ledger.len() - len as usize..],
                "tick {tick}: the tail is the control's verbatim suffix"
            );
        } else {
            assert_eq!(spine.history_kind(), HistoryKind::Full);
            assert_eq!(stats, RetentionStats::default());
        }
        // The authority and the drain semantics: identical to the
        // no-policy twin — stats, queues, watermarks, the report.
        assert_eq!(spine.stats(), twin.stats(), "tick {tick}: stats");
        assert_eq!(spine.pending_count(), twin.pending_count());
        assert_eq!(spine.blocked_count(), twin.blocked_count());
        assert_eq!(spine.held_count(), twin.held_count());
        assert_eq!(
            spine.max_executed_due(),
            twin.max_executed_due(),
            "tick {tick}: the watermark's max input"
        );
        assert_eq!(
            spine.processed_through(),
            twin.processed_through(),
            "tick {tick}: the safe watermark"
        );
        assert_eq!(
            spine.lane_report(),
            twin.lane_report(),
            "tick {tick}: report"
        );
        // Conservation on both.
        for s in [&spine, &twin] {
            let stats = s.stats();
            assert_eq!(
                stats.scheduled,
                stats.executed
                    + s.pending_count() as u64
                    + s.blocked_count() as u64
                    + s.held_count() as u64,
                "tick {tick}: conservation"
            );
        }
    }
    // The final shape: 1000 executed, 900 summarized, 100 retained.
    assert_eq!(spine.stats().executed, 1000);
    let HistoryKind::Compacted {
        summarized_records, ..
    } = spine.history_kind()
    else {
        panic!("the cadence compacted the spine");
    };
    assert_eq!(summarized_records, 900);
    assert_eq!(spine.ledger_retained().len(), 100);
}

/// THE AUTHORITY SURVIVES EVERY CUT: after the cadence has
/// summarized 600 of 700 executed records (seven ticks), executed
/// membership still answers for SUMMARIZED identities — the
/// unfinished complement, never the ledger, is the authority —
/// matching the twin's full-ledger ground truth for every
/// allocated identity; a follow-up may depend on a summarized
/// (already-executed) identity exactly as on the twin; unknown
/// identities are still rejected; and identical continuations
/// agree on stats, watermark, and the verbatim suffix at the cut.
#[test]
fn policy_compaction_preserves_the_identity_authority() {
    let build = || {
        let mut spine = Spine::new(SaveableNoopWorld, 100);
        for t in 1..=10u64 {
            for i in 0..100u64 {
                spine
                    .schedule(spec(0, Field::Near, t, t * 100 + i))
                    .expect("schedule");
            }
        }
        spine
    };
    let mut spine = build();
    spine.set_retention_policy(policy(10, 300), eligibility());
    let mut twin = build();
    spine.run_ticks(7);
    twin.run_ticks(7);
    // 700 executed, 600 summarized (firings at ticks 4 and 7):
    // the complement answers for all 1000 allocated identities.
    let twin_executed: BTreeSet<u64> = twin.ledger().iter().map(|record| record.id.seq).collect();
    assert_eq!(twin_executed.len(), 700);
    let HistoryKind::Compacted {
        summarized_records, ..
    } = spine.history_kind()
    else {
        panic!("two firings have compacted the spine");
    };
    assert_eq!(summarized_records, 600);
    for seq in 0..1000u64 {
        assert_eq!(
            spine.is_executed(EventId { seq }),
            twin_executed.contains(&seq),
            "membership mismatch at #{seq} — summarized identities answer through the complement"
        );
    }
    // A follow-up on a SUMMARIZED identity: accepted on both
    // spines identically (the dependency gates consult
    // executed-membership, never the ledger); the unknown
    // identity is rejected on both.
    let summarized = EventId { seq: 5 };
    assert!(spine.is_executed(summarized));
    assert!(
        spine
            .schedule(dep_spec(9, Field::Near, 12, 7, vec![summarized]))
            .is_ok()
    );
    assert!(
        twin.schedule(dep_spec(9, Field::Near, 12, 7, vec![summarized]))
            .is_ok()
    );
    let unknown = EventId { seq: 5000 };
    for target in [&mut spine, &mut twin] {
        let bad = dep_spec(9, Field::Near, 12, 8, vec![unknown]);
        assert!(matches!(
            target.schedule(bad),
            Err(ScheduleError::UnknownDependency(id)) if id == unknown
        ));
    }
    // Identical continuations: the follow-up executes at its due
    // on both, the stats and watermarks agree, and the compacted
    // history is the twin's verbatim suffix at the policy's cut
    // (firings at ticks 4, 7, 10 → 900 summarized, 101 retained).
    spine.run_ticks(8);
    twin.run_ticks(8);
    assert_eq!(spine.stats(), twin.stats());
    assert_eq!(spine.processed_through(), twin.processed_through());
    assert_eq!(spine.retention_stats().compactions, 3);
    let spine_cut = match spine.history_kind() {
        HistoryKind::Compacted {
            summarized_records, ..
        } => summarized_records as usize,
        HistoryKind::Full => unreachable!("the cadence compacted the spine"),
    };
    assert_eq!(spine_cut, 900);
    assert_eq!(
        spine.ledger_retained(),
        &twin.ledger()[spine_cut..],
        "the compacted history is the twin's verbatim suffix at the cut"
    );
}

/// THE POLICY CHANGES WHEN COMPACTION HAPPENS, NEVER WHAT: three
/// policy firings (3 × 300 records) and one explicit
/// [`Spine::compact`] to the same total window produce IDENTICAL
/// save bytes — the prefix chain is invocation-boundary-
/// independent — and a mid-cadence save→restore with the policy
/// re-configured reproduces the uninterrupted cadence byte for
/// byte (the wire carries the cut; the configuration rides along
/// out of band, and the restored counters count only the new
/// session's firings).
#[test]
fn policy_cadence_equals_the_equivalent_explicit_compaction() {
    let build = || {
        let mut spine = Spine::new(SaveableNoopWorld, 100);
        for t in 1..=10u64 {
            for i in 0..100u64 {
                spine
                    .schedule(spec(0, Field::Near, t, t * 100 + i))
                    .expect("schedule");
            }
        }
        spine
    };
    // The auto cadence: 10 ticks, firings at 4/7/10 (900
    // summarized, 100 retained).
    let mut auto = build();
    auto.set_retention_policy(policy(10, 300), eligibility());
    auto.run_ticks(10);
    assert_eq!(auto.retention_stats().compactions, 3);
    // The explicit equivalent: the same ticks, one manual cut to
    // the same window.
    let mut manual = build();
    manual.run_ticks(10);
    manual.compact(100).expect("the equivalent window compacts");
    assert_eq!(
        auto.save_bytes(),
        manual.save_bytes(),
        "3 × 300 policy firings and one explicit 900-record cut agree byte for byte"
    );

    // Mid-cadence save→restore→reconfigure→continue: identical
    // bytes to the never-interrupted cadence. The save at tick 5
    // carries one firing (300 summarized, 200 retained); the
    // restored spine fires at ticks 7 and 10 — the cadence
    // resumes exactly where the wire left it.
    let mut interrupted = build();
    interrupted.set_retention_policy(policy(10, 300), eligibility());
    interrupted.run_ticks(5);
    let bytes = interrupted.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(
        restored.save_bytes(),
        bytes,
        "the round trip is byte-identical"
    );
    assert_eq!(
        restored.retention_policy(),
        None,
        "configuration never rides the wire"
    );
    restored.set_retention_policy(policy(10, 300), eligibility());
    restored.run_ticks(5);
    assert_eq!(restored.retention_stats().compactions, 2);
    assert_eq!(
        restored.save_bytes(),
        auto.save_bytes(),
        "the interrupted-and-resumed cadence is byte-identical to the uninterrupted one"
    );
}

/// THE BACKLOG DRAINS CHUNK-BOUNDED: a pre-existing 1000-record
/// ledger under a retain-10/chunk-100 policy compacts at most 100
/// records per tick — one bounded invocation per boundary, never
/// a monolithic cut — converging to the band in 9 ticks and
/// stopping (the design's "a 100k-record cut would be ~ms scale —
/// chunk caps it" made mechanical).
#[test]
fn policy_backlog_drains_one_chunk_per_tick() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    for t in 1..=10u64 {
        for i in 0..100u64 {
            spine
                .schedule(spec(0, Field::Near, t, t * 100 + i))
                .expect("schedule");
        }
    }
    spine.run_ticks(10);
    assert_eq!(spine.ledger_retained().len(), 1000);
    spine.set_retention_policy(policy(10, 100), eligibility());
    let mut len = 1000u64;
    for tick in 0..9u64 {
        spine.run_tick(); // no due work remains: only the checkpoint acts
        len -= 100;
        let stats = spine.retention_stats();
        assert_eq!(stats.compactions, tick + 1, "one invocation per tick");
        assert_eq!(
            stats.last_chunk, 100,
            "each invocation cuts exactly one chunk"
        );
        assert_eq!(spine.ledger_retained().len() as u64, len);
    }
    // Inside the band (100 ≤ 110): the cadence stops.
    spine.run_tick();
    assert_eq!(spine.retention_stats().compactions, 9);
    assert_eq!(spine.ledger_retained().len(), 100);
    // The count identity survived the drain.
    let HistoryKind::Compacted {
        summarized_records, ..
    } = spine.history_kind()
    else {
        panic!("the backlog drain compacted the spine");
    };
    assert_eq!(
        summarized_records + 100,
        spine.stats().executed,
        "900 summarized + 100 retained == 1000 executed"
    );
}

/// BOUNDED ACTIVE RAM UNDER SUSTAINED LOAD (the re-audit's bar —
/// engine work and resident memory proportional to the relevant
/// workload, not historical state): 500 ticks of budget-saturated
/// self-feeding execution — 50,000 executions against a
/// retain 128 / chunk 300 policy (bound 428; 128 ≥ budget so the
/// current tick's records always stay verbatim) — keep the
/// retained ledger at or under the bound at EVERY tick boundary,
/// conservation exact at every boundary, the count identity exact
/// at every firing, while `stats.executed` grows 100 per tick
/// without bound. The end-state save round-trips byte-identically
/// in the `spine-history/2` form, the restored spine resumes with
/// no policy (configuration never rides the wire), and the whole
/// 500-tick sustained run is double-run deterministic: two
/// independent runs produce identical save bytes, compacted
/// fingerprints, and counters (the E-8 double-run-identical
/// discipline).
#[test]
fn sustained_load_keeps_the_resident_ledger_at_the_bound() {
    const BUDGET: u64 = 100;
    const TICKS: u64 = 500;
    let policy_config = policy(128, 300);
    let bound = policy_config.resident_bound_records();

    let run = || {
        let mut spine = Spine::new(SustainedWorld, BUDGET as u32);
        for i in 0..BUDGET {
            spine
                .schedule(spec(5, Field::Near, 1, i))
                .expect("schedule");
        }
        spine.set_retention_policy(policy_config, eligibility());
        for tick in 1..=TICKS {
            spine.run_tick();
            let len = spine.ledger_retained().len() as u64;
            assert!(
                len <= bound,
                "tick {tick}: the retained ledger ({len}) is at or under the bound ({bound})"
            );
            // Conservation at every boundary: each execution
            // spawns exactly one successor.
            let stats = spine.stats();
            assert_eq!(
                stats.scheduled,
                stats.executed
                    + spine.pending_count() as u64
                    + spine.blocked_count() as u64
                    + spine.held_count() as u64,
                "tick {tick}: conservation"
            );
            assert_eq!(stats.executed, tick * BUDGET, "tick {tick}: saturation");
            // The count identity at every firing.
            if let HistoryKind::Compacted {
                summarized_records,
                retained_records,
                ..
            } = spine.history_kind()
            {
                assert_eq!(
                    summarized_records + retained_records,
                    stats.executed,
                    "tick {tick}: count identity"
                );
            }
            // With retain ≥ budget, the current tick's records are
            // always verbatim in the tail: the checkpoint runs at
            // the boundary, AFTER the tick's appends (sampled
            // every 50 ticks to keep the witness cheap).
            if tick % 50 == 0 {
                let retained = spine.ledger_retained();
                let current = &retained[retained.len() - BUDGET as usize..];
                assert!(
                    current
                        .iter()
                        .all(|record| record.executed_tick.as_u64() == tick),
                    "tick {tick}: the tick's own records survive verbatim"
                );
            }
        }
        spine
    };
    let spine = run();
    // The exact end shape: firings at ticks 5, 8, …, 500 (every
    // 3 ticks once the sawtooth settles) — 166 firings.
    assert_eq!(spine.stats().executed, TICKS * BUDGET);
    assert_eq!(spine.retention_stats().compactions, 166);
    assert_eq!(spine.retention_stats().summarized_total, 49_800);
    assert_eq!(spine.retention_stats().last_chunk, 300);
    assert_eq!(spine.retention_stats().max_chunk, 300);
    let HistoryKind::Compacted {
        summarized_records,
        retained_records,
        ..
    } = spine.history_kind()
    else {
        panic!("the sustained load compacted the spine");
    };
    assert_eq!(summarized_records, 49_800);
    assert_eq!(retained_records, 200);
    assert_eq!(spine.ledger_retained().len(), 200);
    // The round trip: byte-identical, no policy, the same state.
    let bytes = spine.save_bytes();
    let restored: Spine<SustainedWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(restored.save_bytes(), bytes);
    assert_eq!(restored.retention_policy(), None);
    assert_eq!(restored.retention_stats(), RetentionStats::default());
    assert_eq!(
        restored.compacted_fingerprint(),
        spine.compacted_fingerprint()
    );
    // DOUBLE-RUN DETERMINISM: the whole sustained run reproduces
    // byte for byte (the replay re-validates every per-tick
    // invariant above on the way).
    let replay = run();
    assert_eq!(replay.save_bytes(), bytes);
    assert_eq!(
        replay.compacted_fingerprint(),
        spine.compacted_fingerprint()
    );
    assert_eq!(replay.retention_stats(), spine.retention_stats());
}

// ----------------------------- CA-07 eligibility/lag/tail-move tests (F07)

/// THE REFUSAL ARM (CA-07): a retention bound declared WITHOUT the
/// consequence-eligibility acknowledgment never cuts — the
/// checkpoint refuses at every threshold crossing (counted), the
/// ledger's growth past the bound is exposed as lag, and arming
/// afterwards (the acknowledgment constructed at the composition
/// boundary) resumes the cadence and converges to the bound. The
/// sustained shape at ten executions per tick against
/// retain 4 / chunk 30 (bound 34): ticks 4–6 cross the threshold
/// and refuse, arming at tick 7 fires chunk-bounded cuts until the
/// ledger sits inside the band.
#[test]
fn unacknowledged_retention_bounds_refuse_and_expose_the_lag() {
    let mut spine = Spine::new(SustainedWorld, 10);
    for i in 0..10u64 {
        spine
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    spine.set_retention_bound(policy(4, 30));
    assert_eq!(spine.retention_policy(), Some(policy(4, 30)));
    assert!(
        !spine.retention_armed(),
        "a bound alone never arms the cadence"
    );
    spine.run_ticks(6);
    // 60 records against the 34 bound: three threshold crossings,
    // three refusals, zero cuts, the lag exposed.
    assert_eq!(spine.stats().executed, 60);
    assert_eq!(spine.retention_stats().refused_ticks, 3);
    assert_eq!(spine.retention_stats().compactions, 0);
    assert_eq!(spine.ledger_retained().len(), 60);
    assert_eq!(spine.retention_lag_records(), 60 - 34);
    assert!(matches!(spine.history_kind(), HistoryKind::Full));
    // Arming: the acknowledgment accompanies a fresh
    // configuration (the re-proof), and the cadence fires.
    spine.set_retention_policy(policy(4, 30), eligibility());
    assert!(spine.retention_armed());
    spine.run_tick();
    assert_eq!(spine.retention_stats().compactions, 1);
    assert_eq!(
        spine.retention_stats().refused_ticks,
        3,
        "armed: no more refusals"
    );
    // 70 records, one chunk of 30 cut: 40 retained, 6 above the
    // bound — the hysteresis band converging.
    assert_eq!(spine.ledger_retained().len(), 40);
    assert_eq!(spine.retention_lag_records(), 6);
    spine.run_ticks(3);
    // Tick 8 fires again (50 → 20); ticks 9–10 float inside the
    // band then fire once more (40 → 10): three armed firings
    // total, the ledger at or under the bound.
    assert_eq!(spine.retention_stats().compactions, 3);
    assert!(spine.ledger_retained().len() <= 34);
    assert_eq!(spine.retention_lag_records(), 0);
    assert!(matches!(
        spine.history_kind(),
        HistoryKind::Compacted { .. }
    ));
}

/// THE RESTORE→RECONFIGURE→NEXT-COMPACT PIN with UNRESOLVED
/// CONSEQUENCES (CA-07's mandated control): a spine whose blocked
/// waiter depends on a HELD prerequisite (an obligation that can
/// never complete while the hold stands — the unresolved
/// consequence) compacts on schedule around it; a mid-cadence
/// save→restore→re-arm→continue reproduces the uninterrupted
/// control's canonical saves BYTE FOR BYTE, and the re-arm is
/// required (the restored spine arrives unarmed — configuration
/// never rides the wire, and the acknowledgment never survives a
/// process boundary it was not re-proved at).
#[test]
fn restore_reconfigure_next_compact_matches_the_control_with_unresolved_consequences() {
    fn build() -> Spine<SaveableNoopWorld> {
        let mut spine = Spine::new(SaveableNoopWorld, 100);
        // The unresolved consequence: a waiter on a held
        // prerequisite — blocked forever, serialized with every
        // save, present at every compaction boundary.
        let held = spine
            .schedule_held(spec(0, Field::Near, 1, 999))
            .expect("schedule held");
        spine
            .schedule(dep_spec(0, Field::Near, 1, 1000, vec![held]))
            .expect("schedule");
        for t in 1..=6u64 {
            for i in 0..100u64 {
                spine
                    .schedule(spec(0, Field::Near, t, t * 100 + i))
                    .expect("schedule");
            }
        }
        spine
    }
    // The uninterrupted control: six ticks of 100 executions
    // against retain 10 / chunk 300 (bound 310) — one firing at
    // tick 4 (400 > 310, cutting 300), the blocked waiter
    // unresolved at every boundary.
    let mut control = build();
    control.set_retention_policy(policy(10, 300), eligibility());
    control.run_ticks(6);
    assert_eq!(control.retention_stats().compactions, 1);
    assert_eq!(
        control.blocked_count(),
        1,
        "the consequence stays unresolved"
    );
    assert_eq!(control.held_count(), 1);
    // The split: three ticks (no firing yet), save at the
    // boundary, restore, re-arm, continue.
    let mut split = build();
    split.set_retention_policy(policy(10, 300), eligibility());
    split.run_ticks(3);
    assert_eq!(split.retention_stats().compactions, 0);
    assert_eq!(split.blocked_count(), 1);
    let bytes = split.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(restored.save_bytes(), bytes, "the round trip is stable");
    assert_eq!(
        restored.retention_policy(),
        None,
        "the policy never rides the wire"
    );
    assert!(
        !restored.retention_armed(),
        "the acknowledgment never rides the wire"
    );
    assert_eq!(
        restored.blocked_count(),
        1,
        "the unresolved consequence survived"
    );
    assert_eq!(restored.retention_stats(), RetentionStats::default());
    // A bound without the proof would refuse; the re-armed policy
    // fires the SAME cut the control fired.
    restored.set_retention_bound(policy(10, 300));
    restored.run_ticks(1);
    assert_eq!(restored.retention_stats().refused_ticks, 1);
    assert_eq!(restored.retention_stats().compactions, 0);
    restored.set_retention_policy(policy(10, 300), eligibility());
    restored.run_ticks(2);
    assert_eq!(restored.retention_stats().compactions, 1);
    assert_eq!(
        restored.save_bytes(),
        control.save_bytes(),
        "restore → reconfigure → next compact is byte-identical to the control"
    );
    assert_eq!(
        restored.compacted_fingerprint(),
        control.compacted_fingerprint()
    );
}

/// THE LOGICAL HEAD, MEASURED (T07 §7 — the CA-07 :6920 witness
/// INVERTED by the approved design's §5.9: the drain's per-firing
/// `retained`-record tail move becomes ZERO — the cut is a `head`
/// bump, the summarized prefix dead physical slack): per firing
/// that does not trigger the amortized compact, every surviving
/// record keeps its EXACT physical index (witnessed below; the
/// red-first witness `red_witness_drain_moves_surviving_records_
/// at_every_firing` failed against the drain with
/// `left: seq 200, right: seq 100` at physical index 100 before
/// this landed), and the amortized compact — one
/// `Vec::drain(..head)` when the dead prefix reaches the live
/// tail's size — bounds TOTAL moves by TOTAL discarded records
/// over any prefix of the run (each record physically moved at
/// most once per discard batch, amortized ≤ one move per
/// discarded record, versus the drain's one move per RETAINED
/// record per firing). The capacity witness stays the allocation
/// proof (the IA-07 discipline — operation counts, never
/// wall-clock): the buffer never shrinks and never regrows after
/// the first firing (the head bump and the amortized drain both
/// retain the high-water capacity, so the sustained loop fires
/// with ZERO ledger allocations), and after any firing the
/// capacity strictly exceeds the live tail.
#[test]
fn policy_compaction_bumps_a_logical_head_with_amortized_moves() {
    // Three regimes: the two CA-07 measured windows at chunk 300
    // (retain 128 fires at ticks 5/8/11 from 500 down to 200
    // live; retain 300 fires at ticks 7/10 from 700 down to 400
    // live), and the wide-window regime at chunk 100 (retain 400
    // fires at ticks 6-12 with the amortized compact co-firing
    // at tick 10 — six pure head bumps around it).
    for (retain, chunk, ticks) in [(128u64, 300u64, 12u64), (300, 300, 12), (400, 100, 12)] {
        let mut spine = Spine::new(SustainedWorld, 100);
        for i in 0..100u64 {
            spine
                .schedule(spec(5, Field::Near, 1, i))
                .expect("schedule");
        }
        spine.set_retention_policy(policy(retain, chunk), eligibility());
        let mut capacity_high_water: usize = 0;
        let mut total_moves: u64 = 0;
        let mut total_discarded: u64 = 0;
        let mut discarded_since_compact: u64 = 0;
        let mut firings: u64 = 0;
        let mut pure_bumps: u64 = 0;
        for tick in 1..=ticks {
            // The pre-firing physical snapshot: the survivors'
            // exact positions (the zero-move oracle).
            let pre_physical: Vec<EventId> = spine.ledger.iter().map(|record| record.id).collect();
            let pre_head = spine.head;
            let pre_len = spine.ledger.len();
            spine.run_tick();
            // The capacity witness: never shrinks, never regrows
            // after the first firing (the head bump and the
            // amortized drain both keep the buffer).
            let capacity = spine.ledger.capacity();
            assert!(
                capacity >= capacity_high_water,
                "tick {tick}: the ledger buffer never shrinks (retain {retain})"
            );
            capacity_high_water = capacity_high_water.max(capacity);
            let stats = spine.retention_stats();
            if stats.compactions > firings {
                firings = stats.compactions;
                let cut = stats.last_chunk;
                assert_eq!(cut, chunk, "tick {tick}: the chunk is constant");
                total_discarded += cut;
                discarded_since_compact += cut;
                let live = spine.ledger.len() - spine.head;
                if spine.head == 0 && spine.ledger.len() < pre_len {
                    // The amortized compact co-fired this tick:
                    // the drain moved exactly the live tail down
                    // (live records moved), bounded by the
                    // discards since the last compact.
                    assert!(
                        discarded_since_compact >= live as u64,
                        "tick {tick}: the compact's {live} moves ≤ the \
                         {discarded_since_compact} discards since the last compact \
                         (retain {retain})"
                    );
                    total_moves += live as u64;
                    discarded_since_compact = 0;
                } else {
                    // The pure head bump: zero bytes moved — the
                    // head advanced by exactly the cut, no record
                    // was removed (the tick's arrivals appended
                    // beyond the pre-firing physical length), and
                    // EVERY pre-firing record — dead prefix
                    // included — keeps its exact physical index.
                    assert_eq!(
                        spine.head,
                        pre_head + cut as usize,
                        "tick {tick}: the cut is a head bump (retain {retain})"
                    );
                    assert!(
                        spine.ledger.len() >= pre_len,
                        "tick {tick}: nothing was removed (retain {retain})"
                    );
                    for (offset, id) in pre_physical.iter().enumerate() {
                        assert_eq!(
                            spine.ledger[offset].id, *id,
                            "tick {tick}: physical index {offset} stable across the \
                             firing (retain {retain})"
                        );
                    }
                    pure_bumps += 1;
                }
                // The amortized bound, cumulative at every firing.
                assert!(
                    total_moves <= total_discarded,
                    "tick {tick}: total moves {total_moves} ≤ total discards \
                     {total_discarded} (retain {retain})"
                );
                // The capacity discriminator: after any firing
                // the buffer strictly exceeds the live tail (the
                // high-water survives the cuts — a fresh tight
                // vector per firing would have made them equal).
                assert!(
                    spine.ledger.capacity() > spine.ledger_retained().len(),
                    "the high-water capacity survives every firing (retain {retain})"
                );
            }
        }
        let stats = spine.retention_stats();
        assert_eq!(stats.last_chunk, chunk, "the chunk is constant");
        assert_eq!(stats.max_chunk, chunk);
        assert_eq!(
            stats.summarized_total, total_discarded,
            "the discard accounting matches the cadence (retain {retain})"
        );
        // The published per-regime shape: retain 128 co-fires the
        // amortized compact at every firing (chunk 300 > the
        // 200-record live window — moves 200 per firing, still ≤
        // the 300 discarded); retain 300's first firing is a pure
        // bump and its second co-fires the compact (400 moves ≤
        // 600 discards); the wide window bumps six times around
        // its one compact (500 moves ≤ 700 discards).
        if retain == 128 {
            assert_eq!(firings, 3);
            assert_eq!(pure_bumps, 0);
            assert_eq!(total_moves, 600);
        } else if retain == 300 {
            assert_eq!(firings, 2);
            assert_eq!(pure_bumps, 1);
            assert_eq!(total_moves, 400);
        } else {
            assert_eq!(firings, 7);
            assert_eq!(pure_bumps, 6);
            assert_eq!(total_moves, 500);
        }
        assert!(
            total_moves <= total_discarded,
            "the amortized bound over the whole run (retain {retain})"
        );
    }
}

/// THE DEAD-PREFIX ROUND TRIP (T07 §5.9): a live spine carrying a
/// dead prefix (`head > 0`, physical slack present — only ever
/// after a compaction, per the head invariant) and its restored
/// tight image encode IDENTICAL bytes (the `spine-history/2`
/// section encodes the live tail only; the dead prefix is pure
/// physical slack, never logical, never serialized), the restore
/// rebuilds TIGHT (`head == 0`, the physical length equal to the
/// live length), and every public observable — history kind,
/// compacted fingerprint, stats — agrees between the two storage
/// shapes of the same logical state.
#[test]
fn dead_prefix_round_trips_byte_identical_and_restores_tight() {
    let mut spine = Spine::new(SustainedWorld, 100);
    for i in 0..100u64 {
        spine
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    spine.set_retention_policy(policy(400, 100), eligibility());
    spine.run_ticks(8);
    // Firings at ticks 6, 7, and 8: head 300, live 500, physical
    // 800 — the dead prefix present and the invariant holding.
    assert_eq!(spine.retention_stats().compactions, 3);
    assert_eq!(spine.head, 300);
    assert_eq!(spine.ledger_retained().len(), 500);
    assert_eq!(
        spine.ledger.len(),
        spine.ledger_retained().len() + spine.head,
        "the physical buffer is the live tail plus the dead prefix"
    );
    assert!(
        spine.compacted.is_some(),
        "the head invariant: head > 0 implies compacted.is_some()"
    );
    let bytes = spine.save_bytes();
    let restored: Spine<SustainedWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(
        restored.save_bytes(),
        bytes,
        "the dead prefix never reaches the wire — the round trip is byte-identical"
    );
    assert_eq!(restored.head, 0, "the restore rebuilds tight");
    assert_eq!(restored.ledger.len(), restored.ledger_retained().len());
    assert_eq!(restored.ledger.len(), spine.ledger_retained().len());
    assert_eq!(restored.history_kind(), spine.history_kind());
    assert_eq!(
        restored.compacted_fingerprint(),
        spine.compacted_fingerprint(),
        "the compacted domain hashes the live view — identical under both shapes"
    );
    assert_eq!(restored.stats(), spine.stats());
    assert_eq!(restored.retention_policy(), None);
}

/// THE IN-MEMORY EXECUTION-RECORD STRIDE, ASSERTED (T07 §8's
/// mandated measurement — the design's ~40 B estimate corrected
/// by the measured actual, exactly as the obligation requires):
/// the default representation reorders fields to minimize
/// padding, giving 8 (seq) + 8 (intended due) + 8 (executed
/// tick) + 2 (class) + 1 (field) + 1 (schedule kind) + 1 (late)
/// and 1 trailing pad, totaling 32. This is the unit the
/// retention cost reasoning prices — the pre-T07 drain's
/// per-firing bytes moved (`retained × 32`), the resident-bytes
/// estimate (`records × 32` against the ~31 B wire record), and
/// the amortized compact's move bound.
#[test]
fn execution_record_stride_is_thirty_two_bytes() {
    assert_eq!(
        std::mem::size_of::<ExecutionRecord>(),
        32,
        "the documented in-memory stride — a move here is a cost-model change, \
         never a silent one"
    );
}
