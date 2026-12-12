//! Run with cargo run --release -p engine-slice --no-default-features --example park_bench.
//! The optional --matrix flag changes one independent variable at a time.
//! Use --heap to time the original scheduler on the same guest layout.
#[path = "../../tests/common/mod.rs"]
mod common;
mod model;
mod routes;

mod locality;
use common::PeakBytesScope;
use engine_core::{
    Diagnostics, EventClass, EventSpec, Field, Fingerprinter, Level, Schedule, Spine, Tick, World,
};
use locality::Locality;
use model::{CONTROL, DECISION, END, Park};
use std::time::Instant;

const WARM: u32 = 16;
const MID: u32 = 93;

#[derive(Debug, Clone, Copy)]
struct Case {
    guests: usize,
    side: u32,
    dormant: u32,
    edits: u32,
    history: u32,
}

impl Case {
    fn park(self) -> Park {
        Park::new(self.guests, self.side, self.dormant, self.edits)
    }
    fn launch(self) -> Spine<Park> {
        let per_tick = self.guests.div_ceil(4) as u32 + 1;
        let mut s = Spine::with_reservation(self.park(), per_tick, 1);
        let at = |class, due, payload| {
            EventSpec::new(
                EventClass::new(class),
                Schedule::AtLogicalTime { due: Tick(due) },
                payload,
            )
        };
        // Grow full history independently of guest state. Clear all
        // prior obligations before starting the identical park workload.
        for id in 0..self.history {
            s.schedule(at(0, 1, u64::from(id))).unwrap();
        }
        while s.pending_count() != 0 {
            s.run_tick();
        }
        let first = s.clock().as_u64() + 1;
        s.schedule(at(CONTROL, first, 0).in_field(Field::Near))
            .unwrap();
        for id in 0..self.guests {
            s.schedule(at(DECISION, first + (id % 4) as u64, id as u64).in_field(Field::Far))
                .unwrap();
        }
        let limit = (END * per_tick) as usize;
        s.try_reserve_execution_window(limit, limit).unwrap();
        s
    }
}

// Reference dispatch is a straight ordered loop, independent of heaps,
// execution budgets, scheduled IDs and the replayed follow-up chains.
fn verify(case: Case, expected: &[u8], locality: &mut Locality) -> (u64, u128, usize) {
    let mut reference = case.park();
    let mut replay = case.launch();
    let mut ordered = case.launch();
    ordered.prepare_ordered_lane(Field::Far);
    let mut trace = Fingerprinter::new();
    let mut recovery = 0;
    let mut saved = 0;
    for tick in 1..=END {
        reference.service();
        for id in (((tick - 1) % 4) as usize..case.guests).step_by(4) {
            if let Some(offset) = reference.decision_address(id) {
                locality.visit(offset);
                reference.decide(id);
            }
        }
        replay.run_tick();
        ordered.run_tick();
        assert_eq!(ordered.lane_report(), replay.lane_report());
        assert!(
            ordered.world() == &reference,
            "ordered lane diverged at tick {tick}"
        );
        reference.check();
        assert!(
            replay.world() == &reference,
            "simulation diverged at tick {tick}"
        );
        let digest = |p: &Park| {
            let mut fp = Fingerprinter::new();
            p.fingerprint(&mut fp);
            fp.finish()
        };
        let logical = digest(&reference);
        assert_eq!(digest(replay.world()), logical, "tick {tick}");
        trace.write_u64(logical);
        if tick == MID {
            let bytes = replay.save_bytes();
            assert!(ordered.save_bytes() == bytes);
            saved = bytes.len();
            let start = Instant::now();
            let restored = Spine::<Park>::restore(&bytes, Diagnostics::new(Level::Off)).unwrap();
            recovery = start.elapsed().as_micros();
            assert!(restored.save_bytes() == bytes);
            assert_eq!(replay.state_fingerprint(), restored.state_fingerprint());
            replay = restored;
        }
    }
    assert!(
        expected == replay.save_bytes(),
        "checkpoint continuation diverged"
    );
    assert!(ordered.save_bytes() == expected);
    (trace.finish(), recovery, saved)
}

