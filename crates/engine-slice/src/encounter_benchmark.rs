//! Paired GPU workload for the four-adversary encounter. Each half uses the
//! same input script and simulation in this binary. The control draws only
//! the existing arena; the treatment goes through the playable presentation.
//!
//! The input script is the E7 portable benchmark input generator (the
//! owner-adopted handoff-21814363 item 8): its aim deltas are computed on
//! the engine's bit-portable `engine_core::atan2`/`hypot` — the
//! [`INPUT_WORKLOAD_VERSION`] versioned workload — so the script's inputs,
//! the authoritative aim they drive, and the `AimChain` fingerprint are
//! host-independent bits on every platform. The host-math route the script
//! used before E7 is retained as the LABELED LEGACY comparison
//! (`Workload::legacy_inputs`, test-only), and the battery counts its
//! divergence from the generator: the motivating 4,800-tick evidence
//! (Windows host vs glibc `atan2f`/`hypotf`, and reproduced digit-exact by
//! this lane's RED on Linux) measured 806 differing raw-look ticks / 1,354
//! yaw-or-pitch ticks / 0 fire / 0 counters / 0 per-tick world fingerprints
//! with final digests matching — the world digest folds no camera field, so
//! it cannot see aim differences. The `AimChain` per-tick fingerprint is
//! the cross-host comparison artifact that can.

use std::time::{Duration, Instant};

use engine_core::{CameraMode, Fingerprinter, MoveIntent, WeaponId};
use engine_renderer::config::FRAMES_IN_FLIGHT;
use engine_renderer::{
    GeometryStats, PresentModePreference, RenderConfig, Renderer, ValidationPreference,
};
use engine_shell::{DriverPreference, ShellApp, ShellConfig};

use crate::encounter_demo::{
    ADVERSARY_HALF, EncounterConfig, EncounterCounters, EncounterDemo, EncounterPhase, cover_slab,
    encounter_config, encounter_fingerprint_hex,
};
use crate::encounter_frame::EncounterFrame;
use crate::math::percentile;

const EXTENT: (u32, u32) = (1280, 720);
const WARMUP: usize = 120;
const SAMPLES: usize = 480;
const STEP: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// The input workload's version (the E7 versioning law): the script's
/// aim deltas, their tick cadence, the target rotation and the fire
/// policy are a VERSIONED workload, stamped into every `AimChain`
/// artifact the rig and the battery emit. The version moves — and
/// the movement is recorded in DECISIONS — whenever the workload's
/// RESULTS differ from the prior version's (a cross-host difference
/// in the generator's chains included, which would be a determinism
/// defect to investigate, never a silent re-baseline: the world
/// digest `encounter_fingerprint_hex` and every existing pin stay
/// untouched by this lane; a fingerprint re-baseline is an owner
/// decision). v1 is the E7 landing itself: the host-math script with
/// the aim deltas moved onto the engine's bit-portable pair — byte
/// -identical inputs to the prior script wherever the host libm
/// agreed with the engine routes, and host-independent bits
/// everywhere else.
pub const INPUT_WORKLOAD_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Workload {
    Rest,
    Precision,
    Spread,
    Stress,
}

impl Workload {
    fn fixture(self, camera: CameraMode) -> Result<EncounterDemo, String> {
        // Keep all four targets present throughout both halves. Combat
        // resolution, wave activation and ray/cover classification stay live.
        let config = EncounterConfig {
            player_hp: 100_000.0,
            adversary_hp: 100_000.0,
            adversary_speed: 0.35,
            adversary_spawn: [0.0, 0.0, -10.0],
            spread_cooldown_ticks: if self == Self::Stress {
                1
            } else {
                encounter_config().spread_cooldown_ticks
            },
            ..encounter_config()
        };
        let mut demo = EncounterDemo::new_with_config(config);
        demo.driver.set_trace_recording(false);
        demo.driver.state_mut().camera_mode = camera;
        // Walk through both real activation lines. A stationary sample starts
        // here as well, so rest and firing have identical initial geometry.
        for _ in 0..600 {
            if demo.encounter.wave2_activated {
                break;
            }
            demo.tick(
                MoveIntent {
                    forward: 1,
                    ..MoveIntent::default()
                },
                false,
            );
        }
        if !demo.encounter.wave2_activated || demo.spine.world().count() != 4 {
            return Err("benchmark fixture failed to reach both activation waves".into());
        }
        if matches!(self, Self::Spread | Self::Stress) {
            demo.apply_selection(WeaponId::Spread);
        }
        let now = demo.tick_index();
        demo.encounter.presentation.drain(now, |_, _| {});
        Ok(demo)
    }

