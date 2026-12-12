use super::*;

// ------------- T08 measurement matrix (D-EE-11, the §8 obligations)
//
// The four measurement obligations the T08 design's §8 named for
// the rig window, executed on the pod as inline batteries (the
// T08 precedent): every number below is a deterministic integer
// measured at this tree — no wall-clock canonical decision (the
// E-8 discipline; the ratios are exact rationals over counters).

/// One matrix cell's measured record — the numbers the 1.5×
/// re-pin and the default-cap headroom audit cite. `housekeeping`
/// is the charged total (parks + waiter visits; the `NotBlocked`
/// arm is defensively unreachable through the public API, so the
/// sum IS the charge at these shapes); `worst_ratio_tick` is the
/// worst per-tick (hk, executions) pair on ticks that executed —
/// the housekeeping-per-execution ratio at its worst, the
/// quantity the 1.5× multiple must cover at saturation.
struct CellMeasurement {
    name: &'static str,
    housekeeping: u64,
    executions: u64,
    worst_tick_hk: u64,
    worst_tick_exec: u64,
    worst_ratio_tick: (u64, u64),
    exhaustion_ticks: u64,
    /// The largest `declared_fan_in` value observed (F observed).
    max_declared_fan_in: u32,
    /// The largest raw declaration length the driver issued (D
    /// observed — the fixtures know their own specs).
    max_dependencies: usize,
    /// The largest per-execution follow-up emission count (K
    /// observed — the worlds count their own emissions).
    max_follow_ups_per_execution: u64,
}

/// The matrix cells' per-tick worst tracker: the worst charged
/// tick, the worst execution tick, and the worst (hk, exec) pair
/// on ticks that executed (the ratio's numerator and denominator
/// at its worst — first observation wins ties).
#[derive(Default)]
struct WorstTicks {
    hk: u64,
    exec: u64,
    ratio: (u64, u64),
}

impl WorstTicks {
    fn observe(&mut self, hk: u64, exec: u64) {
        self.hk = self.hk.max(hk);
        self.exec = self.exec.max(exec);
        if exec > 0 && (self.ratio.1 == 0 || hk * self.ratio.1 > self.ratio.0 * exec) {
            self.ratio = (hk, exec);
        }
    }
}

/// Runs one tick and returns its charged housekeeping delta
/// (parks + waiter visits) and execution delta — the per-tick
/// sampling discipline (integers only, never wall-clock).
fn sample_tick<W: World>(spine: &mut Spine<W>) -> (u64, u64) {
    let hk_before = spine.housekeeping_stats().parks + spine.housekeeping_stats().waiter_visits;
    let exec_before = spine.stats().executed;
    spine.run_tick();
    (
        spine.housekeeping_stats().parks + spine.housekeeping_stats().waiter_visits - hk_before,
        spine.stats().executed - exec_before,
    )
}

/// Matrix cell A — the E-8 sustained self-feeding shape (f=0):
/// budget-saturated execution, zero dependencies, one follow-up
/// per execution (K observed 1). The healthy corner: the charged
/// total is ZERO — dependencies, not executions, are what the
/// allowance charges.
fn matrix_cell_sustained_self_feeding() -> CellMeasurement {
    let mut spine = Spine::new(SustainedWorld, 200);
    for i in 0..200u64 {
        spine
            .schedule(spec(5, Field::Near, 1, i))
            .expect("schedule");
    }
    let mut worst = WorstTicks::default();
    for _ in 0..100 {
        let (hk, exec) = sample_tick(&mut spine);
        worst.observe(hk, exec);
    }
    assert_eq!(spine.stats().executed, 20_000, "saturation every tick");
    let counters = spine.housekeeping_stats();
    assert_eq!((counters.parks, counters.waiter_visits), (0, 0));
    assert_eq!(counters.follow_ups_cropped, 0);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 0);
    CellMeasurement {
        name: "e8-sustained-self-feeding (f=0, B=200, 100 ticks)",
        housekeeping: 0,
        executions: 20_000,
        worst_tick_hk: worst.hk,
        worst_tick_exec: worst.exec,
        worst_ratio_tick: worst.ratio,
        exhaustion_ticks: 0,
        max_declared_fan_in: 0,
        max_dependencies: 0,
        max_follow_ups_per_execution: 1,
    }
}

