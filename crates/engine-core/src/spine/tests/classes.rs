use super::*;

// -------------------------------------- CA-08 class-index tests (F08)

/// The equivalence battery's shared dependency anchors, so the
/// park/release shapes can reference them by identity.
struct ClassFixtureDeps {
    /// Due at tick 2 — resolves inside the fixture's two driven
    /// ticks (the partial-release and full-release groups key on
    /// it).
    resolves: EventId,
    /// Due far in the future — never resolves inside any fixture
    /// phase (the still-blocked groups key on it).
    never: EventId,
    /// Due at tick 2 in the near lane (the second resolver).
    resolves_near: EventId,
}

/// Builds one CA-08 fixture twin. Deterministic seq allocation:
/// the three dependency anchors first, then the shape's entries —
/// identical on every call, so the three twins of one shape start
/// byte-identical. Shapes (the CA-03 lane's suspension templates):
///
/// * 0 — the balanced mix: foreign queued in both lanes with
///   interleaved dues, target queued in both lanes, target and
///   foreign held, target blocked on the never-resolving anchor.
/// * 1 — high fan-in: sixteen target entries all blocked on the
///   SAME never-resolving anchor (one waiter list, sixteen
///   registrations), plus foreign queued.
/// * 2 — partial release: target groups with `[resolves, never]`
///   (parks, then partially RELEASED through the release path —
///   remaining 1, still blocked), `[resolves, resolves_near]`
///   (parks, then fully released and re-queued), and
///   `[never, resolves_near]` (parks, partially released).
/// * 3 — the empty class: the target has no member anywhere.
/// * 4 — all-held: the target lives only in the held set (the
///   double-deactivation shape).
///
/// Two ticks are driven so the parks and the partial/full
/// releases happen BEFORE the twins diverge in driving style.
fn build_class_shape(shape: usize) -> (Spine<SaveableNoopWorld>, ClassFixtureDeps) {
    let mut spine = Spine::new(SaveableNoopWorld, 200);
    let deps = ClassFixtureDeps {
        resolves: spine
            .schedule(spec(3, Field::Far, 2, 0))
            .expect("anchor scheduling is valid"),
        never: spine
            .schedule(spec(4, Field::Far, 10_001, 0))
            .expect("anchor scheduling is valid"),
        resolves_near: spine
            .schedule(spec(5, Field::Near, 2, 0))
            .expect("anchor scheduling is valid"),
    };
    let target_at = |due: u64, payload: u64, field: Field, depends: Vec<EventId>| {
        EventSpec::new(
            TARGET_CLASS,
            Schedule::AtLogicalTime { due: Tick(due) },
            payload,
        )
        .in_field(field)
        .with_dependencies(depends)
    };
    match shape {
        0 => {
            for i in 0..56u64 {
                let class = u16::try_from(i % 7).expect("class fits u16");
                let field = if i.is_multiple_of(2) {
                    Field::Near
                } else {
                    Field::Far
                };
                spine
                    .schedule(spec(class, field, 100 + (i % 7) * 10, i))
                    .expect("fixture scheduling is valid");
            }
            for i in 0..10u64 {
                let field = if i.is_multiple_of(2) {
                    Field::Near
                } else {
                    Field::Far
                };
                spine
                    .schedule(spec(7, field, 100 + (i % 5) * 20, 1_000 + i))
                    .expect("fixture scheduling is valid");
            }
            for i in 0..4u64 {
                spine
                    .schedule_held(spec(7, Field::Near, 200 + i * 10, 2_000 + i))
                    .expect("held scheduling is valid");
            }
            for i in 0..8u64 {
                spine
                    .schedule_held(spec(
                        u16::try_from(i % 6).expect("class fits u16"),
                        Field::Far,
                        210 + i * 10,
                        3_000 + i,
                    ))
                    .expect("held scheduling is valid");
            }
            for i in 0..3u64 {
                spine
                    .schedule(target_at(
                        1,
                        4_000 + i,
                        Field::Near,
                        vec![deps.resolves, deps.never],
                    ))
                    .expect("fixture scheduling is valid");
            }
        }
        1 => {
            for i in 0..16u64 {
                spine
                    .schedule(target_at(
                        1,
                        5_000 + i,
                        if i.is_multiple_of(2) {
                            Field::Near
                        } else {
                            Field::Far
                        },
                        vec![deps.never, deps.never],
                    ))
                    .expect("fixture scheduling is valid");
            }
            for i in 0..24u64 {
                spine
                    .schedule(spec(
                        u16::try_from(i % 6).expect("class fits u16"),
                        if i.is_multiple_of(3) {
                            Field::Far
                        } else {
                            Field::Near
                        },
                        100 + (i % 5) * 10,
                        6_000 + i,
                    ))
                    .expect("fixture scheduling is valid");
            }
        }
        2 => {
            for i in 0..4u64 {
                spine
                    .schedule(target_at(
                        1,
                        7_000 + i,
                        Field::Near,
                        vec![deps.resolves, deps.never],
                    ))
                    .expect("fixture scheduling is valid");
            }
            for i in 0..4u64 {
                spine
                    .schedule(target_at(
                        1,
                        7_100 + i,
                        Field::Far,
                        vec![deps.resolves, deps.resolves_near],
                    ))
                    .expect("fixture scheduling is valid");
            }
            for i in 0..4u64 {
                spine
                    .schedule(target_at(
                        1,
                        7_200 + i,
                        Field::Near,
                        vec![deps.never, deps.resolves_near],
                    ))
                    .expect("fixture scheduling is valid");
            }
            for i in 0..20u64 {
                spine
                    .schedule(spec(
                        u16::try_from(i % 6).expect("class fits u16"),
                        if i.is_multiple_of(4) {
                            Field::Far
                        } else {
                            Field::Near
                        },
                        100 + (i % 6) * 10,
                        7_300 + i,
                    ))
                    .expect("fixture scheduling is valid");
            }
        }
        3 => {
            for i in 0..40u64 {
                spine
                    .schedule(spec(
                        u16::try_from(i % 6).expect("class fits u16"),
                        if i.is_multiple_of(2) {
                            Field::Near
                        } else {
                            Field::Far
                        },
                        100 + (i % 8) * 10,
                        8_000 + i,
                    ))
                    .expect("fixture scheduling is valid");
            }
        }
        4 => {
            for i in 0..8u64 {
                spine
                    .schedule_held(spec(7, Field::Near, 150 + i * 10, 9_000 + i))
                    .expect("held scheduling is valid");
            }
            for i in 0..30u64 {
                spine
                    .schedule(spec(
                        u16::try_from(i % 6).expect("class fits u16"),
                        if i.is_multiple_of(2) {
                            Field::Near
                        } else {
                            Field::Far
                        },
                        100 + (i % 7) * 10,
                        9_100 + i,
                    ))
                    .expect("fixture scheduling is valid");
            }
        }
        other => panic!("unknown CA-08 fixture shape {other}"),
    }
    spine.run_ticks(2);
    (spine, deps)
}

