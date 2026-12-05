//! perf-w10-audio-callback — the W10 `audio-callback-input` harness
//! (dec2audit.md §8.5's W10 row, §8.2's missing "standalone audio
//! callback timing benchmark", §8.6-1's baseline/oracle layer).
//!
//! THE NAMED GAP THIS CLOSES (AVAILABILITY.md, the d81f120 session):
//! the engine-shell audio batteries are functional coverage only —
//! no release harness measured the callback body's cost
//! distribution, the publication path's lock-held work, or the
//! device boundary's typed degradations. This wrapper measures the
//! REAL surfaces through their real entry points, env-free (this
//! pod has no audio hardware):
//!
//! - trigger ordering + fixed-tick outcomes — the REAL projection
//!   (`engine_core::audio_triggers::project_triggers` /
//!   `trigger_digest`) over a fixed tick schedule, double-run
//!   in-process and byte-compared (digests, counts, overflow map);
//! - callback distributions, drops/steals/voices — the REAL mixer
//!   through the W10 measurement surface
//!   (`engine_shell::audio::AudioCallbackBench`, the identical
//!   `run_callback` body SDL's audio thread runs, boolean-sink
//!   seam), per-cell warm-up + measured samples, RAW samples
//!   printed, the fail-visible counters read through the production
//!   `AudioStats`;
//! - allocations — the callback body under the engine-shell
//!   host-allocation counting seam (`tests/common/host_alloc.rs`,
//!   #[path]-included — one source of truth, no copy), in a RELEASE
//!   build (the debug-only device battery's law, measured at the
//!   measured profile), installed in THIS harness process so the
//!   product binary's allocator is never touched;
//! - lock hold — the atomic publication's submit cost across batch
//!   sizes below, at, and past the ring capacity (the CA-21
//!   admitted-prefix law's cost side), plus the drain's try_lock
//!   DEFERRAL distribution under real producer contention;
//! - unavailable-device behavior — `AudioDevice::try_new` through
//!   `Platform::init(Real)` (this pod: the typed refusal) and the
//!   dummy-driver device path (dispatch-level evidence only —
//!   software cadence, never hardware timing; the real-device
//!   callback-timing arm is OWNER-RIG and the manifest records it
//!   as such). The two device arms run in ONE process, sequentially
//!   Real-then-Dummy — the platform module's documented lifecycle
//!   (dropping a Platform quits SDL and clears the hints, so
//!   sequential shells switch driver modes freely; the reverse
//!   order would trip Real's fail-closed env-hint refusal).
//!
//! THIN BY CONSTRUCTION: no engine behavior is changed and no route
//! is duplicated — every measurement drives production code through
//! the measurement surface the dec2-w10w11 lane added to
//! engine-shell (`audio::bench`, pure forwarding). Workload
//! parameters are fixed INSIDE this route and printed in its own
//! output (the baseline runner's house rule). Exit is nonzero on any
//! determinism divergence, any nonzero allocation window, or any
//! bound-counter mismatch (the harness self-verifies by exit code +
//! its printed verdicts; no CI leg is owed — the count-gate census
//! pins must not move).
//!
//! The estimator is the house shape (`benchmark::report`): sorted
//! samples, median = index n//2 (upper median), p95/p99 =
//! ceil(q·n)-1. Timing fields carry RAW samples (ns) and never
//! fabricated precision; the deterministic arms (projection, mixer
//! cells, submit counters) are double-run in-process and
//! byte-compared; the scheduling-dependent arms (deferral
//! distribution, device windows) are printed as measured records
//! and never compared across runs.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use engine_core::audio_triggers::{
    ActivityObservation, ClassMapping, SoundEmitter, SoundTrigger, TRIGGER_POOL_BOUND,
    TriggerOverflow, project_triggers, trigger_digest,
};
use engine_core::lod::LodLevel;
use engine_core::npc_behavior::NpcId;
use engine_shell::audio::{
    AudioCallbackBench, AudioDevice, AudioError, Listener, MIX_CHUNK_FRAMES, SOUND_CLASS_AMBIENCE,
    SOUND_CLASS_FOOTSTEP, TRIGGER_QUEUE_CAPACITY,
};
use engine_shell::{DriverPreference, Platform};

// The engine-shell host-allocation counting seam, #[path]-included
// from its one source of truth (the identical file the device
// battery's allocation law uses — never a copy). Installing it here
// makes THIS harness process's global allocator the counting
// forwarder; the product binary's allocator is untouched. The seam
// counts on the MEASURING thread only — exactly the thread the
// synchronous callback cells run on.
#[path = "../../../crates/engine-shell/tests/common/host_alloc.rs"]
mod host_alloc_seam;
use host_alloc_seam::HostAllocScope;

