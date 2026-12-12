use super::*;

// --------------------- T09 stage-1 census batteries (the audit slope)

/// The slope sizes (strict-audit-IV T09): the audit's exact
/// unrelated queued population 1k / 5k / 20k / 100k against one
/// active class — CA-08 measured 1k/10k/100k only; 5k and 20k are
/// the stage-1 additions (the T09 design §7 stage 1) — with the
/// stage-2 SMALL row (100) prepended for the owner's
/// small→genuinely-large comparative condition (D-EE-11): the
/// battery must show the keyed extraction's shape from the tiny
/// population to the genuinely large one, not only the audit's
/// range. The audit's four sizes keep their indices shifted by
/// one (baseline 1k = index 1).
const T09_SLOPE_SIZES: [usize; 5] = [100, 1_000, 5_000, 20_000, 100_000];

/// The fixed affected work at every size — the audit's battery
/// fixes m = 40 (the CA-08 fixture used the same).
const T09_OWN: usize = 40;

/// Builds the T09 stage-1 queued fixture: the target class owns
/// EXACTLY `own` queued obligations (the fixed affected work at
/// every size) while the unrelated foreign population grows with
/// `total`, ALL of it queued — no held foreign seed (the held
/// side is CA-08's measured flat ground; the queued arm is this
/// census's subject). `one_lane` concentrates the entire
/// population in the near lane (the worst per-lane shape — the
/// whole unrelated population sits in the one lane the
/// transition scans); otherwise the CA-08 alternation splits both
/// lanes. Every due is far-future and NO tick ever runs: the
/// battery measures the BETWEEN-TICKS transition exactly where
/// the region director runs it (engine-slice `region.rs`'s
/// `apply` — outside `run_tick`, never housekeeping-charged). The
/// index is materialized WITHOUT moving the target (an
/// absent-class `suspend_class`), so no measured window contains
/// the one-time adoption build (CA-08's already-measured price)
/// — NOR the keyed-lane adoption (T09 stage 2: the positions maps
/// build at the same materialization instant, §4.3, so the
/// fixture's lanes enter every measured window already `Keyed`).
fn build_t09_queued_fixture(total: usize, own: usize, one_lane: bool) -> Spine<SaveableNoopWorld> {
    let mut spine = Spine::new(SaveableNoopWorld, 100_000);
    let field_of = |index: usize| {
        if one_lane || index.is_multiple_of(2) {
            Field::Near
        } else {
            Field::Far
        }
    };
    for i in 0..own {
        spine
            .schedule(spec(
                TARGET_CLASS.0,
                field_of(i),
                500 + u64::try_from(i).expect("due fits u64") * 3,
                i as u64,
            ))
            .expect("fixture scheduling is valid");
    }
    for i in 0..total - own {
        spine
            .schedule(spec(
                u16::try_from(i % 6).expect("class fits u16"),
                field_of(i),
                500 + u64::try_from(i % 97).expect("due fits u64") * 3,
                100_000 + u64::try_from(i).expect("payload fits u64"),
            ))
            .expect("fixture scheduling is valid");
    }
    spine.suspend_class(ABSENT_CLASS);
    spine
}

/// An `Ord`-instrumented `(due, seq)` mirror key for the census:
/// `Pending`'s `Ord` is EXACTLY `(due, seq)` (spine.rs's own
/// `impl Ord for Pending`), so a `BinaryHeap` over
/// `Reverse<T09HeapKey>` holding the same keys in the same buffer
/// order performs the IDENTICAL comparison sequence as the
/// production `BinaryHeap<Reverse<Pending>>` heapify — the
/// counter reads the production rebuild's exact compare count
/// without touching production code (the stage-1
/// zero-production-change discipline; the T09 design's stage-2
/// inline probe replaces this mirror when those paths are edited
/// anyway).
struct T09HeapKey {
    due: u64,
    seq: u64,
}

/// The heapify compare counter (test-local; single-threaded use
/// inside one test — reset before each measured heapify).
static T09_HEAP_COMPARES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl T09HeapKey {
    /// Mirrors one retained buffer (same keys, same order) into
    /// the counting form.
    fn mirror_of(pendings: &[Reverse<Pending>]) -> Vec<Reverse<T09HeapKey>> {
        pendings
            .iter()
            .map(|Reverse(pending)| {
                Reverse(T09HeapKey {
                    due: pending.due.0,
                    seq: pending.seq,
                })
            })
            .collect()
    }
}