/// The from-scratch recomputation of the class index from
/// canonical state — the test-local mirror of
/// `materialize_class_index` (the `rebuilt_witness_index`
/// precedent): the maintained index must equal it at every
/// compared boundary, on the indexed-driven lineage AND on the
/// generic-driven lineage with the index live.
fn rebuilt_class_index(spine: &Spine<SaveableNoopWorld>) -> ClassIndex {
    let mut index: ClassIndex = BTreeMap::new();
    for Reverse(pending) in spine.near_queue.iter() {
        class_track_queued(
            &mut index,
            pending.event.class,
            Field::Near,
            pending.due,
            pending.seq,
        );
    }
    for Reverse(pending) in spine.far_queue.iter() {
        class_track_queued(
            &mut index,
            pending.event.class,
            Field::Far,
            pending.due,
            pending.seq,
        );
    }
    for (seq, event) in &spine.blocked {
        class_track_blocked(&mut index, event.class, *seq);
    }
    for (seq, pending) in &spine.held {
        class_track_held(&mut index, pending.event.class, *seq);
    }
    index
}

/// The full observable comparison across the three twins: the
/// canonical save bytes (which cover clock, frontier, every Stats
/// counter, both lanes, the blocked and held sets, the ledger,
/// and the world), the lane/held/engine fingerprint domains, the
/// never-fingerprinted observational counters (suspension and
/// housekeeping — the CA-03 semantics must move identically),
/// and the coarse counts.
fn assert_class_twin_step(
    generic: &Spine<SaveableNoopWorld>,
    generic_live: &Spine<SaveableNoopWorld>,
    indexed: &Spine<SaveableNoopWorld>,
    shape: usize,
    boundary: &str,
) {
    // T09 stage 2: the twins' lane representations at every
    // boundary — the plain twin never adopts (no class-keyed
    // call), both live lineages Keyed with bijection-consistent
    // positions (the lazy gate's lane form, §4.3).
    assert_lane_representations(generic, false, &format!("shape {shape} {boundary} plain"));
    assert_lane_representations(
        generic_live,
        true,
        &format!("shape {shape} {boundary} live-index"),
    );
    assert_lane_representations(indexed, true, &format!("shape {shape} {boundary} indexed"));
    let bytes = generic.save_bytes();
    assert_eq!(
        generic_live.save_bytes(),
        bytes,
        "shape {shape} {boundary}: the generic path with a live index is byte-identical"
    );
    assert_eq!(
        indexed.save_bytes(),
        bytes,
        "shape {shape} {boundary}: the indexed path is byte-identical"
    );
    for (label, spine) in [("generic-live", generic_live), ("indexed", indexed)] {
        assert_eq!(
            spine.lane_fingerprint(),
            generic.lane_fingerprint(),
            "shape {shape} {boundary}: {label} lane fingerprint"
        );
        assert_eq!(
            spine.held_fingerprint(),
            generic.held_fingerprint(),
            "shape {shape} {boundary}: {label} held fingerprint"
        );
        assert_eq!(
            spine.engine_fingerprint(),
            generic.engine_fingerprint(),
            "shape {shape} {boundary}: {label} engine fingerprint"
        );
        assert_eq!(
            spine.suspension_stats(),
            generic.suspension_stats(),
            "shape {shape} {boundary}: {label} suspension stats"
        );
        assert_eq!(
            spine.housekeeping_stats(),
            generic.housekeeping_stats(),
            "shape {shape} {boundary}: {label} housekeeping stats"
        );
        assert_eq!(
            (
                spine.pending_count(),
                spine.blocked_count(),
                spine.held_count(),
                spine.clock()
            ),
            (
                generic.pending_count(),
                generic.blocked_count(),
                generic.held_count(),
                generic.clock()
            ),
            "shape {shape} {boundary}: {label} coarse counts"
        );
    }
}

