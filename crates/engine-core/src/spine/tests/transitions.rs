use super::*;

// ------------------------------------------ A08a bulk-partition tests

/// The canonical `(due, seq)` enumeration of every queued and
/// blocked obligation — exactly the order `collect_matching`
/// emits (sorted by the spine's priority key) and the order the
/// save encoder and lane fingerprints read.
fn canonical_keys<W: World>(spine: &Spine<W>) -> Vec<(u64, u64)> {
    spine
        .collect_matching(|_| true)
        .iter()
        .map(|view| (view.due.as_u64(), view.id.seq))
        .collect()
}

// Exercise a wraparound stream mixed with a full ring, a late
// arrival and a released older sequence. Check both ways to consume
// the split representation, including keyed adoption on restore.
fn ordered_lane_matches_heap() {
    for indexed in [false, true] {
        let mut reference = Spine::with_reservation(SaveableNoopWorld, 12, 6);
        let mut fast = Spine::with_reservation(SaveableNoopWorld, 12, 6);
        for sp in [&mut reference, &mut fast] {
            for field in [Field::Near, Field::Far] {
                let dep = sp.schedule(spec(4, field, 4, 0)).unwrap();
                sp.schedule(dep_spec(3, field, 1, 1, vec![dep])).unwrap();
                for i in 0..30 {
                    sp.schedule(spec(2, field, 2 + i / 5, i)).unwrap();
                }
            }
        }
        for field in [Field::Near, Field::Far] {
            fast.prepare_ordered_lane(field);
        }
        for tick in 1..=28 {
            for sp in [&mut reference, &mut fast] {
                for field in [Field::Near, Field::Far] {
                    for i in 0..5 {
                        sp.schedule(spec(2, field, tick + 7, i)).unwrap();
                    }
                    if tick % 4 == 0 {
                        sp.schedule(spec(3, field, tick - 2, 0)).unwrap();
                    }
                }
                if tick == 18 {
                    if indexed {
                        sp.warm_class_index();
                        sp.suspend_class(EventClass(2));
                        sp.resume_class(EventClass(2));
                    } else {
                        sp.suspend_matching(|v| v.class.0 == 2);
                        sp.resume_matching(|v| v.class.0 == 2);
                    }
                }
                sp.run_tick();
            }
            assert_eq!(reference.save_bytes(), fast.save_bytes());
            assert_eq!(
                reference.lane_state_fingerprint(),
                fast.lane_state_fingerprint()
            );
            if tick == 11 {
                let mut restored = Spine::<SaveableNoopWorld>::restore(
                    &fast.save_bytes(),
                    Diagnostics::new(Level::Off),
                )
                .unwrap();
                restored.run_ticks(12);
                let mut control = Spine::<SaveableNoopWorld>::restore(
                    &reference.save_bytes(),
                    Diagnostics::new(Level::Off),
                )
                .unwrap();
                control.prepare_ordered_lane(Field::Far);
                control.run_ticks(12);
                assert_eq!(restored.save_bytes(), control.save_bytes());
            }
        }
    }
}