impl PartialEq for T09HeapKey {
    fn eq(&self, other: &Self) -> bool {
        self.due == other.due && self.seq == other.seq
    }
}

impl Eq for T09HeapKey {}

impl PartialOrd for T09HeapKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for T09HeapKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        T09_HEAP_COMPARES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        (self.due, self.seq).cmp(&(other.due, other.seq))
    }
}

/// One census measurement of the with-members queue arm's lane
/// transform — the step-for-step mirror of the PRE-ADOPTION scan
/// arm (`into_vec`, membership-keyed `extract_if`,
/// `BinaryHeap::from`) run over a CLONE of a real fixture lane's
/// buffer (both representations yield it through `iter()`) with
/// the counting closure the production `members.contains` arm
/// carries. This is the STAGE-1 BASELINE the stage-2 keyed
/// extraction replaces — recorded beside the post-stage-2 probe
/// rows, never hidden (the Plain arm still carries this shape
/// pre-adoption). Returns `(entries_touched, membership_hits,
/// extracted, retained, heapify_compares)`.
fn t09_census_one_lane(
    queue: &LaneQueue,
    members: &BTreeSet<(Tick, u64)>,
) -> (u64, u64, usize, usize, u64) {
    let mut items: Vec<Reverse<Pending>> = queue.iter().cloned().collect();
    let mut entries_touched = 0u64;
    let mut membership_hits = 0u64;
    let extracted: Vec<Reverse<Pending>> = items
        .extract_if(.., |Reverse(pending)| {
            entries_touched += 1;
            let hit = members.contains(&(pending.due, pending.seq));
            membership_hits += u64::from(hit);
            hit
        })
        .collect();
    // The extraction post-condition: every extracted entry IS a
    // member, and only members were extracted (the equivalence
    // discipline's local mirror).
    for Reverse(pending) in &extracted {
        assert!(
            members.contains(&(pending.due, pending.seq)),
            "only membership-keyed entries leave the lane"
        );
    }
    let retained = items.len();
    // The re-heapify's compare count, read through the
    // counting-key mirror over the SAME retained buffer (see
    // `T09HeapKey` — the comparison sequence is identical).
    T09_HEAP_COMPARES.store(0, std::sync::atomic::Ordering::Relaxed);
    let rebuilt: BinaryHeap<Reverse<T09HeapKey>> = BinaryHeap::from(T09HeapKey::mirror_of(&items));
    let heapify_compares = T09_HEAP_COMPARES.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(
        rebuilt.len(),
        retained,
        "the mirror heap holds the retained multiset"
    );
    (
        entries_touched,
        membership_hits,
        extracted.len(),
        retained,
        heapify_compares,
    )
}