/// THE EQUIVALENCE PROOF (the lane's first mandatory test): one
/// logical transition sequence — suspend, save/restore boundary,
/// resume, reclassify, re-suspend, execution ticks — applied to
/// three byte-identical twins of every fixture shape: the
/// generic predicate APIs (index never materialized), the SAME
/// generic APIs with the index live (the coexistence proof — the
/// general path's own maintenance sites keep it exact), and the
/// indexed APIs. Every observable — canonical save bytes, all
/// three fingerprint domains, suspension AND housekeeping
/// counters, counts — is identical at every boundary; the
/// generic predicate's visitation is canonical and identical
/// whether or not the index is live; and both live lineages'
/// maintained indexes equal the from-scratch rebuild (the
/// rebuild-equals-maintained invariant).
#[test]
fn class_indexed_transitions_match_the_predicate_forms_bit_for_bit() {
    for shape in 0..5usize {
        let (mut generic, _) = build_class_shape(shape);
        let (mut generic_live, _) = build_class_shape(shape);
        let (mut indexed, _) = build_class_shape(shape);
        assert!(
            generic.class_index.is_none(),
            "shape {shape}: the plain twin never materializes"
        );
        // Materialize the second generic twin WITHOUT moving
        // anything (an absent class: build + early exit).
        generic_live.suspend_class(ABSENT_CLASS);
        assert!(generic_live.class_index.is_some());

        // Phase 1 — suspend, with the visitation recorded on both
        // generic twins.
        let mut visits: Vec<ClassVisit> = Vec::new();
        let mut visits_live: Vec<ClassVisit> = Vec::new();
        let g_count = generic.suspend_matching(|view| {
            visits.push((
                visit_phase(view),
                view.due.as_u64(),
                view.id.seq,
                view.class.0,
            ));
            view.class == TARGET_CLASS
        });
        let g2_count = generic_live.suspend_matching(|view| {
            visits_live.push((
                visit_phase(view),
                view.due.as_u64(),
                view.id.seq,
                view.class.0,
            ));
            view.class == TARGET_CLASS
        });
        let i_count = indexed.suspend_class(TARGET_CLASS);
        assert_eq!(
            g2_count, g_count,
            "shape {shape}: the live-index generic twin moves the same count"
        );
        assert_eq!(
            i_count, g_count,
            "shape {shape}: the indexed suspend returns the predicate form's count"
        );
        assert_eq!(
            visits, visits_live,
            "shape {shape}: the index's liveness never perturbs the generic visitation"
        );
        assert_canonical_class_visitation(&visits, &format!("shape {shape} suspend"));
        assert_class_twin_step(&generic, &generic_live, &indexed, shape, "after suspend");
        assert_eq!(
            generic_live.class_index,
            Some(rebuilt_class_index(&generic_live)),
            "shape {shape}: the generic path's maintenance keeps the index exact"
        );
        assert_eq!(
            indexed.class_index,
            Some(rebuilt_class_index(&indexed)),
            "shape {shape}: the indexed path's maintenance keeps the index exact"
        );

        // Phase 2 — the save/restore boundary: identical bytes
        // across the wire, the restored indexed twin starting
        // unmaterialized (wire-invisibility), then the same
        // resume + reclassify on all three.
        let bytes = generic.save_bytes();
        let mut generic_r = Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
        let mut generic_live_r =
            Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
        let mut indexed_r = Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("restore");
        assert_eq!(generic_r.save_bytes(), bytes);
        assert_eq!(indexed_r.save_bytes(), bytes);
        assert!(
            indexed_r.class_index.is_none(),
            "shape {shape}: the index never reaches the wire"
        );
        // Re-materialize the live-generic twin through the same
        // absent-class call, so its post-restore generic driving
        // again exercises the maintenance sites.
        generic_live_r.suspend_class(ABSENT_CLASS);

        let mut resume_visits: Vec<ClassVisit> = Vec::new();
        let g_resume = generic_r.resume_matching(|view| {
            resume_visits.push((
                visit_phase(view),
                view.due.as_u64(),
                view.id.seq,
                view.class.0,
            ));
            view.class == TARGET_CLASS
        });
        let g2_resume = generic_live_r.resume_matching(|view| view.class == TARGET_CLASS);
        let i_resume = indexed_r.resume_class(TARGET_CLASS);
        assert_eq!(g2_resume, g_resume);
        assert_eq!(i_resume, g_resume, "shape {shape}: indexed resume count");
        assert_canonical_class_visitation(&resume_visits, &format!("shape {shape} resume"));
        assert_class_twin_step(
            &generic_r,
            &generic_live_r,
            &indexed_r,
            shape,
            "after restore+resume",
        );

        let g_reclass =
            generic_r.reclassify_matching(|view| view.class == TARGET_CLASS, Field::Near);
        let g2_reclass =
            generic_live_r.reclassify_matching(|view| view.class == TARGET_CLASS, Field::Near);
        let i_reclass = indexed_r.reclassify_class(TARGET_CLASS, Field::Near);
        assert_eq!(
            g2_reclass, g_reclass,
            "shape {shape}: the live-index reclassify count"
        );
        assert_eq!(
            g_reclass, i_reclass,
            "shape {shape}: indexed reclassify count"
        );
        assert_class_twin_step(
            &generic_r,
            &generic_live_r,
            &indexed_r,
            shape,
            "after reclassify",
        );
        assert_eq!(
            generic_live_r.class_index,
            Some(rebuilt_class_index(&generic_live_r)),
            "shape {shape}: reclassify maintenance exact (generic lineage)"
        );
        assert_eq!(
            indexed_r.class_index,
            Some(rebuilt_class_index(&indexed_r)),
            "shape {shape}: reclassify maintenance exact (indexed lineage)"
        );

        // Phase 3 — the full cycle closed (re-suspend) and two
        // execution ticks: the schedule/pop/park/release hooks
        // run while the indexes are live on both lineages.
        let g_again = generic_r.suspend_matching(|view| view.class == TARGET_CLASS);
        let g2_again = generic_live_r.suspend_matching(|view| view.class == TARGET_CLASS);
        let i_again = indexed_r.suspend_class(TARGET_CLASS);
        assert_eq!(
            g2_again, g_again,
            "shape {shape}: the live-index re-suspend count"
        );
        assert_eq!(
            i_again, g_again,
            "shape {shape}: the cycle re-suspend count"
        );
        generic_r.run_ticks(2);
        generic_live_r.run_ticks(2);
        indexed_r.run_ticks(2);
        assert_class_twin_step(
            &generic_r,
            &generic_live_r,
            &indexed_r,
            shape,
            "after ticks",
        );
        assert_eq!(
            generic_live_r.class_index,
            Some(rebuilt_class_index(&generic_live_r)),
            "shape {shape}: tick-path maintenance exact (generic lineage)"
        );
        assert_eq!(
            indexed_r.class_index,
            Some(rebuilt_class_index(&indexed_r)),
            "shape {shape}: tick-path maintenance exact (indexed lineage)"
        );
    }

    // The reclassify maintenance under the OTHER direction (the
    // loop above drives Near only): fresh twins of the balanced
    // shape, both with the index live, the far lane as the
    // target on both forms — identical count, identical state,
    // both lineages' indexes exact.
    let (mut far_generic, _) = build_class_shape(0);
    let (mut far_indexed, _) = build_class_shape(0);
    far_generic.suspend_class(ABSENT_CLASS);
    far_indexed.suspend_class(ABSENT_CLASS);
    far_generic.suspend_matching(|view| view.class == TARGET_CLASS);
    far_indexed.suspend_class(TARGET_CLASS);
    far_generic.resume_matching(|view| view.class == TARGET_CLASS);
    far_indexed.resume_class(TARGET_CLASS);
    let g_far = far_generic.reclassify_matching(|view| view.class == TARGET_CLASS, Field::Far);
    let i_far = far_indexed.reclassify_class(TARGET_CLASS, Field::Far);
    assert_eq!(i_far, g_far, "the far-direction reclassify count matches");
    assert_eq!(
        far_indexed.save_bytes(),
        far_generic.save_bytes(),
        "the far-direction reclassify state matches"
    );
    assert_eq!(
        far_generic.class_index,
        Some(rebuilt_class_index(&far_generic)),
        "the generic far-direction maintenance keeps the index exact"
    );
    assert_eq!(
        far_indexed.class_index,
        Some(rebuilt_class_index(&far_indexed)),
        "the indexed far-direction maintenance keeps the index exact"
    );
}

