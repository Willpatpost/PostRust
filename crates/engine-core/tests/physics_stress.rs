//! Scalar reference controls for final-clamp ownership in the existing
//! translation-only dynamics contract. These are not general CCD tests.

use engine_core::dynamics::RESTITUTION_SPEED;
use engine_core::player::SKIN;
use engine_core::{
    BodySpec, CollisionWorld, DynamicsConfig, DynamicsReport, DynamicsWorld, Encoder,
    Fingerprinter, KinematicPusher, StaticCollider,
};

const DT: f32 = 1.0 / 60.0;
const GRAVITY: f32 = 0.0;
const TERMINAL_FALL: f32 = 50.0;
const MOVER_CENTER: [f32; 3] = [0.0, 0.5, 0.0];

#[derive(Clone, Copy)]
enum Target {
    Body { center: [f32; 3], half: [f32; 3] },
    Pusher(KinematicPusher),
}

impl Target {
    fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        match *self {
            Self::Body { center, half } => bounds(center, half),
            Self::Pusher(pusher) => (pusher.min, pusher.max),
        }
    }
}

struct Case {
    name: &'static str,
    walls: Vec<StaticCollider>,
    target: Option<Target>,
    mover_half: [f32; 3],
    mover_velocity: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Static,
    Mover,
}

struct Expected {
    center: [f32; 3],
    velocity: [f32; 3],
    owners: [Option<Owner>; 3],
}

struct Outcome {
    center: [f32; 3],
    velocity: [f32; 3],
    report: DynamicsReport,
    tick: u64,
    body_count: usize,
    contacts_empty: bool,
    fingerprint: String,
    wire_hex: String,
}

fn bounds(center: [f32; 3], half: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (
        [
            center[0] - half[0],
            center[1] - half[1],
            center[2] - half[2],
        ],
        [
            center[0] + half[0],
            center[1] + half[1],
            center[2] + half[2],
        ],
    )
}

fn body(center: [f32; 3], half: [f32; 3], velocity: [f32; 3]) -> BodySpec {
    BodySpec {
        half,
        center,
        velocity,
        mass: 30.0,
        restitution: 0.0,
        friction: 0.0,
    }
}

fn body_target(center: [f32; 3], half: [f32; 3]) -> Target {
    Target::Body { center, half }
}

fn pusher_target(center: [f32; 3], half: [f32; 3]) -> Target {
    let (min, max) = bounds(center, half);
    Target::Pusher(KinematicPusher {
        min,
        max,
        velocity: [0.0; 3],
    })
}

fn wall(min_z: f32, max_z: f32) -> StaticCollider {
    StaticCollider {
        min: [-10.0, 0.0, min_z],
        max: [10.0, 3.0, max_z],
    }
}

fn case(
    name: &'static str,
    walls: Vec<StaticCollider>,
    target: Option<Target>,
    mover_half: [f32; 3],
    mover_velocity: [f32; 3],
) -> Case {
    Case {
        name,
        walls,
        target,
        mover_half,
        mover_velocity,
    }
}