/// THE T09 STAGE-2 CENSUS (the audit finding, made executable —
/// now over the REAL production path through the inline probe):
/// for a nonempty class the indexed transition touches EXACTLY
/// its own m members — no unrelated lane entry is visited at all
/// (N + m at stage 1; exactly m post-stage-2, the design's §6
/// headline assertion). The sift work is bounded by the lane
/// DEPTH (log N), never the lane SIZE: at most one hole fill and
/// two sift passes per member. The stage-1 scan shape stays
/// recorded BESIDE as the mirror measurement (the Plain arm
/// still carries it pre-adoption — the baseline, never hidden),
/// and the allocation side stays pinned in the
/// `spine_queued_transition_allocations` binary. The probe
/// counters are the `#[cfg(test)]` tripwires — deterministic
/// integers, exact at every size (pod-observational labels apply
/// only to the TIMING battery below, never to these counts).
#[test]
fn t09_queued_census_the_indexed_arm_touches_exactly_its_members() {
    for (variant, one_lane) in [("one-lane", true), ("both-lanes", false)] {
        let mut first_moves = 0u64;
        let mut last_moves = 0u64;
        for &total in T09_SLOPE_SIZES.iter() {
            let mut spine = build_t09_queued_fixture(total, T09_OWN, one_lane);
            // The fixture's absent-class call materialized the
            // index AND adopted the keyed lanes at the same
            // instant (§4.3) — the lazy gate's lane form, pinned
            // here before anything is measured.
            assert_lane_representations(&spine, true, "the fixture adopted");
            let membership = spine
                .class_index
                .as_ref()
                .and_then(|index| index.get(&TARGET_CLASS))
                .expect("the fixture materialized the class index");
            let near_members = membership.near.clone();
            let far_members = membership.far.clone();
            assert_eq!(
                near_members.len() + far_members.len(),
                T09_OWN,
                "the target's queued membership is the fixed affected work"
            );
            // The stage-1 baseline beside: the scan mirror over
            // the pre-extraction lane (what the pre-adoption
            // Plain arm costs — the recorded residual the keyed
            // extraction replaces).
            let mut mirror_touched = 0u64;
            let mut mirror_compares = 0u64;
            for (label, queue, members) in [
                ("near", &spine.near_queue, &near_members),
                ("far", &spine.far_queue, &far_members),
            ] {
                if members.is_empty() {
                    // The empty-membership early exit's census row:
                    // the real arm returns BEFORE any buffer work
                    // (the dormant-region common case — CA-08
                    // measured it ~200 ns), so nothing is touched
                    // at all. (In these fixtures an empty member
                    // set always implies the empty lane — the
                    // one-lane variant's far side.)
                    assert!(
                        queue.is_empty(),
                        "the fixture's empty member set implies the empty lane"
                    );
                    continue;
                }
                let (touched, hits, extracted, retained, compares) =
                    t09_census_one_lane(queue, members);
                assert_eq!(
                    touched,
                    queue.len() as u64,
                    "{variant} {label} (population {total}): the stage-1 scan \
                     mirror touches EVERY lane entry — the recorded baseline"
                );
                assert_eq!(hits, members.len() as u64);
                assert_eq!(extracted, members.len());
                assert_eq!(retained, queue.len() - members.len());
                assert!(
                    compares <= 4 * retained as u64 + 64,
                    "{variant} {label} (population {total}): the mirror's \
                     re-heapify is O(N) ({compares} compares over {retained} retained)"
                );
                mirror_touched += touched;
                mirror_compares += compares;
            }
            assert_eq!(mirror_touched, total as u64);
            // THE HEADLINE: the real indexed transition, measured
            // through the inline probes — exactly m entries
            // touched (the keyed extraction visits only its own
            // members), and the element moves bounded by the lane
            // depth (two sift passes of ≤ log2 N swaps plus the
            // hole fill per member).
            T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
            T09_KEYED_ELEMENT_MOVES.with(|counter| counter.set(0));
            T09_KEYED_REBUILD_PASSES.with(|counter| counter.set(0));
            let moved = spine.suspend_class(TARGET_CLASS);
            let touched = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
            let moves = T09_KEYED_ELEMENT_MOVES.with(|counter| counter.get());
            let rebuilds = T09_KEYED_REBUILD_PASSES.with(|counter| counter.get());
            assert_eq!(
                moved, T09_OWN as u32,
                "{variant} (population {total}): the transition moves the whole membership"
            );
            assert_eq!(
                touched, T09_OWN as u64,
                "{variant} (population {total}): the with-members indexed transition \
                 touches EXACTLY its own members — flat in the unrelated population \
                 (the stage-1 baseline beside it: {mirror_touched})"
            );
            assert_eq!(
                rebuilds, 0,
                "{variant} (population {total}): the keyed extraction rebuilds no \
                 lane (no into_vec/heapify pass — the member removals sift in place)"
            );
            let depth = u64::from(64 - (total as u64).leading_zeros().max(1));
            assert!(
                moves <= T09_OWN as u64 * (2 * depth + 2),
                "{variant} (population {total}): the extraction's sift work is \
                 bounded by the lane DEPTH ({moves} element moves over {T09_OWN} \
                 members at depth ≤ {depth})"
            );
            // The cycle restores: the resume leg re-queues the
            // members through the keyed pushes (the positions
            // bijection surviving the full cycle).
            assert_eq!(spine.resume_class(TARGET_CLASS), T09_OWN as u32);
            assert_lane_representations(&spine, true, "post-cycle");
            if total == T09_SLOPE_SIZES[1] {
                first_moves = moves;
            }
            if total == T09_SLOPE_SIZES[4] {
                last_moves = moves;
            }
            println!(
                "t09 stage-2 census ({variant}, population {total:6}, target owns \
                 {T09_OWN}): entries touched {touched} (exactly m), keyed element \
                 moves {moves} (depth bound {}), rebuild passes {rebuilds}; the \
                 stage-1 scan-mirror baseline beside it touched {mirror_touched} \
                 with {mirror_compares} heapify compares",
                T09_OWN as u64 * (2 * depth + 2)
            );
        }
        // The flat form, on the DETERMINISTIC counter (exact
        // integers, never timings): the element-move count grows
        // at most with the lane DEPTH across the 100× population
        // range (log2 1k = 10 → log2 100k = 17), never with the
        // population.
        assert!(
            last_moves <= 2 * first_moves.max(1),
            "{variant}: the keyed extraction's sift work grows with the lane DEPTH, \
             not the population (measured {first_moves} → {last_moves} element moves \
             across 1k → 100k)"
        );
    }
}