/// THE WIRE-INVISIBILITY PROOF (the derived-class discipline):
/// the index never reaches the save (a restored spine starts
/// `None`), the first class-keyed call rebuilds the IDENTICAL
/// index the live spine maintained (rebuild-equals-maintained),
/// the from-scratch recomputation agrees with both, and the
/// indexed and scan read forms emit the identical views.
#[test]
fn the_class_index_is_wire_invisible_and_rebuilds_identically() {
    let (mut live, _) = build_class_shape(0);
    live.suspend_class(TARGET_CLASS);
    live.run_ticks(1);
    live.resume_class(TARGET_CLASS);
    live.suspend_class(TARGET_CLASS);
    let maintained = live.class_index.clone().expect("the index is live");
    assert_eq!(maintained, rebuilt_class_index(&live));
    assert_lane_representations(&live, true, "the live indexed spine");

    let bytes = live.save_bytes();
    let mut restored: Spine<SaveableNoopWorld> =
        Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("the fixture spine restores");
    assert!(
        restored.class_index.is_none(),
        "the class index never reaches the wire"
    );
    // T09 stage 2: the lane representation never reaches the wire
    // either — the restored spine resumes Plain (§4.3) and
    // re-adopts Keyed at its first class-keyed call below,
    // rebuilding the positions map from the pushed-in canonical
    // order.
    assert_lane_representations(&restored, false, "the restored spine");
    assert_eq!(restored.save_bytes(), bytes);
    // The read form falls back to the scan before materialization
    // — identical output, so the comparison is meaningful.
    let live_held: Vec<(u64, u16)> = live
        .held_class_view(TARGET_CLASS)
        .iter()
        .map(|view| (view.id.seq, view.class.0))
        .collect();
    let restored_held: Vec<(u64, u16)> = restored
        .held_class_view(TARGET_CLASS)
        .iter()
        .map(|view| (view.id.seq, view.class.0))
        .collect();
    assert_eq!(restored_held, live_held, "the scan fallback is identical");
    // The first class-keyed mutating call rebuilds the exact map.
    restored.suspend_class(ABSENT_CLASS);
    assert_eq!(
        restored.class_index,
        Some(maintained),
        "rebuild-equals-maintained across the wire"
    );
    // And the same call re-adopted the keyed lanes, the positions
    // bijection consistent (the map resolves every live member to
    // its own slot — the honest form of rebuild-equals-maintained
    // for positions: literal slot EQUALITY is impossible by
    // design, layout being rebuild-invisible).
    assert_lane_representations(&restored, true, "the re-adopted restored spine");
}

/// Median-of-`reps` nanoseconds for `f` (the robust statistic
/// under the parallel test battery's noise — the witness-index
/// lane's helper shape).
fn class_median_ns(reps: usize, mut f: impl FnMut()) -> u64 {
    let mut samples = Vec::with_capacity(reps);
    for _ in 0..reps {
        let started = std::time::Instant::now();
        f();
        samples.push(started.elapsed().as_nanos() as u64);
    }
    samples.sort_unstable();
    samples[reps / 2]
}