fn run(case: Case, ordered: bool) -> u64 {
    let peak = PeakBytesScope::new();
    let mut s = case.launch();
    let setup = Instant::now();
    if ordered {
        s.prepare_ordered_lane(Field::Far);
    }
    let prepare_ns = setup.elapsed().as_nanos();
    let mut times = [0u128; (END - WARM) as usize];
    let (mut calls, mut near, mut far) = (0, 0, 0);
    let mut max_late = 0;
    let before = s.stats().executed;
    for tick in 1..=END {
        let cursor = s.ledger().len();
        let prior = peak.calls();
        let start = Instant::now();
        s.run_tick();
        let elapsed = start.elapsed().as_nanos();
        if tick > WARM {
            times[(tick - WARM - 1) as usize] = elapsed;
            calls += peak.calls() - prior;
        }
        let lanes = s.lane_report();
        near += u32::from(lanes.near_backlogged);
        far += u32::from(lanes.far_backlogged);
        for event in &s.ledger()[cursor..] {
            max_late = max_late.max(event.executed_tick.as_u64() - event.intended_due.as_u64());
        }
    }
    let high_water = peak.peak();
    drop(peak);
    assert_eq!(calls, 0, "steady-state allocations after warm-up");
    let t = &s.world().totals;
    assert_eq!(
        (near, far, max_late),
        (0, 0, 0),
        "a logical deadline was missed"
    );
    assert_eq!(s.pending_count(), 0);
    assert_eq!(t.exited as usize, case.guests);
    assert!(t.abandoned > 0 && t.wages > 0 && t.completed > 0 && t.edits > 0);
    assert_eq!(t.boarded, t.completed);
    let executed = s.stats().executed - before;
    let bytes = s.save_bytes();
    let mut locality = Locality::new();
    let (trace, recovery, saved) = verify(case, &bytes, &mut locality);
    assert_eq!(executed, locality.accesses + u64::from(END));
    times.sort_unstable();
    let percentile = |p: usize| times[(p * times.len()).div_ceil(100) - 1];
    println!(
        "guests={} side={} dormant={} edit_interval={} prior_records={} modeled_guest_line_misses={}/{} ordered={ordered} prepare_ns={prepare_ns} p50_ns={} p99_ns={} worst_ns={} allocations={} peak_heap_B={} executions={} backlog_ticks_near={} backlog_ticks_far={} late_max={} checkpoint_B={} restore_us={} trace={trace:016x} {t:?}",
        case.guests,
        case.side,
        case.dormant,
        case.edits,
        case.history,
        locality.misses,
        locality.accesses,
        percentile(50),
        percentile(99),
        percentile(100),
        calls,
        high_water,
        executed,
        near,
        far,
        max_late,
        saved,
        recovery
    );
    trace
}

fn main() {
    let (mut matrix, mut ordered) = (false, true);
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--matrix" => matrix = true,
            "--heap" => ordered = false,
            _ => panic!("usage: park_bench [--matrix] [--heap]"),
        }
    }
    for closed in [false, true] {
        routes::Routes::build(closed).check();
    }
    let base = Case {
        guests: 5000,
        side: 256,
        dormant: 64,
        edits: 32,
        history: 0,
    };
    // Boardwalk v1's per-tick digest stream, independently dispatched
    // and checkpoint-replayed. Never derive these pins from the run under test.
    const STANDARD: u64 = 0xad64_e48b_7d6b_4cd9;
    for (guests, expected) in [
        (1000, 0x4975_3326_7a68_1663),
        (5000, STANDARD),
        (10000, 0x69cb_0fbd_e69f_3958),
        (20000, 0x7974_b6a2_be69_bdf8),
    ] {
        assert_eq!(run(Case { guests, ..base }, ordered), expected);
    }
    if matrix {
        for (case, expected) in [
            (Case { side: 4096, ..base }, 0xd9e6_e10a_9fe6_3f50),
            (
                Case {
                    dormant: 65535,
                    ..base
                },
                0xbca5_e0b1_f3ce_6e48,
            ),
            (
                Case {
                    history: 100_000,
                    ..base
                },
                STANDARD,
            ),
            (Case { edits: 8, ..base }, 0x843f_ff7e_cfd9_d3ce),
        ] {
            assert_eq!(run(case, ordered), expected);
        }
    }
}
