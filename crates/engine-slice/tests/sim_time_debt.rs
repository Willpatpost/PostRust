//! SIM-01 acceptance battery (the project-review simulation audit):
//! the NPC clock's time/debt contract at its boundary cases — the
//! 2³²-due stuck clock, the out-of-domain tick rate, the 2³² headless
//! request, the no-discard invariant under partitioned advances, and
//! the persisted driver's commit-boundary debt charging when a batch
//! fails mid-flight.

// (dec2 F-31) PathBuf reaches only the test-support-gated TestDir
// fixture below.
#[cfg(feature = "test-support")]
use std::path::PathBuf;
use std::time::Duration;

use engine_slice::npc::NpcConfig;
use engine_slice::sim::{SimConfig, SimDriver};

mod common;

// ------------------------------------------------------------- sim boundary

/// A public rate of 1,000,000,001 must not create a zero period: the
/// constructors clamp into the representable range exactly like the
/// player driver (engine-core `MIN_TICK_HZ..=MAX_TICK_HZ`).
#[test]
fn rate_above_one_ghz_clamps_into_the_representable_range() {
    let config = SimConfig {
        tick_rate_hz: 1_000_000_001,
        ..SimConfig::default()
    };
    let mut driver = SimDriver::new(NpcConfig::default(), config);
    // Pre-fix: the period is 1_000_000_000_000_000_000 / 1_000_000_001
    // == 0 ns and the first accounting division panics (divide by
    // zero). Post-fix: the accepted rate is 1 GHz, period 1 ns.
    let step = driver.advance(Duration::from_nanos(5));
    assert_eq!(
        step.executed_ticks, 5,
        "at the clamped 1 GHz period every nanosecond is a tick"
    );
    assert_eq!(step.outstanding_ticks, 0);
    assert_eq!(driver.outstanding_ticks(), 0);
}

/// The same clamp through the region constructor.
#[test]
fn rate_above_one_ghz_clamps_in_the_region_constructor_too() {
    let config = SimConfig {
        tick_rate_hz: 2_000_000_000,
        ..SimConfig::default()
    };
    let driver = SimDriver::with_regions(
        NpcConfig::default(),
        config,
        engine_slice::region::RegionConfig::default(),
        &[],
    )
    .expect("the region driver constructs");
    let _ = driver;
}

/// At 1 GHz, advancing exactly 2³² nanoseconds computes exactly 2³²
/// due ticks: the catch-up bound still grants its per-frame share,
/// the remainder stays outstanding, and zero-duration drains keep
/// settling it — never the u32-wrapped "zero due, zero outstanding,
/// zero forever" stall.
#[test]
fn two_to_32_due_ticks_stay_executed_and_outstanding() {
    let config = SimConfig {
        tick_rate_hz: 1_000_000_000,
        ..SimConfig::default()
    };
    let mut driver = SimDriver::new(NpcConfig::default(), config);
    assert_eq!(config.max_catchup_per_frame, 8);
    let step = driver.advance(Duration::from_nanos(1 << 32));
    assert_eq!(
        step.executed_ticks, 8,
        "the catch-up bound grants its per-frame share of the 2^32 due ticks"
    );
    assert_eq!(
        step.outstanding_ticks,
        (1u64 << 32) - 8,
        "the ungranted remainder is retained and reported"
    );
    assert_eq!(
        driver.outstanding_ticks(),
        (1u64 << 32) - 8,
        "the retained obligation is visible on the driver"
    );
    assert_eq!(
        driver.spine().clock().as_u64() + driver.outstanding_ticks(),
        driver.ticks_due_total(),
        "clock + outstanding == ticks due — the no-discard invariant at the boundary"
    );
    // Zero-duration drains must keep returning work while debt remains.
    let drain = driver.advance(Duration::ZERO);
    assert!(
        drain.executed_ticks > 0,
        "a zero-duration drain settles retained debt (pre-fix it returned zero forever)"
    );
}