/// Matrix cell B — the aligned production herd: 2048
/// single-dependency declarers (the workspace's largest declared
/// fan-in, the lanes.rs 2100/2050 fixture's shape) on one
/// prerequisite at budget 2100. The fully-aligned synchrony
/// corner: every declarer parks (tick 1) and is released (tick
/// 2) — the per-tick ratio the healthy-ratio derivation predicts
/// at "roughly one unit per event".
fn matrix_cell_aligned_herd() -> CellMeasurement {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        2100,
    );
    let prereq = spine.schedule(spec(0, Field::Near, 2, 9999)).unwrap();
    for i in 0..2048u64 {
        spine
            .schedule(dep_spec(1, Field::Near, 1, i, vec![prereq]))
            .unwrap();
    }
    assert_eq!(spine.declared_fan_in.get(&prereq.seq), Some(&2048));
    declared_fan_in_matches_revalidation(&spine);
    let mut worst = WorstTicks::default();
    for _ in 0..2 {
        let (hk, exec) = sample_tick(&mut spine);
        worst.observe(hk, exec);
    }
    assert_eq!(spine.stats().executed, 2049);
    let counters = spine.housekeeping_stats();
    assert_eq!((counters.parks, counters.waiter_visits), (2048, 2048));
    assert_eq!(counters.release_unblocks, 2048);
    assert_eq!(counters.follow_ups_cropped, 0);
    assert_eq!(spine.stats().blocked_transitions, 2048);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 0);
    assert_eq!(
        (worst.hk, worst.exec),
        (2048, 2049),
        "tick 1: 2048 parks / 0 executions; tick 2: 2048 release \
         visits / 2049 executions"
    );
    assert_eq!(worst.ratio, (2048, 2049));
    CellMeasurement {
        name: "aligned-herd-2048 (B=2100, the lanes production shape)",
        housekeeping: 4096,
        executions: 2049,
        worst_tick_hk: 2048,
        worst_tick_exec: 2049,
        worst_ratio_tick: (2048, 2049),
        exhaustion_ticks: 0,
        max_declared_fan_in: 2048,
        max_dependencies: 1,
        max_follow_ups_per_execution: 0,
    }
}

/// Matrix cell C — the saturated production mix: intake 200
/// events per tick at budget 200 (every tick executes exactly B):
/// per tick one producer due t+2 (scheduled first — the declarers
/// need its id) with 99 declarers due t+1 (they pop before it
/// executes, park, and are released next tick) plus 100
/// unrelated. Steady state: 99 parks + 99 release visits against
/// 200 executions — ratio 198/200 = 0.99, the worst healthy
/// SATURATED mix the multiple must cover.
fn matrix_cell_saturated_mix() -> CellMeasurement {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        200,
    );
    let mut worst = WorstTicks::default();
    let mut max_fan_in = 0u32;
    for tick in 1..=50u64 {
        let producer = spine
            .schedule(spec(0, Field::Near, tick + 2, 9_000 + tick))
            .unwrap();
        for i in 0..99u64 {
            spine
                .schedule(dep_spec(
                    1,
                    Field::Near,
                    tick + 1,
                    tick * 100 + i,
                    vec![producer],
                ))
                .unwrap();
        }
        for i in 0..100u64 {
            spine
                .schedule(spec(2, Field::Near, tick + 1, 20_000 + tick * 100 + i))
                .unwrap();
        }
        max_fan_in = max_fan_in.max(spine.declared_fan_in.values().copied().max().unwrap_or(0));
        let (hk, exec) = sample_tick(&mut spine);
        worst.observe(hk, exec);
    }
    // Two flush ticks drain the final intake (the producer due
    // 52 releases its declarers: 198/200 again, then the tail
    // 99/100).
    for _ in 0..2 {
        let (hk, exec) = sample_tick(&mut spine);
        worst.observe(hk, exec);
    }
    assert_eq!(spine.stats().executed, 10_000, "50 intakes of 200");
    let counters = spine.housekeeping_stats();
    assert_eq!((counters.parks, counters.waiter_visits), (4_950, 4_950));
    assert_eq!(counters.follow_ups_cropped, 0);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 0);
    assert_eq!(
        (worst.hk, worst.exec),
        (198, 200),
        "the steady saturated tick: 99 parks + 99 release visits \
         against 200 executions"
    );
    // The worst-ratio pair records the RAMP tick (tick 2: 99
    // parks against 100 unrelated executions) — 99/100 ties the
    // steady tick's 198/200 at exactly 0.99, and the tracker's
    // first-wins tie rule keeps the earlier pair. The ratio is
    // the measured quantity: 0.99 either way.
    assert_eq!(
        worst.ratio,
        (99, 100),
        "0.99 — the ramp tick ties the steady tick"
    );
    CellMeasurement {
        name: "saturated-mix-50pct-declarers (B=200, intake 200/tick)",
        housekeeping: 9_900,
        executions: 10_000,
        worst_tick_hk: 198,
        worst_tick_exec: 200,
        worst_ratio_tick: (99, 100),
        exhaustion_ticks: 0,
        max_declared_fan_in: max_fan_in,
        max_dependencies: 1,
        max_follow_ups_per_execution: 0,
    }
}