fn cases() -> Vec<Case> {
    let far_wall = wall(-2.25, -2.0);
    let near_wall = wall(-1.0, -0.75);
    let positive_wall = wall(2.0, 2.25);
    let tie_wall = StaticCollider {
        min: [-6.0, 0.0, -1.0],
        max: [-4.0, 3.0, -0.75],
    };
    let y_wall = StaticCollider {
        min: [-6.0, -1.0, -10.0],
        max: [-4.0, -0.75, 10.0],
    };
    let z_wall = StaticCollider {
        min: [4.0, -10.0, -2.25],
        max: [6.0, 10.0, -2.0],
    };
    let ordinary_body = body_target([0.0, 0.5, -1.25], [0.5; 3]);
    let ordinary_pusher = pusher_target([0.0, 0.5, -1.25], [0.5; 3]);

    vec![
        case(
            "static-only",
            vec![far_wall],
            None,
            [0.5; 3],
            [0.0, 0.0, -180.0],
        ),
        case(
            "body-only",
            vec![],
            Some(ordinary_body),
            [0.5; 3],
            [0.0, 0.0, -180.0],
        ),
        case(
            "pusher-only",
            vec![],
            Some(ordinary_pusher),
            [0.5; 3],
            [0.0, 0.0, -180.0],
        ),
        case(
            "body-tighter",
            vec![far_wall],
            Some(ordinary_body),
            [0.5; 3],
            [0.0, 0.0, -180.0],
        ),
        case(
            "pusher-tighter",
            vec![far_wall],
            Some(ordinary_pusher),
            [0.5; 3],
            [0.0, 0.0, -180.0],
        ),
        case(
            "static-tighter",
            vec![near_wall],
            Some(body_target([0.0, 0.5, -2.25], [0.5; 3])),
            [0.5; 3],
            [0.0, 0.0, -180.0],
        ),
        case(
            "equal-face-static-body-tie",
            vec![tie_wall],
            Some(body_target([5.0, 0.5, -1.25], [0.5; 3])),
            [10.0, 0.5, 0.5],
            [0.0, 0.0, -180.0],
        ),
        case(
            "equal-face-static-pusher-tie",
            vec![tie_wall],
            Some(pusher_target([5.0, 0.5, -1.25], [0.5; 3])),
            [10.0, 0.5, 0.5],
            [0.0, 0.0, -180.0],
        ),
        case(
            "positive-z-body-tighter",
            vec![positive_wall],
            Some(body_target([0.0, 0.5, 1.25], [0.5; 3])),
            [0.5; 3],
            [0.0, 0.0, 180.0],
        ),
        case(
            "y-static-then-z-body-tighter-reset",
            vec![y_wall, z_wall],
            Some(body_target([5.0, 0.5, -1.25], [0.5, 10.0, 0.5])),
            [10.0, 0.5, 0.5],
            [0.0, -180.0, -180.0],
        ),
        case(
            "y-static-then-later-axes-reset",
            vec![y_wall],
            None,
            [10.0, 0.5, 0.5],
            [60.0, -180.0, -180.0],
        ),
    ]
}

fn boxes_overlap(a_min: [f32; 3], a_max: [f32; 3], b_min: [f32; 3], b_max: [f32; 3]) -> bool {
    (0..3).all(|axis| a_min[axis] < b_max[axis] && a_max[axis] > b_min[axis])
}

fn reference_face(
    min: [f32; 3],
    max: [f32; 3],
    axis: usize,
    delta: f32,
    target_min: [f32; 3],
    target_max: [f32; 3],
) -> Option<f32> {
    for other in 0..3 {
        if other == axis {
            continue;
        }
        if min[other] >= target_max[other] - SKIN || max[other] <= target_min[other] + SKIN {
            return None;
        }
    }
    if delta > 0.0 && max[axis] <= target_min[axis] {
        Some(target_min[axis] - SKIN - max[axis])
    } else if delta < 0.0 && min[axis] >= target_max[axis] {
        Some(target_max[axis] + SKIN - min[axis])
    } else {
        None
    }
}

fn clamps(face: f32, allowed: f32, delta: f32) -> bool {
    if delta > 0.0 {
        face < allowed
    } else {
        face > allowed
    }
}

fn reference_axis(
    case: &Case,
    min: [f32; 3],
    max: [f32; 3],
    axis: usize,
    delta: f32,
) -> (f32, Option<Owner>) {
    let mut allowed = delta;
    let mut owner = None;
    for wall in &case.walls {
        if let Some(face) = reference_face(min, max, axis, delta, wall.min, wall.max)
            && clamps(face, allowed, delta)
        {
            allowed = face;
            owner = Some(Owner::Static);
        }
    }
    if let Some(target) = case.target {
        let (target_min, target_max) = target.bounds();
        if let Some(face) = reference_face(min, max, axis, delta, target_min, target_max)
            && clamps(face, allowed, delta)
        {
            allowed = face;
            owner = Some(Owner::Mover);
        }
    }
    (allowed, owner)
}

fn static_velocity(velocity: f32) -> f32 {
    if velocity.abs() <= RESTITUTION_SPEED {
        0.0
    } else {
        let restitution = 0.0f32;
        -restitution * velocity
    }
}

