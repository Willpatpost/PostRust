#![cfg(feature = "sqlite")]

//! Compare checked saved Play with the legacy derivation on identical in-room
//! scenes, retaining the original out-of-room stress workloads separately.
//! Public sessions record traces, so frame allocations include trace storage.
//! The hub battery measures the live preview and its world vertices separately.

use std::{
    hint::black_box,
    path::PathBuf,
    time::{Duration, Instant},
};

use engine_core::{CameraMode, CameraPose, Fingerprinter, MoveIntent, PlayerState};
use engine_persist::hash::hash_object;
use engine_slice::app::{
    ProjectService,
    play::{FrameOutcome, PlayPhase, PlayReadout, PlaySession},
};

mod common;

const SAMPLE_COUNT: usize = 101;
const WARMUP_FRAMES: usize = 16;
const FRAME_NS: u64 = 16_666_667;

fn frame_duration() -> Duration {
    Duration::from_nanos(FRAME_NS)
}

fn forward_intent() -> MoveIntent {
    MoveIntent {
        forward: 1,
        ..MoveIntent::default()
    }
}

struct Workload {
    name: String,
    root: PathBuf,
    service: Option<ProjectService>,
    authored: Vec<u8>,
    checked: bool,
}

impl Workload {
    fn service(&self) -> &ProjectService {
        self.service.as_ref().expect("workload service is open")
    }

    fn start(&self) -> PlaySession {
        if self.checked {
            self.service().derive_saved_play_instance_checked().unwrap()
        } else {
            self.service().derive_saved_play_instance()
        }
    }

    fn service_mut(&mut self) -> &mut ProjectService {
        self.service.as_mut().expect("workload service is open")
    }
}