/// Matrix cell D — the staggered production fan-in mix
/// (under-saturated, B=200, intake 46/tick): two aligned groups
/// (a producer due t+2 with 8 declarers due t+1 — they park and
/// release), two staggered groups (a producer due t+1 with 8
/// declarers due t+1 — the producer pops first, its declarers
/// execute directly and never park), two two-dependency diamonds
/// on the staggered producers (D observed 2), and 8 unrelated.
/// Steady tick: 16 parks + 16 release visits against 46
/// executions (0.70); the flush tail measures 16/18 ≈ 0.89.
fn matrix_cell_staggered_mix() -> CellMeasurement {
    let mut spine = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        200,
    );
    let mut worst = WorstTicks::default();
    let mut max_fan_in = 0u32;
    for tick in 1..=30u64 {
        // The aligned groups: producers first (ids), due t+2.
        let aligned1 = spine
            .schedule(spec(0, Field::Near, tick + 2, 30_000 + tick * 10))
            .unwrap();
        let aligned2 = spine
            .schedule(spec(0, Field::Near, tick + 2, 30_001 + tick * 10))
            .unwrap();
        for i in 0..8u64 {
            spine
                .schedule(dep_spec(
                    1,
                    Field::Near,
                    tick + 1,
                    tick * 100 + i,
                    vec![aligned1],
                ))
                .unwrap();
            spine
                .schedule(dep_spec(
                    1,
                    Field::Near,
                    tick + 1,
                    tick * 100 + 10 + i,
                    vec![aligned2],
                ))
                .unwrap();
        }
        // The staggered groups: producers due t+1 — their
        // declarers (due t+1, higher seqs) execute directly.
        let staggered1 = spine
            .schedule(spec(0, Field::Near, tick + 1, 40_000 + tick * 10))
            .unwrap();
        let staggered2 = spine
            .schedule(spec(0, Field::Near, tick + 1, 40_001 + tick * 10))
            .unwrap();
        for i in 0..8u64 {
            spine
                .schedule(dep_spec(
                    2,
                    Field::Near,
                    tick + 1,
                    tick * 100 + 20 + i,
                    vec![staggered1],
                ))
                .unwrap();
            spine
                .schedule(dep_spec(
                    2,
                    Field::Near,
                    tick + 1,
                    tick * 100 + 30 + i,
                    vec![staggered2],
                ))
                .unwrap();
        }
        // The diamonds: two dependencies each, both met before
        // they pop (D observed 2 — declared, never registered).
        for i in 0..2u64 {
            spine
                .schedule(dep_spec(
                    3,
                    Field::Near,
                    tick + 1,
                    tick * 100 + 40 + i,
                    vec![staggered1, staggered2],
                ))
                .unwrap();
        }
        for i in 0..8u64 {
            spine
                .schedule(spec(4, Field::Near, tick + 1, 50_000 + tick * 100 + i))
                .unwrap();
        }
        max_fan_in = max_fan_in.max(spine.declared_fan_in.values().copied().max().unwrap_or(0));
        let (hk, exec) = sample_tick(&mut spine);
        worst.observe(hk, exec);
    }
    for _ in 0..2 {
        let (hk, exec) = sample_tick(&mut spine);
        worst.observe(hk, exec);
    }
    assert_eq!(spine.stats().executed, 1_380, "30 intakes of 46");
    let counters = spine.housekeeping_stats();
    assert_eq!((counters.parks, counters.waiter_visits), (480, 480));
    assert_eq!(counters.release_unblocks, 480);
    assert_eq!(counters.follow_ups_cropped, 0);
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 0);
    assert_eq!(
        (worst.hk, worst.exec),
        (32, 46),
        "the steady staggered tick: 16 parks + 16 release visits \
         against 46 executions"
    );
    assert_eq!(
        worst.ratio,
        (16, 18),
        "the flush tail: 16 visits, 18 executions"
    );
    CellMeasurement {
        name: "staggered-fan-in-mix (B=200, intake 46/tick, fan-in 8)",
        housekeeping: 960,
        executions: 1_380,
        worst_tick_hk: 32,
        worst_tick_exec: 46,
        worst_ratio_tick: (16, 18),
        exhaustion_ticks: 0,
        max_declared_fan_in: max_fan_in,
        max_dependencies: 2,
        max_follow_ups_per_execution: 0,
    }
}