fn reference_case(case: &Case) -> Expected {
    let mut center = MOVER_CENTER;
    let mut velocity = case.mover_velocity;
    velocity[1] = (velocity[1] - GRAVITY * DT).max(-TERMINAL_FALL);
    let mut owners = [None, None, None];
    for axis in [1usize, 0, 2] {
        let delta = velocity[axis] * DT;
        if delta == 0.0 {
            continue;
        }
        let (min, max) = bounds(center, case.mover_half);
        let (allowed, owner) = reference_axis(case, min, max, axis, delta);
        center[axis] += allowed;
        if owner == Some(Owner::Static) {
            velocity[axis] = static_velocity(velocity[axis]);
        }
        owners[axis] = owner;
    }
    Expected {
        center,
        velocity,
        owners,
    }
}

fn run(case: &Case) -> Outcome {
    let mut statics = CollisionWorld::new(-100.0);
    assert!(
        statics.bounds().is_none(),
        "no movement bounds in this control"
    );
    assert_eq!(statics.ground_y(), -100.0);
    for wall in &case.walls {
        statics = statics.with_collider(*wall);
    }

    let mut world = DynamicsWorld::new(DynamicsConfig {
        gravity: GRAVITY,
        terminal_fall: TERMINAL_FALL,
    });
    let mover_spec = body(MOVER_CENTER, case.mover_half, case.mover_velocity);
    assert_eq!(mover_spec.mass, 30.0);
    assert_eq!(mover_spec.friction, 0.0);
    assert_eq!(mover_spec.restitution, 0.0);
    let mover = world.add_body(&mover_spec).unwrap();
    let mut pushers = Vec::new();
    if let Some(target) = case.target {
        match target {
            Target::Body { center, half } => {
                let spec = body(center, half, [0.0; 3]);
                assert_eq!(spec.mass, 30.0);
                assert_eq!(spec.friction, 0.0);
                world.add_body(&spec).unwrap();
            }
            Target::Pusher(pusher) => pushers.push(pusher),
        }
    }

    // Prove the one-step setup starts without overlap or depenetration.
    let (mover_min, mover_max) = bounds(MOVER_CENTER, case.mover_half);
    assert!(!statics.box_overlaps(mover_min, mover_max));
    assert!(statics.depenetration(mover_min, mover_max).is_none());
    if let Some(target) = case.target {
        let (target_min, target_max) = target.bounds();
        assert!(!statics.box_overlaps(target_min, target_max));
        assert!(statics.depenetration(target_min, target_max).is_none());
        assert!(!boxes_overlap(mover_min, mover_max, target_min, target_max));
    }

    // Exactly one authoritative step; no second-step momentum assertion.
    let report = world.step(&statics, &pushers, DT);
    let body = world.body(mover).unwrap();
    assert_eq!(body.mass(), 30.0);
    assert_eq!(body.friction(), 0.0);
    assert_eq!(body.half(), case.mover_half);
    let center = body.center();
    let velocity = body.velocity();
    let mut fingerprint = Fingerprinter::new();
    world.write_fingerprint(&mut fingerprint);
    let mut encoder = Encoder::new();
    world.encode(&mut encoder);
    let bytes = encoder.into_bytes();
    let mut wire_hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        wire_hex.push_str(&format!("{byte:02x}"));
    }
    Outcome {
        center,
        velocity,
        report,
        tick: world.tick(),
        body_count: world.bodies().len(),
        contacts_empty: world.contacts().is_empty(),
        fingerprint: fingerprint.finish_hex(),
        wire_hex,
    }
}

fn bits(values: [f32; 3]) -> [u32; 3] {
    values.map(f32::to_bits)
}