/// The fixed tick count of the projection schedule (the workload's
/// horizon; every pattern below derives from `tick` and `i` by
/// integer arithmetic — no RNG, no clocks).
const TICKS: usize = 64;

/// The typical-burst cell's tick (16 observations — the schedule's
/// own burst tick). A `const`, not a `let`: the cell setup closures
/// coerce to `fn` pointers, so they must capture nothing.
const TYPICAL_TICK: usize = 7;

/// Per-cell warm-up callback invocations (excluded from the measured
/// set; the cold/warm separation §8.4 requires, at the invocation
/// level inside one process — the runner's outer protocol keeps the
/// PROCESS-level cold/measured separation).
const WARM_UP: usize = 30;

/// Per-cell measured callback invocations.
const MEASURED: usize = 200;

/// The submit-scaling arm's warm-up submits (drained between
/// submits, so every measured submit sees the ring EMPTY — but each
/// warm-up submit's overflow tail is counted in `triggers_dropped`,
/// exactly like the measured ones).
const SUBMIT_WARM_UP: usize = 10;

/// The submit-scaling arm's measured submits per batch size.
const SUBMIT_MEASURED: usize = 100;

/// The deferral arm's trials under contention.
const DEFERRAL_TRIALS: usize = 50;

/// The recovery window's accepting callbacks after the refused one
/// (the in-file witness's `render_collect` continuation: the bed
/// loops, so the continuation is audible within a bounded window).
const RECOVERY_CALLBACKS: usize = 8;

/// The dummy-driver device-path window (seconds) — dispatch-level
/// evidence only (software cadence, never hardware timing).
const DUMMY_WINDOW: Duration = Duration::from_secs(2);

/// The producer cadence during the dummy-driver window (the 60 Hz
/// tick cadence — the projection publishes once per tick).
const PRODUCER_CADENCE: Duration = Duration::from_nanos(16_666_667);

/// The harness's activity-class vocabulary — POLICY data above the
/// engine (the corner's mapping shape plus the bed class; the table
/// is printed in the output, never implicit). Class 999 appears in
/// the schedule but maps to nothing: the policy table is
/// authoritative and unmapped activity is silence.
const FOOTSTEP_ACTIVITY: u32 = 1;
const AMBIENCE_ACTIVITY: u32 = 2;
const CLASS_MAPPINGS: [ClassMapping; 2] = [
    ClassMapping {
        activity_class: FOOTSTEP_ACTIVITY,
        sound_class: SOUND_CLASS_FOOTSTEP,
    },
    ClassMapping {
        activity_class: AMBIENCE_ACTIVITY,
        sound_class: SOUND_CLASS_AMBIENCE,
    },
];