/// The adversarial reference row — the 600-herd at budget 100
/// (the existing storm batteries' shape): the graph the multiple
/// must CUT OFF, never cover. 600 parks rate-limited across two
/// ticks (300/tick), the atomic 600-visit release overshooting
/// the 150-unit phase allowance, three exhaustion ticks, and the
/// worst per-tick ratio 600/100 = 6.0 — beyond any proportional
/// multiple by design.
fn matrix_cell_adversarial_herd() -> CellMeasurement {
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
    let mut worst = WorstTicks::default();
    for _ in 0..10 {
        let (hk, exec) = sample_tick(&mut spine);
        worst.observe(hk, exec);
    }
    // Tick 10 is the release tick (ticks 1-2 parked 300 + 300,
    // ticks 3-9 quiet): 600 atomic visits against 100 executions.
    assert_eq!(
        (worst.hk, worst.exec),
        (600, 100),
        "the release tick: 600 visits, 100 executions (1 + 99)"
    );
    spine.run_to_completion(100);
    // The deferred waiters execute over the following ticks in
    // canonical (due, seq) order; nothing dropped, nobody blocked.
    assert_eq!(spine.stats().executed, 601);
    let counters = spine.housekeeping_stats();
    assert_eq!((counters.parks, counters.waiter_visits), (600, 600));
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 3);
    CellMeasurement {
        name: "adversarial-600-herd (B=100 — the cutoff reference)",
        housekeeping: 1_200,
        executions: 601,
        worst_tick_hk: 600,
        worst_tick_exec: 100,
        worst_ratio_tick: (600, 100),
        exhaustion_ticks: 3,
        max_declared_fan_in: 600,
        max_dependencies: 1,
        max_follow_ups_per_execution: 0,
    }
}

/// §8 OBLIGATION 1 — THE 1.5× ALLOWANCE RE-PIN (the sustained
/// matrix + adversarial graphs): re-measures the
/// housekeeping-per-execution ratio at healthy sustained shapes
/// and production-representative fan-in mixes, and re-pins the
/// multiple from measured actuals only (the placeholder
/// protocol — the numbers here are the pin's evidence, cited in
/// `housekeeping_cap`'s doc).
///
/// MEASURED (this tree): the worst healthy per-tick ratio is
/// 2048/2049 ≈ 1.00 (the aligned production herd's drain tick —
/// 2048 release visits against 2049 executions; its park tick's
/// 2048 units sit at 0.65 of the same phase's 3150 allowance);
/// the saturated 50%-declarer mix holds 198/200 = 0.99 every
/// steady tick at budget saturation with zero exhaustion (its
/// ramp tick ties the same 0.99 at 99/100 — the recorded worst
/// pair); the staggered mix's worst
/// tick is 16/18 ≈ 0.89 (its flush tail; steady 32/46 ≈ 0.70);
/// the E-8 self-feeding sustained shape is 0.00; and the
/// adversarial 600-herd at budget 100 trips at 600/100 = 6.0 —
/// the cutoff working as designed, never a healthy shape. Every
/// healthy cell ran with ZERO housekeeping-exhaustion ticks.
/// VERDICT: the 1.5× multiple is CONFIRMED and re-pinned in
/// place — it retains ≥ 50% headroom over the worst measured
/// healthy ratio; no measured healthy shape needed more; the
/// concept (a small proportional multiple per drain phase) is
/// unchanged.
#[test]
fn the_sustained_matrix_measures_the_housekeeping_per_execution_ratio() {
    let rows = [
        matrix_cell_sustained_self_feeding(),
        matrix_cell_aligned_herd(),
        matrix_cell_saturated_mix(),
        matrix_cell_staggered_mix(),
    ];
    for row in &rows {
        assert_eq!(
            row.exhaustion_ticks, 0,
            "{}: the healthy acceptance — no allowance trip anywhere in the cell",
            row.name
        );
        assert!(
            2 * row.worst_ratio_tick.0 <= 3 * row.worst_ratio_tick.1,
            "{}: the worst execution tick ({} hk / {} exec) sits under the \
             1.5× multiple",
            row.name,
            row.worst_ratio_tick.0,
            row.worst_ratio_tick.1
        );
    }
    let mut worst = rows[0].worst_ratio_tick;
    for row in &rows[1..] {
        if row.worst_ratio_tick.0 * worst.1 > worst.0 * row.worst_ratio_tick.1 {
            worst = row.worst_ratio_tick;
        }
    }
    assert_eq!(
        worst,
        (2048, 2049),
        "the matrix's worst healthy per-tick ratio: the aligned herd's drain tick"
    );
    // The worst charged ticks and worst execution ticks (the
    // per-tick rows the audit cites beside the ratios).
    assert_eq!((rows[0].worst_tick_hk, rows[0].worst_tick_exec), (0, 200));
    assert_eq!(
        (rows[1].worst_tick_hk, rows[1].worst_tick_exec),
        (2048, 2049)
    );
    assert_eq!((rows[2].worst_tick_hk, rows[2].worst_tick_exec), (198, 200));
    assert_eq!((rows[3].worst_tick_hk, rows[3].worst_tick_exec), (32, 46));
    // The amortized rows (the design's "roughly one unit per
    // event" derivation, verified per cell): the aligned herd
    // amortizes 4096/2049 ≈ 2.0 across its park tick and its
    // release tick — EACH under its own 3150 allowance, which is
    // exactly why the per-tick ratio (not the amortized one) is
    // the pin's quantity; the saturated mix amortizes 0.99; the
    // staggered mix 960/1380 ≈ 0.70; the sustained shape 0.
    assert_eq!(rows[0].housekeeping, 0);
    assert_eq!(rows[1].housekeeping, 2 * 2048);
    assert_eq!(rows[2].housekeeping, 9_900);
    assert_eq!(rows[3].housekeeping, 960);
    // The amortized rows' denominators (executions per cell).
    assert_eq!(rows[0].executions, 20_000);
    assert_eq!(rows[1].executions, 2049);
    assert_eq!(rows[2].executions, 10_000);
    assert_eq!(rows[3].executions, 1_380);

    // THE ADVERSARIAL REFERENCE: the 600-herd at budget 100 trips
    // at ratio 6.0 — beyond any proportional multiple by design,
    // cut off (deferred, never dropped) exactly as the allowance
    // intends.
    let adversarial = matrix_cell_adversarial_herd();
    assert_eq!(adversarial.exhaustion_ticks, 3);
    assert_eq!(adversarial.worst_ratio_tick, (600, 100));
    assert_eq!(adversarial.executions, 601);
    assert!(
        2 * adversarial.worst_ratio_tick.0 > 3 * adversarial.worst_ratio_tick.1,
        "the adversarial herd exceeds any proportional multiple — the cutoff"
    );
}