/// A 2³² headless request must not silently execute zero ticks while
/// accounting 2³² due (the pre-fix narrowing: clock zero for 2³²
/// requested ticks). The full-width consumption itself is proven at
/// the clock's seam with a chunk-counting executor (sim.rs's
/// `headless_two_to_32_consumes_the_full_width_via_chunks` — running
/// 2³² real spine ticks is not a test-scale operation); this
/// driver-level case pins the delegation and the BEFORE-accounting
/// refusal: once the u64 accounting domain is exhausted, a headless
/// request is explicitly refused with nothing executed and nothing
/// charged.
#[test]
fn headless_requests_delegate_refuse_out_of_domain_before_accounting() {
    let mut driver = SimDriver::new(NpcConfig::default(), SimConfig::default());
    driver.run_headless(5);
    assert_eq!(
        driver.spine().clock().as_u64(),
        5,
        "the delegation executes exactly the requested ticks"
    );
    assert_eq!(driver.outstanding_ticks(), 0);
    assert_eq!(driver.ticks_due_total(), 5);
    // Exhaust the accounting domain at the 1 GHz bound: u64::MAX
    // nanoseconds at the 1 ns period is exactly u64::MAX due ticks
    // (the domain clamp reports and grants only the catch-up share —
    // the outstanding debt itself is not execution). The request is
    // one second PAST the boundary so the clamp fires.
    let mut boundary = SimDriver::new(
        NpcConfig::default(),
        SimConfig {
            tick_rate_hz: 1_000_000_000,
            ..SimConfig::default()
        },
    );
    let step = boundary.advance(Duration::from_nanos(u64::MAX) + Duration::from_secs(1));
    assert!(step.domain_clamped, "the domain boundary is reported");
    assert_eq!(boundary.ticks_due_total(), u64::MAX);
    let refusal = boundary.run_headless(1);
    assert_eq!(
        refusal,
        engine_slice::sim::HeadlessRun::RefusedDomainExhausted,
        "one more accounted tick would overflow the u64 domain"
    );
    assert_eq!(
        boundary.spine().clock().as_u64(),
        u64::from(step.executed_ticks),
        "nothing executed by the refusal"
    );
    assert_eq!(
        boundary.ticks_due_total(),
        u64::MAX,
        "nothing accounted by the refusal"
    );
}

/// The no-discard invariant under partitioned advances at the
/// boundary rate: every partitioning of the same elapsed time leaves
/// clock + outstanding == ticks_due_total at every step.
#[test]
fn partitioned_advances_hold_the_no_discard_invariant() {
    let config = SimConfig {
        tick_rate_hz: 1_000_000_000,
        ..SimConfig::default()
    };
    let mut driver = SimDriver::new(NpcConfig::default(), config);
    let total_ns: u64 = (1 << 32) + 12345;
    let partitions = 97u64;
    let base = total_ns / partitions;
    let mut advanced_ns: u64 = 0;
    for index in 0..partitions {
        // Large partitions (each accrues far more due ticks than the
        // per-frame bound retains) whose sizes vary — the retained
        // obligation accumulates across partitions while the u32 wrap
        // boundary at exactly 2³² nanoseconds of accrued time falls
        // mid-stream.
        let take = base + (index % 3);
        driver.advance(Duration::from_nanos(take));
        advanced_ns += take;
        assert_eq!(
            driver.spine().clock().as_u64() + driver.outstanding_ticks(),
            driver.ticks_due_total(),
            "the invariant holds after {} ns advanced (partition {})",
            advanced_ns,
            index
        );
    }
    // A bounded sample of zero-duration drains settles retained debt
    // while the invariant holds (draining all 2^32 outstanding ticks
    // to zero is not the point — the retention is).
    for _ in 0..5 {
        driver.advance(Duration::ZERO);
        assert_eq!(
            driver.spine().clock().as_u64() + driver.outstanding_ticks(),
            driver.ticks_due_total()
        );
    }
    assert!(
        driver.spine().clock().as_u64() >= 40,
        "the drains executed real ticks"
    );
}

// -------------------------------------------------------- persist accounting

/// A unique, self-cleaning campaign directory under the system temp
/// root (the house TestDir pattern — test saves never touch the
/// tracked repository). (dec2 F-31) The one test that uses it arms
/// the worker's FailAppendPreCommit seam, so the whole fixture is
/// test-support only with it.
#[cfg(feature = "test-support")]
struct TestDir {
    root: PathBuf,
}