/// FNV-1a over bytes — the engine's own digest shape
/// (`audio_triggers::trigger_digest`'s constants), restated for the
/// harness's i16 stream digest (the samples are digested as
/// little-endian u16 pairs; identical inputs, identical digest).
fn fnv1a(state: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *state ^= u64::from(byte);
        *state = state.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// The house percentile estimator (`benchmark::report`'s shape):
/// sort, then the ceil(q·n)-1 index; the median is the upper median
/// (index n//2). Returns (min, median, p95, p99, max) in the
/// caller's unit.
fn report_percentiles(samples: &mut [u64]) -> (u64, u64, u64, u64, u64) {
    samples.sort_unstable();
    let n = samples.len();
    let index = |quantile: f64| {
        ((quantile * n as f64).ceil() as usize)
            .saturating_sub(1)
            .min(n - 1)
    };
    (
        samples[0],
        samples[n / 2],
        samples[index(0.95)],
        samples[index(0.99)],
        samples[n - 1],
    )
}

/// One observation of the fixed schedule: the tier cycles
/// Full/Simplified/EventDriven/Dormant (Dormant must NEVER project —
/// the tier gate), the class cycles footstep/ambience/unmapped
/// (unmapped is silence — the policy table is authoritative), and
/// the position derives from integer arithmetic (libm-free,
/// bit-deterministic).
fn observation(tick: usize, index: usize) -> ActivityObservation {
    let tier = match (index + tick) % 4 {
        0 => LodLevel::Full,
        1 => LodLevel::Simplified,
        2 => LodLevel::EventDriven,
        _ => LodLevel::Dormant,
    };
    let activity_class = match (index + 3 * tick) % 8 {
        0..=4 => FOOTSTEP_ACTIVITY,
        5 => AMBIENCE_ACTIVITY,
        _ => 999,
    };
    let position = [
        ((index % 11) as f32) * 0.5 - 2.5,
        0.0,
        (((index + tick) % 7) as f32) * 0.25,
    ];
    ActivityObservation {
        emitter: SoundEmitter::Npc(NpcId(index as u32 + 1)),
        activity_class,
        position,
        tier,
    }
}

/// The fixed per-tick observation count: the ordinary 8-observation
/// tick, a typical 16-burst tick, a dense 96 tick (under the pool
/// bound), and the overflow tick (pool bound + 6 uniform
/// Full/footstep observations — the typed `TriggerOverflow` arm,
/// with the dropped count exactly 6).
fn observation_count(tick: usize) -> usize {
    match tick {
        7 => 16,
        21 => 96,
        42 => TRIGGER_POOL_BOUND + 6,
        _ => 8,
    }
}

/// One tick of the fixed schedule through the REAL projection
/// (`project_triggers` clears `out`, so the buffer is reusable
/// tick-to-tick): returns (kept, digest, dropped).
fn project_tick(tick: usize, out: &mut Vec<SoundTrigger>) -> (usize, u64, u32) {
    let count = observation_count(tick);
    let observations: Vec<ActivityObservation> = (0..count)
        .map(|index| {
            if tick == 42 {
                // The overflow tick's observations are uniform
                // (Full + footstep) so the projection's admitted
                // prefix and refused tail are exact: 64 kept, 6
                // dropped.
                ActivityObservation {
                    emitter: SoundEmitter::Npc(NpcId(index as u32 + 1)),
                    activity_class: FOOTSTEP_ACTIVITY,
                    position: [
                        ((index % 11) as f32) * 0.5 - 2.5,
                        0.0,
                        ((index % 7) as f32) * 0.25,
                    ],
                    tier: LodLevel::Full,
                }
            } else {
                observation(tick, index)
            }
        })
        .collect();
    let dropped = match project_triggers(&observations, &CLASS_MAPPINGS, out) {
        Ok(()) => 0,
        Err(TriggerOverflow { dropped }) => dropped,
    };
    (out.len(), trigger_digest(out), dropped)
}

/// A one-shot footstep at a position (the mixer's per-trigger
/// workload unit).
fn footstep_at(position: [f32; 3]) -> SoundTrigger {
    SoundTrigger {
        class: SOUND_CLASS_FOOTSTEP,
        emitter: SoundEmitter::Npc(NpcId(7)),
        position,
        tier: LodLevel::Full,
    }
}

/// The idempotent looping ambience bed trigger.
fn ambience() -> SoundTrigger {
    SoundTrigger {
        class: SOUND_CLASS_AMBIENCE,
        emitter: SoundEmitter::World(0),
        position: [0.0; 3],
        tier: LodLevel::Full,
    }
}

/// One mixer cell's deterministic record (the surface the in-harness
/// double-run byte-compares: the output digest and every counter;
/// the timing samples are never compared). Every field is a
/// deterministic function of the cell's fixed invocation sequence —
/// including `voices`, the live-voice gauge read after the final
/// invocation: the voice lifetimes are fixed frame counts, so the
/// gauge at an identical invocation count is identical.
#[derive(Clone, PartialEq)]
struct CellRecord {
    output_digest: u64,
    callbacks: u64,
    rejections: u64,
    voices: u32,
    stolen: u64,
    dropped: u64,
    pans_refused: u64,
    allocation_count: u64,
    allocation_bytes: u64,
}

/// Prints one cell's measured block: the percentile line (the house
/// estimator), the RAW samples, the allocation window, the counters,
/// and the output digest.
fn print_cell_block(
    name: &str,
    request: i32,
    warm_up: usize,
    samples: &[u64],
    allocations: (u64, usize),
    stats: &engine_shell::audio::AudioStats,
    digest: u64,
) {
    let mut sorted = samples.to_vec();
    let (min, median, p95, p99, max) = report_percentiles(&mut sorted);
    println!(
        "  cell {name}: request {request} frames · warm-up {warm_up} · measured {}",
        samples.len()
    );
    println!(
        "    callback cost: min {min} / median {median} / p95 {p95} / p99 {p99} / max {max} ns (n={})",
        samples.len()
    );
    println!(
        "    raw_ns: {}",
        samples
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    );
    println!(
        "    allocations (measured window, host-alloc seam): count {} · bytes {}",
        allocations.0, allocations.1
    );
    println!(
        "    counters: callbacks {} · rejections {} · voices {} · stolen {} · dropped {} · pans_refused {}",
        stats.callbacks,
        stats.write_rejections,
        stats.voices_active,
        stats.voices_stolen,
        stats.triggers_dropped,
        stats.pans_refused
    );
    println!("    output digest: {digest:#018x} (fnv-1a over the sink's i16 stream)");
}

/// Runs one mixer cell: fresh real pair, the setup publication, the
/// warm-up pass, then the measured pass (each invocation timed from
/// outside; the allocation scope wraps the measured window only;
/// the sink digests every i16 sample it is offered). Timing is
/// measured, never compared; the record is compared.
fn run_cell(name: &str, request: i32, setup: fn(&AudioCallbackBench)) -> CellRecord {
    let mut bench = AudioCallbackBench::new();
    setup(&bench);
    let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
    let mut sink = |chunk: &[i16]| {
        for &sample in chunk {
            fnv1a(&mut digest, &sample.to_le_bytes());
        }
        true
    };
    for _ in 0..WARM_UP {
        bench.run_callback(request, &mut sink);
    }
    let mut samples = Vec::with_capacity(MEASURED);
    let scope = HostAllocScope::new();
    for _ in 0..MEASURED {
        let started = Instant::now();
        bench.run_callback(request, &mut sink);
        samples.push(started.elapsed().as_nanos() as u64);
    }
    let allocations = scope.totals();
    drop(scope);
    let stats = bench.stats();
    print_cell_block(
        name,
        request,
        WARM_UP,
        &samples,
        allocations,
        &stats,
        digest,
    );
    CellRecord {
        output_digest: digest,
        callbacks: stats.callbacks,
        rejections: stats.write_rejections,
        voices: stats.voices_active,
        stolen: stats.voices_stolen,
        dropped: stats.triggers_dropped,
        pans_refused: stats.pans_refused,
        allocation_count: allocations.0,
        allocation_bytes: allocations.1 as u64,
    }
}

/// The rejected-write cell (the finding-11c witness, measured at the
/// release profile): the sink refuses EVERY put, so each invocation
/// counts exactly one refusal and drops its already-mixed chunk;
/// the recovery window then proves audio flows again through an
/// accepting sink (the bed loops — the continuation is audible
/// within `RECOVERY_CALLBACKS` invocations, the in-file witness's
/// `render_collect` shape). Returns the cell's record and whether
/// the recovery held.
fn run_rejected_write_cell() -> (CellRecord, bool) {
    let mut bench = AudioCallbackBench::new();
    bench.submit(&[ambience()], Listener::default());
    let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
    let mut rejecting = |chunk: &[i16]| {
        for &sample in chunk {
            fnv1a(&mut digest, &sample.to_le_bytes());
        }
        false
    };
    let mut samples = Vec::with_capacity(MEASURED);
    let scope = HostAllocScope::new();
    for _ in 0..MEASURED {
        let started = Instant::now();
        bench.run_callback(512, &mut rejecting);
        samples.push(started.elapsed().as_nanos() as u64);
    }
    let allocations = scope.totals();
    drop(scope);
    let after = bench.stats();
    print_cell_block(
        "rejected-write",
        512,
        0,
        &samples,
        allocations,
        &after,
        digest,
    );
    let record = CellRecord {
        output_digest: digest,
        callbacks: after.callbacks,
        rejections: after.write_rejections,
        voices: after.voices_active,
        stolen: after.voices_stolen,
        dropped: after.triggers_dropped,
        pans_refused: after.pans_refused,
        allocation_count: allocations.0,
        allocation_bytes: allocations.1 as u64,
    };
    // The recovery: a fresh pair, one refused invocation, then a
    // bounded accepting window — audible continuation, no invented
    // second refusal on the recovered pair.
    let mut recovered = AudioCallbackBench::new();
    recovered.submit(&[ambience()], Listener::default());
    recovered.run_callback(512, &mut |_: &[i16]| false);
    let mut audible = false;
    let mut recovery_sink = |chunk: &[i16]| {
        audible |= chunk.iter().any(|&sample| sample != 0);
        true
    };
    for _ in 0..RECOVERY_CALLBACKS {
        recovered.run_callback(512, &mut recovery_sink);
    }
    let recovery_stats = recovered.stats();
    let held = audible
        && recovery_stats.write_rejections == 1
        && recovery_stats.callbacks == 1 + RECOVERY_CALLBACKS as u64;
    println!(
        "    recovery: audible {audible} within {RECOVERY_CALLBACKS} accepting callbacks · refusals {} · callbacks {} (the refused frames are gone; the bed's continuation flows)",
        recovery_stats.write_rejections, recovery_stats.callbacks
    );
    (record, held)
}

/// One mixer cell's fixed shape: the printed name, the requested
/// frame count, and the setup publication (a non-capturing closure
/// coerced to a `fn` pointer — the cells are fixed workload data,
/// never runtime-built).
type CellSpec = (&'static str, i32, fn(&AudioCallbackBench));

fn main() {
    println!(
        "=== W10 audio-callback-input (dec2audit §8.5 W10 — the standalone release timing harness)"
    );
    println!(
        "workload: the REAL trigger projection (engine_core::audio_triggers) over a fixed 64-tick schedule, \
         through the REAL SDL3 device-layer mixer (engine_shell::audio) — the identical run_callback body \
         SDL's audio thread runs, driven through the boolean-sink seam (no device needed); the device \
         boundary itself through AudioDevice::try_new on both driver arms"
    );
    println!(
        "harness: perf-w10-audio-callback (standalone package under scripts/, own workspace root — never a \
         workspace member; release profile, the standing measurement rule; the host-alloc counting seam \
         installed in this harness process only)"
    );
    println!(
        "estimator: sorted samples · median = index n//2 (upper) · p95/p99 = ceil(q·n)-1 (the \
         benchmark::report shape) · raw samples printed per cell (ns)"
    );
    println!("timer: std::time::Instant (Linux CLOCK_MONOTONIC)");
    println!(
        "seed: fixed schedule — every pattern derives from (tick, index) by integer arithmetic; no RNG, \
         no clocks enter the deterministic arms"
    );
    println!(
        "class policy: activity {} → SOUND_CLASS_FOOTSTEP · activity {} → SOUND_CLASS_AMBIENCE · unmapped (999) → silence",
        FOOTSTEP_ACTIVITY, AMBIENCE_ACTIVITY
    );
    let mut failures = 0usize;

    // ------------------------------------------------------------------
    // The projection arm: trigger ordering + fixed-tick outcomes.
    // ------------------------------------------------------------------
    println!("-- section: projection (trigger ordering + fixed-tick outcomes, pure engine-core)");
    let projection_pass = |print: bool| -> (Vec<(usize, u64, u32)>, u64) {
        let mut out = Vec::with_capacity(TRIGGER_POOL_BOUND);
        let mut chain: u64 = 0xcbf2_9ce4_8422_2325;
        let mut per_tick = Vec::with_capacity(TICKS);
        for tick in 0..TICKS {
            let (kept, digest, dropped) = project_tick(tick, &mut out);
            if print {
                println!(
                    "  tick {tick:03}: triggers {kept} · digest {digest:#018x} · dropped {dropped}"
                );
            }
            fnv1a(&mut chain, &(kept as u64).to_le_bytes());
            fnv1a(&mut chain, &digest.to_le_bytes());
            fnv1a(&mut chain, &dropped.to_le_bytes());
            per_tick.push((kept, digest, dropped));
        }
        (per_tick, chain)
    };
    let (first_pass, first_chain) = projection_pass(true);
    println!("  projection chain: {first_chain:#018x} (fnv-1a over per-tick kept|digest|dropped)");
    let (second_pass, second_chain) = projection_pass(false);
    if first_pass == second_pass && first_chain == second_chain {
        println!(
            "  projection double-run: IDENTICAL (per-tick triggers/digests/dropped and the chain)"
        );
    } else {
        println!("  projection double-run: DIVERGED");
        failures += 1;
    }

    // ------------------------------------------------------------------
    // The mixer cells: callback distributions, drops, steals, voice
    // counts, allocations — the identical callback body, boolean-sink
    // seam.
    // ------------------------------------------------------------------
    println!("-- section: mixer callback cells (the identical callback body, boolean-sink seam)");
    println!(
        "  pool bound {TRIGGER_POOL_BOUND} · ring capacity {TRIGGER_QUEUE_CAPACITY} · mix chunk {MIX_CHUNK_FRAMES} frames"
    );
    let cells: Vec<CellSpec> = vec![
        ("idle-silence", 4096, |_| {}),
        ("single-footstep", 4096, |bench| {
            bench.submit(&[footstep_at([5.0, 0.0, 0.0])], Listener::default());
        }),
        ("typical-burst", 4096, |bench| {
            let mut out = Vec::with_capacity(TRIGGER_POOL_BOUND);
            project_tick(TYPICAL_TICK, &mut out);
            bench.submit(&out, Listener::default());
        }),
        ("pool-saturating", 4096, |bench| {
            let burst: Vec<SoundTrigger> = (0..TRIGGER_POOL_BOUND + 6)
                .map(|index| footstep_at([index as f32, 0.0, 0.0]))
                .collect();
            bench.submit(&burst, Listener::default());
        }),
        ("bed-steady", 4096, |bench| {
            bench.submit(&[ambience()], Listener::default());
        }),
        ("bed-plus-pressure", 4096, |bench| {
            let mut batch = vec![ambience()];
            batch
                .extend((0..TRIGGER_POOL_BOUND).map(|index| footstep_at([index as f32, 0.0, 0.0])));
            bench.submit(&batch, Listener::default());
        }),
        ("ring-overflow", 4096, |bench| {
            let burst: Vec<SoundTrigger> = (0..TRIGGER_QUEUE_CAPACITY + 44)
                .map(|index| footstep_at([index as f32, 0.0, 0.0]))
                .collect();
            bench.submit(&burst, Listener::default());
        }),
        ("multi-chunk", (MIX_CHUNK_FRAMES * 5 + 7) as i32, |bench| {
            bench.submit(
                &[ambience(), footstep_at([3.0, 0.0, -2.0])],
                Listener::default(),
            );
        }),
    ];
    let first_records: Vec<CellRecord> = cells
        .iter()
        .map(|(name, request, setup)| run_cell(name, *request, *setup))
        .collect();
    let (rejected_first, recovery_first) = run_rejected_write_cell();
    // The mixer double-run: every cell (and the rejected-write cell)
    // again; the deterministic surface (output digests, counters,
    // allocation windows) must be identical.
    let second_records: Vec<CellRecord> = cells
        .iter()
        .map(|(name, request, setup)| run_cell(name, *request, *setup))
        .collect();
    let (rejected_second, recovery_second) = run_rejected_write_cell();
    if first_records == second_records
        && rejected_first == rejected_second
        && recovery_first
        && recovery_second
    {
        println!(
            "  mixer double-run: IDENTICAL (per-cell output digests, counters, and allocation windows; the recovery held both times; timing never compared)"
        );
    } else {
        println!("  mixer double-run: DIVERGED (or a recovery failed)");
        failures += 1;
    }
    // The bound laws, checked against the measured records (the
    // cells' own expectations — pool/ring/refusal accounting; the
    // allocation windows must be zero: the callback body allocates
    // nothing).
    let saturating = &first_records[3];
    let expected_saturation_steals = 6;
    if saturating.stolen != expected_saturation_steals || saturating.dropped != 0 {
        println!(
            "  bound check FAILED: pool-saturating stole {} (expected {expected_saturation_steals}), dropped {} (expected 0)",
            saturating.stolen, saturating.dropped
        );
        failures += 1;
    }
    let overflow = &first_records[6];
    let expected_overflow_steals = (TRIGGER_QUEUE_CAPACITY - TRIGGER_POOL_BOUND) as u64;
    if overflow.stolen != expected_overflow_steals || overflow.dropped != 44 {
        println!(
            "  bound check FAILED: ring-overflow stole {} (expected {expected_overflow_steals}), dropped {} (expected 44)",
            overflow.stolen, overflow.dropped
        );
        failures += 1;
    }
    if rejected_first.rejections != MEASURED as u64 {
        println!(
            "  bound check FAILED: rejected-write counted {} refusals (expected {MEASURED})",
            rejected_first.rejections
        );
        failures += 1;
    }
    for record in &first_records {
        if record.allocation_count != 0 {
            println!(
                "  bound check FAILED: a mixer cell's measured window counted {} allocations (the callback body must allocate nothing)",
                record.allocation_count
            );
            failures += 1;
        }
    }
    if rejected_first.allocation_count != 0 {
        println!(
            "  bound check FAILED: the rejected-write measured window counted {} allocations",
            rejected_first.allocation_count
        );
        failures += 1;
    }

    // ------------------------------------------------------------------
    // The producer arm: the atomic publication's lock-held work
    // (submit cost across batch sizes; the ring is drained between
    // submits so every measured submit sees the ring EMPTY — the
    // full admitted-prefix copy, the CA-21 law's cost side). The
    // dropped accounting covers the warm-up submits too: each
    // overflow tail is counted exactly like a measured one.
    // ------------------------------------------------------------------
    println!("-- section: producer submit (the atomic publication's lock-held work, cost side)");
    for batch in [
        1usize,
        8,
        TRIGGER_POOL_BOUND,
        TRIGGER_QUEUE_CAPACITY,
        TRIGGER_QUEUE_CAPACITY + 44,
        TRIGGER_QUEUE_CAPACITY * 4,
    ] {
        let mut bench = AudioCallbackBench::new();
        let triggers: Vec<SoundTrigger> = (0..batch)
            .map(|index| footstep_at([index as f32, 0.0, 0.0]))
            .collect();
        let mut drain_sink = |_: &[i16]| true;
        for _ in 0..SUBMIT_WARM_UP {
            bench.submit(&triggers, Listener::default());
            bench.run_callback(64, &mut drain_sink);
        }
        let mut samples = Vec::with_capacity(SUBMIT_MEASURED);
        for _ in 0..SUBMIT_MEASURED {
            let started = Instant::now();
            bench.submit(&triggers, Listener::default());
            samples.push(started.elapsed().as_nanos() as u64);
            bench.run_callback(64, &mut drain_sink);
        }
        let stats = bench.stats();
        let admitted = batch.min(TRIGGER_QUEUE_CAPACITY);
        let expected_dropped =
            ((SUBMIT_WARM_UP + SUBMIT_MEASURED) as u64) * ((batch - admitted) as u64);
        let (min, median, p95, p99, max) = report_percentiles(&mut samples);
        println!(
            "  submit batch {batch}: min {min} / median {median} / p95 {p95} / p99 {p99} / max {max} ns (n={SUBMIT_MEASURED}) · admitted {admitted}/batch · dropped {} (expected {expected_dropped})",
            stats.triggers_dropped
        );
        println!(
            "    raw_ns: {}",
            samples
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        );
        if stats.triggers_dropped != expected_dropped {
            println!(
                "  bound check FAILED: submit batch {batch} dropped {} (expected {expected_dropped})",
                stats.triggers_dropped
            );
            failures += 1;
        }
    }

    // ------------------------------------------------------------------
    // The deferral arm: the drain's try_lock deferral under REAL
    // producer contention (a contender thread hammering the command
    // cell through the real empty-batch publication — the device
    // battery's contender, expressed through production code). The
    // observable: how many callbacks a publication stays queued
    // before a drain wins the cell. SCHEDULING-DEPENDENT: the
    // distribution is a measured record, never compared across runs.
    // ------------------------------------------------------------------
    println!("-- section: drain deferral under contention (try_lock, never blocking)");
    {
        let mut bench = AudioCallbackBench::new();
        let handle = bench.submit_handle();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let contender_stop = std::sync::Arc::clone(&stop);
        let contender = thread::spawn(move || {
            while !contender_stop.load(Ordering::Relaxed) {
                handle.submit(&[], Listener::default());
            }
        });
        let mut histogram = [0usize; 32];
        let mut landings = 0usize;
        for _ in 0..DEFERRAL_TRIALS {
            bench.submit(&[footstep_at([5.0, 0.0, 0.0])], Listener::default());
            let mut deferrals = 0usize;
            while bench.stats().voices_active == 0 {
                bench.run_callback(64, &mut |_: &[i16]| true);
                deferrals += 1;
                if deferrals >= histogram.len() {
                    break;
                }
            }
            if bench.stats().voices_active > 0 {
                histogram[deferrals] += 1;
                landings += 1;
            }
        }
        stop.store(true, Ordering::Relaxed);
        contender.join().expect("the contender finishes");
        let distribution = (0..histogram.len())
            .filter(|&k| histogram[k] > 0)
            .map(|k| format!("{k}×{}", histogram[k]))
            .collect::<Vec<_>>()
            .join(" ");
        let worst = (0..histogram.len())
            .rposition(|k| histogram[k] > 0)
            .map_or(0, |k| k as u64);
        println!(
            "  deferral distribution (callbacks before the publication lands, contender hammering): {distribution} (n={landings} landings of {DEFERRAL_TRIALS} trials)"
        );
        println!(
            "  worst observed deferral: {worst} callbacks (the deferred drain never blocks — it lands on a later period)"
        );
        if landings != DEFERRAL_TRIALS {
            println!(
                "  bound check FAILED: only {landings} of {DEFERRAL_TRIALS} publications landed"
            );
            failures += 1;
        }
    }

    // ------------------------------------------------------------------
    // The device boundary: unavailable-device behavior. This pod has
    // NO audio hardware — the Real arm records the typed refusal
    // (never a crash, never a frame-path impact); the Dummy arm
    // exercises the real SDL audio THREAD with the real mixer at a
    // SOFTWARE cadence (dispatch-level evidence only, never hardware
    // timing — the real-device callback-timing arm is OWNER-RIG).
    // Sequential Real-then-Dummy in one process is the platform
    // module's documented lifecycle (the Real arm's Platform drops
    // at its arm's end: SDL quits, the hint table clears, and the
    // Dummy arm re-initializes freely).
    // ------------------------------------------------------------------
    println!(
        "-- section: device boundary (unavailable-device behavior + the dummy-driver device path)"
    );
    match Platform::init(DriverPreference::Real) {
        Err(reason) => {
            println!(
                "  Platform::init(Real) refused: {reason} — the honest headless record (typed, never a crash)"
            );
        }
        Ok(platform) => match AudioDevice::try_new(&platform) {
            Err(AudioError::NoDevice) => {
                println!(
                    "  Platform(Real) → AudioDevice::try_new → NoDevice (typed silence; this pod enumerates zero playback devices)"
                );
            }
            Err(AudioError::StreamOpen(reason)) => {
                println!(
                    "  Platform(Real) → AudioDevice::try_new → StreamOpen({reason}) — the typed degradation, reason carried"
                );
            }
            Ok(device) => {
                let stats = device.stats();
                println!(
                    "  Platform(Real) → AudioDevice::try_new → OPENED (driver {} · device {} · resident {} B · callbacks {} · worst {} ns) — a real device on this pod, recorded honestly",
                    device.driver(),
                    device.device_name(),
                    device.residency_bytes(),
                    stats.callbacks,
                    stats.worst_callback_ns
                );
            }
        },
    }
    match Platform::init(DriverPreference::Dummy) {
        Err(reason) => {
            println!(
                "  Platform::init(Dummy) refused: {reason} — the honest record (SHELL-02: a competing hint or environment owns the driver)"
            );
            failures += 1;
        }
        Ok(platform) => match AudioDevice::try_new(&platform) {
            Err(error) => {
                println!(
                    "  Platform(Dummy) → AudioDevice::try_new → {error} — the typed degradation, recorded honestly"
                );
                failures += 1;
            }
            Ok(mut device) => {
                println!(
                    "  Platform(Dummy) → AudioDevice::try_new → opened (driver {} · device {})",
                    device.driver(),
                    device.device_name()
                );
                let started = Instant::now();
                let mut cadence_tick = 0usize;
                let mut out = Vec::with_capacity(TRIGGER_POOL_BOUND);
                let mut stats_samples = 0usize;
                let mut last_sample = started;
                while started.elapsed() < DUMMY_WINDOW {
                    project_tick(cadence_tick % TICKS, &mut out);
                    device.submit_triggers(&out, Listener::default());
                    cadence_tick += 1;
                    thread::sleep(PRODUCER_CADENCE);
                    if last_sample.elapsed() >= Duration::from_millis(200) {
                        stats_samples += 1;
                        last_sample = Instant::now();
                    }
                }
                let stats = device.stats();
                println!(
                    "  dummy-driver window: {:.1} s at the 60 Hz producer cadence ({} ticks published) · stats samples {stats_samples}",
                    DUMMY_WINDOW.as_secs_f64(),
                    cadence_tick
                );
                println!(
                    "  dummy-driver counters: callbacks {} · worst_callback_ns {} · write_rejections {} · voices {} · stolen {} · dropped {} · pans_refused {}",
                    stats.callbacks,
                    stats.worst_callback_ns,
                    stats.write_rejections,
                    stats.voices_active,
                    stats.voices_stolen,
                    stats.triggers_dropped,
                    stats.pans_refused
                );
                println!(
                    "  honesty: the dummy driver is a SOFTWARE cadence — dispatch-level device-path evidence only, never hardware timing; the real-device callback-timing arm is OWNER-RIG (recorded as an owner-rig manifest field)"
                );
                if stats.callbacks == 0 {
                    println!(
                        "  bound check FAILED: the dummy audio thread ran zero callbacks in the window"
                    );
                    failures += 1;
                }
            }
        },
    }

    // ------------------------------------------------------------------
    // The harness memory census (corroborates the runner's outer
    // /proc sampler; the mixer's counted residency is the device
    // layer's own constant bound).
    // ------------------------------------------------------------------
    println!("-- section: harness memory census");
    {
        let bench = AudioCallbackBench::new();
        let (resident, vmhwm) = memory_census();
        println!(
            "  memory (harness census): resident {} / VmHWM {} KiB · mixer resident bytes {} (the counted constant)",
            resident.map_or_else(
                || "unmeasured on this platform".to_owned(),
                |v| v.to_string()
            ),
            vmhwm.map_or_else(
                || "unmeasured on this platform".to_owned(),
                |v| v.to_string()
            ),
            bench.resident_bytes()
        );
    }

    if failures == 0 {
        println!(
            "exit gates: PASS (projection double-run · mixer double-run · allocation windows zero · pool/ring/refusal bounds exact · device arms typed)"
        );
    } else {
        println!("exit gates: {failures} FAILURE(S)");
        std::process::exit(1);
    }
}

/// Resident set in KiB and the peak VmHWM in KiB, Linux only — the
/// honesty rule: `None` is reported as "unmeasured on this
/// platform", never omitted silently.
fn memory_census() -> (Option<u64>, Option<u64>) {
    let resident = std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|statm| {
            let mut fields = statm.split_whitespace();
            fields.next()?;
            let pages: u64 = fields.next()?.parse().ok()?;
            Some(pages * 4096 / 1024)
        });
    let vmhwm = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("VmHWM:"))
                .and_then(|value| value.trim_end_matches("kB").trim().parse::<u64>().ok())
        });
    (resident, vmhwm)
}