/// §8 OBLIGATION 2 — THE DEFAULT-CAP HEADROOM AUDIT: D=64 /
/// F=4096 / K=1024 against the production-representative matrix
/// cells' observed maxima, measured per cap. MEASURED (this
/// tree): D observed 2 (the staggered mix's two-dependency
/// diamonds; the workspace fixture census worst is 3 raw entries
/// — 21× headroom); F observed 2048 (the aligned lanes herd —
/// the TIGHTEST at exactly 2× headroom, deliberate: that fixture
/// is the landed B01 semantics' conscious pin and must stay
/// within-cap; the production mixes measure fan-in ≤ 8 — 512×);
/// K observed 1 per execution (the sustained shape's one per
/// wake; the workspace fixture census worst is 3 — 341×). Zero
/// refusals (every schedule in every cell admits) and zero crops
/// on every production cell. RECOMMENDATION (reported per the
/// owner's conditions — the defaults stay provisional,
/// configurable through `set_admission_bounds`, never silently
/// changed): keep all three; if a production world ever
/// concentrates more than 4096 declared dependents on one
/// prerequisite or emits more than 1024 follow-ups per
/// execution, the typed refusals and `follow_ups_cropped`
/// surface it loudly and the setter is the driver's lever.
#[test]
fn the_default_cap_headroom_audit_measures_observed_maxima() {
    let rows = [
        matrix_cell_sustained_self_feeding(),
        matrix_cell_aligned_herd(),
        matrix_cell_saturated_mix(),
        matrix_cell_staggered_mix(),
    ];
    let max_d = rows.iter().map(|row| row.max_dependencies).max().unwrap();
    let max_f = rows
        .iter()
        .map(|row| row.max_declared_fan_in)
        .max()
        .unwrap();
    let max_k = rows
        .iter()
        .map(|row| row.max_follow_ups_per_execution)
        .max()
        .unwrap();
    assert_eq!(max_d, 2, "D observed: the staggered mix's diamonds");
    assert_eq!(max_f, 2048, "F observed: the aligned production herd");
    assert_eq!(max_k, 1, "K observed: the sustained shape's one per wake");
    // The headroom arithmetic against the defaults (integer
    // divisions of measured actuals; the doc row cites the
    // workspace fixture census beside these).
    assert_eq!(64 / max_d as u32, 32, "D headroom over the matrix: 32×");
    assert_eq!(4096 / max_f, 2, "F headroom: 2× — the tightest cap");
    assert_eq!(1024 / max_k, 1024, "K headroom over the matrix: 1024×");
    // The caps are invisible when unused: every cell's healthy
    // acceptance (zero exhaustion) is asserted inside the cell
    // helpers, every schedule admits (the `.unwrap()`s), and no
    // emission was cropped — the 100k battery's property, here at
    // the dependency-bearing production mixes.
    for row in &rows {
        assert_eq!(row.exhaustion_ticks, 0, "{}", row.name);
    }
}