    /// The E7 portable generator: the aim script's own expression on
    /// the engine's bit-portable pair. This was the INPUTDET
    /// investigation's recorded exposure (the mirror of
    /// `encounter_frame`'s presentation-only look-at): these values
    /// fold into `MoveIntent.look`, `tick` applies them to the
    /// AUTHORITATIVE yaw/pitch, and the fire rays and counters
    /// downstream reach `encounter_fingerprint_hex`. E7 closed it by
    /// moving the script onto `engine_core::atan2`/`hypot` — the
    /// same construction the editor aim seam and the gizmo ring
    /// already consume — so the whole scripted route (generator +
    /// the byte-portable encounter sim) is host-independent bits.
    /// The pre-E7 host-math route is retained as the LABELED LEGACY
    /// comparison (`legacy_inputs`, test-only); the battery counts
    /// its divergence from this generator (the 4,800-tick
    /// digest-blindness evidence class).
    fn inputs(self, frame: usize, demo: &EncounterDemo) -> (MoveIntent, bool) {
        if self == Self::Rest {
            return (MoveIntent::default(), false);
        }
        // Rotate through all four opponents and the slab. Stress changes
        // aim every two ticks, leaving simultaneous effects in the world.
        let dwell = if self == Self::Stress { 2 } else { 37 };
        let index = (frame / dwell) % 5;
        let target = if index == 4 {
            // CA-05 consumer adaptation: the geometry read goes through
            // the accessor (the field is private since the
            // stale-cached-bounds fix).
            cover_slab().center()
        } else {
            let [x, y, z] = demo.spine.world().adversary(index).position;
            [x, y + ADVERSARY_HALF[1], z]
        };
        let [x, y, z] = demo.eye();
        let [dx, dy, dz] = [target[0] - x, target[1] - y, target[2] - z];
        let player = demo.driver.state();
        let intent = MoveIntent {
            look: (
                engine_core::atan2(-dx, -dz) - player.yaw,
                engine_core::atan2(dy, engine_core::hypot(dx, dz)) - player.pitch,
            ),
            ..MoveIntent::default()
        };
        (intent, Self::fire_decision(demo))
    }

    /// LEGACY comparison route (test-only, labeled): the aim script
    /// exactly as authored before E7 — the HOST `atan2`/`hypot` this
    /// generator replaced. Kept so the battery can measure and label
    /// the host route's divergence from the generator on every
    /// platform (the RED witness's census: 806/1,354/0/0/0 on the
    /// motivating comparison, reproduced digit-exact by this lane's
    /// RED on Linux glibc). Never used by the rig.
    #[cfg(test)]
    fn legacy_inputs(self, frame: usize, demo: &EncounterDemo) -> (MoveIntent, bool) {
        if self == Self::Rest {
            return (MoveIntent::default(), false);
        }
        let dwell = if self == Self::Stress { 2 } else { 37 };
        let index = (frame / dwell) % 5;
        let target = if index == 4 {
            cover_slab().center()
        } else {
            let [x, y, z] = demo.spine.world().adversary(index).position;
            [x, y + ADVERSARY_HALF[1], z]
        };
        let [x, y, z] = demo.eye();
        let [dx, dy, dz] = [target[0] - x, target[1] - y, target[2] - z];
        let player = demo.driver.state();
        let intent = MoveIntent {
            look: (
                (-dx).atan2(-dz) - player.yaw,
                dy.atan2(dx.hypot(dz)) - player.pitch,
            ),
            ..MoveIntent::default()
        };
        (intent, Self::fire_decision(demo))
    }