#[test]
fn final_clamp_velocity_follows_the_final_owner() {
    let mut disagreements = Vec::new();
    for case in cases() {
        let expected = reference_case(&case);
        let outcome = run(&case);
        println!(
            "CASE={} OWNERS={:?} C_BITS={:?} V_BITS={:?} EXPECTED_C_BITS={:?} EXPECTED_V_BITS={:?} CONTACTS={} IMPULSE_BITS={:08x} FP={} WIRE={}",
            case.name,
            expected.owners,
            bits(outcome.center),
            bits(outcome.velocity),
            bits(expected.center),
            bits(expected.velocity),
            outcome.report.contacts,
            outcome.report.normal_impulse_sum.to_bits(),
            outcome.fingerprint,
            outcome.wire_hex,
        );
        for axis in 0..3 {
            if outcome.center[axis].to_bits() != expected.center[axis].to_bits() {
                disagreements.push(format!(
                    "{} axis {axis}: center bits {:08x}, expected {:08x}",
                    case.name,
                    outcome.center[axis].to_bits(),
                    expected.center[axis].to_bits(),
                ));
            }
            if outcome.velocity[axis].to_bits() != expected.velocity[axis].to_bits() {
                disagreements.push(format!(
                    "{} axis {axis}: velocity bits {:08x}, expected {:08x}",
                    case.name,
                    outcome.velocity[axis].to_bits(),
                    expected.velocity[axis].to_bits(),
                ));
            }
        }
        if outcome.report.contacts != 0 || !outcome.contacts_empty {
            disagreements.push(format!("{}: solver contacts were not empty", case.name));
        }
        if outcome.report.normal_impulse_sum.to_bits() != 0.0f32.to_bits() {
            disagreements.push(format!("{}: normal impulse was not +0.0", case.name));
        }
        if outcome.report.woken != 0 || outcome.report.slept != 0 {
            disagreements.push(format!("{}: wake/sleep accounting changed", case.name));
        }
        if outcome.report.refused.is_some() {
            disagreements.push(format!("{}: step was refused", case.name));
        }
        if outcome.tick != 1 {
            disagreements.push(format!(
                "{}: tick {} was not exactly one",
                case.name, outcome.tick
            ));
        }
        if outcome.report.awake != outcome.body_count {
            disagreements.push(format!("{}: unexpected sleep state", case.name));
        }
    }
    if std::env::var_os("POSTRUST_PHYSICS_MEASURE").is_some() {
        measurement::run_all();
    }
    assert!(
        disagreements.is_empty(),
        "final-clamp control disagreements:\n{}",
        disagreements.join("\n"),
    );
}

mod measurement {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Instant;

    const SAMPLES: usize = 101;

    static ALLOCATION_COUNT: AtomicU64 = AtomicU64::new(0);
    static ALLOCATION_BYTES: AtomicU64 = AtomicU64::new(0);

    thread_local! {
        static IN_WINDOW: Cell<bool> = const { Cell::new(false) };
    }

    fn count_measured(size: usize) {
        IN_WINDOW.with(|measured| {
            if measured.get() {
                ALLOCATION_COUNT.fetch_add(1, Ordering::Relaxed);
                ALLOCATION_BYTES.fetch_add(size as u64, Ordering::Relaxed);
            }
        });
    }

    struct CountingAllocator;