/// The SIM-04 slope sizes (the audit's own range — the durable
/// crossing's cost bound was stated 1,000 → 100,000 unrelated
/// events with the affected count fixed; the 5k/20k midpoints
/// carry the flatness discrimination the same way T09's do).
const SIM04_SLOPE_SIZES: [usize; 4] = [1_000, 5_000, 20_000, 100_000];

/// The fixed affected work at every size (T09_OWN's precedent —
/// the audit's battery fixes the affected count while the
/// unrelated population grows).
const SIM04_OWN: usize = 40;

/// Builds the SIM-04 crossing fixture: the target class owns
/// EXACTLY `own` pending obligations — queued members in both
/// lanes plus ONE PARKED-BLOCKED member (the crossing's mixed
/// queued/blocked plan shape; the blocked member parks on an
/// unexecuted far-future gate through the run's own park path) —
/// while the unrelated population grows with `total`, all of it
/// queued. The index is warmed through the crossing's OWN
/// boundary call (`warm_class_index` — SIM-04's explicit
/// preparation boundary), so no measured window contains the
/// one-time adoption build.
fn build_sim04_crossing_fixture(total: usize, own: usize) -> Spine<SaveableNoopWorld> {
    let mut spine = Spine::new(SaveableNoopWorld, 100_000);
    // The blocked member's unexecuted prerequisite.
    let gate = spine
        .schedule(spec(9, Field::Far, 9_000_000, 50_000))
        .expect("fixture scheduling is valid");
    // The affected queued work: both lanes, far-future dues.
    for i in 0..own - 1 {
        spine
            .schedule(spec(
                TARGET_CLASS.0,
                if i.is_multiple_of(2) {
                    Field::Near
                } else {
                    Field::Far
                },
                500 + u64::try_from(i).expect("due fits u64") * 3,
                i as u64,
            ))
            .expect("fixture scheduling is valid");
    }
    // The affected blocked member: due at tick 2, parked on the
    // gate when it comes due (three ticks park it; nothing else
    // is due that early).
    spine
        .schedule(spec(TARGET_CLASS.0, Field::Near, 2, 60_000).with_dependencies(vec![gate]))
        .expect("fixture scheduling is valid");
    // The unrelated queued population.
    for i in 0..total - own - 1 {
        spine
            .schedule(spec(
                u16::try_from(i % 6).expect("class fits u16"),
                if i.is_multiple_of(2) {
                    Field::Near
                } else {
                    Field::Far
                },
                500 + u64::try_from(i % 97).expect("due fits u64") * 3,
                100_000 + u64::try_from(i).expect("payload fits u64"),
            ))
            .expect("fixture scheduling is valid");
    }
    spine.run_ticks(3);
    assert_eq!(spine.blocked_count(), 1, "the affected dependent is parked");
    assert_eq!(spine.stats().executed, 0, "nothing executed");
    // The crossing's preparation boundary (SIM-04): the warm
    // adopts the keyed lanes and materializes the membership
    // BEFORE any measured window.
    spine.warm_class_index();
    assert_lane_representations(&spine, true, "the SIM-04 fixture warmed");
    spine
}