    /// One tick's scripted fire decision: reads only the tick index
    /// and the selected weapon's cooldown state, so it is
    /// host-independent by construction (input accepted on the next
    /// logical tick).
    fn fire_decision(demo: &EncounterDemo) -> bool {
        demo.arsenal.ready_at(demo.arsenal.selected()) <= demo.tick_index() + 1
    }
}

/// The per-tick aim fingerprint chain — the E7 cross-host comparison
/// artifact. `encounter_fingerprint_hex` folds phase, rounds, the six
/// counters, player HP and the adversary spine, but ZERO camera
/// fields: it cannot see an aim difference (the motivating evidence
/// — 1,354 yaw-or-pitch ticks differing with every per-tick world
/// fingerprint equal). This chain folds, for EVERY scripted tick,
/// the raw `MoveIntent.look` input bits, the fire decision, the
/// post-tick authoritative yaw/pitch bits and the six counters, in
/// fixed order on the engine's own `Fingerprinter` — so a cross-host
/// run compares the whole aim trajectory, not just finals, and the
/// per-tick digests locate the first divergence. The
/// [`INPUT_WORKLOAD_VERSION`] is stamped into both the chain domain
/// and every tick digest: a workload whose results differ is a new
/// version, never a silent reset.
///
/// Scope: this is the benchmark input-workload's own evidence
/// artifact (rig + battery). It reads the same authoritative state
/// the world digest reads plus the camera fields that digest omits;
/// it adds no product surface and changes no existing fingerprint.
struct AimChain {
    chain: Fingerprinter,
    /// The per-tick digests, retained in test builds for
    /// first-difference localization (the cross-host comparison's
    /// "where"); the rig folds only the chain digest.
    #[cfg(test)]
    ticks: Vec<String>,
}

impl AimChain {
    fn new() -> Self {
        let mut chain = Fingerprinter::new();
        chain.write_str("engine-slice/encounter-aim-workload/");
        chain.write_u32(INPUT_WORKLOAD_VERSION);
        Self {
            chain,
            #[cfg(test)]
            ticks: Vec::new(),
        }
    }

    /// Folds one workload cell's identity so a multi-cell chain
    /// cannot confuse cells that happen to tick alike.
    #[cfg(test)]
    fn record_cell(&mut self, camera: CameraMode, work: Workload) {
        self.chain.write_u8(match camera {
            CameraMode::FirstPerson => 1,
            CameraMode::ThirdPerson => 2,
        });
        self.chain.write_u8(match work {
            Workload::Rest => 0,
            Workload::Precision => 1,
            Workload::Spread => 2,
            Workload::Stress => 3,
        });
    }

    /// Folds one scripted tick: the raw look input, the fire
    /// decision, and the post-tick authoritative aim + counters.
    fn record(&mut self, demo: &EncounterDemo, intent: &MoveIntent, fire: bool) {
        let mut tick = Fingerprinter::new();
        tick.write_str("engine-slice/encounter-aim-tick/");
        tick.write_u32(INPUT_WORKLOAD_VERSION);
        tick.write_u64(demo.tick_index());
        tick.write_u32(intent.look.0.to_bits());
        tick.write_u32(intent.look.1.to_bits());
        tick.write_u8(u8::from(fire));
        let player = demo.driver.state();
        tick.write_u32(player.yaw.to_bits());
        tick.write_u32(player.pitch.to_bits());
        let counters = demo.encounter.counters;
        tick.write_u32(counters.fires);
        tick.write_u32(counters.hits);
        tick.write_u32(counters.misses);
        tick.write_u32(counters.blocked);
        tick.write_u32(counters.out_of_range);
        tick.write_u32(counters.attacks_taken);
        let hex = tick.finish_hex();
        self.chain.write_str(&hex);
        #[cfg(test)]
        self.ticks.push(hex);
    }

    fn finish_hex(&self) -> String {
        self.chain.finish_hex()
    }