/// §8 OBLIGATION 3 — THE COMPOSITE PER-TICK ACTUAL AT PRODUCTION
/// SCALE: the adversarial composite at the DEFAULT caps
/// (D=64/F=4096/K=1024 — no `set_admission_bounds`, the
/// production configuration), budget 200 with a 100 near
/// reservation so all four drain phases are live. The composite:
/// a 600-event parking storm on a far-future prerequisite, a
/// QUAD RELEASE — four prerequisites each carrying exactly F =
/// 4096 declared dependents, every declarer depending on all
/// four, so the first three releases DECREMENT (the waiters stay
/// blocked, no requeue flood between phases) and the fourth
/// UNBLOCKS — one full-F atomic release per drain phase in ONE
/// tick; a follow-up emitter attempting 2000 emissions (K at
/// cap: 1024 admitted, 976 cropped); a 64-dependency declarer on
/// held roots (D at cap); and the two typed at-cap probes (the
/// 4097th declarer refused, the 65-dep declaration refused).
///
/// MEASURED (this tree): the quad-release tick charges exactly
/// 16384 = 4F housekeeping units against the §5.3 ceiling
/// 4.5·B + 4F = 17284 (94.8% — the closed form verified
/// empirically at production scale, the 4.5·B park term slack at
/// this shape because the storm's parks landed on earlier
/// ticks); every tick's published worst sits at or under the
/// ceiling; the whole admitted graph completes with conservation
/// exact and the charge identity closed.
#[test]
fn the_production_scale_composite_pins_the_per_tick_ceiling_at_the_caps() {
    struct QuadEmitterWorld;
    impl World for QuadEmitterWorld {
        fn execute(&mut self, event: &Event, ctx: &mut ExecCtx) {
            if event.class == EventClass::new(3) {
                for i in 0..2000u64 {
                    ctx.follow_up(1, EventClass::new(2), i, Vec::new());
                }
            }
        }
        fn fingerprint(&self, fp: &mut Fingerprinter) {
            fp.write_str("engine-core/spine/t08-matrix-composite/1");
        }
    }
    const BUDGET: u64 = 200;
    const FAN_IN: u64 = 4096;
    let mut spine = Spine::with_reservation(QuadEmitterWorld, 200, 100);
    // The storm: one far-future prerequisite, 600 due-now
    // declarers (the parking-storm battery's shape).
    let storm = spine.schedule(spec(0, Field::Near, 9999, 0)).unwrap();
    // The quad: two near prerequisites, two far, all due 50 —
    // the declarers (due 30) park on all four across the park
    // window, and the four releases land one per drain phase at
    // tick 50 (each phase's fresh allowance hosts one full-F
    // atomic release; the loop bound gates the next iteration,
    // never the release — E-10).
    let a = spine.schedule(spec(0, Field::Near, 50, 1)).unwrap();
    let a2 = spine.schedule(spec(0, Field::Near, 50, 2)).unwrap();
    let b = spine.schedule(spec(0, Field::Far, 50, 3)).unwrap();
    let b2 = spine.schedule(spec(0, Field::Far, 50, 4)).unwrap();
    for i in 0..600u64 {
        spine
            .schedule(dep_spec(1, Field::Near, 1, i, vec![storm]))
            .unwrap();
    }
    for i in 0..FAN_IN {
        spine
            .schedule(dep_spec(2, Field::Near, 30, 10_000 + i, vec![a, a2, b, b2]))
            .expect("the quad herd schedules at exactly F per prerequisite");
    }
    declared_fan_in_matches_revalidation(&spine);
    // The F at-cap probe: the 4097th declarer on `a` is refused
    // typed, before any mutation.
    assert_eq!(
        spine.schedule(dep_spec(2, Field::Near, 30, 99_001, vec![a])),
        Err(ScheduleError::PrerequisiteFanInExceeded {
            prerequisite: a,
            observed: 4097,
            cap: 4096
        })
    );
    // The emitter (due 60) and the D-at-cap declarer: 65 held
    // roots, one declarer carrying 64 of them (admitted at
    // exactly D), the 65-dep probe refused typed.
    spine
        .schedule(spec(3, Field::Near, 60, 5))
        .expect("the emitter schedules");
    let mut roots = Vec::new();
    for i in 0..65u64 {
        roots.push(
            spine
                .schedule_held(spec(0, Field::Near, 1000, 20_000 + i))
                .unwrap(),
        );
    }
    spine
        .schedule(dep_spec(4, Field::Near, 30, 30_001, roots[..64].to_vec()))
        .expect("the 64-dep declarer schedules at exactly D");
    assert_eq!(
        spine.schedule(dep_spec(4, Field::Near, 30, 30_002, roots)),
        Err(ScheduleError::DependencyFanOutExceeded {
            observed: 65,
            cap: 64
        })
    );
    assert_eq!(
        spine.stats().scheduled,
        5_792 - 1_024,
        "before the drain: storm 1 + quad 4 + 600 + 4096 + emitter 1 + \
         held 65 + max-D 1 — the refused probes never exist"
    );
    declared_fan_in_matches_revalidation(&spine);
    remaining_counts_match_full_revalidation(&spine);
    // The §5.3 integer ceiling at (B=200, F=4096): Σ phase caps
    // ≤ 3·B, each phase's allowance 1.5×, plus the per-phase
    // terminal overshoot 4F.
    let ceiling = 3 * BUDGET + 3 * (BUDGET / 2) + 4 * FAN_IN;
    assert_eq!(ceiling, 17_284, "4.5·B + 4F at the defaults");
    let mut ticks = 0u64;
    while ticks < 80 {
        spine.run_tick();
        ticks += 1;
        assert!(
            spine.housekeeping_stats().worst_tick_housekeeping <= ceiling,
            "tick {ticks}: the published worst {} sits within the \
             closed-form ceiling {ceiling}",
            spine.housekeeping_stats().worst_tick_housekeeping
        );
    }
    // The measured actuals (deterministic integers at this tree):
    // the quad-release tick charges exactly 4F; the storm's parks
    // (450 + 150) and the herd's park window (450/tick × 9 ticks
    // + 47) never approach the 4.5·B term; the emitter crops 976.
    let counters = spine.housekeeping_stats();
    assert_eq!(
        counters.worst_tick_housekeeping, 16_384,
        "the quad-release tick: 4F"
    );
    assert_eq!(counters.waiter_visits, 16_384);
    assert_eq!(counters.release_decrements, 3 * 4096);
    assert_eq!(counters.release_unblocks, 4096);
    assert_eq!(counters.release_not_blocked, 0);
    assert_release_charge_identity(&spine);
    assert_eq!(counters.parks, 600 + 4096 + 1);
    assert_eq!(counters.follow_ups_cropped, 976, "2000 attempted at K=1024");
    assert_eq!(spine.stats().invalid_dropped, 0);
    assert_eq!(
        counters.dependency_registrations,
        600 + 4 * 4096 + 64,
        "the storm's 600 single edges, the quad herd's 4 edges per \
         declarer, the max-D declarer's 64"
    );
    assert_eq!(
        counters.worst_tick_dependency_registrations, 1_800,
        "the herd's park window: 450 parks × 4 edges"
    );
    assert_eq!(
        spine.stats().executed,
        5_125,
        "quad 4 + herd 4096 + emitter 1 + children 1024"
    );
    assert_eq!(spine.lane_totals().housekeeping_exhausted_ticks, 11);
    // Conservation at the end boundary: the admitted graph
    // completes except the deliberately-unreachable work (the
    // storm's prerequisite due 9999, its 600 parked waiters, the
    // max-D declarer parked on held roots, the 65 held roots).
    let stats = spine.stats();
    assert_eq!(
        stats.scheduled,
        stats.executed
            + spine.pending_count() as u64
            + spine.blocked_count() as u64
            + spine.held_count() as u64,
        "conservation at the composite's end boundary"
    );
    assert_eq!(spine.pending_count(), 1, "the storm prerequisite only");
    assert_eq!(
        spine.blocked_count(),
        601,
        "the storm herd + the max-D declarer"
    );
    assert_eq!(spine.held_count(), 65);
    declared_fan_in_matches_revalidation(&spine);
    remaining_counts_match_full_revalidation(&spine);
}

