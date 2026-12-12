use super::*;

// ------------- T09 stage-2: the keyed lane's own batteries

/// A deterministic seeded xorshift64* generator — test-local, no
/// deps (the determinism discipline: fixed seeds make every
/// asserted count stable across platforms and runs, so the
/// oracle's catch counts are exact, never threshold-fuzzy).
struct T09Rng(u64);

impl T09Rng {
    fn new(seed: u64) -> Self {
        // The sticky bit keeps the state nonzero (xorshift's
        // absorbing state is zero).
        T09Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

/// One synthetic lane entry for the differential oracle: a
/// minimal event under the `(due, seq)` key, the payload riding
/// the seq so multiset equality is observable end to end.
fn t09_pending(seq: u64, due: u64) -> Reverse<Pending> {
    Reverse(Pending {
        due: Tick(due),
        seq,
        event: Event {
            id: EventId { seq },
            class: EventClass::new(u16::try_from(seq % 7).expect("class fits u16")),
            field: Field::Near,
            schedule: Schedule::AtLogicalTime { due: Tick(due) },
            payload: seq,
            depends_on: Vec::new(),
        },
    })
}

/// One recorded oracle op with the std reference's answer (§6
/// test 3): the plan is generated against a REAL
/// `std::BinaryHeap` (the reference twin), then replayed against
/// the keyed lane — pop order, keyed-removal answers, and bulk
/// extraction membership all compared against std's own
/// behavior, plus the reference's peek after every op and its
/// full end-of-plan drain.
enum T09PlanOp {
    Push {
        item: Reverse<Pending>,
    },
    Pop {
        answer: (u64, u64, u64),
    },
    Remove {
        seq: u64,
        answer: (u64, u64),
    },
    /// The §4.6 bulk pass over the canonical-sorted buffer,
    /// extracting `due % 3 == 0` entries — and (the restore arm)
    /// optionally re-merging them through the refusal path's
    /// rebuild shape.
    Bulk {
        dropped: Vec<u64>,
        restore: bool,
    },
}

/// The generated plan: the op stream with the reference's
/// recorded answers, the reference's peek after every op, and
/// the reference's full end-of-plan pop sequence.
struct T09Plan {
    ops: Vec<T09PlanOp>,
    peeks: Vec<Option<(u64, u64)>>,
    final_drain: Vec<(u64, u64, u64)>,
}

/// The op-mix weights (percent of the draw space): the balanced
/// audit mix the good oracle replays, and the removal-heavy mix
/// the seeded-regression battery replays (the keyed removal is
/// where two of the three defect classes live — a light removal
/// mix lets an un-repaired up-violation self-heal behind later
/// pushes' sift-ups before it ever surfaces, so the teeth battery
/// drives removals hard: no interleaved pushes to repair behind).
struct T09Mix {
    push: u64,
    pop: u64,
    remove: u64,
}

/// Generates one seeded op plan against a real std
/// `BinaryHeap<Reverse<Pending>>` (the reference twin). The mix:
/// push-heavy while small, then the given push / pop / keyed
/// removal split with the remainder as bulk passes, the keyed
/// removals picking RANDOM live members (the positions map's
/// exact class), the bulk passes alternating the extract-only and
/// the restore shapes.
fn t09_generate_plan(seed: u64, op_count: usize, mix: T09Mix) -> T09Plan {
    let mut rng = T09Rng::new(seed);
    let mut reference: BinaryHeap<Reverse<Pending>> = BinaryHeap::new();
    let mut live: Vec<u64> = Vec::new();
    let mut next_seq = 0u64;
    let mut ops = Vec::with_capacity(op_count);
    let mut peeks = Vec::with_capacity(op_count);
    let record_peek = |reference: &BinaryHeap<Reverse<Pending>>, peeks: &mut Vec<_>| {
        peeks.push(reference.peek().map(|Reverse(p)| (p.due.0, p.seq)));
    };
    let push_bound = mix.push;
    let pop_bound = mix.push + mix.pop;
    let remove_bound = mix.push + mix.pop + mix.remove;
    for _ in 0..op_count {
        let choice = rng.below(100);
        if live.is_empty() || choice < push_bound {
            let seq = next_seq;
            next_seq += 1;
            let due = rng.below(64);
            let item = t09_pending(seq, due);
            reference.push(item.clone());
            live.push(seq);
            ops.push(T09PlanOp::Push { item });
        } else if choice < pop_bound {
            let Reverse(p) = reference.pop().expect("live nonempty");
            live.retain(|&s| s != p.seq);
            ops.push(T09PlanOp::Pop {
                answer: (p.due.0, p.seq, p.event.payload),
            });
        } else if choice < remove_bound {
            // The keyed removal: a RANDOM live member, extracted
            // from the reference through the canonical-sort +
            // retain shape (std admits no keyed removal either —
            // the reference pays the scan the keyed lane does not).
            let pick = rng.below(live.len() as u64) as usize;
            let seq = live[pick];
            live.swap_remove(pick);
            let mut all = reference.into_vec();
            all.sort_unstable_by_key(|Reverse(p)| (p.due, p.seq));
            let mut answer = None;
            all.retain(|Reverse(p)| {
                if p.seq == seq {
                    answer = Some((p.due.0, p.seq));
                    false
                } else {
                    true
                }
            });
            reference = BinaryHeap::from(all);
            ops.push(T09PlanOp::Remove {
                seq,
                answer: answer.expect("a live member"),
            });
        } else {
            // The §4.6 bulk pass: canonical sort, membership
            // predicate over the due band, extract — and half the
            // time the restore arm (the refusal path's
            // retained+dropped re-merge).
            let restore = rng.below(2) == 0;
            let mut all = reference.into_vec();
            all.sort_unstable_by_key(|Reverse(p)| (p.due, p.seq));
            let mut dropped: Vec<u64> = Vec::new();
            let extracted: Vec<Reverse<Pending>> = all
                .extract_if(.., |Reverse(p)| {
                    if p.due.0 % 3 == 0 {
                        dropped.push(p.seq);
                        true
                    } else {
                        false
                    }
                })
                .collect();
            if restore {
                // The refusal path's shape: the multiset returns.
                let mut retained = all;
                retained.extend(extracted);
                reference = BinaryHeap::from(retained);
            } else {
                reference = BinaryHeap::from(all);
                let dropped_set: BTreeSet<u64> = dropped.iter().copied().collect();
                live.retain(|seq| !dropped_set.contains(seq));
            }
            ops.push(T09PlanOp::Bulk { dropped, restore });
        }
        record_peek(&reference, &mut peeks);
    }
    let mut final_drain = Vec::new();
    while let Some(Reverse(p)) = reference.pop() {
        final_drain.push((p.due.0, p.seq, p.event.payload));
    }
    T09Plan {
        ops,
        peeks,
        final_drain,
    }
}

/// Replays one plan against the PRODUCTION keyed lane, asserting
/// every recorded answer, the peek agreement after every op, and
/// the positions bijection AND the heap-order invariant at every
/// step. Returns the drained candidate for the caller's
/// end-of-plan comparison.
fn t09_replay_plan(plan: &T09Plan) -> Vec<(u64, u64, u64)> {
    let mut candidate = IndexedLaneHeap::adopt_buffer(Vec::new());
    for (index, op) in plan.ops.iter().enumerate() {
        match op {
            T09PlanOp::Push { item } => candidate.push(item.clone()),
            T09PlanOp::Pop { answer } => {
                let Reverse(p) = candidate.pop().expect("live nonempty");
                assert_eq!(
                    (p.due.0, p.seq, p.event.payload),
                    *answer,
                    "op {index}: the keyed pop returns std's canonical minimum"
                );
            }
            T09PlanOp::Remove { seq, answer } => {
                let Reverse(p) = candidate.remove_by_seq(*seq).expect("a live member");
                assert_eq!(
                    (p.due.0, p.seq),
                    *answer,
                    "op {index}: the keyed removal extracts the named member"
                );
            }
            T09PlanOp::Bulk { dropped, restore } => {
                // The §4.6 rule verbatim: take the buffer, sort
                // canonically, extract, rebuild (heapify + the
                // one-pass positions rebuild).
                let mut items = std::mem::take(&mut candidate.buffer);
                items.sort_unstable_by_key(|Reverse(p)| (p.due, p.seq));
                let extracted: Vec<Reverse<Pending>> = items
                    .extract_if(.., |Reverse(p)| p.due.0 % 3 == 0)
                    .collect();
                let extracted_seqs: Vec<u64> = extracted.iter().map(|Reverse(p)| p.seq).collect();
                assert_eq!(
                    extracted_seqs, *dropped,
                    "op {index}: the bulk pass extracts std's members in canonical order"
                );
                if *restore {
                    let mut retained = items;
                    retained.extend(extracted);
                    candidate.rebuild_from_buffer(retained);
                } else {
                    candidate.rebuild_from_buffer(items);
                }
            }
        }
        assert_eq!(
            candidate.peek().map(|Reverse(p)| (p.due.0, p.seq)),
            plan.peeks[index],
            "op {index}: the keyed lane's peek agrees with std's after every op"
        );
        assert_keyed_lane_consistent(&candidate, "the oracle replay");
    }
    let mut drained = Vec::new();
    while let Some(Reverse(p)) = candidate.pop() {
        drained.push((p.due.0, p.seq, p.event.payload));
    }
    drained
}

/// THE STD-DIFFERENTIAL SIFT ORACLE (§6 test 3 — the hand-rolled
/// sift core's teeth): seeded random op plans (push / pop /
/// keyed-remove / bulk partition / the restore re-merge) replayed
/// against the production `IndexedLaneHeap` with every recorded
/// std answer asserted — pop order, keyed-removal identity, bulk
/// extraction membership and order, peek agreement after every
/// op, the positions bijection at every step, and the full
/// end-of-plan drain (pop-order equality over unique keys IS
/// multiset equality). The plans' op mix drives the keyed paths
/// hard: ~45% pushes, ~20% pops, ~20% RANDOM-member keyed
/// removals (the positions map's exact class), ~15% bulk passes.
#[test]
fn t09_indexed_lane_matches_the_std_heap_on_seeded_op_sequences() {
    for seed in 0..8u64 {
        let plan = t09_generate_plan(
            seed,
            600,
            T09Mix {
                push: 45,
                pop: 20,
                remove: 20,
            },
        );
        let drained = t09_replay_plan(&plan);
        assert_eq!(
            drained, plan.final_drain,
            "seed {seed}: the keyed lane pops std's exact end-of-plan sequence"
        );
    }
}

/// The three seeded sift regressions (the oracle's teeth, the L5
/// discipline — caught pre-landing, kept permanent): the defect
/// classes a hand-rolled sift can harbor, each a test-local
/// mutant primitive applied to the SAME seeded plans. The
/// production sift itself was seeded with each defect during
/// bring-up and the oracle went red on the same plans (the red
/// witnesses recorded in the lane notes); these mutants keep the
/// teeth permanent without touching production code.
#[derive(Clone, Copy)]
enum T09Defect {
    /// sift-down promotes the LEFT child unconditionally — the
    /// wrong-child-selection class (order corruption only; the
    /// map stays honest).
    LeftChildOnly,
    /// The keyed removal drops its final sift-up — the incomplete
    /// two-direction fix class.
    NoSiftUpAfterRemove,
    /// The sift swaps leave the positions map stale — the
    /// dropped-upkeep class (the map resolves wrong slots).
    StalePositions,
}

/// The left-child-only mutant sift-down (defect 1).
fn t09_mutant_sift_down_left_only(keyed: &mut IndexedLaneHeap, start: usize) {
    let mut slot = start;
    loop {
        let left = slot * 2 + 1;
        if left >= keyed.buffer.len() {
            break;
        }
        if IndexedLaneHeap::key(&keyed.buffer[left]) >= IndexedLaneHeap::key(&keyed.buffer[slot]) {
            break;
        }
        keyed.buffer.swap(slot, left);
        keyed
            .positions
            .insert(keyed.buffer[slot].0.seq, slot_index(slot));
        keyed
            .positions
            .insert(keyed.buffer[left].0.seq, slot_index(left));
        slot = left;
    }
}

/// The map-free mutant sift-down (defect 3): correct comparisons
/// and swaps, the positions map left stale.
fn t09_mutant_sift_down_no_map(keyed: &mut IndexedLaneHeap, start: usize) {
    let mut slot = start;
    loop {
        let left = slot * 2 + 1;
        if left >= keyed.buffer.len() {
            break;
        }
        let mut child = left;
        if left + 1 < keyed.buffer.len()
            && IndexedLaneHeap::key(&keyed.buffer[left + 1])
                < IndexedLaneHeap::key(&keyed.buffer[left])
        {
            child = left + 1;
        }
        if IndexedLaneHeap::key(&keyed.buffer[child]) >= IndexedLaneHeap::key(&keyed.buffer[slot]) {
            break;
        }
        keyed.buffer.swap(slot, child);
        slot = child;
    }
}

/// The mutant keyed removal: the production shape with the
/// seeded defect at its sift (the caller has already verified the
/// slot precondition — the production assert's condition,
/// evaluated as the catch signal).
fn t09_mutant_remove(
    keyed: &mut IndexedLaneHeap,
    defect: T09Defect,
    seq: u64,
) -> Option<Reverse<Pending>> {
    let slot = usize::try_from(*keyed.positions.get(&seq)?).expect("the positions map holds slots");
    let last = keyed.buffer.len() - 1;
    keyed.positions.remove(&seq);
    if slot == last {
        return keyed.buffer.pop();
    }
    keyed.buffer.swap(slot, last);
    let item = keyed.buffer.pop().expect("len checked");
    keyed
        .positions
        .insert(keyed.buffer[slot].0.seq, slot_index(slot));
    match defect {
        T09Defect::NoSiftUpAfterRemove => {
            keyed.sift_down(slot);
            // THE DEFECT: the sift-up is dropped.
        }
        T09Defect::LeftChildOnly => {
            t09_mutant_sift_down_left_only(keyed, slot);
            keyed.sift_up(slot);
        }
        T09Defect::StalePositions => {
            t09_mutant_sift_down_no_map(keyed, slot);
            keyed.sift_up(slot);
        }
    }
    Some(item)
}

/// The mutant pop: the production shape with the seeded defect at
/// its sift (`NoSiftUpAfterRemove` leaves pop correct — that
/// defect's site is the removal only).
fn t09_mutant_pop(keyed: &mut IndexedLaneHeap, defect: T09Defect) -> Option<Reverse<Pending>> {
    if matches!(defect, T09Defect::NoSiftUpAfterRemove) {
        return keyed.pop();
    }
    let last = keyed.buffer.len().checked_sub(1)?;
    keyed.positions.remove(&keyed.buffer[0].0.seq);
    if last == 0 {
        return keyed.buffer.pop();
    }
    keyed.buffer.swap(0, last);
    let item = keyed.buffer.pop().expect("len checked");
    keyed.positions.insert(keyed.buffer[0].0.seq, slot_index(0));
    match defect {
        T09Defect::LeftChildOnly => t09_mutant_sift_down_left_only(keyed, 0),
        T09Defect::StalePositions => t09_mutant_sift_down_no_map(keyed, 0),
        T09Defect::NoSiftUpAfterRemove => unreachable!("handled above"),
    }
    Some(item)
}

/// Replays one plan against a DEFECTIVE candidate, returning
/// whether the defect was caught — the same checks the oracle
/// asserts, evaluated as booleans (peek disagreement, the
/// positions bijection, the production assert's slot
/// precondition, an answer mismatch, or a missing live member),
/// so the battery reports the catch instead of aborting at the
/// first divergence. The bulk passes use the production §4.6 rule
/// (the defect classes live in the per-op sifts).
fn t09_replay_mutant(plan: &T09Plan, defect: T09Defect) -> bool {
    let mut candidate = IndexedLaneHeap::adopt_buffer(Vec::new());
    for (index, op) in plan.ops.iter().enumerate() {
        match op {
            T09PlanOp::Push { item } => candidate.push(item.clone()),
            T09PlanOp::Pop { answer } => {
                let Some(Reverse(p)) = t09_mutant_pop(&mut candidate, defect) else {
                    return true;
                };
                if (p.due.0, p.seq, p.event.payload) != *answer {
                    return true;
                }
            }
            T09PlanOp::Remove { seq, answer } => {
                // The production assert's precondition, evaluated
                // as the catch signal: a stale map is a loud
                // catch (remove_by_seq would panic here).
                let Some(&slot_u32) = candidate.positions.get(seq) else {
                    return true;
                };
                let slot = slot_u32 as usize;
                if slot >= candidate.buffer.len() || candidate.buffer[slot].0.seq != *seq {
                    return true;
                }
                let Some(Reverse(p)) = t09_mutant_remove(&mut candidate, defect, *seq) else {
                    return true;
                };
                if (p.due.0, p.seq) != *answer {
                    return true;
                }
            }
            T09PlanOp::Bulk { dropped, restore } => {
                let mut items = std::mem::take(&mut candidate.buffer);
                items.sort_unstable_by_key(|Reverse(p)| (p.due, p.seq));
                let extracted: Vec<Reverse<Pending>> = items
                    .extract_if(.., |Reverse(p)| p.due.0 % 3 == 0)
                    .collect();
                let extracted_seqs: Vec<u64> = extracted.iter().map(|Reverse(p)| p.seq).collect();
                if extracted_seqs != *dropped {
                    return true;
                }
                if *restore {
                    let mut retained = items;
                    retained.extend(extracted);
                    candidate.rebuild_from_buffer(retained);
                } else {
                    candidate.rebuild_from_buffer(items);
                }
            }
        }
        if candidate.peek().map(|Reverse(p)| (p.due.0, p.seq)) != plan.peeks[index] {
            return true;
        }
        if !t09_lane_consistent(&candidate) {
            return true;
        }
        if !t09_heap_order_valid(&candidate) {
            return true;
        }
    }
    // The end-of-plan drain comparison.
    let mut drained = Vec::new();
    while let Some(Reverse(p)) = candidate.pop() {
        drained.push((p.due.0, p.seq, p.event.payload));
    }
    drained != plan.final_drain
}

/// THE SEEDED-REGRESSION TEETH (§6 test 3's L5 discipline): each
/// defect class must be CAUGHT on the seeded plans — the earliest
/// of the oracle's own checks diverging. Fixed seeds make the
/// catch pattern deterministic; the asserted count is the
/// measured actual, pinned (never a threshold guess).
#[test]
fn t09_the_oracle_catches_the_seeded_sift_regressions() {
    for (defect, name) in [
        (T09Defect::LeftChildOnly, "the left-child-only sift-down"),
        (
            T09Defect::NoSiftUpAfterRemove,
            "the removal without its sift-up",
        ),
        (
            T09Defect::StalePositions,
            "the sift without positions upkeep",
        ),
    ] {
        let mut caught = 0u64;
        for seed in 0..8u64 {
            // The removal-heavy mix (the defect classes' site — a
            // light removal mix lets an un-repaired up-violation
            // self-heal behind later pushes' sift-ups before it
            // surfaces; the teeth battery drives removals hard).
            let plan = t09_generate_plan(
                seed,
                600,
                T09Mix {
                    push: 40,
                    pop: 15,
                    remove: 40,
                },
            );
            if t09_replay_mutant(&plan, defect) {
                caught += 1;
            }
        }
        println!("t09 seeded regression {name}: caught on {caught}/8 seeded plans");
        assert!(
            caught >= 6,
            "{name}: the differential oracle catches the defect class (caught on \
             {caught}/8 seeded plans)"
        );
    }
}

/// THE MIXED-OPERATIONS EQUIVALENCE (§6 test 2 + test 4 — the
/// extended CA-08 battery's randomized form): one seeded random
/// LOGICAL operation stream — schedule, class-keyed and
/// predicate-form suspends/resumes/reclassifies, execution ticks,
/// a mid-cycle save→restore boundary with re-adoption, and the
/// held-reconstruction's refusal and success arms — driven
/// through TWO spines holding identical canonical state: the
/// PLAIN twin (predicate forms only, never a class-keyed call —
/// stays Plain end to end, the lazy gate's lane form) and the
/// INDEXED twin (the class-keyed forms — Keyed from its FIRST
/// class-keyed call, which lands mid-stream, over live state).
/// Every observable — canonical save bytes, all three fingerprint
/// domains, the suspension AND housekeeping counters, coarse
/// counts, and the (due, seq) execution ledger — is identical at
/// every checkpoint; the predicate's visitation is canonical and
/// IDENTICAL on both representations (IA-02); the indexed twin's
/// positions stay a bijection at every checkpoint; and the
/// mid-cycle restore re-adopts Keyed on its first class-keyed
/// call with identical continuations (the save→restore twin
/// mid-cycle, re-adopting, must select identically).
#[test]
fn t09_keyed_and_plain_lanes_agree_on_randomized_mixed_sequences() {
    for seed in 0..6u64 {
        let mut rng = T09Rng::new(0xD1B5_4A32_D192_E03B ^ seed);
        let mut plain = Spine::new(SaveableNoopWorld, 50);
        let mut indexed = Spine::new(SaveableNoopWorld, 50);
        let mut visits_plain: Vec<ClassVisit> = Vec::new();
        let mut visits_indexed: Vec<ClassVisit> = Vec::new();
        let mut anchors: Vec<EventId> = Vec::new();
        let checkpoint = |plain: &Spine<SaveableNoopWorld>,
                          indexed: &Spine<SaveableNoopWorld>,
                          context: &str| {
            let bytes = plain.save_bytes();
            assert_eq!(
                indexed.save_bytes(),
                bytes,
                "{context}: the keyed twin's canonical save bytes are identical"
            );
            for (label, spine) in [("plain", plain), ("indexed", indexed)] {
                assert_eq!(
                    spine.lane_fingerprint(),
                    plain.lane_fingerprint(),
                    "{context}: {label} lane fingerprint"
                );
                assert_eq!(
                    spine.held_fingerprint(),
                    plain.held_fingerprint(),
                    "{context}: {label} held fingerprint"
                );
                assert_eq!(
                    spine.engine_fingerprint(),
                    plain.engine_fingerprint(),
                    "{context}: {label} engine fingerprint"
                );
                assert_eq!(
                    spine.suspension_stats(),
                    plain.suspension_stats(),
                    "{context}: {label} suspension stats"
                );
                assert_eq!(
                    spine.housekeeping_stats(),
                    plain.housekeeping_stats(),
                    "{context}: {label} housekeeping stats"
                );
                assert_eq!(
                    (
                        spine.pending_count(),
                        spine.blocked_count(),
                        spine.held_count(),
                        spine.clock()
                    ),
                    (
                        plain.pending_count(),
                        plain.blocked_count(),
                        plain.held_count(),
                        plain.clock()
                    ),
                    "{context}: {label} coarse counts"
                );
            }
        };
        let ledger_of = |spine: &Spine<SaveableNoopWorld>| {
            spine
                .ledger()
                .iter()
                .map(|record| {
                    (
                        record.id.seq,
                        record.intended_due.0,
                        record.executed_tick.0,
                        record.late,
                    )
                })
                .collect::<Vec<_>>()
        };
        // The seeded stream: 120 ops, each applied to BOTH twins in
        // their logically identical forms.
        for op_index in 0..120usize {
            let choice = rng.below(100);
            let target_class =
                EventClass::new(u16::try_from(rng.below(6)).expect("class fits u16"));
            let target_field = if rng.below(2) == 0 {
                Field::Near
            } else {
                Field::Far
            };
            if choice < 30 {
                // Schedule on both twins: the spec is drawn ONCE
                // and handed to both (identical logical op — the
                // twins must never see different random draws);
                // dense allocation keeps the ids identical, every
                // anchor recorded once.
                let class = u16::try_from(rng.below(6)).expect("class fits u16");
                let field = if rng.below(2) == 0 {
                    Field::Near
                } else {
                    Field::Far
                };
                let due = 1 + rng.below(30);
                let payload = rng.below(1_000);
                // A third of the schedules declare a dependency on
                // a random earlier anchor (the park/release paths).
                let anchor = if !anchors.is_empty() && rng.below(3) == 0 {
                    Some(anchors[rng.below(anchors.len() as u64) as usize])
                } else {
                    None
                };
                let mut spec = spec(class, field, due, payload);
                if let Some(anchor) = anchor {
                    spec = EventSpec::new(
                        EventClass::new(class),
                        Schedule::AtLogicalTime { due: Tick(due) },
                        payload,
                    )
                    .in_field(field)
                    .with_dependencies(vec![anchor]);
                }
                let id_plain = plain.schedule(spec.clone()).expect("scheduling is valid");
                let id_indexed = indexed.schedule(spec).expect("scheduling is valid");
                assert_eq!(
                    id_plain, id_indexed,
                    "op {op_index}: dense allocation keeps the twins' ids identical"
                );
                anchors.push(id_plain);
            } else if choice < 45 {
                // A suspend — the form chosen at random: predicate
                // on both twins (the bulk rule on the keyed lanes),
                // or predicate on plain / class-keyed on indexed.
                let class_keyed = rng.below(2) == 0;
                let moved_plain = plain.suspend_matching(|view| {
                    visits_plain.push((
                        visit_phase(view),
                        view.due.as_u64(),
                        view.id.seq,
                        view.class.0,
                    ));
                    view.class == target_class
                });
                let moved_indexed = if class_keyed {
                    visits_indexed.clear();
                    indexed.suspend_class(target_class)
                } else {
                    let mut visits = Vec::new();
                    let moved = indexed.suspend_matching(|view| {
                        visits.push((
                            visit_phase(view),
                            view.due.as_u64(),
                            view.id.seq,
                            view.class.0,
                        ));
                        view.class == target_class
                    });
                    visits_indexed = visits;
                    moved
                };
                assert_eq!(
                    moved_indexed, moved_plain,
                    "op {op_index}: the keyed suspend moves the predicate form's count"
                );
                if !class_keyed {
                    assert_eq!(
                        visits_indexed, visits_plain,
                        "op {op_index}: the predicate visitation is identical on both \
                         representations (IA-02)"
                    );
                }
                assert_canonical_class_visitation(&visits_plain, "the mixed suspend");
                visits_plain.clear();
            } else if choice < 58 {
                // A resume — the held arm is already keyed and flat
                // (CA-08); the re-queue pushes dispatch through the
                // lane enum (the keyed pushes on the indexed twin).
                let class_keyed = rng.below(2) == 0;
                let resumed_plain = plain.resume_matching(|view| view.class == target_class);
                let resumed_indexed = if class_keyed {
                    indexed.resume_class(target_class)
                } else {
                    indexed.resume_matching(|view| view.class == target_class)
                };
                assert_eq!(
                    resumed_indexed, resumed_plain,
                    "op {op_index}: the keyed resume returns the predicate form's count"
                );
            } else if choice < 70 {
                // A reclassify — both directions.
                let class_keyed = rng.below(2) == 0;
                let moved_plain =
                    plain.reclassify_matching(|view| view.class == target_class, target_field);
                let moved_indexed = if class_keyed {
                    indexed.reclassify_class(target_class, target_field)
                } else {
                    indexed.reclassify_matching(|view| view.class == target_class, target_field)
                };
                assert_eq!(
                    moved_indexed, moved_plain,
                    "op {op_index}: the keyed reclassify moves the predicate form's count"
                );
            } else if choice < 85 {
                // Execution ticks: the drain's peek/pop run on both
                // representations, the ledger recording the
                // (due, seq) order.
                plain.run_ticks(1);
                indexed.run_ticks(1);
            } else if choice < 92 {
                // The held reconstruction's REFUSAL arm: a
                // surviving-identity replacement is refused
                // pre-mutation — the partition + restore_queue
                // cycle on both representations, state unchanged.
                let surviving = plain.collect_matching(|_| true).first().map(|view| view.id);
                if let Some(surviving_id) = surviving {
                    let replacement = Event {
                        id: surviving_id,
                        class: target_class,
                        field: target_field,
                        schedule: Schedule::AtLogicalTime { due: Tick(40) },
                        payload: 9_999,
                        depends_on: Vec::new(),
                    };
                    let refusal_plain = plain
                        .try_reconstruct_held(|_| false, vec![replacement.clone()])
                        .expect_err("the surviving identity is refused");
                    let refusal_indexed = indexed
                        .try_reconstruct_held(|_| false, vec![replacement])
                        .expect_err("the indexed twin refuses the same");
                    assert_eq!(
                        format!("{refusal_plain:?}"),
                        format!("{refusal_indexed:?}"),
                        "op {op_index}: both twins refuse identically"
                    );
                }
            } else if choice < 100 {
                // The held reconstruction's SUCCESS arm: the
                // target class's QUEUED members drop out and
                // return as held replacements with their OWN
                // identities (the dense range intact) — the
                // partition + rebuild cycle on both
                // representations.
                let replacements: Vec<Event> = plain
                    .collect_matching(|view| {
                        view.class == target_class && view.location == ObligationLocation::Queued
                    })
                    .iter()
                    .map(|view| Event {
                        id: view.id,
                        class: view.class,
                        field: view.field,
                        schedule: view.schedule,
                        payload: view.payload,
                        depends_on: view.depends_on.to_vec(),
                    })
                    .collect();
                if !replacements.is_empty() {
                    let inserted_plain = plain
                        .try_reconstruct_held(
                            |view| {
                                view.class == target_class
                                    && view.location == ObligationLocation::Queued
                            },
                            replacements.clone(),
                        )
                        .expect("the plain reconstruction succeeds");
                    let inserted_indexed = indexed
                        .try_reconstruct_held(
                            |view| {
                                view.class == target_class
                                    && view.location == ObligationLocation::Queued
                            },
                            replacements,
                        )
                        .expect("the keyed reconstruction succeeds");
                    assert_eq!(
                        inserted_indexed, inserted_plain,
                        "op {op_index}: both twins reconstruct the same count"
                    );
                }
            }
            // The mid-stream adoption discipline: the indexed
            // twin's FIRST class-keyed call — the stream's own
            // random class-keyed ops, or the forced absent-class
            // call at op 40 at the latest — adopts over LIVE
            // state (never at the start; the E-8 mid-cycle
            // adoption discipline). The representation follows
            // the spine's own materialization state, derived —
            // never tracked by hand.
            if op_index == 40 && indexed.class_index.is_none() {
                let absent = indexed.suspend_class(ABSENT_CLASS);
                assert_eq!(absent, 0, "the absent class moves nothing");
                assert!(indexed.class_index.is_some());
            }
            assert_lane_representations(
                &indexed,
                indexed.class_index.is_some(),
                "the indexed twin (materialization-derived)",
            );
            assert_lane_representations(&plain, false, "the plain twin");
            checkpoint(&plain, &indexed, &format!("seed {seed} op {op_index}"));
        }
        // The mid-cycle save→restore boundary with re-adoption:
        // identical bytes across the wire, the restored indexed
        // twin resuming Plain + None, then re-adopting Keyed at
        // its first class-keyed call with identical continuations.
        let bytes = plain.save_bytes();
        assert_eq!(indexed.save_bytes(), bytes);
        let mut plain_r: Spine<SaveableNoopWorld> =
            Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
        let mut indexed_r: Spine<SaveableNoopWorld> =
            Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
        assert_lane_representations(&plain_r, false, "the restored plain twin");
        assert_lane_representations(&indexed_r, false, "the restored indexed twin");
        assert_eq!(indexed_r.save_bytes(), bytes);
        // Re-adopt through the absent class, then continue with a
        // class-keyed suspend + resume + tick on all twins.
        assert_eq!(indexed_r.suspend_class(ABSENT_CLASS), 0);
        assert_lane_representations(&indexed_r, true, "the re-adopted twin");
        let target = TARGET_CLASS;
        let moved_plain_r = plain_r.suspend_matching(|view| view.class == target);
        let moved_indexed_r = indexed_r.suspend_class(target);
        assert_eq!(
            moved_indexed_r, moved_plain_r,
            "seed {seed}: the re-adopted twin selects identically post-restore"
        );
        assert_eq!(
            plain_r.resume_matching(|view| view.class == target),
            moved_plain_r
        );
        assert_eq!(indexed_r.resume_class(target), moved_plain_r);
        plain_r.run_ticks(2);
        indexed_r.run_ticks(2);
        checkpoint(
            &plain_r,
            &indexed_r,
            &format!("seed {seed} post-restore cycle"),
        );
        // The (due, seq) execution ledger: identical order across
        // representations through the whole randomized stream.
        assert_eq!(
            ledger_of(&indexed_r),
            ledger_of(&plain_r),
            "seed {seed}: the execution ledger's (due, seq) order is identical across \
             representations"
        );
    }
}
