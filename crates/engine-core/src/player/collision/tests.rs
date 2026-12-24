use super::*;
use crate::player::*;

// -----------------------------------------------------------------
// P2 L5 — the static broad phase battery (the design's L5
// acceptance row: exhaustive small-world equivalence, ties
// explicit, the gate boundary, the fail-closed domains, and the
// scaling evidence).
// -----------------------------------------------------------------

/// A deterministic xorshift64* stream for fixture generation
/// (std-only, seeded per world, so every run of the battery
/// builds the IDENTICAL population — the no-RNG discipline
/// applied to tests).
struct FixtureRng(u64);

impl FixtureRng {
    fn next_u32(&mut self) -> u32 {
        debug_assert!(self.0 != 0, "a zero state would freeze the stream");
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as u32
    }

    /// [0, 1) at 24-bit granularity.
    fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// One fixture placement: a jittered lattice over ±60 m (dense
/// enough for real candidate sets), carrying the adversarial
/// placement classes the broad phase must survive — every 7th
/// base lands EXACTLY on cell boundaries (multiples of
/// [`GRID_CELL_SIZE`], the floor-edge class), and every 13th
/// stretches ~8× farther out (sparse cells, mostly-empty walks).
fn fixture_base(rng: &mut FixtureRng, index: usize) -> [f32; 3] {
    let lattice = 3.0;
    let x = (rng.range(-60.0, 60.0) / lattice).round() * lattice;
    let z = (rng.range(-60.0, 60.0) / lattice).round() * lattice;
    let y = if index.is_multiple_of(4) {
        0.0
    } else {
        rng.range(0.0, 3.0)
    };
    if index % 13 == 5 {
        [x * 8.0, y, z * 8.0]
    } else if index.is_multiple_of(7) {
        [
            (x / GRID_CELL_SIZE).round() * GRID_CELL_SIZE,
            y,
            (z / GRID_CELL_SIZE).round() * GRID_CELL_SIZE,
        ]
    } else {
        [x, y, z]
    }
}

/// A deterministic mixed fixture world: `aabb_count` axis-aligned
/// boxes plus `rotated_count` yaw-rotated prisms, with inverted
/// literals (every 11th — the linear narrow phases consult
/// inverted intervals too, so the grid must cover the sorted
/// span), yaw-0 rotated colliders (every 5th — exact sin/cos, the
/// exact-tie-capable class), and arbitrary yaws elsewhere.
fn fixture_world(seed: u64, aabb_count: usize, rotated_count: usize) -> CollisionWorld {
    let mut rng = FixtureRng(seed);
    let mut world = CollisionWorld::new(0.0);
    for index in 0..aabb_count {
        let base = fixture_base(&mut rng, index);
        let footprint = rng.range(0.4, 3.0);
        let height = rng.range(0.3, 4.0);
        if index % 11 == 3 {
            let min = [
                base[0] - footprint / 2.0,
                base[1],
                base[2] - footprint / 2.0,
            ];
            let max = [
                base[0] + footprint / 2.0,
                base[1] + height,
                base[2] + footprint / 2.0,
            ];
            world = world.with_collider(StaticCollider { min: max, max: min });
        } else {
            world = world.with_box(base, footprint, height);
        }
    }
    for index in 0..rotated_count {
        let base = fixture_base(&mut rng, index + aabb_count);
        let footprint = rng.range(0.4, 2.5);
        let height = rng.range(0.3, 3.0);
        let yaw = if index.is_multiple_of(5) {
            0.0
        } else {
            rng.range(-3.1, 3.1)
        };
        world = world.with_rotated_collider(RotatedCollider::from_base_yaw(
            base,
            footprint,
            rng.range(0.4, 2.5),
            height,
            yaw,
        ));
    }
    world
}

/// Forces the broad phase on (building the grid from the current
/// lists, regardless of the gate) or off — the battery's control:
/// the SAME collider set through both paths must produce
/// bit-identical results. Returns whether the grid is active
/// after the call (a poisoned world cannot be forced on).
fn force_broad_phase(world: &mut CollisionWorld, on: bool) -> bool {
    if on {
        match build_static_grid(&world.colliders, &world.rotated, world.moving) {
            Some(grid) => {
                world.grid = BroadPhase::Grid(grid);
                true
            }
            None => {
                world.grid = BroadPhase::Unusable;
                false
            }
        }
    } else {
        world.grid = BroadPhase::Off;
        false
    }
}

/// Bit-level equality — the battery's claim IS bit-identity, so
/// even NaN results compare by their bit patterns.
fn same_f32(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits()
}

fn same_option_f32(a: Option<f32>, b: Option<f32>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same_f32(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn same_option_vec3(a: Option<[f32; 3]>, b: Option<[f32; 3]>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.iter().zip(b.iter()).all(|(a, b)| same_f32(*a, *b)),
        (None, None) => true,
        _ => false,
    }
}

fn same_sweep(a: (f32, bool), b: (f32, bool)) -> bool {
    same_f32(a.0, b.0) && a.1 == b.1
}

/// The L5 equivalence battery (the design's L5 acceptance row):
/// for fixture populations BELOW and ABOVE the gate, every query
/// arm through the grid path vs the exact linear path on the
/// IDENTICAL collider set — bit-for-bit, ties included. The
/// below-gate arm force-activates the grid (the gate otherwise
/// keeps those worlds linear); the above-gate arm force-disables
/// it on the control clone. Query placements mix pseudo-random
/// street points, collider-interior spawns (real depenetration
/// pushes), face-adjacent sweeps, and both segment regimes of the
/// [`GRID_CELL_WASTE_FACTOR`] guard (the 1000+100 population
/// lifts the crossover so the long diagonal runs the GRID arm).
#[test]
fn broad_phase_equivalence_battery() {
    let config = PlayerConfig::default();
    for (aabb_count, rotated_count) in [(40usize, 17usize), (96, 31), (150, 40), (1000, 100)] {
        for seed in [0x5EED_0001u64, 0x5EED_0010, 0x5EED_0110] {
            let world = fixture_world(seed, aabb_count, rotated_count);
            let mut linear = world.clone();
            force_broad_phase(&mut linear, false);
            let mut grid = world.clone();
            let grid_active = force_broad_phase(&mut grid, true);
            assert!(
                grid_active,
                "seed {seed}: the fixture must be grid-usable \
                 (every AABB finite and in-domain)"
            );
            let label = format!("{aabb_count}+{rotated_count} @ {seed}");

            // The same broad-phase decision must preserve complete
            // paths, including any blocked endpoints and tie breaks.
            let mut routes = crate::navigation::GroundRoutes::new([-6.0; 2], 1.0, [13; 2]).unwrap();
            let expected = routes
                .find(&linear, &config, [0, 0], [12, 12])
                .map(<[_]>::to_vec);
            let visited = routes.visited();
            let actual = routes.find(&grid, &config, [0, 0], [12, 12]);
            assert_eq!(actual, expected.as_deref().map_err(|e| *e), "{label}");
            assert_eq!(routes.visited(), visited);

            // Pseudo-random street placements, player-sized boxes.
            let mut rng = FixtureRng(seed ^ 0x9E37_79B9_7F4A_7C15);
            for query in 0..48 {
                let base = fixture_base(&mut rng, query);
                let (min, max) = player_box(base, &config);
                assert_eq!(
                    grid.box_overlaps(min, max),
                    linear.box_overlaps(min, max),
                    "box_overlaps {label} q{query}"
                );
                assert!(
                    same_option_vec3(grid.depenetration(min, max), linear.depenetration(min, max)),
                    "depenetration {label} q{query}"
                );
                for axis in 0..3 {
                    for delta in [0.2, 1.7, -0.3, -9.0, 55.0, -55.0] {
                        assert!(
                            same_sweep(
                                grid.sweep_axis(min, max, axis, delta),
                                linear.sweep_axis(min, max, axis, delta)
                            ),
                            "sweep_axis {label} q{query} a{axis} d{delta}"
                        );
                    }
                }
                // Segments from the query base: a short
                // camera-like ray and a long cross-world diagonal
                // (which guard regime depends on the population),
                // each at three margins.
                for (to, kind) in [
                    ([base[0] + 4.5, base[1] + 0.3, base[2] - 1.2], "short"),
                    (
                        [base[0] + 120.0, base[1] + 0.5, base[2] - 120.0],
                        "diagonal",
                    ),
                ] {
                    for margin in [0.0, CAMERA_MARGIN, 0.75] {
                        assert!(
                            same_option_f32(
                                grid.segment_hit(base, to, margin),
                                linear.segment_hit(base, to, margin)
                            ),
                            "segment_hit {kind} {label} q{query} m{margin}"
                        );
                    }
                }
            }

            // Collider-interior spawns: overlapping boxes, real
            // depenetration pushes, and face-adjacent sweeps.
            for (index, col) in world.colliders().iter().enumerate().step_by(3) {
                let center = [
                    (col.min[0] + col.max[0]) / 2.0,
                    (col.min[1] + col.max[1]) / 2.0,
                    (col.min[2] + col.max[2]) / 2.0,
                ];
                let (min, max) = player_box(center, &config);
                assert!(
                    same_option_vec3(grid.depenetration(min, max), linear.depenetration(min, max)),
                    "interior depenetration {label} c{index}"
                );
                assert_eq!(
                    grid.box_overlaps(min, max),
                    linear.box_overlaps(min, max),
                    "interior box_overlaps {label} c{index}"
                );
                let mut face = col.max;
                face[0] += SKIN * 4.0; // just past the +X face
                let (min, max) = player_box(face, &config);
                for delta in [0.5, -0.5] {
                    assert!(
                        same_sweep(
                            grid.sweep_axis(min, max, 0, delta),
                            linear.sweep_axis(min, max, 0, delta)
                        ),
                        "face sweep {label} c{index} d{delta}"
                    );
                }
            }
            for (index, col) in world.rotated().iter().enumerate().step_by(2) {
                // CA-05 consumer adaptation: the geometry read goes
                // through the accessor (the field is private since
                // the stale-cached-bounds fix).
                let (min, max) = player_box(col.center(), &config);
                assert!(
                    same_option_vec3(grid.depenetration(min, max), linear.depenetration(min, max)),
                    "rotated-interior depenetration {label} r{index}"
                );
            }
        }
    }
}

/// The exact mathematical-tie classes (the design's L5
/// discriminating tests): equal-magnitude depenetration pushes
/// from DIFFERENT colliders — an observable tie, because the
/// winning push DIRECTION differs — plus the rotated-list
/// symmetric tie at yaw 0 (exact sin/cos, so the magnitudes are
/// bit-equal) and the equal-face sweep tie. The first candidate
/// in insertion order must win on BOTH paths.
#[test]
fn broad_phase_mathematical_ties_resolve_identically() {
    // Two walls flanking a centered player box: wall X (x ∈
    // [−2, −0.1], spanning z) yields a +X push of −0.1 + SKIN +
    // 0.35; wall Z (z ∈ [−2, −0.1], spanning x) yields a +Z push
    // of the SAME expression over the SAME values — bit-equal
    // magnitudes. Whichever wall was inserted FIRST wins.
    let tie_world = |z_first: bool| {
        let wall_x = StaticCollider {
            min: [-2.0, 0.0, -2.0],
            max: [-0.1, 3.0, 2.0],
        };
        let wall_z = StaticCollider {
            min: [-2.0, 0.0, -2.0],
            max: [2.0, 3.0, -0.1],
        };
        let (first, second) = if z_first {
            (wall_z, wall_x)
        } else {
            (wall_x, wall_z)
        };
        let mut world = CollisionWorld::new(0.0).with_collider(first);
        // Padding to the gate (distant colliders, never
        // interacting): the GRID arm runs.
        for i in 0..GRID_COLLIDER_GATE - 2 {
            world = world.with_box([400.0 + i as f32 * 4.0, 0.0, 400.0], 0.5, 0.5);
        }
        world.with_collider(second)
    };
    let (min, max) = ([-0.35, 0.0, -0.35], [0.35, 1.7, 0.35]);
    for (z_first, expected_axis, label) in [(false, 0usize, "X-first"), (true, 2, "Z-first")] {
        let world = tie_world(z_first);
        assert!(
            matches!(world.grid, BroadPhase::Grid(_)),
            "{label}: the grid arm is active"
        );
        let mut linear = world.clone();
        force_broad_phase(&mut linear, false);
        let grid_push = world.depenetration(min, max).expect("the overlap resolves");
        let linear_push = linear
            .depenetration(min, max)
            .expect("the overlap resolves");
        assert!(
            same_option_vec3(Some(grid_push), Some(linear_push)),
            "{label}: the tie resolves identically"
        );
        let other = if expected_axis == 0 { 2 } else { 0 };
        assert!(
            linear_push[expected_axis] > 0.0 && linear_push[other] == 0.0 && linear_push[1] == 0.0,
            "{label}: the FIRST wall's push wins the tie: {linear_push:?}"
        );
    }

    // The rotated-list symmetric tie at yaw 0: two identical
    // prisms flanking the player at ±1.05 — bit-equal local-X
    // depths (0.35 + 0.75 − 1.05 + SKIN), opposite directions.
    // The LOWER rotated index wins (the AABB padding has no
    // overlap here, so the rotated arm owns the tie).
    let flank =
        |center_x: f32| RotatedCollider::new([center_x, 1.5, 0.0], [0.75, 1.5, 2.0], 0.0).unwrap();
    let mut rotated_world = CollisionWorld::new(0.0)
        .with_rotated_collider(Some(flank(-1.05)))
        .with_rotated_collider(Some(flank(1.05)));
    for i in 0..GRID_COLLIDER_GATE - 2 {
        rotated_world = rotated_world.with_box([400.0 + i as f32 * 4.0, 0.0, 400.0], 0.5, 0.5);
    }
    assert!(matches!(rotated_world.grid, BroadPhase::Grid(_)));
    let mut linear = rotated_world.clone();
    force_broad_phase(&mut linear, false);
    let grid_push = rotated_world
        .depenetration(min, max)
        .expect("the flanks overlap");
    let linear_push = linear.depenetration(min, max).expect("the flanks overlap");
    assert!(same_option_vec3(Some(grid_push), Some(linear_push)));
    assert!(
        linear_push[0] > 0.0 && linear_push[1] == 0.0 && linear_push[2] == 0.0,
        "the first rotated flank wins the tie: {linear_push:?}"
    );

    // The equal-face sweep tie (value-identical by nature — both
    // walls clamp to the same allowed — but pinned): two walls at
    // the same x-plane in different z bands, both straddling the
    // player's z extent.
    let mut sweep_world = CollisionWorld::new(0.0).with_collider(StaticCollider {
        min: [3.0, 0.0, -2.0],
        max: [5.0, 3.0, 0.1],
    });
    for i in 0..GRID_COLLIDER_GATE - 2 {
        sweep_world = sweep_world.with_box([400.0 + i as f32 * 4.0, 0.0, 400.0], 0.5, 0.5);
    }
    sweep_world = sweep_world.with_collider(StaticCollider {
        min: [3.0, 0.0, -0.1],
        max: [5.0, 3.0, 2.0],
    });
    let mut linear = sweep_world.clone();
    force_broad_phase(&mut linear, false);
    let (grid_allowed, grid_hit) = sweep_world.sweep_axis(min, max, 0, 10.0);
    let (linear_allowed, linear_hit) = linear.sweep_axis(min, max, 0, 10.0);
    assert!(same_sweep(
        (grid_allowed, grid_hit),
        (linear_allowed, linear_hit)
    ));
    assert!(grid_hit && same_f32(grid_allowed, 3.0 - SKIN - 0.35));
}

/// The gate boundary (the L5 acceptance row): at 127 total
/// colliders the world is below the gate (the exact linear path);
/// the 128th push ACTIVATES the grid; the 129th keeps it
/// (incremental insertion). A refused rotated collider never
/// counts toward the gate. And the switch is behavior-invisible:
/// the AT-gate world answers bit-identically to its forced-linear
/// clone — the design's "at the threshold, the switch is correct"
/// in both directions.
#[test]
fn broad_phase_gate_boundary() {
    // Install before, at and after activation, then move through
    // disjoint cells. A stale grid entry can neither hide a new hit
    // nor leave a ghost in the previous cell.
    for n in [0, GRID_COLLIDER_GATE - 1, GRID_COLLIDER_GATE + 1] {
        let mut world = CollisionWorld::new(0.0);
        for i in 0..=GRID_COLLIDER_GATE + 1 {
            if i == n {
                world.set_moving_box(StaticCollider::from_base([0.0; 3], 1.0, 2.0));
            }
            world = world.with_box([i as f32, 0.0, 50.0], 1.0, 2.0);
        }
        for x in [-20.0, 20.0, -60.0] {
            let old = world.colliders()[n];
            let new = StaticCollider::from_base([x, 0.0, 0.0], 1.0, 2.0);
            world.set_moving_box(new);
            assert!(!world.box_overlaps(old.min, old.max));
            assert!(world.box_overlaps(new.min, new.max));
            assert_eq!(
                world.segment_hit([x, 1.0, 1.0], [x, 1.0, -1.0], 0.0),
                Some(0.25)
            );
            assert_eq!(
                world.grid_candidates(new.min, new.max).unwrap().as_slice(),
                &[(false, n as u32)]
            );
        }
    }
    let config = PlayerConfig::default();
    let mut below = CollisionWorld::new(0.0);
    for i in 0..64 {
        below = below.with_box(
            [
                (i % 8) as f32 * 3.0 - 10.0,
                0.0,
                (i / 8) as f32 * 3.0 - 10.0,
            ],
            1.0,
            2.0,
        );
    }
    for i in 0..63 {
        below = below.with_rotated_collider(RotatedCollider::from_base_yaw(
            [(i % 7) as f32 * 3.0 - 9.0, 0.0, (i / 7) as f32 * 3.0 - 9.0],
            0.8,
            0.8,
            1.5,
            0.3,
        ));
    }
    assert_eq!(below.colliders().len() + below.rotated().len(), 127);
    assert!(matches!(below.grid, BroadPhase::Off), "127: below the gate");

    let at = below.clone().with_box([0.0, 0.0, 0.0], 1.0, 1.0);
    assert_eq!(
        at.colliders().len() + at.rotated().len(),
        GRID_COLLIDER_GATE
    );
    assert!(
        matches!(at.grid, BroadPhase::Grid(_)),
        "the 128th push activates the grid"
    );

    let above = at.clone().with_box([6.0, 0.0, 6.0], 1.0, 1.0);
    assert!(
        matches!(above.grid, BroadPhase::Grid(_)),
        "the 129th push keeps it (incremental insertion)"
    );

    // A refused rotated collider never enters the list, so it
    // never counts toward the gate.
    let mut refused = below.clone();
    refused = refused.with_rotated_collider(None);
    assert!(matches!(refused.grid, BroadPhase::Off));

    // The switch is behavior-invisible at the exact boundary.
    let mut linear = at.clone();
    force_broad_phase(&mut linear, false);
    let mut rng = FixtureRng(0xBEEF_CAFE);
    for query in 0..32 {
        let base = fixture_base(&mut rng, query);
        let (min, max) = player_box(base, &config);
        assert_eq!(
            at.box_overlaps(min, max),
            linear.box_overlaps(min, max),
            "q{query}"
        );
        assert!(same_option_vec3(
            at.depenetration(min, max),
            linear.depenetration(min, max)
        ));
        for axis in 0..3 {
            assert!(
                same_sweep(
                    at.sweep_axis(min, max, axis, 1.3),
                    linear.sweep_axis(min, max, axis, 1.3)
                ),
                "q{query} a{axis}"
            );
        }
        let to = [base[0] + 20.0, base[1], base[2] - 15.0];
        assert!(same_option_f32(
            at.segment_hit(base, to, 0.1),
            linear.segment_hit(base, to, 0.1)
        ));
    }
}

/// The fail-closed domains (the design's §2.2.6 numerical-domain
/// contract): a non-finite or out-of-domain collider AABB poisons
/// the broad phase permanently (the exact linear paths); an
/// out-of-domain QUERY extent, a negative margin, a non-finite
/// sweep delta, and the waste-guard regime each fall back per
/// query — behavior is bit-identical by fallback in every case.
#[test]
fn broad_phase_failclosed_domains() {
    let config = PlayerConfig::default();
    let healthy = fixture_world(0xFACE_1000, 150, 40);
    assert!(matches!(healthy.grid, BroadPhase::Grid(_)));

    // A non-finite collider poisons a previously-active grid...
    let poisoned = healthy.clone().with_collider(StaticCollider {
        min: [f32::NAN, 0.0, 0.0],
        max: [1.0, 1.0, 1.0],
    });
    assert!(matches!(poisoned.grid, BroadPhase::Unusable));
    // ...and it stays poisoned: further healthy pushes cannot
    // resurrect it (colliders never leave).
    let mut more = poisoned.clone();
    for i in 0..10 {
        more = more.with_box([50.0 + i as f32, 0.0, 50.0], 1.0, 1.0);
    }
    assert!(matches!(more.grid, BroadPhase::Unusable));

    // An out-of-domain coordinate (|cell| ≥ GRID_CELL_LIMIT)
    // does the same.
    let domain_edge = GRID_CELL_LIMIT as f32 * GRID_CELL_SIZE;
    let huge = healthy.clone().with_collider(StaticCollider {
        min: [domain_edge, 0.0, 0.0],
        max: [domain_edge + 1.0, 1.0, 1.0],
    });
    assert!(matches!(huge.grid, BroadPhase::Unusable));

    // The poisoned world still answers bit-identically (fallback).
    let mut linear = poisoned.clone();
    force_broad_phase(&mut linear, false);
    let (min, max) = player_box([0.0, 0.0, 0.0], &config);
    assert!(same_option_vec3(
        poisoned.depenetration(min, max),
        linear.depenetration(min, max)
    ));

    // An out-of-domain QUERY on a healthy grid falls back per
    // query: a far-out segment endpoint, and a far-spanning
    // segment that still ends inside the world.
    let mut linear = healthy.clone();
    force_broad_phase(&mut linear, false);
    let far = [domain_edge, 1.0, 0.0];
    assert!(same_option_f32(
        healthy.segment_hit(far, [far[0] + 5.0, 1.0, 0.0], 0.0),
        linear.segment_hit(far, [far[0] + 5.0, 1.0, 0.0], 0.0)
    ));
    assert!(same_option_f32(
        healthy.segment_hit(far, [0.0, 1.0, 0.0], 0.1),
        linear.segment_hit(far, [0.0, 1.0, 0.0], 0.1)
    ));

    // A negative margin takes the linear path (the validated
    // broad-phase domain) — the shrunk-interval geometry the raw
    // slab arithmetic produces, identical either way.
    assert!(same_option_f32(
        healthy.segment_hit([-30.0, 1.0, 0.0], [30.0, 1.0, 0.0], -0.5),
        linear.segment_hit([-30.0, 1.0, 0.0], [30.0, 1.0, 0.0], -0.5)
    ));

    // A non-finite sweep delta: the linear path's own NaN
    // handling, identical through the fallback.
    assert!(same_sweep(
        healthy.sweep_axis(min, max, 0, f32::NAN),
        linear.sweep_axis(min, max, 0, f32::NAN)
    ));

    // Non-finite QUERY coordinates (the raw-before-sort trap: the
    // per-axis min/max swallow NaN, so the fallback must engage
    // at the source — a NaN endpoint makes the linear slab treat
    // that axis as an infinite slab, a NaN query box compares
    // false everywhere). Every arm, identical through the
    // fallback.
    let nan_min = [f32::NAN, 0.0, 0.0];
    let nan_max = [2.0, 2.0, 2.0];
    assert_eq!(
        healthy.box_overlaps(nan_min, nan_max),
        linear.box_overlaps(nan_min, nan_max)
    );
    assert!(same_option_vec3(
        healthy.depenetration(nan_min, nan_max),
        linear.depenetration(nan_min, nan_max)
    ));
    for axis in 0..3 {
        assert!(
            same_sweep(
                healthy.sweep_axis(nan_min, nan_max, axis, 1.0),
                linear.sweep_axis(nan_min, nan_max, axis, 1.0)
            ),
            "NaN-box sweep a{axis}"
        );
        assert!(
            same_sweep(
                healthy.sweep_axis(min, max, axis, 1.0),
                linear.sweep_axis(min, max, axis, 1.0),
            ),
            "sanity: the finite probe stays identical a{axis}"
        );
    }
    assert!(same_option_f32(
        healthy.segment_hit([f32::NAN, 1.0, 0.0], [10.0, 1.0, 0.0], 0.1),
        linear.segment_hit([f32::NAN, 1.0, 0.0], [10.0, 1.0, 0.0], 0.1)
    ));

    // The waste-guard regime: a query box spanning the whole
    // fixture (far more cells than GRID_CELL_WASTE_FACTOR per
    // collider) takes the linear path — identical results.
    let wide = ([-500.0, -5.0, -500.0], [500.0, 10.0, 500.0]);
    assert_eq!(
        healthy.box_overlaps(wide.0, wide.1),
        linear.box_overlaps(wide.0, wide.1)
    );
    assert!(same_option_vec3(
        healthy.depenetration(wide.0, wide.1),
        linear.depenetration(wide.0, wide.1)
    ));
}

/// Q01's amplification case, the bound proof: a collider spanning
/// (nearly) the whole cell domain — every coordinate finite and
/// IN domain, coverage ~(4×10⁶)³ = 6.4×10¹⁹ cells, beyond u64 and
/// beyond any allocation — produces ONE oversized entry, not the
/// per-cell amplification the unbounded insertion loop would
/// attempt (effectively a build-time hang/OOM for ONE collider).
/// The resident-entry bound holds at the population: the cell map
/// is IDENTICAL to the same world without the huge collider (it
/// contributed zero cell entries), and total entries stay within
/// ( [`GRID_OVERSIZED_CELL_LIMIT`] + 1 ) per collider. The huge
/// collider is NOT a poison (in-domain and finite — conservative
/// correctness is preserved through the universally-consulted
/// oversized list) while an out-of-domain collider still poisons
/// (the fail-closed domain contract, unchanged), and queries over
/// the huge world answer bit-identically to the linear oracle.
#[test]
fn broad_phase_oversized_collider_is_bounded_not_amplified() {
    let config = PlayerConfig::default();
    // 128 small boxes (the gate): the control grid.
    let mut control = CollisionWorld::new(0.0);
    for i in 0..GRID_COLLIDER_GATE {
        control = control.with_box(
            [(i % 16) as f32 * 3.0, 0.0, (i / 16) as f32 * 3.0],
            1.0,
            2.0,
        );
    }
    assert!(matches!(control.grid, BroadPhase::Grid(_)));
    let BroadPhase::Grid(control_grid) = &control.grid else {
        unreachable!("checked above");
    };
    let control_entries: usize = control_grid.grid.cells.values().map(Vec::len).sum();

    // The whole-domain collider: ±4,000,000 m per axis — every
    // cell |2×10⁶| < GRID_CELL_LIMIT, so it is IN domain and
    // finite; its coverage (4,000,001)³ ≈ 6.4×10¹⁹ cells exceeds
    // u64 itself, which is over the cap by any measure. Both
    // routes to the oversized list are exercised: this one
    // (checked-multiply overflow) and, below, a ~10⁹-cell
    // coverage that fits u64 but exceeds the cap.
    let world = control.clone().with_collider(StaticCollider {
        min: [-4_000_000.0; 3],
        max: [4_000_000.0; 3],
    });
    let BroadPhase::Grid(grid) = &world.grid else {
        panic!(
            "an in-domain finite oversized collider keeps the grid \
             ACTIVE (oversized, never a poison)"
        );
    };
    assert_eq!(
        grid.grid.oversized,
        vec![(false, GRID_COLLIDER_GATE as u32)],
        "the whole-domain collider is ONE oversized entry"
    );
    assert_eq!(
        grid.grid.cells, control_grid.grid.cells,
        "the whole-domain collider contributed ZERO cell entries — \
         the cell map is identical to the control world's"
    );
    let entries: usize = grid.grid.cells.values().map(Vec::len).sum();
    let total = world.colliders().len() + world.rotated().len();
    assert_eq!(entries, control_entries);
    assert!(
        entries + grid.grid.oversized.len() <= (GRID_OVERSIZED_CELL_LIMIT as usize + 1) * total,
        "the resident-entry bound: (cap + 1) per collider — got \
         {entries} cell entries + {} oversized over {total} colliders",
        grid.grid.oversized.len()
    );

    // The count-overflow-free route: a ±1000 m collider covers
    // (1001)³ ≈ 10⁹ cells — representable in u64, far over the
    // cap — same ONE oversized entry, same untouched cell map.
    let moderate = control.clone().with_collider(StaticCollider {
        min: [-1000.0; 3],
        max: [1000.0; 3],
    });
    let BroadPhase::Grid(moderate_grid) = &moderate.grid else {
        panic!("the in-domain oversized collider keeps the grid active");
    };
    assert_eq!(
        moderate_grid.grid.oversized,
        vec![(false, GRID_COLLIDER_GATE as u32)]
    );
    assert_eq!(moderate_grid.grid.cells, control_grid.grid.cells);

    // The fail-closed domain contract is untouched: an
    // out-of-domain collider still poisons (permanently linear),
    // exactly as before the oversized mechanism existed.
    let domain_edge = GRID_CELL_LIMIT as f32 * GRID_CELL_SIZE;
    let poisoned = control.clone().with_collider(StaticCollider {
        min: [domain_edge, 0.0, 0.0],
        max: [domain_edge + 1.0, 1.0, 1.0],
    });
    assert!(
        matches!(poisoned.grid, BroadPhase::Unusable),
        "out-of-domain still poisons — the oversized list never \
         weakens the fail-closed domain rules"
    );

    // Equivalence with the whole-domain collider present: every
    // query box overlaps it, depenetration resolves inside it,
    // segments start inside it — bit-identical to the linear
    // oracle through the universally-consulted oversized list.
    let mut linear = world.clone();
    force_broad_phase(&mut linear, false);
    let (min, max) = player_box([0.0, 5.0, 0.0], &config);
    assert!(world.box_overlaps(min, max), "inside the huge collider");
    assert_eq!(world.box_overlaps(min, max), linear.box_overlaps(min, max));
    assert!(same_option_vec3(
        world.depenetration(min, max),
        linear.depenetration(min, max)
    ));
    assert!(same_sweep(
        world.sweep_axis(min, max, 1, -4.0),
        linear.sweep_axis(min, max, 1, -4.0)
    ));
    assert!(same_option_f32(
        world.segment_hit([0.0, 5.0, 0.0], [0.0, -5.0, 0.0], 0.0),
        linear.segment_hit([0.0, 5.0, 0.0], [0.0, -5.0, 0.0], 0.0)
    ));
}

/// Q01's equivalence case: queries over worlds WITH oversized
/// colliders present are bit-identical to the linear oracle — the
/// oversized entries enter the same re-sort-to-insertion-order
/// candidate discipline. The DISCRIMINATING ORDER TIE: an
/// oversized slab (insertion index 0) and a local box (index 1)
/// offer bit-equal depenetration magnitudes with DIFFERENT
/// directions (+Y vs +X) — the first-in-insertion-order candidate
/// must win on BOTH paths, so an implementation that appended the
/// oversized entries after the sort (or skipped the re-sort for
/// them) would flip the tie and fail this test. Also pins the
/// sweep clamp and segment hit ON the oversized slab (the
/// universally-consulted candidate), plus a pseudo-random query
/// battery over the mixed world.
#[test]
fn broad_phase_oversized_queries_bit_identical_with_order_tie() {
    let config = PlayerConfig::default();
    // The oversized slab first (insertion index 0): y ∈ [0, 2],
    // x/z ±4,000,000 m — coverage ~3.2×10¹³ cells, in-domain,
    // over the cap.
    let slab = StaticCollider {
        min: [-4_000_000.0, 0.0, -4_000_000.0],
        max: [4_000_000.0, 2.0, 4_000_000.0],
    };
    // The local tie box (index 1): its +X push is the SAME
    // expression as the slab's +Y push (col.max + SKIN −
    // player_min, both 2.0 + SKIN − 1.0) — bit-equal magnitudes,
    // different directions.
    let tie_box = StaticCollider {
        min: [-1.0, 0.0, -2.0],
        max: [2.0, 2.0, 2.0],
    };
    let mut world = CollisionWorld::new(0.0)
        .with_collider(slab)
        .with_collider(tie_box);
    // Padding to the gate (distant, never interacting).
    for i in 0..GRID_COLLIDER_GATE - 2 {
        world = world.with_box([400.0 + i as f32 * 4.0, 0.0, 400.0], 0.5, 0.5);
    }
    // A second, ROTATED oversized collider (the rotated-list
    // arm): a 60 m × 60 m prism whose world AABB spans ~3.5 k
    // cells.
    let rotated_big = RotatedCollider::new([50.0, 1.0, 0.0], [30.0, 1.0, 30.0], 0.6).unwrap();
    world = world.with_rotated_collider(Some(rotated_big));
    let BroadPhase::Grid(grid) = &world.grid else {
        panic!("the mixed oversized world keeps the grid active");
    };
    // SIM-08's two-level lane: the ±4 M m slab's coarse coverage
    // (500,001)² itself exceeds the coarse cap → ONE RESIDUAL
    // entry, universally consulted; the 60 m prism's coarse
    // coverage is 6×6×1 = 36 coarse cells → COARSE-RESIDENT (in
    // NO base cell, in no residual entry — localized, the exact
    // class the second level exists for). Both remain candidates
    // for every query that can reach them, through the same
    // re-sort, so every behavioral assertion below is unchanged.
    assert_eq!(
        grid.grid.oversized,
        vec![(false, 0)],
        "only the whole-domain slab (axis-aligned index 0) is \
         residual — the big prism (rotated index 0) is \
         coarse-resident, not on the residual list"
    );
    let prism_coarse_entries: usize = grid
        .grid
        .coarse
        .values()
        .map(|cell| cell.iter().filter(|&&entry| entry.0).count())
        .sum();
    assert_eq!(
        prism_coarse_entries, 36,
        "the 60 m prism covers exactly 36 coarse cells (6×6×1 at the \
         16 m coarse cell over its ~71×71×2 m world AABB)"
    );
    let mut linear = world.clone();
    force_broad_phase(&mut linear, false);

    // THE ORDER TIE: the player straddles both the slab and the
    // box at pos [1.35, 1.0, 0.0] (player_min.x == player_min.y ==
    // 1.0 exactly). The slab's +Y push and the box's +X push are
    // bit-equal (2.0 + SKIN − 1.0); the slab was inserted FIRST,
    // so its push must win on both paths.
    let (min, max) = player_box([1.35, 1.0, 0.0], &config);
    let grid_push = world
        .depenetration(min, max)
        .expect("the straddle resolves");
    let linear_push = linear
        .depenetration(min, max)
        .expect("the straddle resolves");
    assert!(
        same_option_vec3(Some(grid_push), Some(linear_push)),
        "the oversized-present depenetration is bit-identical"
    );
    assert!(
        linear_push[1] > 0.0 && linear_push[0] == 0.0 && linear_push[2] == 0.0,
        "the FIRST-in-insertion-order oversized slab wins the \
         magnitude tie (its +Y push): {linear_push:?}"
    );

    // The sweep clamp ON the oversized slab: a player above it
    // sweeps down and must stop SKIN short of its top face —
    // only the universally-consulted oversized list can supply
    // that candidate (the slab is in NO cell).
    let (above_min, above_max) = player_box([1.35, 5.0, 0.0], &config);
    let (grid_allowed, grid_hit) = world.sweep_axis(above_min, above_max, 1, -4.0);
    let (linear_allowed, linear_hit) = linear.sweep_axis(above_min, above_max, 1, -4.0);
    assert!(same_sweep(
        (grid_allowed, grid_hit),
        (linear_allowed, linear_hit)
    ));
    assert!(
        grid_hit && grid_allowed > -3.0 && grid_allowed < -2.99,
        "the oversized slab clamps the downward sweep at its top \
         face (2 + SKIN − 5): {grid_allowed}"
    );

    // The segment through the oversized slab (and the tie box,
    // whose top shares the y = 2 plane — the minimum wins
    // identically either way).
    let segment = world.segment_hit([1.35, 5.0, 0.0], [1.35, -5.0, 0.0], 0.0);
    assert!(same_option_f32(
        segment,
        linear.segment_hit([1.35, 5.0, 0.0], [1.35, -5.0, 0.0], 0.0)
    ));
    let t = segment.expect("the segment crosses the slab");
    assert!((t - 0.3).abs() < 1e-6, "enters at the y = 2 top: {t}");

    // Above the slab: clear of everything (the slab's y ≤ 2).
    assert_eq!(
        world.box_overlaps(above_min, above_max),
        linear.box_overlaps(above_min, above_max)
    );
    assert!(!world.box_overlaps(above_min, above_max));
    // Inside the slab band: overlapping.
    let (in_min, in_max) = player_box([1.35, 1.0, 0.0], &config);
    assert!(world.box_overlaps(in_min, in_max));

    // The pseudo-random battery over the mixed world: street
    // placements, interior spawns, sweeps, and segments (short
    // and long — the long diagonal rides the waste guard's
    // regime decision, both arms bit-identical).
    let mut rng = FixtureRng(0x0D06_5EED);
    for query in 0..24 {
        let base = fixture_base(&mut rng, query);
        let (q_min, q_max) = player_box(base, &config);
        assert_eq!(
            world.box_overlaps(q_min, q_max),
            linear.box_overlaps(q_min, q_max),
            "q{query}"
        );
        assert!(same_option_vec3(
            world.depenetration(q_min, q_max),
            linear.depenetration(q_min, q_max)
        ));
        for axis in 0..3 {
            assert!(
                same_sweep(
                    world.sweep_axis(q_min, q_max, axis, 1.1),
                    linear.sweep_axis(q_min, q_max, axis, 1.1)
                ),
                "q{query} a{axis}"
            );
        }
        let to = [base[0] + 20.0, base[1] + 0.4, base[2] - 15.0];
        assert!(same_option_f32(
            world.segment_hit(base, to, 0.1),
            linear.segment_hit(base, to, 0.1)
        ));
        let far_to = [base[0] + 120.0, base[1] + 0.5, base[2] - 120.0];
        assert!(same_option_f32(
            world.segment_hit(base, far_to, CAMERA_MARGIN),
            linear.segment_hit(base, far_to, CAMERA_MARGIN)
        ));
    }
}

/// SIM-08's demanded contract, part 1 — LOCALITY over the
/// oversized population: a collider beyond the base cap but
/// within the coarse level's cap must be stored in the SECOND,
/// coarser grid, and a local query's candidate set must contain
/// only the oversized colliders whose coarse cells the query's
/// own conservative extent overlaps — NOT the entire oversized
/// population. The audit's measured pathology (Windows x64,
/// optimized, isolated workload): the 512-box street plus K
/// remote 400×2×0.5 m slabs starting 2,048 m off, local
/// segment-query median 65 ns at K=0 → 2,941 ns at K=1,024
/// (~45×), because the flat oversized list is appended to EVERY
/// candidate set. The witness: the same street with K=256 remote
/// slabs must produce, for a street-local extent, a candidate
/// set with NO remote slab entry and a count independent of K —
/// while every query RESULT stays bit-identical to the linear
/// oracle (the determinism bar; the canonical-order battery
/// below extends the differential to the tie level at scale).
#[test]
fn broad_phase_oversized_fanout_is_coarse_localized() {
    let config = PlayerConfig::default();
    // The audit's street shape: 512 half-meter-footprint,
    // one-meter-high boxes in a 32×16 layout, four meters apart
    // (x ∈ [0, 124], z ∈ [0, 60]).
    let street = |remote_slabs: usize| {
        let mut world = CollisionWorld::new(0.0);
        for row in 0..16 {
            for col in 0..32 {
                world = world.with_box([col as f32 * 4.0, 0.0, row as f32 * 4.0], 0.5, 1.0);
            }
        }
        // The audit's oversized row: 400×2×0.5 m slabs starting
        // 2,048 m off the street, spaced eight meters apart —
        // base coverage 201×2×1 = 402 cells (over the 64 cap),
        // coarse coverage 26×1×1 = 26 (within the coarse cap).
        for k in 0..remote_slabs {
            let z = 2_048.0 + k as f32 * 8.0;
            world = world.with_collider(StaticCollider {
                min: [-200.0, 0.0, z],
                max: [200.0, 2.0, z + 0.5],
            });
        }
        world
    };
    let with_slabs = street(256);
    assert!(
        matches!(with_slabs.grid, BroadPhase::Grid(_)),
        "the mixed street keeps the grid active (the slabs are finite, \
         in-domain, merely oversized)"
    );
    let without_slabs = street(0);
    assert!(matches!(without_slabs.grid, BroadPhase::Grid(_)));
    // A street-local query extent: the mover-box slice between
    // rows 4 (z = 16) and 5 (z = 20), inside the street gap.
    let (q_min, q_max) = player_box([2.0, 0.5, 18.0], &config);
    let remote = with_slabs
        .grid_candidates(q_min, q_max)
        .expect("the grid serves the street-local extent");
    let local = without_slabs
        .grid_candidates(q_min, q_max)
        .expect("the grid serves the street-local extent");
    let slab_base = with_slabs.colliders().len() - 256;
    for k in 0..256 {
        let entry = (false, (slab_base + k) as u32);
        assert!(
            !remote.contains(&entry),
            "the remote slab {k} is NOT a candidate for a street-local \
             query (SIM-08: the coarse level localizes the oversized \
             population; the flat-list fan-out the audit measured is \
             gone)"
        );
    }
    assert_eq!(
        remote.len(),
        local.len(),
        "the street-local candidate count is independent of the remote \
         oversized population (the K-slope the audit measured ~45×)"
    );
    // The scratch borrow guards end here (F-1: the reusable
    // scratch serves one query at a time — the determinism bar
    // below re-queries both worlds).
    drop(remote);
    drop(local);

    // THE DETERMINISM BAR (at scale, K=256): the same world
    // through the grid path vs the forced-linear twin — every
    // query arm bit-identical, ties included.
    let mut linear256 = with_slabs.clone();
    force_broad_phase(&mut linear256, false);
    let mut linear0 = without_slabs.clone();
    force_broad_phase(&mut linear0, false);
    let mut rng = FixtureRng(0x0E08_0001);
    for query in 0..16 {
        let x = rng.range(1.0, 123.0);
        let z = 16.0 + rng.range(1.0, 3.0);
        let base = [x, 0.5, z];
        let (min, max) = player_box(base, &config);
        assert_eq!(
            with_slabs.box_overlaps(min, max),
            linear256.box_overlaps(min, max),
            "q{query}"
        );
        assert!(same_option_vec3(
            with_slabs.depenetration(min, max),
            linear256.depenetration(min, max)
        ));
        for axis in 0..3 {
            assert!(
                same_sweep(
                    with_slabs.sweep_axis(min, max, axis, 0.7),
                    linear256.sweep_axis(min, max, axis, 0.7)
                ),
                "q{query} a{axis}"
            );
        }
        let to = [x + 2.0, 0.5, z];
        assert!(same_option_f32(
            with_slabs.segment_hit(base, to, 0.0),
            linear256.segment_hit(base, to, 0.0)
        ));
        // The K=0 twin: the remote slabs never changed a street
        // result (the audit's own observation — every query hit
        // the same local box as its K=0 counterpart).
        assert!(same_option_f32(
            without_slabs.segment_hit(base, to, 0.0),
            linear0.segment_hit(base, to, 0.0)
        ));
        assert_eq!(
            without_slabs.segment_hit(base, to, 0.0),
            linear256.segment_hit(base, to, 0.0),
            "q{query}: the remote slabs are invisible to the street \
             probe on BOTH paths"
        );
    }
}

/// SIM-08's demanded contract, part 2 — the SECOND-LEVEL
/// STRUCTURE: a collider beyond the BASE cap but within the
/// COARSE cap is resident in the coarse grid's cells (bounded:
/// at most [`GRID_OVERSIZED_CELL_LIMIT`] coarse entries), NOT on
/// the residual list; a collider beyond even the coarse cap (the
/// whole-domain class) is ONE residual entry, universally
/// consulted; and the CROSS-LEVEL RESIDENT BOUND holds — total
/// entries across `cells` + `coarse` + the residual list are at
/// most (cap + 1) × collider count, because every collider is
/// resident at exactly ONE level. The coarse map is a hash grid
/// (occupied cells only — the galaxy rule, both levels).
#[test]
fn broad_phase_oversized_second_level_structure() {
    // The control street at the gate.
    let mut world = CollisionWorld::new(0.0);
    for i in 0..GRID_COLLIDER_GATE {
        world = world.with_box(
            [(i % 16) as f32 * 3.0, 0.0, (i / 16) as f32 * 3.0],
            1.0,
            2.0,
        );
    }
    // (a) The audit's 400×2×0.5 m slab, remote: base coverage
    // 402 cells (over the cap) but coarse coverage
    // 26×1×1 = 26 (within the coarse cap) → COARSE-RESIDENT,
    // never on the residual list.
    world = world.with_collider(StaticCollider {
        min: [-200.0, 0.0, 2_048.0],
        max: [200.0, 2.0, 2_048.5],
    });
    let BroadPhase::Grid(grid) = &world.grid else {
        panic!("the mixed world keeps the grid active");
    };
    assert!(
        grid.grid.oversized.is_empty(),
        "the mid-size slab is NOT residual — it is coarse-resident"
    );
    let slab_entries: usize = grid.grid.coarse.values().map(Vec::len).sum();
    assert_eq!(
        slab_entries, 26,
        "the 400 m slab covers exactly 26 coarse cells (x cells \
         −13..=12 at the 16 m coarse cell, y and z single)"
    );
    // (b) The whole-domain slab: the coarse coverage product
    // itself overflows → ONE residual entry, universally
    // consulted (the capped residual class).
    world = world.with_collider(StaticCollider {
        min: [-4_000_000.0; 3],
        max: [4_000_000.0; 3],
    });
    let BroadPhase::Grid(grid) = &world.grid else {
        panic!("the residual world keeps the grid active");
    };
    assert_eq!(
        grid.grid.oversized,
        vec![(false, GRID_COLLIDER_GATE as u32 + 1)],
        "only the whole-domain collider is residual (ONE entry, its \
         insertion index)"
    );
    let residual_entries: usize = grid.grid.coarse.values().map(Vec::len).sum();
    assert_eq!(
        residual_entries, slab_entries,
        "the whole-domain collider contributed ZERO coarse entries"
    );
    // (c) The cross-level resident bound: a collider is resident
    // at exactly ONE level, so the total is still bounded by
    // (cap + 1) × collider count.
    let cell_entries: usize = grid.grid.cells.values().map(Vec::len).sum();
    let total = world.colliders().len() + world.rotated().len();
    assert!(
        cell_entries + residual_entries + grid.grid.oversized.len()
            <= (GRID_OVERSIZED_CELL_LIMIT as usize + 1) * total,
        "the cross-level resident bound: {cell_entries} cell + \
         {residual_entries} coarse + {} residual over {total} \
         colliders",
        grid.grid.oversized.len()
    );
    // (d) The coarse map is a lookup-only hash grid: occupied
    // cells only (26 entries in ≤ 26 keys — the slab's own
    // footprint, no dense world-space allocation).
    assert!(grid.grid.coarse.len() <= slab_entries);
    assert!(!grid.grid.coarse.is_empty());
}

/// SIM-08's demanded contract, part 3 — CANONICAL ORDER through
/// the coarse level (the determinism bar, at the audit's scale):
/// with MANY oversized colliders present (K=64), the candidate
/// sequence the narrow phases see is the linear walk's own
/// (list, index) insertion order — restored by the same re-sort
/// over coarse-gathered, base-gathered, and residual entries
/// alike — so every result and every mathematical tie is
/// bit-identical to the linear oracle. The DISCRIMINATING ORDER
/// TIE at K=64 (the landed K=2 battery's shape, extended): a
/// coarse-resident slab (insertion index 0) and a local box
/// (index 1) offer bit-equal depenetration magnitudes on
/// DIFFERENT axes (+Y vs +X) — the first-in-insertion-order
/// candidate must win on BOTH paths; an implementation that
/// consulted the coarse level in walk order (or skipped the
/// re-sort for coarse-gathered entries) would flip the tie and
/// fail. Plus the pseudo-random differential battery over the
/// mixed world (street placements, interior spawns, sweeps,
/// short and long segments).
#[test]
fn broad_phase_oversized_canonical_order_through_coarse_level() {
    let config = PlayerConfig::default();
    // The LOCAL oversized slab (axis-aligned index 0): y ∈ [0, 2],
    // x ±200 m, z ∈ [−2, 2] — 26×1×2 = 52 coarse cells,
    // straddling the probe street. The z-span MIRRORS the tie
    // box's (±2 m): the z-pushes (±2.35) exceed the tie
    // magnitude (1.0001), so the +Y/+X magnitude TIE is the
    // minimal push and the order decides it (the landed K=2
    // battery used a ±4 M m z-span for the same reason).
    let slab = StaticCollider {
        min: [-200.0, 0.0, -2.0],
        max: [200.0, 2.0, 2.0],
    };
    // The local tie box (index 1): its +X push is the SAME
    // expression as the slab's +Y push (col.max + SKIN −
    // player_min, both 2.0 + SKIN − 1.0) — bit-equal magnitudes,
    // different directions (the landed K=2 discriminator).
    let tie_box = StaticCollider {
        min: [-1.0, 0.0, -2.0],
        max: [2.0, 2.0, 2.0],
    };
    let mut world = CollisionWorld::new(0.0)
        .with_collider(slab)
        .with_collider(tie_box);
    // Sixty-three MORE oversized slabs, remote (2,048 m off, the
    // audit's row) — every one coarse-resident, none residual,
    // none a local candidate.
    for k in 0..63 {
        let z = 2_048.0 + k as f32 * 8.0;
        world = world.with_collider(StaticCollider {
            min: [-200.0, 0.0, z],
            max: [200.0, 2.0, z + 0.5],
        });
    }
    // Local street boxes around the probe (mixed candidate
    // sources: base cells AND the coarse level in one query).
    for i in 0..8 {
        world = world.with_box(
            [(i % 4) as f32 * 2.0 - 3.0, 0.0, 4.0 + (i / 4) as f32 * 2.0],
            0.5,
            1.0,
        );
    }
    // Padding to the gate (distant, never interacting).
    for i in 0..GRID_COLLIDER_GATE - 73 {
        world = world.with_box([400.0 + i as f32 * 4.0, 0.0, 400.0], 0.5, 0.5);
    }
    let BroadPhase::Grid(grid) = &world.grid else {
        panic!("the K=64 mixed world keeps the grid active");
    };
    // STRUCTURAL: every slab here is within the coarse cap —
    // the local slab (index 0) IS coarse-resident, the residual
    // list is EMPTY.
    assert!(
        grid.grid
            .coarse
            .values()
            .any(|cell| cell.contains(&(false, 0))),
        "the local slab's entry is resident in the coarse grid"
    );
    assert_eq!(
        grid.grid.oversized.len(),
        0,
        "no slab here is residual (all within the coarse cap)"
    );
    let mut linear = world.clone();
    force_broad_phase(&mut linear, false);

    // THE ORDER TIE (the landed arithmetic, at K=64): the player
    // straddles both the slab and the box at [1.35, 1.0, 0.0]
    // (player_min.x == player_min.y == 1.0 exactly); the slab's
    // +Y push and the box's +X push are bit-equal; the slab was
    // inserted FIRST, so its push must win on both paths.
    let (min, max) = player_box([1.35, 1.0, 0.0], &config);
    let grid_push = world
        .depenetration(min, max)
        .expect("the straddle resolves");
    let linear_push = linear
        .depenetration(min, max)
        .expect("the straddle resolves");
    assert!(
        same_option_vec3(Some(grid_push), Some(linear_push)),
        "the K=64 oversized-present depenetration is bit-identical"
    );
    assert!(
        linear_push[1] > 0.0 && linear_push[0] == 0.0 && linear_push[2] == 0.0,
        "the FIRST-in-insertion-order slab wins the magnitude tie \
         (its +Y push) through the coarse level: {linear_push:?}"
    );

    // The sweep clamp and the segment through the local slab,
    // plus the pseudo-random differential battery (the landed
    // K=2 battery's shape at K=64).
    let (above_min, above_max) = player_box([1.35, 5.0, 0.0], &config);
    assert!(same_sweep(
        world.sweep_axis(above_min, above_max, 1, -4.0),
        linear.sweep_axis(above_min, above_max, 1, -4.0)
    ));
    let segment = world.segment_hit([1.35, 5.0, 0.0], [1.35, -5.0, 0.0], 0.0);
    assert!(same_option_f32(
        segment,
        linear.segment_hit([1.35, 5.0, 0.0], [1.35, -5.0, 0.0], 0.0)
    ));
    let t = segment.expect("the segment crosses the local slab");
    assert!((t - 0.3).abs() < 1e-6, "enters at the y = 2 top: {t}");
    let mut rng = FixtureRng(0x0E08_0006);
    for query in 0..24 {
        let base = fixture_base(&mut rng, query);
        let (q_min, q_max) = player_box(base, &config);
        assert_eq!(
            world.box_overlaps(q_min, q_max),
            linear.box_overlaps(q_min, q_max),
            "q{query}"
        );
        assert!(same_option_vec3(
            world.depenetration(q_min, q_max),
            linear.depenetration(q_min, q_max)
        ));
        for axis in 0..3 {
            assert!(
                same_sweep(
                    world.sweep_axis(q_min, q_max, axis, 1.1),
                    linear.sweep_axis(q_min, q_max, axis, 1.1)
                ),
                "q{query} a{axis}"
            );
        }
        let to = [base[0] + 20.0, base[1] + 0.4, base[2] - 15.0];
        assert!(same_option_f32(
            world.segment_hit(base, to, 0.1),
            linear.segment_hit(base, to, 0.1)
        ));
        let far_to = [base[0] + 120.0, base[1] + 0.5, base[2] - 120.0];
        assert!(same_option_f32(
            world.segment_hit(base, far_to, CAMERA_MARGIN),
            linear.segment_hit(base, far_to, CAMERA_MARGIN)
        ));
    }
}

/// SIM-08's measurement matrix (the audit's isolated workload,
/// mirrored locally): the 512-box street plus K remote oversized
/// slabs; short two-meter segment queries through one street
/// row, cycling 32 X positions; median ns per query over five
/// batches after one warm-up batch (the audit's statistics),
/// grid arm vs the forced-linear twin. The adjacent shapes the
/// audit names for comparison: LONG DIAGONAL walls (the
/// fat-world-AABB class — 100 m walls land within the coarse
/// cap, 200 m walls beyond it, the capped residual tail), DENSE
/// overlap (all slabs stacked ON the street — genuine local
/// density no broad phase may elide), and the complete
/// MOVEMENT-tick battery at matched results (movers sweeping
/// every axis plus depenetration per tick, grid vs linear,
/// bit-compared). Printed, not gated: generous sanity bounds
/// only (the F-06 no-thresholds-before-variance rule). CAVEAT,
/// stated honestly: the lib battery runs the UNOPTIMIZED test
/// profile — the K-slope and the ratios are the evidence here;
/// the release-profile medians are recorded in the lane report
/// (the audit's own profile). Every probe is bit-compared
/// against the linear path inline (matched results).
#[test]
fn broad_phase_oversized_k_slope_evidence() {
    let config = PlayerConfig::default();
    // The audit's batch shape: five measured batches after one
    // warm-up batch, median of the five. The debug battery
    // shrinks the batch (the battery-runtime budget); the release
    // run carries the audit's own 20,000 queries per batch.
    #[cfg(debug_assertions)]
    const BATCH: usize = 500;
    #[cfg(not(debug_assertions))]
    const BATCH: usize = 20_000;
    const BATCHES: usize = 5;

    // Median ns/query over warm-up + BATCHES measured batches.
    fn median_ns(batch: usize, mut run: impl FnMut()) -> f64 {
        let mut samples = Vec::with_capacity(BATCHES);
        for b in 0..=BATCHES {
            let start = std::time::Instant::now();
            for _ in 0..batch {
                run();
            }
            let ns = start.elapsed().as_secs_f64() / batch as f64 * 1e9;
            if b > 0 {
                samples.push(ns);
            }
        }
        samples.sort_by(|a, b| a.partial_cmp(b).expect("finite ns"));
        samples[samples.len() / 2]
    }

    // The audit's street (see the localization witness).
    let street = |remote_slabs: usize| {
        let mut world = CollisionWorld::new(0.0);
        for row in 0..16 {
            for col in 0..32 {
                world = world.with_box([col as f32 * 4.0, 0.0, row as f32 * 4.0], 0.5, 1.0);
            }
        }
        for k in 0..remote_slabs {
            let z = 2_048.0 + k as f32 * 8.0;
            world = world.with_collider(StaticCollider {
                min: [-200.0, 0.0, z],
                max: [200.0, 2.0, z + 0.5],
            });
        }
        world
    };
    // One probe: a 2 m segment through the street row at z = 32,
    // crossing the box ahead (every probe hits the same local
    // box as its K=0 counterpart — the audit's observation).
    let probe = |world: &CollisionWorld, x_index: usize| -> Option<f32> {
        let start_x = x_index as f32 * 4.0 + 3.0;
        let from = std::hint::black_box([start_x, 0.5, 32.0]);
        let to = std::hint::black_box([start_x + 2.0, 0.5, 32.0]);
        std::hint::black_box(world).segment_hit(from, to, 0.0)
    };

    // THE K-ROW (the audit's table): grid arm and linear arm at
    // K ∈ {0, 16, 64, 256, 1024}, matched results inline. One
    // probe per batch iteration (cycling the 32 X positions), so
    // a batch is exactly BATCH queries — the audit's shape.
    let mut probe_x = 0usize;
    for k in [0usize, 16, 64, 256, 1024] {
        let world = street(k);
        assert!(matches!(world.grid, BroadPhase::Grid(_)));
        let mut linear = world.clone();
        force_broad_phase(&mut linear, false);
        for x in 0..32 {
            assert!(
                same_option_f32(probe(&world, x), probe(&linear, x)),
                "K={k} x={x}: matched results"
            );
        }
        let grid_ns = median_ns(BATCH, || {
            probe(&world, probe_x);
            probe_x = (probe_x + 1) % 32;
        });
        let linear_ns = median_ns(BATCH, || {
            probe(&linear, probe_x);
            probe_x = (probe_x + 1) % 32;
        });
        println!(
            "[oversized-k-slope] K {k:5} · street segment median \
             grid {grid_ns:9.1} ns vs linear {linear_ns:9.1} ns"
        );
    }

    // LONG DIAGONAL WALLS (the audit's comparison): rotated 45°
    // walls 2,048 m off. A 100 m wall's world AABB is ~71 m per
    // horizontal axis — ~2.6k base cells (over the cap), ~36
    // coarse cells (within the coarse cap: coarse-localized). A
    // 200 m wall's AABB is ~142 m — ~100 coarse cells (BEYOND
    // the coarse cap: the capped residual tail, universally
    // consulted by design).
    for (length, class) in [(100.0, "coarse"), (200.0, "residual")] {
        for walls in [16usize, 64] {
            let mut world = street(0);
            for k in 0..walls {
                world = world.with_rotated_collider(RotatedCollider::from_base_yaw(
                    [0.0, 1.5, 2_048.0 + k as f32 * 8.0],
                    length,
                    0.6,
                    3.0,
                    std::f32::consts::FRAC_PI_4,
                ));
            }
            assert!(matches!(world.grid, BroadPhase::Grid(_)));
            let mut linear = world.clone();
            force_broad_phase(&mut linear, false);
            for x in 0..32 {
                assert!(
                    same_option_f32(probe(&world, x), probe(&linear, x)),
                    "wall {length} m × {walls}: matched results"
                );
            }
            let grid_ns = median_ns(BATCH, || {
                probe(&world, probe_x);
                probe_x = (probe_x + 1) % 32;
            });
            println!(
                "[oversized-diagonal-walls] {length:5.1} m ({class}) × \
                 {walls:3} · street segment median grid {grid_ns:9.1} ns"
            );
        }
    }

    // DENSE OVERLAP (the audit's comparison): all 256 slabs
    // stacked ON the street row — every local probe GENUINELY
    // hits them all, and the linear path evaluates them all too.
    // The coarse level does not (and must not) elide genuine
    // local density; this row records that honestly.
    let mut dense = street(0);
    for k in 0..256 {
        let z = 31.0 + k as f32 * 0.01;
        dense = dense.with_collider(StaticCollider {
            min: [-200.0, 0.0, z],
            max: [200.0, 2.0, z + 0.5],
        });
    }
    assert!(matches!(dense.grid, BroadPhase::Grid(_)));
    let mut dense_linear = dense.clone();
    force_broad_phase(&mut dense_linear, false);
    for x in 0..32 {
        assert!(
            same_option_f32(probe(&dense, x), probe(&dense_linear, x)),
            "dense x={x}: matched results"
        );
    }
    let dense_grid_ns = median_ns(BATCH, || {
        probe(&dense, probe_x);
        probe_x = (probe_x + 1) % 32;
    });
    let dense_linear_ns = median_ns(BATCH, || {
        probe(&dense_linear, probe_x);
        probe_x = (probe_x + 1) % 32;
    });
    println!(
        "[oversized-dense] 256 slabs ON the street · segment median \
         grid {dense_grid_ns:9.1} ns vs linear {dense_linear_ns:9.1} ns"
    );

    // THE MOVEMENT-TICK BATTERY (the audit's "measure complete
    // movement ticks at matched results"): 64 movers, 50 ticks,
    // three axis sweeps plus a depenetration per mover per tick
    // against street(1024) — grid arm vs the forced-linear twin,
    // every tick's positions bit-compared, ns per mover-tick
    // printed for both arms.
    let world = street(1024);
    let mut linear = world.clone();
    force_broad_phase(&mut linear, false);
    let simulate = |world: &CollisionWorld| -> (Vec<[f32; 3]>, f64) {
        let mut rng = FixtureRng(0x0E08_0002);
        let mut movers: Vec<[f32; 3]> = (0..64)
            .map(|i| [rng.range(1.0, 123.0), 3.0, 30.0 + (i % 4) as f32 * 4.0])
            .collect();
        let mut trace = Vec::with_capacity(50 * 64);
        let mut vy = 0.0f32;
        let start = std::time::Instant::now();
        for tick in 0..50 {
            for (m, mover) in movers.iter_mut().enumerate() {
                let (min, max) = player_box(*mover, &config);
                let dx = ((m + tick) % 7) as f32 * 0.05 - 0.15;
                let dz = ((m + tick) % 5) as f32 * 0.06 - 0.12;
                let (allowed_x, _) = world.sweep_axis(min, max, 0, dx);
                mover[0] += allowed_x;
                let (min, max) = player_box(*mover, &config);
                let (allowed_z, _) = world.sweep_axis(min, max, 2, dz);
                mover[2] += allowed_z;
                vy = (vy - 0.166).max(-4.0);
                let (min, max) = player_box(*mover, &config);
                let (allowed_y, hit_ground) = world.sweep_axis(min, max, 1, vy);
                mover[1] += allowed_y;
                if hit_ground {
                    vy = 0.0;
                }
                let (min, max) = player_box(*mover, &config);
                if let Some(push) = world.depenetration(min, max) {
                    mover[0] += push[0];
                    mover[1] += push[1];
                    mover[2] += push[2];
                }
            }
            if tick % 10 == 9 {
                trace.extend_from_slice(&movers);
            }
        }
        let per_mover_tick_ns = start.elapsed().as_secs_f64() / (64.0 * 50.0) * 1e9;
        (trace, per_mover_tick_ns)
    };
    let (grid_trace, grid_move_ns) = simulate(&world);
    let (linear_trace, linear_move_ns) = simulate(&linear);
    assert_eq!(
        grid_trace.len(),
        linear_trace.len(),
        "the movement traces carry the same sample count"
    );
    for (i, (g, l)) in grid_trace.iter().zip(linear_trace.iter()).enumerate() {
        assert!(
            same_option_vec3(Some(*g), Some(*l)),
            "movement trace sample {i} diverged: {g:?} vs {l:?}"
        );
    }
    println!(
        "[oversized-movement] 64 movers × 50 ticks vs street(1024) · \
         per mover-tick grid {grid_move_ns:9.1} ns vs linear \
         {linear_move_ns:9.1} ns (matched results, bit-compared)"
    );
}

/// The L5 scaling evidence — the design's §9.4 measurement shape,
/// observational: city-block populations at multiple collider
/// counts, each query arm through the grid path vs the
/// forced-linear clone, with least-squares slopes (ns per 1k
/// colliders), the one-time build cost, and the grid's resident
/// shape (cells / entries). Printed, not gated: generous sanity
/// bounds only (the F-06 no-thresholds-before-variance rule, and
/// the collision.rs Q512 characterization precedent). CAVEAT,
/// stated honestly: this runs under the UNOPTIMIZED test profile
/// — the slopes and the grid/linear RATIO are the evidence here;
/// absolute constants belong to the release-mode rig matrix
/// (§9, the measurement owner). Every probe is also bit-compared
/// against the linear path inline (the battery's claim, measured
/// on the very populations being timed).
#[test]
fn broad_phase_scaling_evidence() {
    let config = PlayerConfig::default();
    // The city-block shape: colliders on a 3 m lattice (1 m
    // footprints — 2 m streets), every 8th a yaw-0.6 rotated
    // prism, roughly square extents.
    let city_block = |count: usize| {
        let mut world = CollisionWorld::new(0.0);
        let side = ((count as f64).sqrt().ceil() as usize).max(1);
        for i in 0..count {
            let base = [(i % side) as f32 * 3.0, 0.0, (i / side) as f32 * 3.0];
            if i % 8 == 3 {
                world = world.with_rotated_collider(RotatedCollider::from_base_yaw(
                    base, 1.2, 1.2, 2.0, 0.6,
                ));
            } else {
                world = world.with_box(base, 1.0, 2.0);
            }
        }
        world
    };

    fn mean_ns(queries: usize, mut run: impl FnMut()) -> f64 {
        let start = std::time::Instant::now();
        for _ in 0..queries {
            run();
        }
        start.elapsed().as_secs_f64() / queries as f64 * 1e9
    }

    // Least-squares slope, ns per 1k colliders, over the measured
    // (population, ns) pairs.
    let slope = |points: &[(usize, f64)]| -> f64 {
        let n = points.len() as f64;
        let sum_x: f64 = points.iter().map(|(x, _)| *x as f64).sum();
        let sum_y: f64 = points.iter().map(|(_, y)| *y).sum();
        let sum_xy: f64 = points.iter().map(|(x, y)| *x as f64 * y).sum();
        let sum_xx: f64 = points.iter().map(|(x, _)| (*x as f64) * (*x as f64)).sum();
        (n * sum_xy - sum_x * sum_y) / (n * sum_xx - sum_x * sum_x) * 1000.0
    };

    // The probes: a street-center box (the per-tick miss case),
    // an in-collider box (the depenetration hit case), a per-tick
    // sweep, a camera-length segment along a street, and the long
    // diagonal — the honest waste row (which regime the
    // GRID_CELL_WASTE_FACTOR guard picks depends on the
    // population: linear at 128/512, grid from 2048 up).
    let street = [1.5, 0.0, 1.5];
    let (s_min, s_max) = player_box(street, &config);
    let (h_min, h_max) = player_box([0.0, 0.0, 0.0], &config);
    let cam_from = [1.5, 1.6, 1.5];
    let cam_to = [1.5, 1.6, 6.0];
    let diag_from = [-60.0, 1.0, -60.0];
    let diag_to = [60.0, 1.0, 60.0];

    let sizes = [128usize, 512, 2048, 8192, 32768];
    // Per-arm (population, ns) series: the six grid arms plus the
    // linear reference arms measured alongside (box_miss stands
    // for the mover arms, diag_ray for the segment arms).
    let mut grid_series: Vec<Vec<(usize, f64)>> = vec![Vec::new(); 6];
    let mut linear_box_series: Vec<(usize, f64)> = Vec::new();
    let mut linear_diag_series: Vec<(usize, f64)> = Vec::new();
    for size in sizes {
        let queries = ((600_000 / size as u64).clamp(100, 5000)) as usize;
        let build_start = std::time::Instant::now();
        let world = city_block(size);
        let build_ms = build_start.elapsed().as_secs_f64() * 1e3;
        let mut linear = world.clone();
        force_broad_phase(&mut linear, false);
        assert!(
            matches!(world.grid, BroadPhase::Grid(_)),
            "the city world at {size} activates the grid"
        );

        // Inline bit-identity on the probe set (the battery's
        // claim, restated on the timed populations).
        assert!(same_option_vec3(
            world.depenetration(s_min, s_max),
            linear.depenetration(s_min, s_max)
        ));
        assert!(same_sweep(
            world.sweep_axis(s_min, s_max, 0, 0.2),
            linear.sweep_axis(s_min, s_max, 0, 0.2)
        ));
        assert!(same_option_f32(
            world.segment_hit(diag_from, diag_to, 0.0),
            linear.segment_hit(diag_from, diag_to, 0.0)
        ));

        let t = |world: &CollisionWorld| -> [f64; 6] {
            [
                mean_ns(queries, || {
                    world.box_overlaps(s_min, s_max);
                }),
                mean_ns(queries, || {
                    world.depenetration(s_min, s_max);
                }),
                mean_ns(queries, || {
                    world.depenetration(h_min, h_max);
                }),
                mean_ns(queries, || {
                    world.sweep_axis(s_min, s_max, 0, 0.2);
                }),
                mean_ns(queries, || {
                    world.segment_hit(cam_from, cam_to, CAMERA_MARGIN);
                }),
                mean_ns(queries, || {
                    world.segment_hit(diag_from, diag_to, 0.0);
                }),
            ]
        };
        let grid_times = t(&world);
        let linear_times = t(&linear);
        if let BroadPhase::Grid(grid) = &world.grid {
            let entries: usize = grid.grid.cells.values().map(Vec::len).sum();
            println!(
                "[broad-phase-scaling] pop {size:6} · build {build_ms:8.3} ms · \
                 cells {} · entries {entries} · oversized {} · queries {queries}",
                grid.grid.cells.len(),
                grid.grid.oversized.len()
            );
        }
        println!(
            "[broad-phase-scaling] pop {size:6} · ns/query grid vs linear — \
             box_miss {:9.1}/{:9.1} · dep_miss {:9.1}/{:9.1} · dep_hit {:9.1}/{:9.1} · \
             sweep {:9.1}/{:9.1} · cam_ray {:9.1}/{:9.1} · diag_ray {:9.1}/{:9.1}",
            grid_times[0],
            linear_times[0],
            grid_times[1],
            linear_times[1],
            grid_times[2],
            linear_times[2],
            grid_times[3],
            linear_times[3],
            grid_times[4],
            linear_times[4],
            grid_times[5],
            linear_times[5]
        );
        for (arm, value) in grid_times.iter().enumerate() {
            grid_series[arm].push((size, *value));
        }
        linear_box_series.push((size, linear_times[0]));
        linear_diag_series.push((size, linear_times[5]));
        // Sanity bounds only (characterization, not a gate). The
        // per-record form (the 877590f/3e0c729 precedent): the
        // diagonal grid arm walks cells proportionally to the
        // population (the same class the CI runner fired on the
        // combat twin — 51.3 ms at 32,768 vs the fixed 50 ms);
        // corrected here in the same pass so the slower-runner
        // arithmetic cannot fire this file next.
        for ns in grid_times.iter().chain(linear_times.iter()) {
            assert!(
                ns.is_finite() && *ns < 5_000_000.0 + size as f64 * 4_000.0,
                "pop {size}: a query arm is absurdly slow: {ns} ns"
            );
        }
    }

    // The fitted slopes (ns per 1k colliders), grid vs linear per
    // arm — the delivery report's numbers.
    let arms = [
        "box_miss", "dep_miss", "dep_hit", "sweep", "cam_ray", "diag_ray",
    ];
    for (arm, series) in arms.iter().zip(&grid_series) {
        let grid_slope = slope(series);
        let (linear_slope, note) = if *arm == "box_miss" {
            (slope(&linear_box_series), "")
        } else if *arm == "diag_ray" {
            (
                slope(&linear_diag_series),
                " (the guard's mixed regime: linear below ~1k pop, grid above)",
            )
        } else {
            (
                slope(&linear_box_series),
                " (linear reference: box_miss arm)",
            )
        };
        println!(
            "[broad-phase-scaling] slope {arm:9}: grid {grid_slope:9.1} vs linear \
             {linear_slope:9.1} ns per 1k colliders{note}"
        );
    }
}