/// The A08a partition rebuilds each lane's heap from its own
/// buffer (`into_vec` + heapify), so the proof these tests pin is
/// that the CANONICAL `(due, seq)` enumeration — which save bytes,
/// fingerprints, and `collect_matching` all derive from — is
/// exactly the pre-partition set minus the moved entries, in the
/// same order, for every one of the three operations, and that a
/// full suspend/resume cycle restores it element-for-element.
#[test]
fn bulk_partition_preserves_the_canonical_due_seq_order() {
    ordered_lane_matches_heap();
    let mut spine = Spine::new(NoopWorld, 100);
    for i in 0..40u64 {
        let class = u16::try_from(i % 4).expect("class fits u16");
        let field = if i % 3 == 0 { Field::Far } else { Field::Near };
        // Interleaved dues across classes and lanes, so no
        // partition shortcut (class or lane) coincides with due
        // order.
        let due = 100 + (i % 7) * 10;
        spine
            .schedule(spec(class, field, due, i))
            .expect("schedule");
    }
    let before = canonical_keys(&spine);
    assert_eq!(before.len(), 40);
    assert!(
        before.windows(2).all(|pair| pair[0] < pair[1]),
        "collect_matching emits strictly ascending (due, seq)"
    );

    // Suspend one region-owned class: the queued enumeration must
    // be the original minus exactly the held identities, order
    // untouched.
    let region = EventClass::new(2);
    assert_eq!(spine.suspend_matching(|view| view.class == region), 10);
    let held_ids: BTreeSet<u64> = spine.held_view().iter().map(|view| view.id.seq).collect();
    let expected: Vec<(u64, u64)> = before
        .iter()
        .copied()
        .filter(|&(_, seq)| !held_ids.contains(&seq))
        .collect();
    assert_eq!(canonical_keys(&spine), expected);
    assert_eq!(spine.pending_count(), 30, "held work left the lanes");

    // Resume restores the original canonical enumeration exactly.
    assert_eq!(spine.resume_matching(|view| view.class == region), 10);
    assert_eq!(canonical_keys(&spine), before);
    assert_eq!(spine.held_count(), 0);

    // Reclassification moves obligations between lanes without
    // touching the canonical order (only the lane column changes).
    // Matching events ALREADY in the target lane are left as they
    // are and not counted (the documented contract), so the moved
    // count is the class's cross-lane population only: 7 of the
    // 10 class-1 obligations sit in Near against a Far target.
    assert_eq!(
        spine.reclassify_matching(|view| view.class == EventClass::new(1), Field::Far),
        7
    );
    assert_eq!(canonical_keys(&spine), before);
    assert!(
        spine
            .collect_matching(|view| view.class == EventClass::new(1))
            .iter()
            .all(|view| view.field == Field::Far),
        "the reclassified region sits in the target lane"
    );
    assert_eq!(
        spine.pending_count(),
        40,
        "reclassification moves, never drops"
    );
}

/// The partition walks each lane's internal buffer, not pop
/// order — sound only because the outcome is a function of the
/// logical multiset alone. Two spines hold the SAME obligations
/// with different internal layouts (one has been through
/// parity-suspend/resume rebuild churn, which reheapifies both
/// lanes); the same class-based suspension must then produce
/// identical canonical state on both. This is the property that
/// keeps the buffer-order predicate calls (every production
/// predicate is a pure function of the view) observationally
/// identical to the old pop-order walk.
#[test]
fn bulk_partition_outcomes_are_heap_layout_independent() {
    let build = || {
        let mut spine = Spine::new(NoopWorld, 100);
        for i in 0..50u64 {
            let class = u16::try_from(i % 5).expect("class fits u16");
            let field = if i % 2 == 0 { Field::Far } else { Field::Near };
            spine
                .schedule(spec(class, field, 100 + (i % 9) * 7, i))
                .expect("schedule");
        }
        spine
    };
    let mut churned = build();
    assert_eq!(churned.suspend_matching(|view| view.payload % 2 == 0), 25);
    assert_eq!(churned.resume_matching(|view| view.payload % 2 == 0), 25);
    let fresh = build();
    // Same logical state after the churn: the no-op cycle is
    // fingerprint-invisible (also pinned by the suspension
    // battery, here the precondition for the layout test).
    assert_eq!(
        churned.engine_fingerprint(),
        fresh.engine_fingerprint(),
        "the churn cycle is a state no-op"
    );

    let region = EventClass::new(3);
    let mut partitioned = churned;
    let mut control = fresh;
    assert_eq!(
        partitioned.suspend_matching(|view| view.class == region),
        control.suspend_matching(|view| view.class == region),
        "the same predicate moves the same count under either layout"
    );
    assert_eq!(partitioned.held_fingerprint(), control.held_fingerprint());
    assert_eq!(
        partitioned.lane_state_fingerprint(),
        control.lane_state_fingerprint()
    );
    assert_eq!(
        partitioned.engine_fingerprint(),
        control.engine_fingerprint()
    );
    assert_eq!(canonical_keys(&partitioned), canonical_keys(&control));
}

/// The partition's degenerate shapes: empty lanes (a zero-length
/// `extract_if` over an empty buffer) and single-entry lanes
/// round-trip through suspend/resume/reclassify without loss —
/// the conservation identity holds at every step.
#[test]
fn bulk_partition_handles_empty_and_single_entry_lanes() {
    let mut spine = Spine::new(NoopWorld, 10);
    assert_eq!(spine.suspend_matching(|_| true), 0);
    assert_eq!(spine.resume_matching(|_| true), 0);
    assert_eq!(spine.reclassify_matching(|_| true, Field::Far), 0);
    assert_eq!(spine.pending_count(), 0);

    spine
        .schedule(spec(0, Field::Near, 5, 1))
        .expect("schedule");
    assert_eq!(spine.suspend_matching(|_| true), 1);
    assert_eq!(spine.pending_count(), 0, "the lone obligation is held");
    assert_eq!(spine.resume_matching(|_| true), 1);
    assert_eq!(spine.pending_count(), 1);
    assert_eq!(spine.reclassify_matching(|_| true, Field::Far), 1);
    spine.run_ticks(10);
    assert_eq!(
        spine.stats().executed,
        1,
        "the obligation survived every partition"
    );
    assert_eq!(spine.pending_count(), 0);
}