// One class, several payload regions. Include a blocked member,
// held admission, both lanes and a change of group on replacement.
fn grouped_transitions_match_scans() {
    struct Grouped;
    impl World for Grouped {
        fn execute(&mut self, _: &Event, _: &mut ExecCtx) {}
        fn fingerprint(&self, _: &mut Fingerprinter) {}
        fn transition_group(class: EventClass, payload: u64) -> Option<u64> {
            (class.0 == 7).then_some(payload)
        }
    }
    impl SaveWorld for Grouped {
        const SAVE_DOMAIN: &'static str = "test/grouped/1";
        fn save(&self, _: &mut Encoder) {}
        fn restore(_: &mut Decoder) -> Result<Self, SaveError> {
            Ok(Self)
        }
    }
    for foreign in [0, 64, 16384] {
        let mut fast = Spine::new(Grouped, 100);
        let dep = fast.schedule(spec(9, Field::Near, 4, 1)).unwrap();
        fast.schedule(dep_spec(7, Field::Near, 1, 1, vec![dep]))
            .unwrap();
        fast.schedule(spec(7, Field::Near, 6, 1)).unwrap();
        fast.schedule(spec(7, Field::Far, 3, 1)).unwrap();
        let held = fast.schedule_held(spec(7, Field::Far, 5, 1)).unwrap();
        for _ in 0..foreign {
            fast.schedule(spec(7, Field::Near, 90, 2)).unwrap();
        }
        fast.run_tick();
        assert_eq!(fast.blocked_count(), 1);
        let mut scan =
            Spine::<Grouped>::restore(&fast.save_bytes(), Diagnostics::new(Level::Off)).unwrap();
        let target = |v: &ObligationView| v.class.0 == 7 && v.payload == 1;
        T09_INDEXED_ENTRIES_TOUCHED.with(|v| v.set(0));
        assert_eq!(fast.suspend_group(1), 3);
        assert_eq!(T09_INDEXED_ENTRIES_TOUCHED.with(|v| v.get()), 3);
        assert_eq!(scan.suspend_matching(target), 3);
        assert_eq!(fast.save_bytes(), scan.save_bytes());
        for sp in [&mut fast, &mut scan] {
            let replacement = Event {
                id: held,
                class: EventClass::new(7),
                schedule: Schedule::AtLogicalTime { due: Tick(5) },
                payload: 3,
                field: Field::Far,
                depends_on: vec![],
            };
            sp.reconstruct_held(|v| v.id == held, vec![replacement]);
        }
        fast = Spine::<Grouped>::restore(&fast.save_bytes(), Diagnostics::new(Level::Off)).unwrap();
        T09_INDEXED_ENTRIES_TOUCHED.with(|v| v.set(0));
        assert_eq!(fast.resume_group(1), 3);
        assert_eq!(T09_INDEXED_ENTRIES_TOUCHED.with(|v| v.get()), 3);
        assert_eq!(scan.resume_matching(target), 3);
        assert_eq!(fast.resume_group(3), 1);
        assert_eq!(scan.resume_matching(|v| v.payload == 3), 1);
        for _ in 0..6 {
            fast.run_tick();
            scan.run_tick();
            assert_eq!(fast.save_bytes(), scan.save_bytes());
        }
        assert_eq!(fast.suspend_group(1), 0);
        assert!(!fast.transition_groups.contains_key(&1));
    }
}