/// §8 OBLIGATION 4 — THE DECLARED-VS-REGISTERED GAP: the F cap
/// bounds DECLARED fan-in (unfinished declarers), while the
/// atomic release walks only the REGISTERED subset (parked
/// waiters) — the conservatism's size at real workload shapes,
/// measured at stable boundaries through the `waiting_on`
/// lengths against the `declared_fan_in` sums (the design's
/// named observables: `dependency_registrations` against the
/// map's counts).
///
/// MEASURED (this tree): the staggered corner (the producer
/// executes before its declarers pop) consumes 100 declarations
/// of F budget and registers ZERO waiters — 100% conservative,
/// zero release walks; the aligned corner (the declarers pop
/// first) is exact — declared 100 == registered 100; the 50/50
/// production mix consumes 100 declared for 50 registered — the
/// release walks half the budgeted fan-in, and at a configured
/// F=100 the 101st declaration is refused while at most 50 will
/// ever park (the conservatism's admission cost, measured). The
/// gap is exactly the mix's staggered fraction, bounded,
/// observable, and — at the defaults — nowhere near tight (the
/// production mixes measure fan-in ≤ 8 against F=4096). VERDICT:
/// no registered-count cap warranted — the §3.1 park-time
/// livelock rejection stands; re-open only on evidence of a real
/// workload whose staggered declarations starve parked waiters of
/// F budget at the defaults.
#[test]
fn the_declared_vs_registered_gap_measures_the_f_cap_conservatism() {
    fn declared_total<W: World>(spine: &Spine<W>) -> u64 {
        spine.declared_fan_in.values().sum::<u32>() as u64
    }
    fn registered_total<W: World>(spine: &Spine<W>) -> u64 {
        spine.waiting_on.values().map(|w| w.len() as u64).sum()
    }
    let build = |declarer_due: u64, count: u64| {
        let mut spine = Spine::new(
            RecordingWorld {
                executed: Vec::new(),
            },
            100,
        );
        // The producer first (the declarers need its id), due 5.
        let producer = spine.schedule(spec(0, Field::Near, 5, 9999)).unwrap();
        for i in 0..count {
            spine
                .schedule(dep_spec(1, Field::Near, declarer_due, i, vec![producer]))
                .unwrap();
        }
        (spine, producer)
    };

    // The staggered corner: declarers due 6 — the producer
    // (due 5, lower seq) executes first, so they pop with their
    // dependency met and NEVER park. At the stable boundary
    // before the producer's due: 100 declared, 0 registered.
    let (mut spine, _) = build(6, 100);
    spine.run_ticks(4);
    assert_eq!(
        (declared_total(&spine), registered_total(&spine)),
        (100, 0),
        "the staggered corner: F budget consumed, zero waiters to walk"
    );
    spine.run_ticks(2);
    assert_eq!(spine.stats().executed, 101, "everything executes");
    let counters = spine.housekeeping_stats();
    assert_eq!(
        (
            counters.parks,
            counters.waiter_visits,
            counters.dependency_registrations
        ),
        (0, 0, 0)
    );

    // The aligned corner: declarers due 4 — they pop first (due
    // 4, higher seqs than the producer's) while the producer is
    // unmet, park, and register. At the boundary after their
    // park tick: declared 100 == registered 100 — exact.
    let (mut spine, producer) = build(4, 100);
    spine.run_ticks(4);
    assert_eq!(
        (declared_total(&spine), registered_total(&spine)),
        (100, 100),
        "the aligned corner: declared == registered"
    );
    assert_eq!(spine.declared_fan_in.get(&producer.seq), Some(&100));
    assert_eq!(
        spine.waiting_on.get(&producer.seq).map(Vec::len),
        Some(100),
        "the registered waiter list is exactly the declared count"
    );
    spine.run_ticks(2);
    assert_eq!(spine.stats().executed, 101);
    let counters = spine.housekeeping_stats();
    assert_eq!(
        (
            counters.parks,
            counters.waiter_visits,
            counters.dependency_registrations
        ),
        (100, 100, 100)
    );
    assert_eq!(counters.release_unblocks, 100);

    // The 50/50 production mix at a configured F=100: 50 aligned
    // (due 4, park) + 50 staggered (due 6, direct) — the cap
    // fills at 100 DECLARATIONS while only 50 ever register, and
    // the 101st is refused typed with the would-be count named.
    let mut mixed = Spine::new(
        RecordingWorld {
            executed: Vec::new(),
        },
        100,
    );
    mixed.set_admission_bounds(admission(64, 100, 1024));
    let producer = mixed.schedule(spec(0, Field::Near, 5, 9999)).unwrap();
    for i in 0..50u64 {
        mixed
            .schedule(dep_spec(1, Field::Near, 4, i, vec![producer]))
            .unwrap();
        mixed
            .schedule(dep_spec(1, Field::Near, 6, 100 + i, vec![producer]))
            .unwrap();
    }
    assert_eq!(
        mixed.schedule(dep_spec(1, Field::Near, 6, 999, vec![producer])),
        Err(ScheduleError::PrerequisiteFanInExceeded {
            prerequisite: producer,
            observed: 101,
            cap: 100
        }),
        "the conservatism's admission cost: the cap filled on \
         declarations, half of which will never park"
    );
    mixed.run_ticks(4);
    assert_eq!(
        (declared_total(&mixed), registered_total(&mixed)),
        (100, 50),
        "the production mix: the release will walk half the budgeted fan-in"
    );
    assert_eq!(
        mixed.housekeeping_stats().dependency_registrations,
        50,
        "the published counter against the map: 50 edges registered \
         of 100 declared"
    );
    mixed.run_ticks(2);
    assert_eq!(mixed.stats().executed, 101);
    let counters = mixed.housekeeping_stats();
    assert_eq!(
        (counters.parks, counters.waiter_visits),
        (50, 50),
        "the staggered half never parked and was never visited"
    );
    assert_release_charge_identity(&mixed);
    declared_fan_in_matches_revalidation(&mixed);
}