// ----------------------------------- IA-02 canonical-visitation tests

/// The IA-02 three-event fixture: near-lane obligations due
/// `[1, 3, 2]` in that insertion order. The live heap's internal
/// buffer then reads `[1, 3, 2]`, while the save encoder writes
/// lanes in canonical `(due, seq)` order — so a save→restored copy
/// of the SAME logical spine rebuilds its buffer as `[1, 2, 3]`.
/// Those two buffers are exactly the states a public `FnMut`
/// predicate must never be able to tell apart: visitation is the
/// canonical `(due, seq)` order on both (the pre-bulk-partition
/// pop loop's order).
fn ia02_fixture() -> Spine<SaveableNoopWorld> {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    for due in [1u64, 3, 2] {
        spine
            .schedule(spec(0, Field::Near, due, due))
            .expect("schedule");
    }
    spine
}

/// IA-02's first mandatory witness (the audit's three-event
/// fixture): `suspend_matching`'s predicate must observe queued
/// candidates in the canonical `(due, seq)` order the pop loop
/// visited — never the heap's rebuild-dependent buffer order. A
/// stateful closure accepting its second call visits `[1, 2, 3]`
/// and holds the due-2 obligation, on a live spine AND on a
/// save→restored copy of the same spine: restore rebuilds the
/// lane buffer in a different order than live scheduling did,
/// and an unchanged public call must select identically on both
/// (the independent audit observed the selections — and the
/// resulting saves — diverging on the unsorted bulk path).
#[test]
fn suspension_visits_canonically_on_live_and_restored_spines() {
    let mut live = ia02_fixture();
    let mut visited: Vec<u64> = Vec::new();
    let mut calls = 0u32;
    assert_eq!(
        live.suspend_matching(|view| {
            visited.push(view.due.as_u64());
            calls += 1;
            calls == 2
        }),
        1,
        "the stateful predicate accepts exactly its second call"
    );
    assert_eq!(
        visited,
        vec![1, 2, 3],
        "queued candidates are visited in canonical (due, seq) order"
    );
    assert_eq!(
        live.held_view()
            .iter()
            .map(|view| view.payload)
            .collect::<Vec<_>>(),
        vec![2],
        "the second canonical visit is the due-2 obligation"
    );

    // The decisive save→restore half: the same spine saved before
    // suspension, restored from those bytes, identical closure.
    let pristine = ia02_fixture();
    let bytes = pristine.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(
        restored.save_bytes(),
        bytes,
        "precondition: the two spines initially serialize identically"
    );
    let mut restored_visited: Vec<u64> = Vec::new();
    let mut restored_calls = 0u32;
    assert_eq!(
        restored.suspend_matching(|view| {
            restored_visited.push(view.due.as_u64());
            restored_calls += 1;
            restored_calls == 2
        }),
        1,
        "the stateful predicate accepts exactly its second call"
    );
    assert_eq!(
        restored_visited,
        vec![1, 2, 3],
        "the restored spine's visitation is canonical too"
    );
    assert_eq!(
        restored
            .held_view()
            .iter()
            .map(|view| view.payload)
            .collect::<Vec<_>>(),
        vec![2],
        "the restored spine selects identically"
    );
    assert_eq!(
        live.save_bytes(),
        restored.save_bytes(),
        "identical selections leave the two spines byte-identical"
    );
}