#[cfg(feature = "test-support")]
impl TestDir {
    fn new(name: &str) -> Self {
        let root = common::temp_root(&format!("s1-sim01-red-{name}"));
        TestDir { root }
    }
}

#[cfg(feature = "test-support")]
impl Drop for TestDir {
    fn drop(&mut self) {
        // Best-effort — a failed remove never fails a test.
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A mid-batch failure must not leave the batch's earlier successful
/// ticks in the clock AND in the accrued debt: each successfully
/// advanced tick is charged exactly once at its commit boundary, and
/// the post-failure drain settles only the unexecuted remainder —
/// never a phantom re-execution of ticks that already ran.
///
/// Construction (deterministic, all seams existing): the compressed
/// soak scenario `Stage6V1Short` scripts per-tick presence — a tour
/// visiting each region plate for four ticks from scenario tick 230.
/// Scenario tick 237 is the stable last tick of the region-1 window
/// (no transitions, no worker jobs); scenario tick 238 is the
/// region-2 window's first tick, where the signal-rich region 0
/// (72 accrued consequential signals) demotes to Dormant — a
/// capture-bearing deactivation whose REQUIRED canonical confirmation
/// goes through the worker as a store append. Arming the one-shot
/// `FailAppendPreCommit` fault makes exactly that second batch tick
/// fail (the worker stays healthy, the refusal definite and
/// retryable), after the first tick committed.
#[cfg(feature = "test-support")]
#[test]
fn a_second_tick_failure_then_drain_charges_each_tick_once() {
    use engine_slice::persist_demo::PersistDemo;
    use engine_slice::soak_scenario::{STAGE6_SCENARIO_SEED, SoakScenario, SoakScenarioId};
    use engine_slice::worker::WorkerFault;

    let dir = TestDir::new("double-charge");
    let timing = SimConfig::default(); // 10 Hz, catch-up bound 8
    let (mut demo, _launch) =
        PersistDemo::open_or_recover(&dir.root, timing).expect("the campaign opens");
    let centers = demo.session().director().config().centers;
    demo.attach_scenario(SoakScenario::new(
        SoakScenarioId::Stage6V1Short,
        STAGE6_SCENARIO_SEED,
        centers,
    ));
    // Scenario ticks 0..=236: the founding, the scripted action cycle,
    // and the tour's first window — the next executed tick consumes
    // scenario step 237 (the stable last tick of the region-1 window).
    demo.run_headless(237)
        .expect("the pre-batch scenario ticks run");
    let clock_before = demo.session().clock().as_u64();
    let due_before = demo.ticks_due_total();
    assert_eq!(
        clock_before, due_before,
        "no retained debt before the batch"
    );
    // The one-shot DEFINITE pre-commit append failure: the worker
    // stays healthy, the next store append refuses, the direct-retry
    // contract applies.
    demo.session()
        .fault_control()
        .set(WorkerFault::FailAppendPreCommit);
    // The two-tick advance batch: tick A (scenario step 237 — stable,
    // job-free) commits; tick B (scenario step 238 — region 0's
    // capture-bearing demotion and its required confirmation) refuses.
    let two_periods = Duration::from_nanos(200_000_000); // 2 × the 10 Hz period
    let outcome = demo.advance(two_periods);
    assert!(
        outcome.is_err(),
        "the batch's second tick refuses (the armed append fault)"
    );
    let clock = demo.session().clock().as_u64();
    let outstanding = demo.outstanding_ticks();
    let due = demo.ticks_due_total();
    assert_eq!(
        clock + outstanding,
        due,
        "no double charge: both batch ticks advanced, both are charged \
         exactly once (clock {clock} + outstanding {outstanding} vs due {due})"
    );
    // The drain settles ONLY unexecuted remainder — a committed tick
    // must never execute a second time.
    let drain = demo.drain_bounded(10);
    assert!(
        drain.completed,
        "the drain completes (the append fault was one-shot)"
    );
    assert_eq!(drain.outstanding_after, 0, "the retained debt drains fully");
    assert_eq!(
        demo.session().clock().as_u64(),
        due,
        "the clock lands exactly on the due total — no tick executed twice"
    );
    assert!(
        drain.time_accounting_holds,
        "the drain's own accounting gate holds"
    );
}