/// The scaling fixture: the target owns EXACTLY `own` obligations
/// (40 at every size — the fixed affected work), the unrelated
/// population grows with `total` — foreign classes queued in both
/// lanes AND foreign entries seeded directly into the held set
/// (the scan form's cost is the WHOLE held map, so the unrelated
/// held population must grow too). The target is suspended, so
/// its members are the held set the queries walk.
fn build_class_scaling_fixture(total: usize, own: usize) -> Spine<SaveableNoopWorld> {
    let mut spine = Spine::new(SaveableNoopWorld, 100_000);
    let held_foreign = (total / 2).saturating_sub(own);
    let queued_foreign = total - own - held_foreign;
    for i in 0..own {
        spine
            .schedule(spec(
                7,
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
    for i in 0..queued_foreign {
        spine
            .schedule(spec(
                u16::try_from(i % 6).expect("class fits u16"),
                if i.is_multiple_of(2) {
                    Field::Near
                } else {
                    Field::Far
                },
                500 + u64::try_from(i % 97).expect("due fits u64") * 3,
                100_000 + i as u64,
            ))
            .expect("fixture scheduling is valid");
    }
    for i in 0..held_foreign {
        spine
            .schedule_held(spec(
                u16::try_from(i % 6).expect("class fits u16"),
                if i.is_multiple_of(2) {
                    Field::Near
                } else {
                    Field::Far
                },
                900 + u64::try_from(i % 89).expect("due fits u64") * 3,
                200_000 + i as u64,
            ))
            .expect("held scheduling is valid");
    }
    spine.suspend_class(TARGET_CLASS);
    spine
}

/// THE SCALING EVIDENCE (the lane's second mandatory test, the
/// post-stage-2 form, made DETERMINISTIC): the affected work
/// fixed (the target owns 40 obligations at every size) while
/// the unrelated population grows 100×. The held-side indexed
/// queries — `held_class_view` and `resume_class` — are FLAT in
/// the unrelated population (the member set resolves through the
/// held map's keyed lookup; the scan forms walk the whole map).
/// The queue-side indexed suspend's EMPTY-membership arm — the
/// dormant-region common case — is flat through the early exit
/// while the generic empty-predicate suspend still sorts both
/// lanes. The queue-side WITH-MEMBERS arm — the stage-1 honest
/// residual (O(lane): the `BinaryHeap` admitted no keyed
/// removal) — is FLAT post-stage-2: the keyed lane's named
/// extraction touches only its own members (the §6 headline).
/// THE ASSERTIONS are the T09 probe's DETERMINISTIC walk counts
/// (the census discipline — exact integers at every size, never
/// timings): the scan forms visit EXACTLY the fixture's whole
/// population half, the indexed forms EXACTLY the target's forty
/// (or nothing, through the early exit) — flatness is an
/// EQUALITY and growth is the fixture's exact 100× arithmetic.
/// The wall-clock numbers stay pod-observational ONLY (printed,
/// never gated — the sim04 census's house rule); the ratio
/// thresholds the timing bounds carried were a shared-runner
/// noise flake (a macOS CI leg failed on an inflated 1k
/// baseline) and are gone with them.
#[test]
fn class_indexed_queries_are_flat_in_unrelated_population() {
    let sizes = [1_000usize, 10_000, 100_000];
    const OWN: usize = 40;
    // The deterministic walk-count series (the T09 probe — the
    // pinned quantities).
    let mut held_scan_walks = [0u64; 3];
    let mut held_indexed_walks = [0u64; 3];
    let mut resume_scan_walks = [0u64; 3];
    let mut resume_indexed_walks = [0u64; 3];
    let mut suspend_scan_walks = [0u64; 3];
    let mut suspend_indexed_walks = [0u64; 3];
    let mut empty_scan_walks = [0u64; 3];
    let mut empty_indexed_walks = [0u64; 3];
    // The pod-observational timing series (printed, never gated).
    let mut held_scan = [0u64; 3];
    let mut held_indexed = [0u64; 3];
    let mut resume_scan = [0u64; 3];
    let mut resume_indexed = [0u64; 3];
    let mut suspend_scan = [0u64; 3];
    let mut suspend_indexed = [0u64; 3];
    let mut empty_scan = [0u64; 3];
    let mut empty_indexed = [0u64; 3];
    for (i, &total) in sizes.iter().enumerate() {
        let held_total = total / 2;
        let queued_total = total / 2;
        let mut scan_spine = build_class_scaling_fixture(total, OWN);
        let mut indexed_spine = build_class_scaling_fixture(total, OWN);
        // The probe reads are only meaningful on the indexed
        // branch — the fixture's closing class-keyed call must
        // have materialized the index (the lazy gate).
        assert!(
            indexed_spine.class_index.is_some(),
            "size {total}: the fixture's closing class-keyed call materialized the index"
        );

        // The held arms: one counted call each (the count is
        // pinned against the fixture's arithmetic right here),
        // the timing beside them.
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        let held_all = scan_spine.held_view();
        held_scan_walks[i] = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        assert_eq!(
            held_all.len(),
            held_total,
            "size {total}: the scan view materializes every held entry"
        );
        assert_eq!(
            held_all
                .iter()
                .filter(|view| view.class == TARGET_CLASS)
                .count(),
            OWN,
            "size {total}: the target's forty are among them"
        );
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        let held_own = indexed_spine.held_class_view(TARGET_CLASS);
        held_indexed_walks[i] = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        assert_eq!(
            held_own.len(),
            OWN,
            "size {total}: the indexed view answers the whole membership"
        );
        held_scan[i] = class_median_ns(9, || {
            let _ = scan_spine.held_view();
        });
        held_indexed[i] = class_median_ns(60, || {
            let _ = indexed_spine.held_class_view(TARGET_CLASS);
        });

        // The transitions are state-mutating: the cycle
        // held→queued→held repeats, each leg timed, so every
        // repetition measures the identical state and BOTH timed
        // legs move real members (the fixture enters held; the
        // resume leg queues the target's forty; the suspend leg
        // partitions them back out of the lanes). Every leg is
        // ALSO counted on EVERY repetition — each count is
        // pinned against the fixture's arithmetic, so the
        // determinism across repetitions is proven, never
        // assumed.
        let mut resume_samples = Vec::new();
        let mut resume_indexed_samples = Vec::new();
        let mut suspend_samples = Vec::new();
        let mut suspend_indexed_samples = Vec::new();
        for _ in 0..9 {
            T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
            let started = std::time::Instant::now();
            scan_spine.resume_matching(|view| view.class == TARGET_CLASS);
            resume_samples.push(started.elapsed().as_nanos() as u64);
            let walked = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
            assert_eq!(
                walked, held_total as u64,
                "size {total}: the scan resume visits every held entry (identical every \
                 repetition)"
            );
            resume_scan_walks[i] = walked;

            T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
            let started = std::time::Instant::now();
            indexed_spine.resume_class(TARGET_CLASS);
            resume_indexed_samples.push(started.elapsed().as_nanos() as u64);
            let walked = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
            assert_eq!(
                walked, OWN as u64,
                "size {total}: the indexed resume touches exactly the membership \
                 (identical every repetition)"
            );
            resume_indexed_walks[i] = walked;

            T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
            let started = std::time::Instant::now();
            scan_spine.suspend_matching(|view| view.class == TARGET_CLASS);
            suspend_samples.push(started.elapsed().as_nanos() as u64);
            let walked = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
            assert_eq!(
                walked,
                (queued_total + OWN) as u64,
                "size {total}: the scan suspend visits every queued entry — the fixture's \
                 half plus the cycle's forty (identical every repetition)"
            );
            suspend_scan_walks[i] = walked;

            T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
            let started = std::time::Instant::now();
            indexed_spine.suspend_class(TARGET_CLASS);
            suspend_indexed_samples.push(started.elapsed().as_nanos() as u64);
            let walked = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
            assert_eq!(
                walked, OWN as u64,
                "size {total}: the with-members indexed suspend touches exactly its own \
                 members (identical every repetition)"
            );
            suspend_indexed_walks[i] = walked;
        }
        let median = |samples: &mut Vec<u64>| {
            samples.sort_unstable();
            samples[samples.len() / 2]
        };
        resume_scan[i] = median(&mut resume_samples);
        resume_indexed[i] = median(&mut resume_indexed_samples);
        suspend_scan[i] = median(&mut suspend_samples);
        suspend_indexed[i] = median(&mut suspend_indexed_samples);

        // The empty-class arms: state-neutral on both forms (the
        // generic still drains, sorts, and re-heaps both lanes)
        // — one counted call each, the timing beside them.
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        scan_spine.suspend_matching(|view| view.class == ABSENT_CLASS);
        empty_scan_walks[i] = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        indexed_spine.suspend_class(ABSENT_CLASS);
        empty_indexed_walks[i] = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        empty_scan[i] = class_median_ns(9, || {
            scan_spine.suspend_matching(|view| view.class == ABSENT_CLASS);
        });
        empty_indexed[i] = class_median_ns(60, || {
            indexed_spine.suspend_class(ABSENT_CLASS);
        });

        println!(
            "ca08 scaling (population {total:6}, target owns {OWN}): held_view scan \
             {h_scan:9} ns (walks {h_sw:6}) vs indexed {h_idx:8} ns (walks {h_iw:2}); \
             resume scan {r_scan:9} ns (walks {r_sw:6}) vs indexed {r_idx:8} ns (walks \
             {r_iw:2}); empty-class suspend scan {e_scan:9} ns (walks {e_sw:6}) vs \
             indexed {e_idx:7} ns (walks {e_iw:2}); with-members suspend scan \
             {s_scan:9} ns (walks {s_sw:6}) vs indexed {s_idx:8} ns (walks {s_iw:2}) \
             (pod-observational timings; the walk counts are the deterministic pins)",
            h_scan = held_scan[i],
            h_idx = held_indexed[i],
            h_sw = held_scan_walks[i],
            h_iw = held_indexed_walks[i],
            r_scan = resume_scan[i],
            r_idx = resume_indexed[i],
            r_sw = resume_scan_walks[i],
            r_iw = resume_indexed_walks[i],
            e_scan = empty_scan[i],
            e_idx = empty_indexed[i],
            e_sw = empty_scan_walks[i],
            e_iw = empty_indexed_walks[i],
            s_scan = suspend_scan[i],
            s_idx = suspend_indexed[i],
            s_sw = suspend_scan_walks[i],
            s_iw = suspend_indexed_walks[i],
        );
    }

    // THE DETERMINISTIC CENSUS, restated over the recorded series
    // (the T09 probe discipline — exact integers, never timings):
    // every walk count is the fixture's own arithmetic. The scan
    // forms visit EXACTLY the whole population half — held side
    // and queued side alike — and the indexed forms EXACTLY the
    // target's forty, or NOTHING through the empty-membership
    // early exit. Flatness is an equality at every size; the
    // growth is the exact 100× population arithmetic (no ratio
    // thresholds, no runner noise — the timing-bound flake class
    // is structurally gone).
    for (i, &total) in sizes.iter().enumerate() {
        let half = total as u64 / 2;
        let own = OWN as u64;
        assert_eq!(
            held_scan_walks[i], half,
            "size {total}: the scan held view walks the whole held map"
        );
        assert_eq!(
            resume_scan_walks[i], half,
            "size {total}: the scan resume visits every held entry"
        );
        assert_eq!(
            suspend_scan_walks[i],
            half + own,
            "size {total}: the scan suspend visits every queued entry (the fixture's \
             half plus the cycle's forty)"
        );
        assert_eq!(
            empty_scan_walks[i], half,
            "size {total}: the empty-class scan still walks every queued entry"
        );
        assert_eq!(
            held_indexed_walks[i], own,
            "size {total}: the indexed held view touches exactly the membership"
        );
        assert_eq!(
            resume_indexed_walks[i], own,
            "size {total}: the indexed resume touches exactly the membership"
        );
        assert_eq!(
            suspend_indexed_walks[i], own,
            "size {total}: the with-members indexed suspend touches exactly its own \
             members (the T09 stage-2 headline)"
        );
        assert_eq!(
            empty_indexed_walks[i], 0,
            "size {total}: the empty-membership indexed arm touches nothing (the early \
             exit)"
        );
    }
    // The growth/flatness story as exact arithmetic across the
    // 100× population range: the held-side scan walks grow
    // EXACTLY 100× (both are the population half), the indexed
    // walks are the SAME integer at every size.
    assert_eq!(
        held_scan_walks[2],
        100 * held_scan_walks[0].max(1),
        "the scan walk grows exactly with the population"
    );
    assert_eq!(
        resume_scan_walks[2],
        100 * resume_scan_walks[0].max(1),
        "the scan resume's walk grows exactly with the population"
    );
    assert_eq!(
        held_indexed_walks[0], held_indexed_walks[2],
        "the indexed walk is the same integer at 1k and 100k (exactly flat)"
    );
    // CA-08's never-regress pin, in the deterministic form: the
    // keyed extraction's walk stays strictly inside the predicate
    // form's at the largest population.
    assert!(
        suspend_indexed_walks[2] < suspend_scan_walks[2],
        "the indexed with-members suspend never regresses against the predicate form \
         ({} vs {} walks at 100k)",
        suspend_indexed_walks[2],
        suspend_scan_walks[2]
    );
}

/// The pre-CORE-03 watermark construction, VERBATIM (the na8 W1
/// discipline: the reference side stays the legacy construction
/// the production form replaces, so a swap can never change an
/// answer without this oracle going red). The blocked arm is the
/// full-map scan; the held arm already reads `held_index` (the
/// base form's own state).
fn scan_min_pending_due<W: World>(spine: &Spine<W>) -> Option<Tick> {
    let mut min = spine
        .near_queue
        .peek()
        .map(|item| item.0.due)
        .into_iter()
        .chain(spine.far_queue.peek().map(|item| item.0.due))
        .min();
    for event in spine.blocked.values() {
        let due = event.schedule.due();
        min = Some(min.map_or(due, |m| m.min(due)));
    }
    if let Some((due, _)) = spine.held_index.first() {
        min = Some(min.map_or(*due, |m| m.min(*due)));
    }
    min
}

/// The base `processed_through` composition over the scan
/// reference — the verbatim shape of the watermark's public
/// consumer (the graphical overlay's per-frame query).
fn scan_processed_through<W: World>(spine: &Spine<W>) -> Option<Tick> {
    let max_exec = spine.max_executed_due()?;
    match scan_min_pending_due(spine) {
        Some(min_pending) => {
            let due = min_pending.as_u64();
            if due == 0 {
                None
            } else {
                Some(Tick(max_exec.as_u64().min(due - 1)))
            }
        }
        None => Some(max_exec),
    }
}

/// CORE-03's identity pin: the watermark's blocked arm answers
/// EXACTLY as the scan construction did, across interleaved
/// park/release/requeue/suspend/resume/reclassify shapes and a
/// save/restore boundary — `min_pending_due` and every surface
/// that consumes it (`processed_through`) compared at every
/// boundary. Equal dues are deliberately in the fixture (the
/// tie-break case: the scan folds a VALUE minimum over the map's
/// dues; the `(due, seq)` index order attains the same minimum
/// value — which member attains it was never observable).
#[test]
fn watermark_blocked_arm_matches_the_scan_form_across_interleavings() {
    let check = |spine: &Spine<SaveableNoopWorld>, step: &str| {
        assert_eq!(
            spine.min_pending_due(),
            scan_min_pending_due(spine),
            "min_pending_due at {step}: the blocked arm's answer is the scan's"
        );
        assert_eq!(
            spine.processed_through(),
            scan_processed_through(spine),
            "processed_through at {step}: the watermark's public consumer is the scan's"
        );
    };
    let mut spine = Spine::new(SaveableNoopWorld, 10_000);
    // The park-heavy shape (the run_class_workload anchor): the
    // parker's due sits far past every dependent's, so each
    // dependent PARKS at its own due tick.
    let parker = spine
        .schedule(spec(0, Field::Far, 400, 7))
        .expect("anchor scheduling is valid");
    for i in 0..30u64 {
        // Dues cycling 5..=24 — with exact TIES inside (every
        // twentieth reuses a due) and both lanes mixed.
        let due = 5 + (i % 20);
        let field = if i.is_multiple_of(3) {
            Field::Far
        } else {
            Field::Near
        };
        let dependent = EventSpec::new(
            EventClass::new(1),
            Schedule::AtLogicalTime { due: Tick(due) },
            100 + i,
        )
        .in_field(field)
        .with_dependencies(vec![parker]);
        spine
            .schedule(dependent)
            .expect("dependent scheduling is valid");
    }
    spine.run_ticks(24);
    assert_eq!(spine.blocked_count(), 30, "every dependent parked");
    check(&spine, "the park storm");

    // Suspend a third of the blocked set (the extract_if arm).
    assert_eq!(spine.suspend_matching(|view| view.payload % 3 == 0), 10);
    check(&spine, "blocked suspension");

    // Resume part of the held set: the parker is still unexecuted,
    // so every resumed member RE-PARKS (the requeue leg through
    // the blocked map's re-entry).
    assert_eq!(spine.resume_matching(|view| view.payload % 9 == 0), 3);
    check(&spine, "resume re-park");

    // The staged exact-ID suspension on blocked members.
    let staged: Vec<EventId> = spine
        .collect_matching(|_| true)
        .iter()
        .filter(|view| spine.blocked.contains_key(&view.id.seq))
        .take(4)
        .map(|view| view.id)
        .collect();
    assert_eq!(
        spine
            .suspend_ids_staged(&staged)
            .expect("the staged plan validates"),
        4
    );
    check(&spine, "the staged suspension");

    // Reclassify across lanes: blocked members flip their lane
    // field only (the index key (due, seq) is untouched by
    // construction — the field doc's stability argument).
    assert!(
        spine.reclassify_matching(|view| view.class == EventClass::new(1), Field::Far) > 0,
        "some blocked member changes lanes"
    );
    check(&spine, "reclassify");

    // Drive past the parker's due: it executes, every remaining
    // waiter RELEASES through the unblock path and runs — the
    // blocked map empties through the release site.
    spine.run_ticks(376);
    assert_eq!(
        spine.blocked_count(),
        0,
        "the parker's execution released everyone"
    );
    check(&spine, "the release");

    // A save/restore boundary with a NON-EMPTY blocked map: the
    // restored spine rebuilds its derived index from the
    // canonical map, so the answers must survive the wire.
    let parker2 = spine
        .schedule(spec(0, Field::Far, 10_000, 0))
        .expect("the second anchor schedules");
    for i in 0..12u64 {
        let dependent = EventSpec::new(
            EventClass::new(2),
            Schedule::AtLogicalTime {
                due: Tick(300 + i * 7),
            },
            i,
        )
        .in_field(Field::Near)
        .with_dependencies(vec![parker2]);
        spine
            .schedule(dependent)
            .expect("the second storm schedules");
    }
    spine.run_ticks(12);
    assert_eq!(spine.blocked_count(), 12);
    check(&spine, "the second storm");
    let bytes = spine.save_bytes();
    let restored = Spine::restore(&bytes, Diagnostics::new(Level::Off)).expect("the save restores");
    check(&restored, "the restored spine");
    assert_eq!(
        restored.min_pending_due(),
        spine.min_pending_due(),
        "the watermark survives the save/restore boundary"
    );
    assert_eq!(
        restored.engine_fingerprint(),
        spine.engine_fingerprint(),
        "the restored spine fingerprints identically"
    );
}

/// CORE-03's cost witness: the watermark query never walks the
/// blocked map. The park-heavy fixture (one never-executing
/// anchor set, N dependents with interleaved dues and ties, both
/// lanes), then the T09 entries-touched counter around the
/// queries — the indexed arm must touch ZERO blocked entries at
/// every size. The recorded baseline at the pre-fix tree (the
/// witness commit, the scan arm instrumented): 64,000 touches at
/// N = 1,000 (64 queries × N entries — N per call, the map's
/// size), 102,929 ns median per query at 1k; the indexed tip
/// measures 0 touches and a flat ~170 ns at 1k and 10k alike.
/// The wall-clock row prints beside it (pod-observational, never
/// gated — the suspension battery's dormant-cost discipline).
#[test]
fn watermark_queries_never_walk_the_blocked_map() {
    for &n in &[1_000usize, 10_000] {
        let mut spine = Spine::new(NoopWorld, 100_000);
        // The parking-storm shape: the dependents spread across
        // EIGHT never-executing anchors (round-robin), so the
        // declared fan-in stays at n/8 — inside the T08 default
        // cap (4096) at every size, the storms battery's own
        // discipline.
        let anchors: Vec<EventId> = (0..8)
            .map(|a| {
                spine
                    .schedule(spec(0, Field::Far, 100_000, a))
                    .expect("anchor scheduling is valid")
            })
            .collect();
        for i in 0..n as u64 {
            let due = 5 + (i % 20);
            let field = if i.is_multiple_of(3) {
                Field::Far
            } else {
                Field::Near
            };
            let dependent = EventSpec::new(
                EventClass::new(1),
                Schedule::AtLogicalTime { due: Tick(due) },
                i,
            )
            .in_field(field)
            .with_dependencies(vec![anchors[(i % 8) as usize]]);
            spine
                .schedule(dependent)
                .expect("dependent scheduling is valid");
        }
        spine.run_ticks(24);
        assert_eq!(spine.blocked_count(), n, "the whole fixture parked");
        assert_eq!(
            spine.min_pending_due(),
            Some(Tick(5)),
            "size {n}: the minimum due is the fixture's smallest"
        );
        // The pod-observational wall-clock row (never gated),
        // printed before the counted assert so a red run still
        // carries the timing evidence.
        let per_query = class_median_ns(64, || {
            let _ = spine.min_pending_due();
        });
        // The counted probe: 64 queries must touch NOTHING in the
        // blocked map and must consult the index exactly once
        // each — the two-sided witness (an instrumented scan
        // shows entry touches; a reverted uninstrumented scan
        // stops consulting the index).
        T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(0));
        WATERMARK_BLOCKED_INDEX_CONSULTS.with(|counter| counter.set(0));
        for _ in 0..64 {
            let _ = spine.min_pending_due();
        }
        let touched = T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.get());
        let consults = WATERMARK_BLOCKED_INDEX_CONSULTS.with(|counter| counter.get());
        println!(
            "watermark query at {n} parked: {per_query} ns median per query \
             (64 queries, {touched} blocked entries touched, {consults} index consults)"
        );
        assert_eq!(
            touched, 0,
            "size {n}: the watermark query touches no blocked entry (the index arm)"
        );
        assert_eq!(
            consults, 64,
            "size {n}: every query consults the blocked (due, seq) index exactly once \
             (the mechanism witness — a scan arm consults it zero times)"
        );
    }
}

/// THE UPDATE COST (the lane's third mandatory test): the index
/// maintenance overhead on the generic main path — a
/// schedule/execute/park workload with the index live vs never
/// materialized. The live form pays one O(log) set insert per
/// schedule, one removal per execution, one move per park — and,
/// post-stage-2, the keyed lanes' sift upkeep: one hash probe
/// plus two map writes per sift swap (measured BESIDE the CA-08
/// overhead, never replacing it — the design's §1.7 discipline).
/// THE ASSERTIONS are the T09 probe's DETERMINISTIC counters
/// (the census discipline — exact integers, never timings): the
/// membership-mutation count is the fixture's exact per-transition
/// arithmetic (one mutation per transition, the plain twin zero),
/// the keyed element moves are depth-bounded per lane operation,
/// and no bulk-rebuild pass ever runs; the per-op move rate's
/// sub-linearity is the cross-multiplied integer form. The lazy
/// gate is pinned beside it: a spine whose driver never makes a
/// class-keyed call stays unmaterialized AND PLAIN through the
/// whole workload — the property that keeps the
/// `spine_allocations` pins' scenario byte-identical.
fn run_class_workload(total: usize, materialize: bool) -> Spine<SaveableNoopWorld> {
    let mut spine = Spine::new(SaveableNoopWorld, 10_000);
    if materialize {
        spine.suspend_class(ABSENT_CLASS);
    }
    // The never-resolving anchor: every tenth entry parks on it.
    let anchor = spine
        .schedule(spec(0, Field::Far, 100_000, 0))
        .expect("anchor scheduling is valid");
    for i in 0..total {
        let spec = if i.is_multiple_of(10) {
            EventSpec::new(
                EventClass::new(u16::try_from(i % 8).expect("class fits u16")),
                Schedule::AtLogicalTime {
                    due: Tick(1 + u64::try_from(i % 50).expect("due fits u64")),
                },
                i as u64,
            )
            .in_field(if i.is_multiple_of(3) {
                Field::Far
            } else {
                Field::Near
            })
            .with_dependencies(vec![anchor])
        } else {
            spec(
                u16::try_from(i % 8).expect("class fits u16"),
                if i.is_multiple_of(3) {
                    Field::Far
                } else {
                    Field::Near
                },
                1 + u64::try_from(i % 50).expect("due fits u64"),
                i as u64,
            )
        };
        spine.schedule(spec).expect("workload scheduling is valid");
    }
    spine.run_ticks(60);
    spine
}

#[test]
fn class_index_maintenance_overhead_is_bounded_and_the_index_stays_lazy() {
    // THE DETERMINISTIC UPDATE CENSUS (the T09 probe discipline —
    // exact integers, never timings): the index's per-transition
    // update work is EXACTLY one membership mutation per
    // transition — the fixture's own arithmetic: the anchor
    // tracks once and never resolves, every free entry tracks at
    // schedule and drops at execution (two each), every tenth
    // entry parks on the anchor (track at schedule + drop-queued
    // + track-blocked at the park, three each) — 2×total +
    // total/10 + 1 membership mutations, INDEPENDENT of tick
    // count, layout, and runner. The plain twin mutates NOTHING
    // (the lazy gate's counter form). The keyed upkeep beside it:
    // element moves bounded by the lane DEPTH per lane operation
    // (2×total + 1 lane ops — one push per schedule, one pop per
    // execution, one keyed removal per park) and ZERO
    // bulk-rebuild passes (the sift upkeep only).
    let mut first_moves = 0u64;
    let mut first_lane_ops = 1u64;
    let mut last_moves = 0u64;
    let mut last_lane_ops = 1u64;
    for &total in &[2_000usize, 20_000] {
        let tenth = total / 10;
        let events_expected = (2 * total + tenth + 1) as u64;
        let lane_ops = (2 * total + 1) as u64;
        let depth = u64::from(64 - (total as u64).leading_zeros().max(1));

        T09_CLASS_MAINTENANCE_EVENTS.with(|counter| counter.set(0));
        let _plain_probe = run_class_workload(total, false);
        assert_eq!(
            T09_CLASS_MAINTENANCE_EVENTS.with(|counter| counter.get()),
            0,
            "population {total}: the plain workload never mutates the index (the lazy \
             gate, counter form)"
        );

        T09_CLASS_MAINTENANCE_EVENTS.with(|counter| counter.set(0));
        T09_KEYED_ELEMENT_MOVES.with(|counter| counter.set(0));
        T09_KEYED_REBUILD_PASSES.with(|counter| counter.set(0));
        let _live_probe = run_class_workload(total, true);
        let events = T09_CLASS_MAINTENANCE_EVENTS.with(|counter| counter.get());
        let moves = T09_KEYED_ELEMENT_MOVES.with(|counter| counter.get());
        let passes = T09_KEYED_REBUILD_PASSES.with(|counter| counter.get());
        assert_eq!(
            events,
            events_expected,
            "population {total}: the maintained index mutates exactly once per \
             transition (the anchor once, {tenth} parked tenths three each, \
             {} free entries two each)",
            total - tenth
        );
        assert_eq!(
            passes, 0,
            "population {total}: the maintained path bulk-rebuilds no lane (the sift \
             upkeep only)"
        );
        assert!(
            moves <= lane_ops * (2 * depth + 2),
            "population {total}: the keyed upkeep's element moves are bounded by the \
             lane DEPTH ({moves} moves over {lane_ops} lane ops at depth <= {depth})"
        );
        if total == 2_000 {
            first_moves = moves;
            first_lane_ops = lane_ops;
        } else {
            last_moves = moves;
            last_lane_ops = lane_ops;
        }

        // The pod-observational timing row, printed BESIDE the
        // deterministic pins — never gated (the sim04 census's
        // house rule; the timing bound this test once carried was
        // the same shared-runner noise class the scaling test's
        // corrective removed).
        let plain = class_median_ns(5, || {
            let _ = run_class_workload(total, false);
        });
        let live = class_median_ns(5, || {
            let _ = run_class_workload(total, true);
        });
        println!(
            "ca08 update cost (population {total:6}): schedule+execute workload plain \
             {plain:11} ns vs index-live {live:11} ns ({:.2}×, pod-observational, test \
             profile; the deterministic pins: {events} membership mutations, {moves} \
             element moves over {lane_ops} lane ops, {passes} rebuild passes)",
            live as f64 / plain.max(1) as f64
        );
    }
    // The sub-linearity claim, deterministic: the per-lane-op
    // move rate grows with the lane DEPTH across the 10×
    // population range (11 → 15 bits), never with the population
    // — at most doubled per-op while the population grew 10×
    // (cross-multiplied integers, no floats).
    assert!(
        last_moves * first_lane_ops <= 2 * first_moves * last_lane_ops,
        "the keyed upkeep's per-lane-op move rate grows with the lane DEPTH, not the \
         population ({} moves over {} lane ops at 20k vs {} over {} at 2k)",
        last_moves,
        last_lane_ops,
        first_moves,
        first_lane_ops
    );
    // The lazy gate — the allocation-pin scenario's guarantee,
    // restated as its own pin: no class-keyed call, no index AND
    // NO KEYED LANE (T09 §4.3 — the Plain arm is the literal std
    // path, the pins' by-construction argument; the extended
    // assertion is what makes "unmoved" checkable, never argued).
    let plain_spine = run_class_workload(20_000, false);
    assert!(
        plain_spine.class_index.is_none(),
        "a spine whose driver never makes a class-keyed call never materializes the index"
    );
    assert_lane_representations(&plain_spine, false, "the plain workload");
    // And the live workload's maintained index is exact through
    // the whole generic tick path (the coexistence proof at
    // scale) — with the lanes Keyed and the positions bijection
    // surviving the full schedule/execute/park/release cycle.
    let live_spine = run_class_workload(20_000, true);
    assert_eq!(
        live_spine.class_index,
        Some(rebuilt_class_index(&live_spine)),
        "the generic tick path's maintenance keeps the index exact at scale"
    );
    assert_lane_representations(&live_spine, true, "the keyed workload");
}