    /// The first differing tick index between two chains recorded
    /// over the same cell sequence (None when they are identical) —
    /// the cross-host comparison's localization.
    #[cfg(test)]
    fn first_difference(&self, other: &AimChain) -> Option<usize> {
        self.ticks
            .iter()
            .zip(&other.ticks)
            .position(|(left, right)| left != right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One lockstep cell comparison: two fresh fixtures driven by two
    /// input routes over the same tick sequence, with the per-tick
    /// census the E7 charter compares across hosts (raw look bits,
    /// post-tick aim bits, fire decisions, counters, per-tick world
    /// fingerprints) recorded into both `AimChain`s.
    struct CellRun {
        look: usize,
        aim: usize,
        fires: usize,
        counters: usize,
        world: usize,
        world_left: Vec<String>,
        world_right: Vec<String>,
        final_left: String,
        final_right: String,
    }

    fn lockstep_cell(
        camera: CameraMode,
        work: Workload,
        mut route_left: impl FnMut(Workload, usize, &EncounterDemo) -> (MoveIntent, bool),
        mut route_right: impl FnMut(Workload, usize, &EncounterDemo) -> (MoveIntent, bool),
        left_chain: &mut AimChain,
        right_chain: &mut AimChain,
    ) -> CellRun {
        let mut left = work.fixture(camera).unwrap();
        let mut right = work.fixture(camera).unwrap();
        left_chain.record_cell(camera, work);
        right_chain.record_cell(camera, work);
        let mut run = CellRun {
            look: 0,
            aim: 0,
            fires: 0,
            counters: 0,
            world: 0,
            world_left: Vec::with_capacity(WARMUP + SAMPLES),
            world_right: Vec::with_capacity(WARMUP + SAMPLES),
            final_left: String::new(),
            final_right: String::new(),
        };
        for index in 0..WARMUP + SAMPLES {
            let (left_intent, left_fire) = route_left(work, index, &left);
            let (right_intent, right_fire) = route_right(work, index, &right);
            run.look += usize::from(
                [left_intent.look.0, left_intent.look.1].map(f32::to_bits)
                    != [right_intent.look.0, right_intent.look.1].map(f32::to_bits),
            );
            run.fires += usize::from(left_fire != right_fire);
            for (demo, intent, fire) in [
                (&mut left, left_intent, left_fire),
                (&mut right, right_intent, right_fire),
            ] {
                let step = demo.advance_frame(STEP, intent, fire);
                assert_eq!(step.executed_ticks, 1);
                assert_eq!(step.outstanding_ticks, 0);
                assert_eq!(demo.encounter.phase, EncounterPhase::Active);
                let now = demo.tick_index();
                demo.encounter.presentation.drain(now, |_, _| {});
            }
            left_chain.record(&left, &left_intent, left_fire);
            right_chain.record(&right, &right_intent, right_fire);
            let left_state = left.driver.state();
            let right_state = right.driver.state();
            run.aim += usize::from(
                [left_state.yaw, left_state.pitch].map(f32::to_bits)
                    != [right_state.yaw, right_state.pitch].map(f32::to_bits),
            );
            let left_world = encounter_fingerprint_hex(&left);
            let right_world = encounter_fingerprint_hex(&right);
            run.world += usize::from(left_world != right_world);
            run.world_left.push(left_world);
            run.world_right.push(right_world);
            run.counters += usize::from(left.encounter.counters != right.encounter.counters);
        }
        run.final_left = encounter_fingerprint_hex(&left);
        run.final_right = encounter_fingerprint_hex(&right);
        run
    }

    /// The generator's full-workload aim chain is byte-identical
    /// across repeated runs (identical inputs produce identical
    /// execution) and matches the pinned chain digest — the
    /// cross-host comparison artifact: every CI leg runs this pin,
    /// so a platform whose generator chain differs fails here (the
    /// E7 charter's "compare per-tick fingerprints across hosts";
    /// a difference is investigated and versioned, never
    /// silently re-pinned).
    #[test]
    fn generator_aim_chain_is_reproducible_and_pinned() {
        let generator =
            |work: Workload, index: usize, demo: &EncounterDemo| work.inputs(index, demo);
        let mut first = AimChain::new();
        let mut second = AimChain::new();
        let mut total = 0;
        for camera in [CameraMode::FirstPerson, CameraMode::ThirdPerson] {
            for work in [
                Workload::Rest,
                Workload::Precision,
                Workload::Spread,
                Workload::Stress,
            ] {
                let run =
                    lockstep_cell(camera, work, generator, generator, &mut first, &mut second);
                assert_eq!(run.look, 0, "the generator's look bits repeat exactly");
                assert_eq!(run.aim, 0, "the driven aim repeats exactly");
                assert_eq!(run.fires, 0);
                assert_eq!(run.counters, 0);
                assert_eq!(run.world, 0);
                assert_eq!(run.final_left, run.final_right);
                total += WARMUP + SAMPLES;
            }
        }
        assert_eq!(total, 4800);
        let first_hex = first.finish_hex();
        let second_hex = second.finish_hex();
        assert_eq!(
            first_hex, second_hex,
            "the full workload's aim chain is byte-identical across runs"
        );
        // MEASURED at this lane's head on Linux glibc (the log
        // retained with the lane's evidence); the engine's
        // byte-portable routes make the pinned chain host-independent
        // — a differing platform fails here, it is never re-pinned.
        assert_eq!(
            first_hex, "294d41058f3de5f8",
            "the pinned full-workload aim chain (workload v{INPUT_WORKLOAD_VERSION})"
        );
    }

    /// The charter's core claim, made structural: a controlled
    /// ulp-class aim difference (the 4,800-tick evidence's
    /// substitution class — every tick's yaw delta shifted one
    /// representable step) is INVISIBLE to the world digest at
    /// every tick AND at the finals, while the aim chain catches
    /// it. This also guards the world digest's scope: if camera
    /// fields ever enter `encounter_fingerprint_hex`, the
    /// per-tick-equal assertion fails — a fingerprint scope change
    /// is an owner-gated re-baseline, never a silent one.
    #[test]
    fn aim_chain_catches_aim_differences_the_world_digest_misses() {
        let generator =
            |work: Workload, index: usize, demo: &EncounterDemo| work.inputs(index, demo);
        let perturbed = |work: Workload, index: usize, demo: &EncounterDemo| {
            let (mut intent, fire) = work.inputs(index, demo);
            intent.look.0 = f32::from_bits(intent.look.0.to_bits() + 1);
            (intent, fire)
        };
        let mut straight = AimChain::new();
        let mut shifted = AimChain::new();
        let mut total = 0;
        for camera in [CameraMode::FirstPerson, CameraMode::ThirdPerson] {
            for work in [
                Workload::Rest,
                Workload::Precision,
                Workload::Spread,
                Workload::Stress,
            ] {
                let run = lockstep_cell(
                    camera,
                    work,
                    generator,
                    perturbed,
                    &mut straight,
                    &mut shifted,
                );
                assert_eq!(
                    run.world, 0,
                    "the world digest misses the aim difference ({camera:?} {work:?})"
                );
                assert_eq!(
                    run.world_left, run.world_right,
                    "every per-tick world fingerprint is equal ({camera:?} {work:?})"
                );
                assert_eq!(
                    run.final_left, run.final_right,
                    "the final digests match ({camera:?} {work:?})"
                );
                assert_eq!(run.fires, 0, "the fire decision reads no aim state");
                total += WARMUP + SAMPLES;
            }
        }
        assert_eq!(total, 4800);
        assert_ne!(
            straight.finish_hex(),
            shifted.finish_hex(),
            "the aim chain catches the aim difference the digest misses"
        );
        assert_eq!(
            straight.first_difference(&shifted).is_some(),
            straight.finish_hex() != shifted.finish_hex()
        );
    }

    /// The LABELED LEGACY comparison: the pre-E7 host-math route
    /// against the generator, over the full 4,800-tick workload —
    /// the lane's RED census in its enduring form. The divergence
    /// counts (look/aim/world) are host-libm facts, PRINTED and
    /// never pinned (this lane's Linux glibc instance: 806/1,354/
    /// 0/0/0, digit-identical to the handoff's motivating
    /// Windows-vs-glibc substitution); the pinned classes are the
    /// structural ones — the fire decision reads no aim state, and
    /// the aim chains differ exactly when the raw look bits do
    /// (a chain that ignored its inputs could not pass this).
    #[test]
    fn legacy_host_math_divergence_is_labeled_and_counted() {
        let generator =
            |work: Workload, index: usize, demo: &EncounterDemo| work.inputs(index, demo);
        let legacy =
            |work: Workload, index: usize, demo: &EncounterDemo| work.legacy_inputs(index, demo);
        let mut generated = AimChain::new();
        let mut host = AimChain::new();
        let (mut look, mut aim, mut fires, mut counters, mut world) = (0, 0, 0, 0, 0);
        let mut total = 0;
        for camera in [CameraMode::FirstPerson, CameraMode::ThirdPerson] {
            for work in [
                Workload::Rest,
                Workload::Precision,
                Workload::Spread,
                Workload::Stress,
            ] {
                let run = lockstep_cell(camera, work, generator, legacy, &mut generated, &mut host);
                println!(
                    "LEGACY camera={camera:?} work={work:?} look={} aim={} fire={} \
                     counters={} per_tick_digest={} final={} vs {}",
                    run.look,
                    run.aim,
                    run.fires,
                    run.counters,
                    run.world,
                    run.final_left,
                    run.final_right
                );
                look += run.look;
                aim += run.aim;
                fires += run.fires;
                counters += run.counters;
                world += run.world;
                total += WARMUP + SAMPLES;
            }
        }
        println!(
            "LEGACY total ticks={total} look={look} aim={aim} fire={fires} \
             counters={counters} per_tick_digest={world} generator_chain={} \
             legacy_chain={} first_difference={:?}",
            generated.finish_hex(),
            host.finish_hex(),
            generated.first_difference(&host)
        );
        assert_eq!(total, 4800, "the census covers the full workload");
        assert_eq!(
            fires, 0,
            "the fire decision reads only tick index and cooldowns — host-independent"
        );
        assert_eq!(
            look > 0,
            generated.finish_hex() != host.finish_hex(),
            "the aim chains differ exactly when the raw look bits do"
        );
    }
}

#[derive(Default)]
struct GeometryTotals {
    scene: u64,
    overlay: u64,
    omitted: u64,
    draws: u64,
    bytes: u64,
    peak_scene: u32,
    peak_overlay: u32,
}

impl GeometryTotals {
    fn add(&mut self, frame: GeometryStats) {
        self.scene += u64::from(frame.scene_drawn);
        self.overlay += u64::from(frame.overlay_drawn);
        self.omitted += u64::from(frame.scene_omitted) + u64::from(frame.overlay_omitted);
        self.draws += u64::from(frame.dynamic_draw_calls);
        self.bytes += frame.uploaded_bytes;
        self.peak_scene = self.peak_scene.max(frame.scene_drawn);
        self.peak_overlay = self.peak_overlay.max(frame.overlay_drawn);
    }
}

fn distribution(samples: &[f64]) -> String {
    if samples.is_empty() {
        return "unavailable".to_string();
    }
    format!(
        "{:.6}/{:.6}/{:.6}",
        percentile(samples, 0.50),
        percentile(samples, 0.95),
        percentile(samples, 0.99)
    )
}

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    tick: u64,
    digest: String,
    counters: EncounterCounters,
    /// The full run's `AimChain` digest — the paired halves now
    /// compare the aim trajectory too, not only the world digest
    /// (which folds no camera field and cannot see an aim
    /// difference).
    aim: String,
}

fn measure(
    app: &mut ShellApp,
    renderer: &mut Renderer,
    workload: Workload,
    camera: CameraMode,
    integrated: bool,
) -> Result<Outcome, String> {
    let mut demo = workload.fixture(camera)?;
    let mut presentation = EncounterFrame::default();
    let mut cpu = Vec::with_capacity(SAMPLES);
    let mut tick_cpu = Vec::with_capacity(SAMPLES);
    let mut preparation = Vec::with_capacity(SAMPLES);
    let mut gpu = Vec::with_capacity(SAMPLES);
    let mut geometry = GeometryTotals::default();
    let mut warm_bytes = 0;
    let mut growths = 0;
    let mut peak_volleys = 0;
    let mut peak_rays = 0;
    let mut previous_bytes = 0;
    let mut warm_counters = EncounterCounters::default();
    let mut aim = AimChain::new();
    let lag = FRAMES_IN_FLIGHT as usize;
    let mut snapshot = engine_shell::InputSnapshot::default();
    // Read the two outstanding timestamps after the last measured submission.
    // The drain submits the final prepared frame without advancing simulation.
    for index in 0..WARMUP + SAMPLES + lag {
        let recording = (WARMUP..WARMUP + SAMPLES).contains(&index);
        let start = Instant::now();
        app.frame_into(&mut snapshot);
        if snapshot.quit_requested || snapshot.minimized || app.window().size_in_pixels() != EXTENT
        {
            return Err("benchmark interrupted by close, minimize, or resize".into());
        }
        if index < WARMUP + SAMPLES {
            let (intent, fire) = workload.inputs(index, &demo);
            let tick_start = Instant::now();
            let step = demo.advance_frame(STEP, intent, fire);
            let tick_ms = tick_start.elapsed().as_secs_f64() * 1_000.0;
            if step.executed_ticks != 1
                || step.outstanding_ticks != 0
                || demo.encounter.phase != EncounterPhase::Active
            {
                return Err(format!(
                    "benchmark fixture diverged at {index}: {step:?} {:?}",
                    demo.encounter.phase
                ));
            }
            let prepare_start = Instant::now();
            // The aim chain records the tick's raw inputs and the
            // post-tick authoritative aim — before either half's
            // presentation path runs, so the arena control and the
            // integrated treatment fold identical evidence.
            aim.record(&demo, &intent, fire);
            if integrated {
                presentation.observe(&mut demo, STEP, |_| {});
                presentation.prepare(&demo, EXTENT);
            } else {
                let now = demo.tick_index();
                demo.encounter.presentation.drain(now, |_, _| {});
                presentation.prepare_base(&demo, EXTENT);
            }
            let prepare_ms = prepare_start.elapsed().as_secs_f64() * 1_000.0;
            let bytes = presentation.scratch_bytes();
            if index + 1 == WARMUP {
                warm_bytes = bytes;
                warm_counters = demo.encounter.counters;
            }
            if recording {
                tick_cpu.push(tick_ms);
                preparation.push(prepare_ms);
                growths += usize::from(bytes > previous_bytes);
                let effects = presentation.visuals.stats();
                peak_volleys = peak_volleys.max(effects.live_volleys);
                peak_rays = peak_rays.max(effects.live_rays);
            }
            previous_bytes = bytes;
        }
        let frame = presentation
            .draw(renderer, None, EXTENT)
            .map_err(|e| e.to_string())?;
        let cpu_ms = start.elapsed().as_secs_f64() * 1_000.0;
        if !frame.presented || frame.recreated || frame.suboptimal {
            return Err(format!(
                "benchmark presentation interrupted at {index}: {frame:?}"
            ));
        }
        if recording {
            cpu.push(cpu_ms);
            geometry.add(frame.geometry);
        }
        if (WARMUP + lag..WARMUP + SAMPLES + lag).contains(&index)
            && let Some(ms) = frame.gpu_render_ms
        {
            gpu.push(ms);
        }
    }
    if !gpu.is_empty() && gpu.len() != SAMPLES {
        return Err(format!(
            "incomplete GPU timestamps: {} of {SAMPLES}",
            gpu.len()
        ));
    }
    let outcome = Outcome {
        tick: demo.tick_index(),
        digest: encounter_fingerprint_hex(&demo),
        counters: demo.encounter.counters,
        aim: aim.finish_hex(),
    };
    let fires = outcome.counters.fires - warm_counters.fires;
    let hits = outcome.counters.hits - warm_counters.hits;
    let cover = outcome.counters.blocked - warm_counters.blocked;
    if workload != Workload::Rest && (fires == 0 || hits == 0 || cover == 0) {
        return Err(format!(
            "workload did not exercise firing, hit, and cover: {outcome:?}"
        ));
    }
    let n = SAMPLES as f64;
    let half = if integrated { "integrated" } else { "arena" };
    println!(
        "case={workload:?} camera={camera:?} presentation={half} frames={SAMPLES} fires={fires} hits={hits} cover={cover} fingerprint={} aim_workload_v{INPUT_WORKLOAD_VERSION}={}",
        outcome.digest, outcome.aim
    );
    println!(
        "  ms p50/p95/p99: frame_cpu={} tick_cpu={} prepare_cpu={} gpu={} gpu_samples={}",
        distribution(&cpu),
        distribution(&tick_cpu),
        distribution(&preparation),
        distribution(&gpu),
        gpu.len()
    );
    println!(
        "  per frame: scene_vertices={:.1} overlay_vertices={:.1} draws={:.2} upload_bytes={:.0} peak_scene={} peak_overlay={} omitted_total={}",
        geometry.scene as f64 / n,
        geometry.overlay as f64 / n,
        geometry.draws as f64 / n,
        geometry.bytes as f64 / n,
        geometry.peak_scene,
        geometry.peak_overlay,
        geometry.omitted
    );
    println!(
        "  retained_vertex_bytes warm={warm_bytes} final={previous_bytes} growth_frames={growths} peak_volleys={peak_volleys} peak_rays={peak_rays} effects_including_warmup={:?} stream={:?}",
        presentation.visuals.stats(),
        demo.encounter.presentation.stats()
    );
    if geometry.omitted > 0 {
        return Err(format!(
            "renderer omitted {} vertices under benchmark workload",
            geometry.omitted
        ));
    }
    Ok(outcome)
}

pub fn run() -> Result<(), String> {
    let shell = ShellConfig {
        title: "Encounter presentation benchmark".into(),
        width: EXTENT.0,
        height: EXTENT.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    };
    let render = RenderConfig {
        present_mode: PresentModePreference::Immediate,
        validation: ValidationPreference::Off,
        ..RenderConfig::default()
    };
    let mut presentation = crate::presentation::Presentation::without_capture(shell, render)?;
    let (app, renderer, _) = presentation.parts();
    renderer.set_overlay_enabled(false);
    let stats = renderer.stats();
    if stats.extent != EXTENT {
        return Err(format!(
            "benchmark needs 1280x720, acquired {:?}",
            stats.extent
        ));
    }
    println!(
        "Encounter paired GPU benchmark | {} | Vulkan {} | present={} | {:?} | debug_assertions={} | validation={}",
        stats.gpu_name,
        stats.api_version,
        stats.present_mode,
        stats.extent,
        cfg!(debug_assertions),
        stats.validation_active
    );
    println!(
        "Same-binary arena control and playable presentation; one fixed 60 Hz tick per frame; {WARMUP} warmup + {SAMPLES} measured per half. No pacing sleep, audio or debug text. Frame CPU includes SDL poll, scripted aim, simulation, preparation, Vulkan wait/submit/present. GPU timestamps cover the render pass. Retained bytes count CPU vertex capacity; allocator traffic is uninstrumented. Input workload v{INPUT_WORKLOAD_VERSION}: the E7 portable generator (engine_core::atan2/hypot) — inputs, aim and the per-tick aim chain are host-independent bits; the paired halves compare world digest, counters AND the aim chain."
    );
    println!(
        "Fixture: four long-lived opponents, 0.35 m/s movement, both waves active; ordinary weapon cooldowns, stress uses one five-ray volley per tick."
    );
    for (camera_index, camera) in [CameraMode::FirstPerson, CameraMode::ThirdPerson]
        .into_iter()
        .enumerate()
    {
        for (index, workload) in [
            Workload::Rest,
            Workload::Precision,
            Workload::Spread,
            Workload::Stress,
        ]
        .into_iter()
        .enumerate()
        {
            // Counterbalance order across workloads and cameras to reduce
            // systematic warm-clock bias.
            let integrated_first = (camera_index + index) % 2 == 1;
            let first = measure(app, renderer, workload, camera, integrated_first)?;
            let second = measure(app, renderer, workload, camera, !integrated_first)?;
            if first != second {
                return Err(format!(
                    "paired simulation mismatch in {camera:?} {workload:?}: {first:?} vs {second:?}"
                ));
            }
            println!("  matched logical outcomes at tick {}", first.tick);
        }
    }
    Ok(())
}