/// IA-02's second mandatory witness: `reclassify_matching`'s
/// traversal carries the same canonical-visitation contract (its
/// near-lane arm runs the same bulk partition `suspend_matching`
/// does; the far-lane arm early-returns on target == source and
/// the blocked arm is empty in this fixture, so the predicate
/// observes exactly the near-lane walk). The identical stateful
/// closure moves the due-2 obligation to the far lane on a live
/// spine AND on a save→restored copy of the same spine.
#[test]
fn reclassification_visits_canonically_on_live_and_restored_spines() {
    let mut live = ia02_fixture();
    let mut visited: Vec<u64> = Vec::new();
    let mut calls = 0u32;
    assert_eq!(
        live.reclassify_matching(
            |view| {
                visited.push(view.due.as_u64());
                calls += 1;
                calls == 2
            },
            Field::Far
        ),
        1,
        "the stateful predicate accepts exactly its second call"
    );
    assert_eq!(
        visited,
        vec![1, 2, 3],
        "queued candidates are visited in canonical (due, seq) order"
    );
    assert_eq!(
        live.collect_matching(|view| view.field == Field::Far)
            .iter()
            .map(|view| view.payload)
            .collect::<Vec<_>>(),
        vec![2],
        "the second canonical visit moves the due-2 obligation"
    );
    assert_eq!(live.near_pending_count(), 2);
    assert_eq!(live.far_pending_count(), 1);
    assert_eq!(
        live.pending_count(),
        3,
        "reclassification moves, never drops"
    );

    // The decisive save→restore half, identical in shape to the
    // suspension witness.
    let pristine = ia02_fixture();
    let bytes = pristine.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
    assert_eq!(
        restored.save_bytes(),
        bytes,
        "precondition: the two spines initially serialize identically"
    );
    let mut restored_visited: Vec<u64> = Vec::new();
    let mut restored_calls = 0u32;
    assert_eq!(
        restored.reclassify_matching(
            |view| {
                restored_visited.push(view.due.as_u64());
                restored_calls += 1;
                restored_calls == 2
            },
            Field::Far
        ),
        1,
        "the stateful predicate accepts exactly its second call"
    );
    assert_eq!(
        restored_visited,
        vec![1, 2, 3],
        "the restored spine's visitation is canonical too"
    );
    assert_eq!(
        restored
            .collect_matching(|view| view.field == Field::Far)
            .iter()
            .map(|view| view.payload)
            .collect::<Vec<_>>(),
        vec![2],
        "the restored spine selects identically"
    );
    assert_eq!(
        live.save_bytes(),
        restored.save_bytes(),
        "identical selections leave the two spines byte-identical"
    );
}

// ----------------------------------- IA-06 replacement-validation tests

/// IA-06's mandatory witness, the audit's probe verbatim: schedule
/// seq 0, attempt the held reconstruction with a replacement event
/// carrying the SAME seq under a predicate that matches nothing
/// (so the queued seq-0 obligation SURVIVES the removal), and
/// assert the TYPED refusal — never the duplicate insert. The
/// pre-fix form reported one insertion and the save then failed
/// restore with `Duplicate { section: "spine-save/identities",
/// seq: 0 }` (reproduced red-on-old before this fix landed); the
/// refusal is pre-mutation, so the spine is exactly the spine
/// that scheduled seq 0 and the save restores cleanly.
#[test]
fn reconstruct_held_refuses_a_surviving_identity_before_mutation() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    spine
        .schedule(spec(0, Field::Near, 5, 50))
        .expect("schedule");
    let bytes_before = spine.save_bytes();
    let replacement = Event {
        id: EventId { seq: 0 },
        class: EventClass::new(0),
        schedule: Schedule::AtLogicalTime { due: Tick(9) },
        payload: 900,
        field: Field::Near,
        depends_on: Vec::new(),
    };
    assert_eq!(
        spine.try_reconstruct_held(|_| false, vec![replacement]),
        Err(ReconstructionError::SurvivingIdentity {
            id: EventId { seq: 0 }
        }),
        "the identity still belongs to the surviving queued obligation"
    );
    // Never the duplicate insert: the refusal left the spine
    // observationally exact — the obligation still queued (not
    // held), the accounting untouched, the save bytes identical.
    assert_eq!(spine.near_pending_count(), 1);
    assert_eq!(spine.held_count(), 0);
    assert_eq!(spine.stats().scheduled, 1);
    assert_eq!(spine.stats().executed, 0);
    assert_eq!(
        spine.save_bytes(),
        bytes_before,
        "the refusal is observationally a no-op"
    );
    // The save restores cleanly — the pre-fix form's save failed
    // with Duplicate { section: "spine-save/identities", seq: 0 }.
    let bytes = spine.save_bytes();
    let restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("clean restore");
    assert_eq!(restored.save_bytes(), bytes);
}