/// THE SIM-04 CENSUS (the durable crossing's operation sequence,
/// made executable — the audit's three enumerations, the
/// post-fix form): the crossing's class-keyed phases over the
/// warmed spine — the preparation query (`collect_class`), the
/// plan's presence validation (`class_membership_pending`), and
/// the staged exact-ID suspension (`suspend_ids_staged`) — touch
/// EXACTLY the affected ids' own entries, FLAT in the unrelated
/// population, and rebuild no lane. The GENERIC forms the
/// crossing used at the audit's base run BESIDE as the recorded
/// baseline (never hidden): `suspend_ids`'s sort-and-rebuild
/// visits EVERY entry of both lanes — the deterministic counter's
/// exact integer, asserted so the generic path stays honest —
/// and the two `collect_matching` enumerations' O(population)
/// scans are the fixture's arithmetic beside them. The two forms
/// leave the IDENTICAL canonical state (the save bytes close the
/// loop). The deterministic counters carry the bound; the
/// wall-clock confirmation is the report's numbers, never a gate
/// threshold (the house rule).
#[test]
fn sim04_crossing_sequence_census_the_staged_path_touches_exactly_its_ids() {
    grouped_transitions_match_scans();
    let mut first_moves = 0u64;
    let mut last_moves = 0u64;
    for &total in SIM04_SLOPE_SIZES.iter() {
        // The indexed sequence — the crossing's own phases, in
        // the crossing's own order.
        let mut indexed = build_sim04_crossing_fixture(total, SIM04_OWN);
        let queued_population = (indexed.near_queue.len() + indexed.far_queue.len()) as u64;
        // Phase 2 — the preparation query.
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        let collected = indexed.collect_class(TARGET_CLASS);
        let query_touched = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        assert_eq!(
            collected.len(),
            SIM04_OWN,
            "(population {total}): the query collects the whole affected membership"
        );
        assert_eq!(
            query_touched, SIM04_OWN as u64,
            "(population {total}): the read-only class query touches EXACTLY the \
             affected members — flat in the unrelated population ({queued_population} \
             queued beside them)"
        );
        assert!(
            collected
                .iter()
                .any(|view| view.location == ObligationLocation::Blocked),
            "(population {total}): the mixed work's blocked member is in the plan"
        );
        // The install's presence validation — keyed probes, no
        // traversal (the counter's zero is the point: the audit's
        // SECOND enumeration is gone).
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        for view in &collected {
            assert!(
                indexed.class_membership_pending(TARGET_CLASS, view.due, view.id),
                "(population {total}): every plan id probes pending"
            );
        }
        let probe_touched = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        assert_eq!(
            probe_touched, 0,
            "(population {total}): the membership validation traverses nothing"
        );
        // Phase 5 — the staged exact-ID suspension.
        let ids: Vec<EventId> = collected.iter().map(|view| view.id).collect();
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        T09_KEYED_ELEMENT_MOVES.with(|counter| counter.set(0));
        T09_KEYED_REBUILD_PASSES.with(|counter| counter.set(0));
        let moved = indexed
            .suspend_ids_staged(&ids)
            .expect("every plan id is pending");
        let suspend_touched = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        let moves = T09_KEYED_ELEMENT_MOVES.with(|counter| counter.get());
        let rebuilds = T09_KEYED_REBUILD_PASSES.with(|counter| counter.get());
        assert_eq!(
            moved, SIM04_OWN as u32,
            "(population {total}): the whole plan moves"
        );
        assert_eq!(
            suspend_touched, SIM04_OWN as u64,
            "(population {total}): the staged suspension touches EXACTLY the moved ids \
             — the audit's sort-and-rebuild of {queued_population} unrelated queued \
             entries is gone"
        );
        assert_eq!(
            rebuilds, 0,
            "(population {total}): the staged suspension rebuilds no lane"
        );
        let depth = u64::from(64 - (total as u64).leading_zeros().max(1));
        assert!(
            moves <= SIM04_OWN as u64 * (2 * depth + 2),
            "(population {total}): the extraction's sift work is bounded by the lane \
             DEPTH ({moves} element moves over {SIM04_OWN} ids at depth ≤ {depth})"
        );
        // The generic BASELINE beside — the audit's third
        // enumeration, on an identical twin: `suspend_ids`'s
        // sort-and-rebuild visits EVERY entry of both lanes (its
        // canonical-visitation contract, IA-02 — unchanged by
        // design, and now measured as the recorded baseline).
        let mut generic = build_sim04_crossing_fixture(total, SIM04_OWN);
        let generic_ids: Vec<EventId> = generic
            .collect_matching(|view| view.class == TARGET_CLASS)
            .iter()
            .map(|view| view.id)
            .collect();
        assert_eq!(generic_ids.len(), SIM04_OWN);
        // The queued population BEFORE the suspension — the
        // extract_if passes visit the lanes as they stand when
        // the pass begins (the 40 moved ids leave DURING it).
        let generic_queued = (generic.near_queue.len() + generic.far_queue.len()) as u64;
        // The blocked map the generic form ALSO walks (the
        // predicate's third arm — the fixture's parked dependent;
        // the probe now counts it, the complete visitation).
        let generic_blocked = generic.blocked_count() as u64;
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        let generic_moved = generic.suspend_ids(&generic_ids);
        let baseline_touched = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        assert_eq!(generic_moved, SIM04_OWN as u32);
        assert_eq!(
            baseline_touched,
            generic_queued + generic_blocked,
            "(population {total}): the generic form visits every queued entry and the \
             whole blocked map (the recorded baseline: {generic_queued} queued + \
             {generic_blocked} blocked visits for {SIM04_OWN} moved ids)"
        );
        // The two enumerations the baseline twin also paid (the
        // audit's first two): each `collect_matching` scans both
        // lanes and the whole blocked map — the fixture's
        // arithmetic, stated beside the counters.
        println!(
            "sim04 census (population {total:6}, affected {SIM04_OWN}): indexed \
             sequence touches {query_touched}+{probe_touched}+{suspend_touched} \
             (exactly m at every phase, 0 rebuild passes) vs the generic baseline's \
             2 enumerations over {generic_queued} queued + 1 blocked entries plus \
             {baseline_touched} sort-and-rebuild visits; sift moves {moves} \
             (depth ≤ {depth})"
        );
        // The exact-equivalence close: the two sequences leave
        // the identical canonical state.
        assert_eq!(
            indexed.save_bytes(),
            generic.save_bytes(),
            "(population {total}): the indexed sequence's state is byte-identical"
        );
        assert_eq!(indexed.held_count(), generic.held_count());
        if total == SIM04_SLOPE_SIZES[0] {
            first_moves = moves;
        }
        if total == SIM04_SLOPE_SIZES[3] {
            last_moves = moves;
        }
    }
    // The flat form, on the DETERMINISTIC counter (exact
    // integers, never timings): the affected-fixed sift work
    // grows at most with the lane DEPTH across the 100×
    // population range, never with the population.
    assert!(
        last_moves <= 2 * first_moves.max(1),
        "the staged sequence's sift work grows with the lane DEPTH, not the \
         population (measured {first_moves} → {last_moves} element moves across \
         1k → 100k)"
    );
}