impl Drop for Workload {
    fn drop(&mut self) {
        if let Some(service) = self.service.take() {
            let _ = service.close();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

// Six columns of unit boxes, eight rows and three levels. The central
// two-metre aisle stays free for the player and the moving crate.
fn room_slot(index: usize) -> [f32; 3] {
    let x = [-3.5, -2.5, -1.5, 1.5, 2.5, 3.5][index % 6];
    [x, (index / 48) as f32, (index / 6 % 8) as f32 - 3.5]
}

fn workload(name: &str, objects: usize, deep: bool, checked: bool) -> Workload {
    let root = common::temp_root(&format!("play-performance-{name}"));
    let mut service = ProjectService::create(&root.join("project")).unwrap();
    let mut parent = service.object().id;
    service.move_object(parent, [0.0, 0.0, -1.0]).unwrap();
    for index in 1..objects {
        let position = if checked {
            room_slot(index - 1)
        } else {
            [8.0 + (index - 1) as f32 * 0.25, 0.0, 0.0]
        };
        let id = service
            .create_object(format!("{name}-{index}"), position)
            .unwrap();
        if deep {
            // Reparenting preserves the world position.
            service.set_object_parent(id, Some(parent)).unwrap();
            parent = id;
        }
    }
    let authored = service.document().encode();
    Workload {
        name: name.to_owned(),
        root,
        service: Some(service),
        authored,
        checked,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Behavior {
    bytes: Vec<u8>,
    fingerprint: String,
}

#[derive(Debug, Clone, Copy)]
struct Observation {
    outcome: Option<FrameOutcome>,
    presented: PlayerState,
    camera: CameraPose,
    readout: PlayReadout,
    crate_translation: [f32; 3],
}

fn startup_observation(session: &PlaySession) -> Observation {
    Observation {
        outcome: None,
        presented: session.presented(),
        camera: session.camera_pose(),
        readout: session.readout(),
        crate_translation: session.crate_translation(),
    }
}

fn observe_frame(session: &mut PlaySession, intent: MoveIntent) -> Observation {
    let outcome = session.frame(frame_duration(), intent);
    Observation {
        outcome: Some(outcome),
        presented: session.presented(),
        camera: session.camera_pose(),
        readout: session.readout(),
        crate_translation: session.crate_translation(),
    }
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    ns: u128,
    calls: u64,
    peak: u64,
}

fn timed_observation(session: &mut PlaySession, intent: MoveIntent) -> (Sample, Observation) {
    let scope = common::PeakBytesScope::new();
    let start = Instant::now();
    let observation = black_box(observe_frame(session, intent));
    let ns = start.elapsed().as_nanos();
    let calls = scope.calls();
    let peak = scope.peak();
    drop(scope);
    (Sample { ns, calls, peak }, observation)
}

fn push_u8(bytes: &mut Vec<u8>, value: u8) {
    bytes.push(value);
}

fn push_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn push_f32(bytes: &mut Vec<u8>, value: f32) {
    bytes.extend_from_slice(&value.to_bits().to_le_bytes());
}

fn push_triple(bytes: &mut Vec<u8>, value: [f32; 3]) {
    for component in value {
        push_f32(bytes, component);
    }
}

fn push_player(bytes: &mut Vec<u8>, player: PlayerState) {
    push_triple(bytes, player.position);
    push_triple(bytes, player.velocity);
    push_f32(bytes, player.yaw);
    push_f32(bytes, player.pitch);
    push_u8(bytes, u8::from(player.on_ground));
    push_u8(
        bytes,
        match player.camera_mode {
            CameraMode::FirstPerson => 0,
            CameraMode::ThirdPerson => 1,
        },
    );
}

fn push_camera(bytes: &mut Vec<u8>, camera: CameraPose) {
    push_triple(bytes, camera.position);
    push_f32(bytes, camera.yaw);
    push_f32(bytes, camera.pitch);
    push_f32(bytes, camera.roll);
}

fn push_collider(bytes: &mut Vec<u8>, collider: &engine_core::StaticCollider) {
    push_triple(bytes, collider.min);
    push_triple(bytes, collider.max);
}

fn push_payload(bytes: &mut Vec<u8>, tag: &[u8], payload: &[u8]) {
    bytes.extend_from_slice(tag);
    push_u64(bytes, payload.len() as u64);
    bytes.extend_from_slice(payload);
}

fn capture_behavior(session: &PlaySession, observation: &Observation) -> Behavior {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"postrust-play-performance/behavior/1");
    match observation.outcome {
        None => push_u8(&mut bytes, 0),
        Some(FrameOutcome::Advanced { ticks }) => {
            push_u8(&mut bytes, 1);
            push_u64(&mut bytes, ticks);
        }
        Some(FrameOutcome::Exhausted { ticks }) => {
            push_u8(&mut bytes, 2);
            push_u64(&mut bytes, ticks);
        }
    }

    let readout = observation.readout;
    push_u64(&mut bytes, readout.tick);
    push_u64(&mut bytes, readout.outstanding);
    push_u8(
        &mut bytes,
        match readout.phase {
            PlayPhase::Running => 0,
            PlayPhase::Paused => 1,
        },
    );
    push_player(&mut bytes, readout.player);
    push_player(&mut bytes, observation.presented);
    push_camera(&mut bytes, observation.camera);
    push_triple(&mut bytes, observation.crate_translation);

    let dynamics = session.dynamics_state();
    push_payload(&mut bytes, b"dynamics", &dynamics);
    let world = session.collision_world();
    push_u64(&mut bytes, world.colliders().len() as u64);
    for collider in world.colliders() {
        push_collider(&mut bytes, collider);
    }
    match world.bounds() {
        Some(bounds) => {
            push_u8(&mut bytes, 1);
            push_collider(&mut bytes, bounds);
        }
        None => push_u8(&mut bytes, 0),
    }
    push_f32(&mut bytes, world.ground_y());
    push_u8(&mut bytes, u8::from(world.bounds_refused()));

    let mut fingerprinter = Fingerprinter::new();
    session.dynamics().write_fingerprint(&mut fingerprinter);
    push_u64(&mut bytes, fingerprinter.finish());
    let fingerprint = session.fingerprint_hex();
    push_payload(&mut bytes, b"player-trace", fingerprint.as_bytes());
    Behavior { bytes, fingerprint }
}

fn assert_behavior(actual: &Behavior, expected: &Behavior, context: &str) {
    assert_eq!(actual, expected, "{context}");
}

fn print_oracle(workload: &str, phase: &str, behavior: &Behavior) {
    println!(
        "PLAY_PERF_ORACLE workload={workload} phase={phase} sha256={} bytes={} fingerprint={}",
        hash_object(&behavior.bytes).hex(),
        behavior.bytes.len(),
        behavior.fingerprint
    );
}

#[derive(Default)]
struct PhaseReport {
    samples: Vec<Sample>,
}

impl PhaseReport {
    fn record(&mut self, sample: Sample) {
        self.samples.push(sample);
    }

    fn finish(self, workload: &str, phase: &str) -> u128 {
        assert_eq!(self.samples.len(), SAMPLE_COUNT);
        let mut ordered: Vec<u128> = self.samples.iter().map(|sample| sample.ns).collect();
        ordered.sort_unstable();
        let median_ns = ordered[SAMPLE_COUNT / 2];
        let p99_ns = ordered[(SAMPLE_COUNT * 99).div_ceil(100) - 1];
        let allocation_calls: u128 = self
            .samples
            .iter()
            .map(|sample| u128::from(sample.calls))
            .sum();
        let peak_bytes = self
            .samples
            .iter()
            .map(|sample| sample.peak)
            .max()
            .unwrap_or(0);
        println!(
            "PLAY_PERF_SUMMARY workload={workload} phase={phase} samples={SAMPLE_COUNT} median_ns={median_ns} p99_ns={p99_ns} allocation_calls={allocation_calls} peak_bytes={peak_bytes}"
        );
        let samples: Vec<(u128, u64, u64)> = self
            .samples
            .iter()
            .map(|sample| (sample.ns, sample.calls, sample.peak))
            .collect();
        println!("PLAY_PERF_SAMPLES workload={workload} phase={phase} (ns,calls,peak)={samples:?}");
        allocation_calls
    }
}

fn measure_startup(workload: &Workload) {
    let mut report = PhaseReport::default();
    let mut oracle = None;
    for index in 0..SAMPLE_COUNT {
        let scope = common::PeakBytesScope::new();
        let start = Instant::now();
        let session = workload.start();
        let ns = start.elapsed().as_nanos();
        let calls = scope.calls();
        let peak = scope.peak();
        drop(scope);

        let reference = workload.service().derive_saved_play_instance();
        let actual_observation = startup_observation(&session);
        let expected_observation = startup_observation(&reference);
        let actual = capture_behavior(&session, &actual_observation);
        let expected = capture_behavior(&reference, &expected_observation);
        assert_behavior(
            &actual,
            &expected,
            &format!("{} startup sample {index}", workload.name),
        );
        oracle = Some(expected);
        report.record(Sample { ns, calls, peak });
    }
    print_oracle(
        &workload.name,
        "startup",
        &oracle.expect("startup samples produced an oracle"),
    );
    report.finish(&workload.name, "startup");
}

fn measure_first_frame(workload: &Workload) {
    let mut report = PhaseReport::default();
    let mut oracle = None;
    for index in 0..SAMPLE_COUNT {
        let mut session = workload.start();
        let mut reference = workload.service().derive_saved_play_instance();
        let (sample, actual_observation) = timed_observation(&mut session, MoveIntent::default());
        let expected_observation = observe_frame(&mut reference, MoveIntent::default());
        let actual = capture_behavior(&session, &actual_observation);
        let expected = capture_behavior(&reference, &expected_observation);
        assert_behavior(
            &actual,
            &expected,
            &format!("{} first-frame sample {index}", workload.name),
        );
        oracle = Some(expected);
        report.record(sample);
    }
    print_oracle(
        &workload.name,
        "first-frame",
        &oracle.expect("first-frame samples produced an oracle"),
    );
    report.finish(&workload.name, "first-frame");
}

fn measure_steady(workload: &Workload) {
    let mut session = workload.start();
    let mut reference = workload.service().derive_saved_play_instance();
    session.toggle_camera();
    reference.toggle_camera();
    for _ in 0..WARMUP_FRAMES {
        let _ = observe_frame(&mut session, forward_intent());
        let _ = observe_frame(&mut reference, forward_intent());
    }

    let mut report = PhaseReport::default();
    let mut oracle = None;
    for index in 0..SAMPLE_COUNT {
        let (sample, actual_observation) = timed_observation(&mut session, forward_intent());
        let expected_observation = observe_frame(&mut reference, forward_intent());
        let actual = capture_behavior(&session, &actual_observation);
        let expected = capture_behavior(&reference, &expected_observation);
        assert_behavior(
            &actual,
            &expected,
            &format!("{} steady sample {index}", workload.name),
        );
        oracle = Some(expected);
        report.record(sample);
    }
    print_oracle(
        &workload.name,
        "steady",
        &oracle.expect("steady samples produced an oracle"),
    );
    report.finish(&workload.name, "steady");
}

fn measure_paused(workload: &Workload) {
    let mut session = workload.start();
    let mut reference = workload.service().derive_saved_play_instance();
    session.toggle_camera();
    reference.toggle_camera();
    for _ in 0..WARMUP_FRAMES {
        let _ = observe_frame(&mut session, forward_intent());
        let _ = observe_frame(&mut reference, forward_intent());
    }
    session.pause();
    reference.pause();
    for _ in 0..WARMUP_FRAMES {
        let _ = observe_frame(&mut session, MoveIntent::default());
        let _ = observe_frame(&mut reference, MoveIntent::default());
    }
    let baseline_observation = observe_frame(&mut session, MoveIntent::default());
    let baseline = capture_behavior(&session, &baseline_observation);

    let mut report = PhaseReport::default();
    let mut oracle = None;
    for index in 0..SAMPLE_COUNT {
        let (sample, actual_observation) = timed_observation(&mut session, MoveIntent::default());
        let expected_observation = observe_frame(&mut reference, MoveIntent::default());
        assert_eq!(
            actual_observation.outcome,
            Some(FrameOutcome::Advanced { ticks: 0 }),
            "{} paused sample {index} advanced no tick",
            workload.name
        );
        let actual = capture_behavior(&session, &actual_observation);
        let expected = capture_behavior(&reference, &expected_observation);
        assert_behavior(
            &actual,
            &expected,
            &format!("{} paused sample {index}", workload.name),
        );
        assert_eq!(
            actual, baseline,
            "{} paused sample {index} changed the frozen behavior",
            workload.name
        );
        oracle = Some(expected);
        report.record(sample);
    }
    print_oracle(
        &workload.name,
        "paused",
        &oracle.expect("paused samples produced an oracle"),
    );
    let allocation_calls = report.finish(&workload.name, "paused");
    assert_eq!(
        allocation_calls, 0,
        "{} warm paused frames allocated",
        workload.name
    );
}

fn measure_stop_restart(workload: &Workload) {
    let mut report = PhaseReport::default();
    let mut oracle = None;
    for index in 0..SAMPLE_COUNT {
        let mut previous = workload.start();
        for _ in 0..4 {
            let _ = observe_frame(&mut previous, forward_intent());
        }

        let scope = common::PeakBytesScope::new();
        let start = Instant::now();
        drop(previous);
        let mut restarted = workload.start();
        let actual_observation = observe_frame(&mut restarted, MoveIntent::default());
        let ns = start.elapsed().as_nanos();
        let calls = scope.calls();
        let peak = scope.peak();
        drop(scope);

        let mut reference = workload.service().derive_saved_play_instance();
        let expected_observation = observe_frame(&mut reference, MoveIntent::default());
        let actual = capture_behavior(&restarted, &actual_observation);
        let expected = capture_behavior(&reference, &expected_observation);
        assert_behavior(
            &actual,
            &expected,
            &format!("{} stop/restart sample {index}", workload.name),
        );
        let authored = workload.service().document().encode();
        assert_eq!(
            authored.as_slice(),
            workload.authored.as_slice(),
            "{} stop/restart sample {index} changed authored bytes",
            workload.name
        );
        oracle = Some(expected);
        report.record(Sample { ns, calls, peak });
    }
    print_oracle(
        &workload.name,
        "stop-restart",
        &oracle.expect("stop/restart samples produced an oracle"),
    );
    report.finish(&workload.name, "stop-restart");
}

#[test]
fn public_measurements_are_repeatable_and_report_samples() {
    for checked in [false, true] {
        let prefix = if checked { "checked-" } else { "" };
        for (shape, sizes) in [
            ("wide", &[8, 32, 124, 125, 128][..]),
            ("deep", &[8, 32][..]),
        ] {
            for &size in sizes {
                let name = format!("{prefix}{shape}-{size:03}");
                let scene = workload(&name, size, shape == "deep", checked);
                measure_startup(&scene);
                measure_first_frame(&scene);
                measure_steady(&scene);
                measure_paused(&scene);
                measure_stop_restart(&scene);
            }
        }
    }
}

#[test]
fn changed_input_and_signed_zero_are_visible_to_the_oracles() {
    let mut changed = workload("negative-changed-input", 2, false, true);
    let session = changed.start();
    let observation = startup_observation(&session);
    let before = capture_behavior(&session, &observation);
    let before_authored = changed.service().document().encode();
    let first = changed.service().object().id;
    changed
        .service_mut()
        .move_object(first, [0.5, 0.0, -1.0])
        .unwrap();
    let changed_session = changed.start();
    let changed_observation = startup_observation(&changed_session);
    let after = capture_behavior(&changed_session, &changed_observation);
    let after_authored = changed.service().document().encode();
    assert_ne!(before, after, "changed authored input must change behavior");
    assert_ne!(
        before_authored, after_authored,
        "changed authored input must change document bytes"
    );

    let mut signed = workload("negative-signed-zero", 1, false, true);
    let first = signed.service().object().id;
    let before = signed.service().document().encode();
    signed
        .service_mut()
        .move_object(first, [-0.0, 0.0, -1.0])
        .unwrap();
    let after = signed.service().document().encode();
    assert_ne!(before, after, "a signed-zero edit is a real byte change");
    assert_eq!(
        signed.service().object_with(first).unwrap().translation[0].to_bits(),
        (-0.0f32).to_bits()
    );
}