/// The validation's other half — replacement identities against
/// ONE ANOTHER: the pre-fix insertion loop keyed the held map by
/// seq, so a repeated identity silently OVERWROTE its earlier
/// install while the scheduled statistic counted both — a
/// partial install the conservation identity cannot represent.
/// The typed refusal fires before any mutation.
#[test]
fn reconstruct_held_refuses_a_repeated_replacement_identity() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    spine
        .schedule(spec(0, Field::Near, 5, 50))
        .expect("schedule");
    let bytes_before = spine.save_bytes();
    let replacement = |seq: u64| Event {
        id: EventId { seq },
        class: EventClass::new(3),
        schedule: Schedule::AtLogicalTime { due: Tick(9) },
        payload: 900,
        field: Field::Near,
        depends_on: Vec::new(),
    };
    assert_eq!(
        spine.try_reconstruct_held(|_| false, vec![replacement(9001), replacement(9001)]),
        Err(ReconstructionError::DuplicateReplacement {
            id: EventId { seq: 9001 }
        }),
        "the replacement set repeats an identity"
    );
    assert_eq!(spine.held_count(), 0, "never a partial install");
    assert_eq!(
        spine.near_pending_count(),
        1,
        "the queued obligation is untouched"
    );
    assert_eq!(spine.stats().scheduled, 1);
    assert_eq!(
        spine.save_bytes(),
        bytes_before,
        "the refusal is observationally a no-op"
    );
    let bytes = spine.save_bytes();
    let restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("clean restore");
    assert_eq!(restored.save_bytes(), bytes);
}

/// The direct form surfaces the conflict loudly — the
/// `ledger()`/`try_ledger_full` discipline: an inconsistent
/// replacement set is a documented contract violation, never a
/// silent duplicate install. (IA-06's fixture: seq 0 scheduled,
/// a replacement carrying the same seq, predicate matching
/// nothing.)
#[test]
#[should_panic(expected = "reconstruct_held requires a replacement set whose identities")]
fn reconstruct_held_surfaces_a_conflicting_replacement_loudly() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    spine
        .schedule(spec(0, Field::Near, 5, 50))
        .expect("schedule");
    let replacement = Event {
        id: EventId { seq: 0 },
        class: EventClass::new(0),
        schedule: Schedule::AtLogicalTime { due: Tick(9) },
        payload: 900,
        field: Field::Near,
        depends_on: Vec::new(),
    };
    spine.reconstruct_held(|_| false, vec![replacement]);
}

/// The legitimate replacement the crossing's recovery performs
/// (B4's id-exact install): the matching chains removed, the
/// plan's obligation installed as held under the JUST-FREED
/// identity — the validation must not refuse this, and the
/// resulting spine must save and restore cleanly (the
/// conservation identity holds with the delta:
/// scheduled 2 - 1 + 1 == next_seq, executed unchanged).
#[test]
fn a_validated_replacement_installs_and_saves_cleanly() {
    let mut spine = Spine::new(SaveableNoopWorld, 100);
    spine
        .schedule(spec(0, Field::Near, 5, 500))
        .expect("schedule"); // seq 0, class 0 — replaced
    spine
        .schedule(spec(1, Field::Far, 6, 501))
        .expect("schedule"); // seq 1, class 1 — survives
    let replacement = Event {
        id: EventId { seq: 0 }, // the identity the removal frees
        class: EventClass::new(0),
        schedule: Schedule::AtLogicalTime { due: Tick(9) },
        payload: 900,
        field: Field::Near,
        depends_on: Vec::new(),
    };
    assert_eq!(
        spine
            .try_reconstruct_held(|view| view.class == EventClass::new(0), vec![replacement])
            .expect("the legitimate replacement installs"),
        1
    );
    assert_eq!(spine.held_count(), 1);
    assert_eq!(
        spine.far_pending_count(),
        1,
        "the class-1 obligation survives the replacement"
    );
    assert_eq!(
        spine
            .held_view()
            .iter()
            .map(|view| view.id.seq)
            .collect::<Vec<_>>(),
        vec![0],
        "the replacement is held under its own identity"
    );
    let bytes = spine.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off))
            .expect("the replaced spine saves and restores cleanly");
    assert_eq!(restored.save_bytes(), bytes);
    // The reconstructed obligation resumes under its identity and
    // executes.
    assert_eq!(restored.resume_matching(|_| true), 1);
    restored.run_to_completion(60);
    assert!(
        restored.ledger().iter().any(|record| record.id.seq == 0),
        "the reconstructed obligation executes under its own identity"
    );
}