    #[allow(unsafe_code)]
    // SAFETY: every method forwards to the system allocator unchanged and
    // only performs allocation-free, relaxed atomic bookkeeping first.
    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            count_measured(layout.size());
            // SAFETY: forwarded unchanged to the system allocator.
            unsafe { System.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            count_measured(layout.size());
            // SAFETY: forwarded unchanged to the system allocator.
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            count_measured(new_size);
            // SAFETY: forwarded unchanged to the system allocator.
            unsafe { System.realloc(ptr, layout, new_size) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: forwarded unchanged to the system allocator.
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    type Fixture = (DynamicsWorld, CollisionWorld, Vec<KinematicPusher>);

    struct Sample {
        ns: f64,
        events: u64,
        bytes: u64,
        fingerprint: u64,
        wire: Vec<u8>,
    }

    struct Summary {
        median_ns: f64,
        p99_ns: f64,
        median_events: f64,
        p99_events: f64,
        median_bytes: f64,
        p99_bytes: f64,
        oracle: String,
    }

    fn metrics(mut values: Vec<f64>) -> (f64, f64) {
        values.sort_by(|a, b| a.total_cmp(b));
        let median = if values.len() % 2 == 1 {
            values[values.len() / 2]
        } else {
            (values[values.len() / 2 - 1] + values[values.len() / 2]) / 2.0
        };
        // Nearest rank: ceil(0.99 * N), converted from one-based rank to index.
        let rank = (0.99 * values.len() as f64).ceil() as usize;
        (median, values[rank - 1])
    }

    fn measure(name: &str, mut fixture: impl FnMut() -> Fixture) -> Summary {
        let mut samples = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            // Fixture construction and oracle encoding stay outside the window.
            let (mut world, statics, pushers) = fixture();
            ALLOCATION_COUNT.store(0, Ordering::Relaxed);
            ALLOCATION_BYTES.store(0, Ordering::Relaxed);
            IN_WINDOW.with(|measured| measured.set(true));
            let started = Instant::now();
            let report = std::hint::black_box(world.step(&statics, &pushers, DT));
            let elapsed = started.elapsed();
            IN_WINDOW.with(|measured| measured.set(false));
            std::hint::black_box(report);
            let events = ALLOCATION_COUNT.load(Ordering::Relaxed);
            let bytes = ALLOCATION_BYTES.load(Ordering::Relaxed);

            let mut fingerprint = Fingerprinter::new();
            world.write_fingerprint(&mut fingerprint);
            let mut encoder = Encoder::new();
            world.encode(&mut encoder);
            samples.push(Sample {
                ns: elapsed.as_secs_f64() * 1e9,
                events,
                bytes,
                fingerprint: fingerprint.finish(),
                wire: encoder.into_bytes(),
            });
        }

        let (median_ns, p99_ns) = metrics(samples.iter().map(|sample| sample.ns).collect());
        let (median_events, p99_events) =
            metrics(samples.iter().map(|sample| sample.events as f64).collect());
        let (median_bytes, p99_bytes) =
            metrics(samples.iter().map(|sample| sample.bytes as f64).collect());
        let mut oracle = Fingerprinter::new();
        for sample in &samples {
            oracle.write_u64(sample.fingerprint);
            oracle.write_u64(sample.wire.len() as u64);
            oracle.write_bytes(&sample.wire);
        }
        let summary = Summary {
            median_ns,
            p99_ns,
            median_events,
            p99_events,
            median_bytes,
            p99_bytes,
            oracle: oracle.finish_hex(),
        };
        println!(
            "MEASURE={} SAMPLES={} MEDIAN_NS={:.3} P99_NS={:.3} MEDIAN_EVENTS={:.3} P99_EVENTS={:.3} MEDIAN_BYTES={:.3} P99_BYTES={:.3} ORACLE={}",
            name,
            SAMPLES,
            summary.median_ns,
            summary.p99_ns,
            summary.median_events,
            summary.p99_events,
            summary.median_bytes,
            summary.p99_bytes,
            summary.oracle,
        );
        summary
    }

    fn population_fixture(population: usize) -> Fixture {
        let statics = CollisionWorld::new(0.0);
        let mut world = DynamicsWorld::new(DynamicsConfig {
            gravity: 25.0,
            terminal_fall: TERMINAL_FALL,
        });
        for index in 0..population {
            let mut spec = body([3.0 * index as f32, 0.5, 0.0], [0.5; 3], [0.0; 3]);
            spec.friction = 0.4;
            world.add_body(&spec).unwrap();
        }
        (world, statics, Vec::new())
    }

    fn occupied_fixture(colliders: usize) -> Fixture {
        let mut statics = CollisionWorld::new(-100.0).with_collider(wall(-2.25, -2.0));
        for index in 0..colliders - 1 {
            statics = statics.with_collider(StaticCollider::from_base(
                [20.0 + index as f32 * 2.0, 0.0, 0.0],
                1.0,
                1.0,
            ));
        }
        assert_eq!(statics.colliders().len(), colliders);
        let mut world = DynamicsWorld::new(DynamicsConfig {
            gravity: GRAVITY,
            terminal_fall: TERMINAL_FALL,
        });
        world
            .add_body(&body(MOVER_CENTER, [0.5; 3], [0.0, 0.0, -180.0]))
            .unwrap();
        (world, statics, Vec::new())
    }

    pub(super) fn run_all() {
        for population in [1usize, 8, 32, 128] {
            measure(&format!("resting-population-{population}"), || {
                population_fixture(population)
            });
        }
        for colliders in [1usize, 127, 128, 1024] {
            measure(&format!("static-clamp-occupied-cells-{colliders}"), || {
                occupied_fixture(colliders)
            });
        }
    }
}
