use super::*;

// ------------------------------- T07 retention-frontier tests (Class 2)

/// THE MOVING CUT, HELD (T07's central case — the audit's first,
/// and the RED-FIRST witness this battery grew out of: written
/// first against the OLD api as
/// `red_witness_standing_token_cuts_past_a_would_be_consumers_need`,
/// run RED at the pre-fix tree — the standing-token cadence cut
/// exactly the 30 records a would-be consumer still needed,
/// `left: 0, right: 30` — then replaced by this frontier form):
/// the threshold is exceeded, a registered consumer's
/// acknowledgment sits below the policy's cut, and the checkpoint
/// REFUSES — counted in `refused_ticks` AND
/// `frontier_hold_ticks`, both lag metrics advanced, no cut,
/// `history_kind()` stays `Full`, the ledger grows past the bound
/// with conservation exact at every boundary (the no-discard
/// rule made mechanical: a held frontier costs one threshold
/// comparison, never a record). The consumer then reads its
/// history intact; when it acknowledges 15 ordinals, the next
/// firing cuts EXACTLY `min(excess, chunk, eligible −
/// summarized)` = 15 — the clamp, not the policy's 30.
#[test]
fn retention_frontier_holds_the_cut_below_a_registered_consumers_need() {
    let mut spine = Spine::new(SustainedWorld, 10);
    for i in 0..10u64 {
        spine
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    spine.arm_retention_frontier(policy(4, 30));
    let accounting = consumer("accounting");
    spine
        .register_retention_consumer(accounting, 0)
        .expect("a fresh consumer on an uncut spine registers at zero");
    assert!(spine.retention_armed());
    // Six ticks with the consumer holding at ack 0: ticks 4–6
    // cross the bound (40/50/60 > 34) and every one refuses.
    for tick in 1..=6u64 {
        spine.run_tick();
        let stats = spine.retention_stats();
        assert_eq!(stats.compactions, 0, "tick {tick}: no cut while held");
        let expected_holds = tick.saturating_sub(3);
        assert_eq!(stats.frontier_hold_ticks, expected_holds);
        assert_eq!(stats.refused_ticks, expected_holds);
        // Conservation and the no-discard growth: every record
        // the world executed is still in the verbatim tail.
        assert_eq!(spine.stats().executed, tick * 10);
        assert_eq!(spine.ledger_retained().len() as u64, tick * 10);
        assert_eq!(
            spine.retention_lag_records(),
            (tick * 10).saturating_sub(34),
            "tick {tick}: the growth past the bound is exposed"
        );
        let stats = spine.stats();
        assert_eq!(
            stats.scheduled,
            stats.executed
                + spine.pending_count() as u64
                + spine.blocked_count() as u64
                + spine.held_count() as u64,
            "tick {tick}: conservation"
        );
    }
    // The would-be consumer's window — the first 30 records (the
    // executions of ticks 1–3) — is INTACT (the red witness's
    // assertion, now held by the frontier).
    let retained = spine.ledger_retained();
    assert_eq!(
        retained
            .iter()
            .filter(|record| record.executed_tick.as_u64() <= 3)
            .count(),
        30,
        "the consumer's un-released records survive the cadence"
    );
    assert_eq!(spine.retention_stats().retention_frontier_lag_records, 30);
    assert!(matches!(spine.history_kind(), HistoryKind::Full));
    // The consumer absorbs 15 ordinals (records 1–15); the next
    // crossing cuts exactly the released prefix — the clamp.
    spine
        .acknowledge_retention_through(accounting, 15)
        .expect("advancing ack");
    spine.run_tick();
    let stats = spine.retention_stats();
    assert_eq!(stats.compactions, 1);
    assert_eq!(stats.last_chunk, 15, "the cut is min(excess, chunk, 15)");
    assert_eq!(stats.summarized_total, 15);
    assert_eq!(spine.ledger_retained().len(), 70 - 15);
    assert_eq!(stats.retention_frontier_lag_records, 30 - 15);
    assert_eq!(
        stats.frontier_hold_ticks, 3,
        "the firing was clamped, not held"
    );
    // The count identity at the boundary.
    let HistoryKind::Compacted {
        summarized_records,
        retained_records,
        ..
    } = spine.history_kind()
    else {
        panic!("the clamped firing compacted the spine");
    };
    assert_eq!(
        summarized_records + retained_records,
        spine.stats().executed
    );
    // Records 16–30 (the rest of the consumer's window) are
    // still verbatim in the tail.
    let retained = spine.ledger_retained();
    assert_eq!(
        retained
            .iter()
            .filter(|record| record.executed_tick.as_u64() <= 3)
            .count(),
        15,
        "only the acknowledged 15 were cut; the rest of the window survives"
    );
}

/// THE CLAMPED CADENCE IS THE EXPLICIT SEQUENCE (the :6487
/// discipline extended to the frontier mode): a consumer
/// acknowledging past the threshold in steps makes each firing
/// cut exactly `min(excess, chunk, eligible − summarized)`, and
/// the resulting save bytes are BYTE-IDENTICAL both to one
/// explicit compaction of the same total window and to the
/// interleaved explicit compaction sequence with the same cuts
/// at the same tick boundaries — the frontier only ever vetoes
/// or clamps a firing, so the wire stays a function of the cut
/// sequence alone (the count identity holds at every boundary).
#[test]
fn retention_frontier_advances_in_clamped_steps_matching_the_explicit_sequence() {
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
    // The frontier cadence: the consumer acknowledges BETWEEN
    // ticks (its durable cadence — the value is visible to the
    // next checkpoint), and the firings cut [150, 150, 300, 100]
    // at ticks 4, 5, 7, 10 (700 summarized, 300 retained). The
    // step values are honest against the executed extent AT ACK
    // TIME (before the tick's own 100 executions — R2's ack
    // ceiling): the tick-7 step is 600 (the six ticks' executed
    // count), which releases the same 300-record window the
    // pre-R2 schedule's 700 did once the tick's own arrivals are
    // counted by the NEXT crossing.
    let mut frontier = build();
    frontier.arm_retention_frontier(policy(10, 300));
    let accounting = consumer("accounting");
    frontier
        .register_retention_consumer(accounting, 0)
        .expect("register");
    let schedule: [(u64, u64); 4] = [(4, 150), (5, 300), (7, 600), (10, 700)];
    let mut acked = 0u64;
    let mut cuts: Vec<(u64, u64)> = Vec::new(); // (tick, cut)
    for tick in 1..=10u64 {
        if let Some(&(_, ack_to)) = schedule.iter().find(|&&(at, _)| at == tick) {
            frontier
                .acknowledge_retention_through(accounting, ack_to)
                .expect("the step schedule is monotone");
            acked = ack_to;
        }
        // The oracle inputs, captured before the checkpoint runs.
        let pre_summarized = match frontier.history_kind() {
            HistoryKind::Compacted {
                summarized_records, ..
            } => summarized_records,
            HistoryKind::Full => 0,
        };
        frontier.run_tick();
        let stats = frontier.retention_stats();
        if stats.compactions > cuts.len() as u64 {
            // The at-checkpoint length: the post-firing retained
            // tail plus the cut (the tick's own arrivals
            // included).
            let at_len = frontier.ledger_retained().len() as u64 + stats.last_chunk;
            let expected = (at_len - 10)
                .min(300)
                .min(acked.saturating_sub(pre_summarized));
            assert_eq!(
                stats.last_chunk, expected,
                "tick {tick}: the cut is min(excess, chunk, eligible − summarized)"
            );
            cuts.push((tick, stats.last_chunk));
            let HistoryKind::Compacted {
                summarized_records,
                retained_records,
                ..
            } = frontier.history_kind()
            else {
                panic!("tick {tick}: a firing compacted the spine");
            };
            assert_eq!(
                summarized_records + retained_records,
                frontier.stats().executed,
                "tick {tick}: count identity"
            );
        }
    }
    assert_eq!(
        cuts,
        vec![(4, 150), (5, 150), (7, 300), (10, 100)],
        "the clamped cut sequence"
    );
    assert_eq!(frontier.ledger_retained().len(), 300);
    // The explicit one-cut equivalent: the same ticks, one manual
    // cut of the same total window (the prefix chain is
    // invocation-boundary-independent — the :6487 pin).
    let mut manual = build();
    manual.run_ticks(10);
    manual.compact(300).expect("the equivalent window compacts");
    assert_eq!(
        frontier.save_bytes(),
        manual.save_bytes(),
        "the clamped cadence and one explicit 700-record cut agree byte for byte"
    );
    // The interleaved explicit equivalent: the same cuts at the
    // same tick boundaries, through the driver's own tool.
    let mut stepped = build();
    let mut total_cut = 0u64;
    for tick in 1..=10u64 {
        stepped.run_tick();
        let firings_through: u64 = cuts
            .iter()
            .filter(|&&(at, _)| at <= tick)
            .map(|&(_, cut)| cut)
            .sum();
        if firings_through > total_cut {
            total_cut = firings_through;
            let executed = stepped.stats().executed;
            stepped
                .compact(executed - total_cut)
                .expect("the step window compacts");
        }
    }
    assert_eq!(
        frontier.save_bytes(),
        stepped.save_bytes(),
        "the clamped cadence and the interleaved explicit sequence agree byte for byte"
    );
}

/// Every refusal is TYPED and every hold is COUNTED (the §5.3
/// matrix): an armed-but-empty frontier never cuts (the
/// empty-frontier fail-closed rule — `min(∅)` is a refusal,
/// never a permission, and `retention_armed` reports the truth);
/// an acknowledgment for an unknown consumer is a typed
/// `UnknownConsumer`; a regressing acknowledgment is a typed
/// `Regression` (monotonicity enforced, never assumed); a
/// registration whose vouch sits below the standing cut is the
/// typed join-time impossibility (`NeedsSummarizedRecords` — the
/// register rule); a duplicate registration and a registration
/// without a frontier armed are typed wiring refusals.
#[test]
fn retention_frontier_refusals_are_typed() {
    let mut spine = Spine::new(SustainedWorld, 10);
    for i in 0..10u64 {
        spine
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    // Registration without a frontier armed: a wiring mistake,
    // surfaced typed — never a silent registry entry.
    let audit = consumer("audit");
    assert!(matches!(
        spine.register_retention_consumer(audit, 0),
        Err(RetentionRegisterError::FrontierNotArmed { id }) if id == audit
    ));
    spine.arm_retention_frontier(policy(4, 30));
    assert!(
        !spine.retention_armed(),
        "an empty frontier is not an armed cadence"
    );
    spine.run_ticks(4);
    // 40 records against the 34 bound: the empty frontier
    // refuses exactly like an unarmed policy — counted, exposed,
    // never a permission.
    let stats = spine.retention_stats();
    assert_eq!(stats.compactions, 0);
    assert_eq!(stats.frontier_hold_ticks, 1);
    assert_eq!(stats.refused_ticks, 1);
    assert_eq!(stats.retention_frontier_lag_records, 30);
    assert_eq!(spine.ledger_retained().len(), 40);
    // An acknowledgment for a consumer that was never registered.
    let unknown = consumer("never-registered");
    assert!(matches!(
        spine.acknowledge_retention_through(unknown, 10),
        Err(RetentionAckError::UnknownConsumer { id }) if id == unknown
    ));
    // Registration and the monotone rule.
    spine
        .register_retention_consumer(audit, 20)
        .expect("register at a durable read point");
    spine
        .acknowledge_retention_through(audit, 35)
        .expect("advancing");
    assert!(matches!(
        spine.acknowledge_retention_through(audit, 34),
        Err(RetentionAckError::Regression {
            id,
            acknowledged_through: 35,
            attempted_through: 34,
        }) if id == audit
    ));
    assert!(matches!(
        spine.register_retention_consumer(audit, 40),
        Err(RetentionRegisterError::AlreadyRegistered {
            id,
            acknowledged_through: 35,
        }) if id == audit
    ));
    // The register rule: a consumer joining a COMPACTED spine
    // vouches the standing cut or is refused typed.
    let mut compacted = Spine::new(SaveableNoopWorld, 100);
    for t in 1..=4u64 {
        for i in 0..100u64 {
            compacted
                .schedule(spec(0, Field::Near, t, t * 100 + i))
                .expect("schedule");
        }
    }
    compacted.run_ticks(4);
    compacted.compact(100).expect("an explicit 300-record cut");
    compacted.arm_retention_frontier(policy(10, 300));
    let late = consumer("late-joiner");
    assert!(matches!(
        compacted.register_retention_consumer(late, 299),
        Err(RetentionRegisterError::NeedsSummarizedRecords {
            id,
            summarized_records: 300,
            consumer_read_point: 299,
        }) if id == late
    ));
    compacted
        .register_retention_consumer(late, 300)
        .expect("vouching the standing cut registers");
    assert_eq!(
        compacted.retention_consumer_lag(late),
        Some(0),
        "the sole consumer is the leader"
    );
}

/// THE RESTORE→RE-REGISTER→CONTINUE PIN (the :6824 control shape
/// extended to the frontier): a mid-cadence save→restore arrives
/// with the frontier EMPTY and the policy cleared (no
/// acknowledgment, no consumer registry, no counter ever rides
/// the wire — a restored process can never resume cutting on a
/// vouch a prior process made); re-arming and re-registering
/// with the consumer's durably-derived ack reproduces the
/// uninterrupted control's save BYTE FOR BYTE under the same
/// acknowledgment schedule, and the restored process that fails
/// to re-register REFUSES instead of cutting.
#[test]
fn retention_frontier_restore_requires_fresh_registration() {
    fn build() -> Spine<SustainedWorld> {
        let mut spine = Spine::new(SustainedWorld, 10);
        for i in 0..10u64 {
            spine
                .schedule(spec(5, Field::Near, 1, i))
                .expect("schedule");
        }
        spine
    }
    let accounting = consumer("accounting");
    // The acknowledgment schedule: the consumer absorbs each
    // tick's ten records after the tick (its durable read point
    // is the executed count).
    let drive = |spine: &mut Spine<SustainedWorld>, ticks: u64, start_tick: u64| {
        for t in start_tick..start_tick + ticks {
            spine.run_tick();
            spine
                .acknowledge_retention_through(accounting, t * 10)
                .expect("the schedule is monotone");
        }
    };
    // The uninterrupted control: firings at ticks 4 and 7 (each
    // cutting 30 — the consumer releases each tick's records, so
    // the clamp never binds), 90 executed, 60 summarized, 30
    // retained at the end.
    let mut control = build();
    control.arm_retention_frontier(policy(4, 30));
    control
        .register_retention_consumer(accounting, 0)
        .expect("register");
    drive(&mut control, 9, 1);
    assert_eq!(control.retention_stats().compactions, 2);
    assert_eq!(control.retention_stats().summarized_total, 60);
    assert_eq!(control.ledger_retained().len(), 30);
    // The split: five ticks (one firing in), save, restore.
    let mut split = build();
    split.arm_retention_frontier(policy(4, 30));
    split
        .register_retention_consumer(accounting, 0)
        .expect("register");
    drive(&mut split, 5, 1);
    assert_eq!(split.retention_stats().compactions, 1);
    let bytes = split.save_bytes();
    // The pin: restore → re-arm → re-register at the DURABLE read
    // point (50 — what the consumer had absorbed when the save
    // happened) → continue the same schedule → byte-identical.
    let mut restored: Spine<SustainedWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(restored.save_bytes(), bytes, "the round trip is stable");
    assert_eq!(restored.retention_policy(), None);
    assert!(!restored.retention_armed());
    assert_eq!(restored.retention_stats(), RetentionStats::default());
    restored.arm_retention_frontier(policy(4, 30));
    restored
        .register_retention_consumer(accounting, 50)
        .expect("the durable point vouches the standing 30-record cut");
    drive(&mut restored, 4, 6);
    assert_eq!(restored.retention_stats().compactions, 1);
    assert_eq!(restored.retention_stats().summarized_total, 30);
    assert_eq!(
        restored.save_bytes(),
        control.save_bytes(),
        "restore → re-register → continue is byte-identical to the control"
    );
    // The failure to re-register: the restored process re-arms
    // but never registers — it REFUSES at every crossing, never
    // cutting on the prior process's vouch.
    let mut unregistered: Spine<SustainedWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    unregistered.arm_retention_frontier(policy(4, 30));
    unregistered.run_ticks(4);
    let stats = unregistered.retention_stats();
    assert_eq!(stats.compactions, 0);
    assert_eq!(
        stats.frontier_hold_ticks, 3,
        "ticks 7, 8, and 9 crossed and held"
    );
    assert!(
        matches!(unregistered.history_kind(), HistoryKind::Compacted { .. }),
        "the wire-carried cut persists; the cadence simply never adds to it"
    );
    assert_eq!(unregistered.ledger_retained().len(), 20 + 40);
}

/// THE TWIN DISCIPLINE THROUGH THE FRONTIER (the :6267 discipline
/// extended): a frontier-armed spine whose consumer releases
/// everything each tick (the clamp never binds) is
/// indistinguishable from the no-policy twin in every
/// authoritative observable at EVERY tick — stats, queues,
/// watermarks, the report — while the twin's FULL ledger is the
/// verbatim-suffix oracle at every cut: the frontier cadence
/// reproduces the classic sawtooth exactly.
#[test]
fn retention_frontier_cadence_matches_the_no_policy_twin_at_every_tick() {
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
    spine.arm_retention_frontier(policy(10, 300));
    let accounting = consumer("accounting");
    spine
        .register_retention_consumer(accounting, 0)
        .expect("register");
    let mut twin = build();
    // The sawtooth: (retained length, cumulative firings) — the
    // :6267 table, reproduced through the frontier.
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
        // The consumer absorbs the tick's records after the tick
        // (its durable cadence) — the next checkpoint sees them.
        spine
            .acknowledge_retention_through(accounting, tick as u64 * 100)
            .expect("monotone");
        assert_eq!(spine.ledger_retained().len() as u64, len);
        assert_eq!(spine.retention_stats().compactions, firings);
        assert_eq!(spine.stats(), twin.stats(), "tick {tick}: stats");
        assert_eq!(spine.pending_count(), twin.pending_count());
        assert_eq!(spine.blocked_count(), twin.blocked_count());
        assert_eq!(spine.held_count(), twin.held_count());
        assert_eq!(spine.max_executed_due(), twin.max_executed_due());
        assert_eq!(spine.processed_through(), twin.processed_through());
        assert_eq!(spine.lane_report(), twin.lane_report());
        if firings > 0 {
            assert_eq!(spine.retention_stats().last_chunk, 300);
            let HistoryKind::Compacted {
                summarized_records,
                retained_records,
                ..
            } = spine.history_kind()
            else {
                panic!("tick {tick}: a firing compacted the spine");
            };
            assert_eq!(
                summarized_records + retained_records,
                spine.stats().executed,
                "tick {tick}: count identity"
            );
            let twin_ledger = twin.ledger();
            assert_eq!(
                spine.ledger_retained(),
                &twin_ledger[twin_ledger.len() - len as usize..],
                "tick {tick}: the tail is the control's verbatim suffix"
            );
        }
    }
    assert_eq!(spine.retention_stats().frontier_hold_ticks, 0);
    assert_eq!(spine.retention_stats().retention_frontier_lag_records, 0);
}

/// THE RATE REGIMES (the §5.6 matrix): the consumer's
/// acknowledgment rate against the arrival rate governs the
/// ledger — a consumer slower than the arrivals nets the ledger
/// UPWARD (observable in the frontier lag, never resolved by
/// discarding a record); a consumer at the arrival rate under a
/// chunk that covers it holds the bound; a chunk below the
/// arrival rate nets upward through the frontier exactly as the
/// documented chunk misconfiguration rule does without it.
#[test]
fn retention_frontier_consumer_rate_governs_the_ledger_bound() {
    // SLOWER THAN THE ARRIVALS (5 acked per tick against 10
    // executed): clamped firings, the ledger nets upward ~5 per
    // tick, the frontier lag exposes the shortfall, nothing is
    // ever discarded.
    let mut slow = Spine::new(SustainedWorld, 10);
    for i in 0..10u64 {
        slow.schedule(spec(5, Field::Near, 1, i)).expect("schedule");
    }
    slow.arm_retention_frontier(policy(4, 30));
    let accounting = consumer("accounting");
    slow.register_retention_consumer(accounting, 0)
        .expect("register");
    let mut acked = 0u64;
    let mut last_len = 0u64;
    for tick in 1..=8u64 {
        slow.run_tick();
        acked += 5;
        slow.acknowledge_retention_through(accounting, acked)
            .expect("monotone");
        let len = slow.ledger_retained().len() as u64;
        if tick >= 5 {
            assert!(
                len > last_len,
                "tick {tick}: the consumer-limited ledger nets upward"
            );
        }
        last_len = len;
        let stats = slow.stats();
        assert_eq!(
            stats.scheduled,
            stats.executed
                + slow.pending_count() as u64
                + slow.blocked_count() as u64
                + slow.held_count() as u64,
            "tick {tick}: conservation — a held frontier never discards"
        );
        if let HistoryKind::Compacted {
            summarized_records,
            retained_records,
            ..
        } = slow.history_kind()
        {
            assert_eq!(
                summarized_records + retained_records,
                stats.executed,
                "tick {tick}: count identity"
            );
        }
    }
    assert_eq!(slow.stats().executed, 80);
    assert_eq!(slow.ledger_retained().len(), 45);
    assert_eq!(
        slow.retention_stats().retention_frontier_lag_records,
        25,
        "the shortfall is exposed: the policy wants 30, the consumer releases 5"
    );
    // AT THE ARRIVAL RATE (10 per tick, chunk 30 covers it): the
    // bound holds at every tick boundary.
    let mut steady = Spine::new(SustainedWorld, 10);
    for i in 0..10u64 {
        steady
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    steady.arm_retention_frontier(policy(4, 30));
    steady
        .register_retention_consumer(accounting, 0)
        .expect("register");
    for tick in 1..=9u64 {
        steady.run_tick();
        steady
            .acknowledge_retention_through(accounting, tick * 10)
            .expect("monotone");
        assert!(
            steady.ledger_retained().len() as u64 <= 34,
            "tick {tick}: the bound holds"
        );
    }
    // CHUNK BELOW THE ARRIVAL RATE (chunk 5 against 10 per
    // tick): the ledger nets upward through the frontier exactly
    // as the documented misconfiguration rule does — the
    // consumer is not the limiter, and its lag is not blamed.
    let mut choked = Spine::new(SustainedWorld, 10);
    for i in 0..10u64 {
        choked
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    choked.arm_retention_frontier(policy(4, 5));
    choked
        .register_retention_consumer(accounting, 0)
        .expect("register");
    for tick in 1..=6u64 {
        choked.run_tick();
        choked
            .acknowledge_retention_through(accounting, tick * 10)
            .expect("monotone");
    }
    assert_eq!(choked.stats().executed, 60);
    assert!(
        choked.ledger_retained().len() as u64 > 34,
        "the chunk-limited ledger nets upward (the configuration rule)"
    );
    assert_eq!(
        choked.retention_stats().retention_frontier_lag_records,
        0,
        "the consumer released everything the policy wanted — the chunk is the limiter"
    );
}

/// THE MULTI-CONSUMER MIN (the §5.6 closing case): with two
/// registered consumers the LAGGING one gates the cut — the
/// frontier is the minimum acknowledgment — and
/// `retention_consumer_lag` NAMES the gate (the leader reports
/// zero, the laggard reports its distance behind).
#[test]
fn retention_frontier_min_over_consumers_names_the_gate() {
    let mut spine = Spine::new(SustainedWorld, 10);
    for i in 0..10u64 {
        spine
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    spine.arm_retention_frontier(policy(4, 30));
    let audit = consumer("audit");
    let accounting = consumer("accounting");
    spine
        .register_retention_consumer(audit, 0)
        .expect("register");
    spine
        .register_retention_consumer(accounting, 0)
        .expect("register");
    // The leader absorbs everything; the auditor lags at 5/tick.
    for tick in 1..=6u64 {
        spine.run_tick();
        spine
            .acknowledge_retention_through(accounting, tick * 10)
            .expect("monotone");
        spine
            .acknowledge_retention_through(audit, tick * 5)
            .expect("monotone");
    }
    // 60 executed; the auditor's acknowledgment gated every
    // clamped firing (cuts 15 + 5 + 5 = 25 — exactly the
    // auditor's released prefix at each crossing).
    let HistoryKind::Compacted {
        summarized_records, ..
    } = spine.history_kind()
    else {
        panic!("the clamped cadence compacted the spine");
    };
    assert_eq!(summarized_records, 25);
    assert_eq!(
        spine.retention_stats().summarized_total,
        25,
        "the lagging consumer's ack is exactly what was cut"
    );
    assert_eq!(spine.ledger_retained().len(), 35);
    // The named gate: the leader (accounting, acked 60) reports
    // zero; the auditor (acked 30) reports its 30-ordinal
    // distance behind the leader.
    assert_eq!(spine.retention_consumer_lag(audit), Some(30));
    assert_eq!(
        spine.retention_consumer_lag(accounting),
        Some(0),
        "the leader reports zero — the auditor is the named gate"
    );
    // The tick-6 crossing: the policy wanted 30, the auditor had
    // released 5 above the standing prefix — lag 25.
    assert_eq!(spine.retention_stats().retention_frontier_lag_records, 25);
}

/// LATE JOIN (the §5.7 register rule, live): a consumer
/// registering after a firing vouches the standing cut (its
/// durable read point is at or above the summarized prefix) and
/// holds the NEXT firing at its own pace — the join is honest
/// about what is already unrecoverable, and the fresh consumer's
/// acknowledgment is exactly as binding as the veteran's.
/// Also pins `retention_ordinal_of` (the driver-cadence
/// convenience): a retained identity's global ordinal is
/// `summarized + tail position + 1`, and a summarized or
/// unexecuted identity reports `None` (the prefix cannot be
/// mapped back, by design).
#[test]
fn retention_frontier_late_join_vouches_the_standing_cut() {
    let mut spine = Spine::new(SustainedWorld, 10);
    for i in 0..10u64 {
        spine
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    spine.arm_retention_frontier(policy(4, 30));
    let veteran = consumer("veteran");
    spine
        .register_retention_consumer(veteran, 0)
        .expect("register");
    for tick in 1..=4u64 {
        spine.run_tick();
        spine
            .acknowledge_retention_through(veteran, tick * 10)
            .expect("monotone");
    }
    // The tick-4 firing cut 30 (summarized 30, retained 10).
    assert_eq!(spine.retention_stats().summarized_total, 30);
    assert_eq!(spine.ledger_retained().len(), 10);
    // The late joiner vouches the standing cut and registers at
    // its own durable point above it.
    let late = consumer("late-joiner");
    spine
        .register_retention_consumer(late, 30)
        .expect("vouching the standing cut registers");
    // Ticks 5–7 with the veteran releasing and the joiner
    // holding: the tick-7 crossing (40 > 34) refuses — the
    // joiner's ack is exactly as binding.
    for tick in 5..=7u64 {
        spine.run_tick();
        spine
            .acknowledge_retention_through(veteran, tick * 10)
            .expect("monotone");
    }
    let stats = spine.retention_stats();
    assert_eq!(
        stats.compactions, 1,
        "the tick-7 crossing held at the joiner"
    );
    assert_eq!(stats.frontier_hold_ticks, 1);
    assert_eq!(spine.retention_consumer_lag(late), Some(70 - 30));
    assert_eq!(spine.retention_consumer_lag(veteran), Some(0));
    // The joiner releases: the next crossing fires, clamped from
    // the new `summarized_records`.
    spine
        .acknowledge_retention_through(late, 50)
        .expect("monotone");
    spine.run_tick();
    let stats = spine.retention_stats();
    assert_eq!(stats.compactions, 2);
    assert_eq!(
        stats.last_chunk, 20,
        "the clamp is min(excess, chunk, 50 − 30)"
    );
    assert_eq!(spine.ledger_retained().len(), 80 - 30 - 20);
    // The ordinal convenience: the first retained record is
    // ordinal 51 (summarized 50 + position 0 + 1); the
    // summarized identity #1 and an unexecuted identity report
    // None.
    assert_eq!(
        spine.retention_ordinal_of(spine.ledger_retained()[0].id),
        Some(51)
    );
    assert_eq!(spine.retention_ordinal_of(EventId { seq: 0 }), None);
    assert_eq!(spine.retention_ordinal_of(EventId { seq: 100_000 }), None);
}

/// CLASS-1 COMPAT (the §5.8 bar): every historical
/// `ConsequenceEligibility` call site compiles unchanged against
/// the deprecated alias, and a permanently-free-armed cadence —
/// through either constructor — reproduces the classic sawtooth
/// (the :6267 shape) with the frontier counters untouched: the
/// world-class capability leaves the cut at `min(excess,
/// chunk)`, unclamped, exactly the pre-T07 firing math.
#[test]
#[allow(deprecated)]
fn permanently_free_eligibility_and_the_alias_reproduce_the_classic_sawtooth() {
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
    // The deprecated alias path (the CA-07 call sites, unchanged).
    let mut aliased = build();
    aliased.set_retention_policy(policy(10, 300), ConsequenceEligibility::acknowledged());
    assert!(aliased.retention_armed());
    // The renamed Class-1 path.
    let mut renamed = build();
    renamed.set_retention_policy(policy(10, 300), ConsequenceFreedom::permanently_free());
    assert!(renamed.retention_armed());
    for spine in [&mut aliased, &mut renamed] {
        spine.run_ticks(10);
    }
    for (name, spine) in [("alias", &aliased), ("renamed", &renamed)] {
        let stats = spine.retention_stats();
        assert_eq!(stats.compactions, 3, "{name}: firings at ticks 4/7/10");
        assert_eq!(stats.summarized_total, 900);
        assert_eq!(stats.last_chunk, 300);
        assert_eq!(stats.frontier_hold_ticks, 0, "{name}: no frontier is armed");
        assert_eq!(
            stats.retention_frontier_lag_records, 0,
            "{name}: no frontier is armed"
        );
        assert_eq!(spine.ledger_retained().len(), 100);
    }
    assert_eq!(
        aliased.save_bytes(),
        renamed.save_bytes(),
        "the two Class-1 constructors agree byte for byte"
    );
}

/// ADMINISTRATIVE AUTHORITY (the §5.10 bar, the audit's explicit
/// clause, extended by R2's safe-vs-administrative split): the
/// ORDINARY explicit [`Spine::compact`] between frontier-held
/// firings REFUSES the cut past a consumer's ack — typed
/// [`CompactionError::ConsumerFrontierHolds`], mutating nothing —
/// while the explicitly authorized administrative cut
/// ([`Spine::compact_authorized`] with
/// [`AdministrativeCompaction::explicit_override`]) SUCCEEDS: the
/// operator who explicitly authorizes the cut takes the
/// responsibility explicitly, through a named, greppable call
/// shape. The frontier accounting stays COHERENT fail-closed
/// around the authorized cut: a cut past a consumer's ack leaves
/// the clamp saturating at zero (the frontier holds until the
/// consumer's acknowledgment catches up past the new
/// `summarized_records`), and once it catches up the next firing
/// is measured from the new standing prefix.
#[test]
fn explicit_compact_between_frontier_holdings_keeps_the_frontier_coherent() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    for t in 1..=10u64 {
        for i in 0..100u64 {
            spine
                .schedule(spec(0, Field::Near, t, t * 100 + i))
                .expect("schedule");
        }
    }
    spine.run_ticks(6);
    assert_eq!(spine.ledger_retained().len(), 600);
    spine.arm_retention_frontier(policy(10, 300));
    let accounting = consumer("accounting");
    spine
        .register_retention_consumer(accounting, 0)
        .expect("register");
    // The held crossing: the policy wants 300, the consumer has
    // released nothing — the frontier refuses.
    spine.run_tick();
    let stats = spine.retention_stats();
    assert_eq!(stats.compactions, 0);
    assert_eq!(stats.frontier_hold_ticks, 1);
    assert_eq!(stats.retention_frontier_lag_records, 300);
    // The safe-by-default rule (R2): the ORDINARY explicit compact
    // now REFUSES the cut past the consumer's 0-ordinal ack —
    // typed, with the frontier named in the refusal (the crossing
    // tick executed 100 more records: 700 live).
    assert!(matches!(
        spine.compact(300),
        Err(CompactionError::ConsumerFrontierHolds {
            ledger_len: 700,
            retain: 300,
            summarized_records: 0,
            frontier_through: 0,
            consumers: 1,
        })
    ));
    assert!(
        matches!(spine.history_kind(), HistoryKind::Full),
        "the refused ordinary compact mutated nothing"
    );
    // The administrative authority (R2's loud, named override):
    // the operator cuts 300 anyway — PAST the consumer's
    // 0-ordinal ack — through the explicitly authorized path.
    spine
        .compact_authorized(300, AdministrativeCompaction::explicit_override())
        .expect("the authorized administrative cut is the operator's authority");
    let HistoryKind::Compacted {
        summarized_records, ..
    } = spine.history_kind()
    else {
        panic!("the manual cut compacted the spine");
    };
    assert_eq!(summarized_records, 400);
    // Coherent fail-closed accounting: the consumer's ack (0)
    // now sits BELOW the standing cut, the clamp saturates at
    // zero, and the frontier holds until the ack catches up —
    // the ack may advance to a point still below the standing
    // cut (progress toward catching up, monotone vs its own
    // prior value only).
    spine.run_tick();
    assert_eq!(
        spine.retention_stats().compactions,
        0,
        "the clamp saturates: releasable is ack 0 − summarized 400"
    );
    spine
        .acknowledge_retention_through(accounting, 250)
        .expect("monotone vs the consumer's own ack, though below the standing cut");
    spine.run_tick();
    assert_eq!(
        spine.retention_stats().compactions,
        0,
        "still saturating: releasable is ack 250 − summarized 400"
    );
    // Catch-up: the ack passes the standing cut and the next
    // crossing fires, measured from the NEW summarized_records.
    spine
        .acknowledge_retention_through(accounting, 500)
        .expect("monotone");
    spine.run_tick();
    let stats = spine.retention_stats();
    assert_eq!(stats.compactions, 1);
    assert_eq!(
        stats.last_chunk, 100,
        "the clamp is min(excess, chunk, 500 − 400)"
    );
    assert_eq!(spine.ledger_retained().len(), 1000 - 400 - 100);
    // The count identity survived the interleave.
    let HistoryKind::Compacted {
        summarized_records,
        retained_records,
        ..
    } = spine.history_kind()
    else {
        panic!("the frontier firing compacted the spine");
    };
    assert_eq!(
        summarized_records + retained_records,
        spine.stats().executed
    );
}