/// THE T09 STAGE-2 SLOPE BATTERY (the audit's exact test, the
/// post-stage-2 form): one active class fixed at m = 40 while the
/// unrelated queued population grows 100 / 1k / 5k / 20k / 100k
/// (the audit's four sizes plus the stage-2 small row for the
/// owner's small→genuinely-large condition), both the one-lane
/// and both-lanes variants, the generic predicate form
/// (`suspend_matching` — the canonical sort and per-entry
/// predicate calls are its CONTRACT, IA-02, unchanged by design)
/// beside the indexed form (`suspend_class` — the keyed lane's
/// named extraction, O(m log N)). The stage-1 honest residual
/// (the indexed arm growing linearly beside the scan form — CA-08
/// had removed only the sort and the predicate calls) is REPLACED
/// by the design's §6 headline assertion: the indexed arm joins
/// the FLAT set (≤3× + headroom across the 100× population range,
/// the log-depth allowance), while the scan form keeps its
/// linearithmic growth pins and the never-regress comparison at
/// the largest population. Pod-observational numbers; robust-
/// invariant assertions only (the medians of state-mutating cycle
/// legs, the CA-08 held→queued→held discipline — every timed leg
/// moves the same real members).
#[test]
fn t09_queued_slope_at_the_audit_sizes_the_indexed_arm_is_flat() {
    for (variant, one_lane) in [("one-lane", true), ("both-lanes", false)] {
        let mut scan = [0u64; 5];
        let mut indexed = [0u64; 5];
        let mut scan_max = [0u64; 5];
        let mut indexed_max = [0u64; 5];
        for (i, &total) in T09_SLOPE_SIZES.iter().enumerate() {
            let mut scan_spine = build_t09_queued_fixture(total, T09_OWN, one_lane);
            let mut indexed_spine = build_t09_queued_fixture(total, T09_OWN, one_lane);
            let mut scan_samples = Vec::with_capacity(9);
            let mut indexed_samples = Vec::with_capacity(9);
            for _ in 0..9 {
                let started = std::time::Instant::now();
                let moved = scan_spine.suspend_matching(|view| view.class == TARGET_CLASS);
                scan_samples.push(started.elapsed().as_nanos() as u64);
                assert_eq!(
                    moved, T09_OWN as u32,
                    "the scan cycle moves the whole target membership"
                );
                let resumed = scan_spine.resume_matching(|view| view.class == TARGET_CLASS);
                assert_eq!(resumed, T09_OWN as u32);

                let started = std::time::Instant::now();
                let moved = indexed_spine.suspend_class(TARGET_CLASS);
                indexed_samples.push(started.elapsed().as_nanos() as u64);
                assert_eq!(
                    moved, T09_OWN as u32,
                    "the indexed cycle moves the whole target membership"
                );
                let resumed = indexed_spine.resume_class(TARGET_CLASS);
                assert_eq!(resumed, T09_OWN as u32);
            }
            let median = |samples: &mut Vec<u64>| {
                samples.sort_unstable();
                samples[samples.len() / 2]
            };
            scan[i] = median(&mut scan_samples);
            indexed[i] = median(&mut indexed_samples);
            // After the median sort the last sample is the max —
            // the p99-of-9 proxy, reported but never asserted.
            scan_max[i] = *scan_samples.last().expect("nine samples");
            indexed_max[i] = *indexed_samples.last().expect("nine samples");
            println!(
                "t09 slope ({variant}, population {total:6}, target owns {T09_OWN}): \
                 with-members suspend scan {s:9} ns (max-of-9 {sm:9}) vs indexed \
                 {n:8} ns (max-of-9 {nm:8}) — pod-observational, test profile",
                s = scan[i],
                sm = scan_max[i],
                n = indexed[i],
                nm = indexed_max[i],
            );
        }
        // The scan forms grow linearly with the unrelated
        // population (CA-08's factor-10 discipline over the
        // 100× range; the 20k midpoint's 20× range gets 4×).
        // The 20k threshold recalibrated from CI actuals
        // (2026-11-29, runs 46155517625/46154762231): shared
        // runners read a noisy-high 1k baseline (2.14 ms vs the
        // pod's 0.94), compressing the measured ratio to 6.4×
        // against the original 8× — 4× retains ~1.5× headroom
        // under that noise while still discriminating a
        // logarithmic form (ln 20 ≈ 3.0×) and a constant form
        // (1×); the 100k row's 10× discriminates ln 100 ≈ 4.6×.
        // The deterministic teeth (the census battery's probe and
        // mirror counters) carry the census; these rows are the
        // observational confirmation.
        assert!(
            scan[4] >= 10 * scan[1].max(1),
            "{variant}: the scan form grows with the unrelated population (measured \
             {} → {} ns across 1k → 100k)",
            scan[1],
            scan[4]
        );
        assert!(
            scan[3] >= 4 * scan[1].max(1),
            "{variant}: the scan form grows into the 20k midpoint (measured {} → {} ns \
             across 1k → 20k)",
            scan[1],
            scan[3]
        );
        // THE STAGE-2 HEADLINE (the design's §6 test 1): the
        // with-members indexed arm joins the FLAT set — the keyed
        // lane's named extraction is O(m log N), so across the
        // 100× population range it stays within ≤3× + headroom
        // (the log-depth allowance; a linear form — the stage-1
        // residual, ~86× measured — exceeds this by an order of
        // magnitude). The deterministic teeth (entries touched =
        // exactly m, asserted in the census battery) carry the
        // proof; these rows are the observational confirmation,
        // with the headroom covering the noisy-small keyed
        // baseline (µs-scale legs on shared runners).
        assert!(
            indexed[4] <= 3 * indexed[1] + 40_000,
            "{variant}: the with-members indexed arm is flat in the unrelated \
             population (measured {} → {} ns across 1k → 100k)",
            indexed[1],
            indexed[4]
        );
        assert!(
            indexed[3] <= 3 * indexed[1] + 40_000,
            "{variant}: the with-members indexed arm stays flat into the 20k \
             midpoint (measured {} → {} ns across 1k → 20k)",
            indexed[1],
            indexed[3]
        );
        // The owner's small→genuinely-large condition (D-EE-11),
        // pinned directly: from the SMALL row (100 — the tiny
        // population, the class owning 40 of it) to the genuinely
        // large one (100k), the keyed extraction stays within the
        // same flat family (the m-dominated cost).
        assert!(
            indexed[4] <= 3 * indexed[0] + 40_000,
            "{variant}: the with-members indexed arm is flat from the small \
             population to the genuinely large one (measured {} → {} ns across \
             100 → 100k)",
            indexed[0],
            indexed[4]
        );
        // CA-08's residual pin (:11191–11197 shape), extended to
        // the audit's sizes and both lane variants: removing the
        // canonical sort and the per-entry predicate calls must
        // never regress against the form that still pays them.
        assert!(
            indexed[4] <= scan[4],
            "{variant}: the indexed with-members suspend never regresses against the \
             predicate form (measured {} vs {} ns at 100k)",
            indexed[4],
            scan[4]
        );
    }
}
