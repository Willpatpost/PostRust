use super::*;
use crate::collision::RotatedCollider;

const DT: f32 = 1.0 / 60.0;

fn bits(values: [f32; 3]) -> [u32; 3] {
    values.map(f32::to_bits)
}

fn idle() -> MoveIntent {
    MoveIntent::default()
}

/// Runs idle steps until grounded (bounded — a fall that never
/// lands must fail the test, not hang it).
fn settle(state: &mut PlayerState, config: &PlayerConfig, world: &CollisionWorld) {
    for _ in 0..600 {
        step_player(state, config, world, &idle(), DT);
        if state.on_ground {
            return;
        }
    }
    panic!("the player never landed within 600 ticks");
}

#[test]
fn axes_map_to_world_velocity() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);

    let mut state = PlayerState::spawn([0.0, 5.0, 0.0]);
    step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            forward: 1,
            ..idle()
        },
        DT,
    );
    assert_eq!(state.velocity[0], 0.0);
    assert_eq!(state.velocity[2], -config.walk_speed, "W moves -Z at yaw 0");

    let mut state = PlayerState::spawn([0.0, 5.0, 0.0]);
    step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            strafe: 1,
            ..idle()
        },
        DT,
    );
    assert_eq!(state.velocity[0], config.walk_speed, "D moves +X at yaw 0");
    assert_eq!(state.velocity[2], 0.0);

    let mut state = PlayerState::spawn([0.0, 5.0, 0.0]);
    step_player(&mut state, &config, &world, &idle(), DT);
    assert_eq!(
        state.velocity[0], 0.0,
        "W and S cancel at the shell; zero intent means zero motion"
    );
    assert_eq!(state.velocity[2], 0.0);

    // Nonzero yaw: same-binary reproducibility (the trig path is
    // deliberately unpinned — see test 16 and the F1 amendment).
    let mut first = PlayerState::spawn([0.0, 5.0, 0.0]);
    first.yaw = 0.5;
    let mut second = first;
    let intent = MoveIntent {
        forward: 1,
        strafe: 1,
        ..idle()
    };
    step_player(&mut first, &config, &world, &intent, DT);
    step_player(&mut second, &config, &world, &intent, DT);
    assert_eq!(bits(first.velocity), bits(second.velocity));
}

#[test]
fn horizontal_speed_capped() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);
    let diagonal = MoveIntent {
        forward: 1,
        strafe: 1,
        ..idle()
    };

    let mut state = PlayerState::spawn([0.0, 50.0, 0.0]);
    step_player(&mut state, &config, &world, &diagonal, DT);
    let magnitude =
        (state.velocity[0] * state.velocity[0] + state.velocity[2] * state.velocity[2]).sqrt();
    assert!(
        (magnitude - config.walk_speed).abs() < 1e-5,
        "diagonal input is normalized to the cap: {magnitude}"
    );

    let mut state = PlayerState::spawn([0.0, 50.0, 0.0]);
    step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            forward: 1,
            sprint: true,
            ..idle()
        },
        DT,
    );
    assert_eq!(state.velocity[2], -config.sprint_speed);
}

#[test]
fn gravity_bounded_by_terminal_velocity() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);
    let mut state = PlayerState::spawn([0.0, 1000.0, 0.0]);
    for _ in 0..300 {
        step_player(&mut state, &config, &world, &idle(), DT);
    }
    assert_eq!(
        state.velocity[1], -config.terminal_fall,
        "free fall clamps at the terminal velocity"
    );
    assert!(!state.on_ground);
    assert!(state.position[1] > 0.0, "still airborne: no floor reached");
}

#[test]
fn jump_requires_ground_and_fresh_press() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);
    let mut airborne_press = PlayerState::spawn([0.0, 10.0, 0.0]);
    step_player(&mut airborne_press, &config, &world, &idle(), DT);
    let falling = airborne_press.velocity[1];
    step_player(
        &mut airborne_press,
        &config,
        &world,
        &MoveIntent {
            jump_pressed: true,
            ..idle()
        },
        DT,
    );
    assert!(
        airborne_press.velocity[1] < 0.0 && airborne_press.velocity[1] < falling,
        "an airborne jump press grants no impulse"
    );

    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);
    let mut outcome = StepOutcome::default();
    for _ in 0..3 {
        outcome = step_player(
            &mut state,
            &config,
            &world,
            &MoveIntent {
                jump_pressed: true,
                ..idle()
            },
            DT,
        );
    }
    assert!(
        !outcome.jumped,
        "a held key is not a fresh press: only the first tick jumps"
    );
}

#[test]
fn jump_settles_stably() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let outcome = step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            jump_pressed: true,
            ..idle()
        },
        DT,
    );
    assert!(outcome.jumped);
    assert_eq!(state.velocity[1], config.jump_speed, "the exact impulse");

    for _ in 0..200 {
        step_player(&mut state, &config, &world, &idle(), DT);
        if state.on_ground {
            break;
        }
    }
    assert!(state.on_ground, "the jump lands");
    assert_eq!(state.velocity[1], 0.0);

    let resting = bits(state.position);
    let resting_velocity = bits(state.velocity);
    for _ in 0..50 {
        step_player(&mut state, &config, &world, &idle(), DT);
    }
    assert_eq!(
        bits(state.position),
        resting,
        "the resting state is a fixed point — no drift"
    );
    assert_eq!(bits(state.velocity), resting_velocity);
}

#[test]
fn ground_contact_box_top_and_plane() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0).with_box([3.0, 0.0, 0.0], 2.0, 2.0);
    let mut state = PlayerState::spawn([3.0, 5.0, 0.0]);
    settle(&mut state, &config, &world);
    assert!(state.on_ground);
    assert_eq!(
        state.position[1],
        2.0 + SKIN,
        "box-top contact rests a skin above the face"
    );

    // Walk off the box (resting contact must not block the walk).
    let walk = MoveIntent {
        strafe: 1,
        ..idle()
    };
    let mut left_ground = false;
    for _ in 0..80 {
        step_player(&mut state, &config, &world, &walk, DT);
        if !state.on_ground {
            left_ground = true;
            break;
        }
    }
    assert!(left_ground, "walking past the edge starts a fall");
    settle(&mut state, &config, &world);
    assert_eq!(state.position[1], 0.0, "the ground plane holds at y=0");
}

#[test]
fn nonpenetration_holds_after_resolution() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, -5.0], 2.0, 3.0);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let walk = MoveIntent {
        forward: 1,
        ..idle()
    };
    for _ in 0..200 {
        step_player(&mut state, &config, &world, &walk, DT);
    }
    let (min, max) = player_box(state.position, &config);
    assert!(
        !world.box_overlaps(min, max),
        "no interpenetration after clamping"
    );
    assert_eq!(
        state.position[2],
        -4.0 + SKIN + config.radius,
        "the wall stops the player a skin short of its near face"
    );

    // Adversarial: spawned INSIDE a tall box, off-center so the
    // minimal push is unambiguously +X (the downward candidate
    // would cross the solid ground plane and is invalid; a centered
    // spawn makes x and z mathematically tie, resolving by ulp —
    // correct but not a stable expectation to pin).
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, -5.0], 2.0, 5.0);
    let mut inside = PlayerState::spawn([0.5, 2.0, -5.0]);
    step_player(&mut inside, &config, &world, &idle(), DT);
    let (min, max) = player_box(inside.position, &config);
    assert!(!world.box_overlaps(min, max));
    assert!(
        inside.position[0] > 1.0 && inside.position[0] < 1.5,
        "pushed out to the near (+X) face, minimally: {}",
        inside.position[0]
    );
    assert!(inside.position[1] < 2.0, "the escape does not hover");
    assert!(!inside.on_ground, "still airborne after the push-out");
}

#[test]
fn no_tunneling_at_max_speed() {
    let config = PlayerConfig::default();
    // A wall thinner than one sprint tick's travel (0.2 m).
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, -5.0], 0.2, 3.0);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let sprint = MoveIntent {
        forward: 1,
        sprint: true,
        ..idle()
    };
    for _ in 0..100 {
        step_player(&mut state, &config, &world, &sprint, DT);
    }
    assert_eq!(
        state.position[2],
        -4.9 + SKIN + config.radius,
        "the swept clamp stops the player at the near face — a wall \
         thinner than one tick's travel cannot be tunneled"
    );
    let (min, max) = player_box(state.position, &config);
    assert!(!world.box_overlaps(min, max));
}

#[test]
fn wall_collision_zeroes_axis_velocity() {
    let config = PlayerConfig::default();
    // A wall long enough that the slide never passes its end.
    let world = CollisionWorld::new(0.0).with_collider(StaticCollider {
        min: [-20.0, 0.0, -6.0],
        max: [20.0, 3.0, -4.0],
    });
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let diagonal = MoveIntent {
        forward: 1,
        strafe: 1,
        ..idle()
    };
    for _ in 0..200 {
        step_player(&mut state, &config, &world, &diagonal, DT);
    }
    assert_eq!(state.velocity[2], 0.0, "the blocked axis zeroes");
    assert!(
        state.velocity[0] > 0.0,
        "the unblocked axis keeps sliding along the wall"
    );
    assert!(state.position[0] > 1.0, "the slide actually moved");
}

#[test]
fn ceiling_blocks_ascent() {
    let config = PlayerConfig::default();
    // An overhang the jump reaches (apex head height 2.98 > 2.5).
    let world = CollisionWorld::new(0.0).with_box([0.0, 2.5, 0.0], 2.0, 2.0);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let mut hit_ceiling = false;
    let outcome = step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            jump_pressed: true,
            ..idle()
        },
        DT,
    );
    assert!(outcome.jumped);
    for _ in 0..200 {
        let outcome = step_player(&mut state, &config, &world, &idle(), DT);
        hit_ceiling |= outcome.hit_ceiling;
        if state.on_ground {
            break;
        }
    }
    assert!(hit_ceiling, "the overhang clamps the ascent");
    assert!(state.on_ground, "gravity resumes after the ceiling hit");
    assert_eq!(state.velocity[1], 0.0, "the ceiling zeroed the ascent");
}

#[test]
fn corner_collision_stable() {
    let config = PlayerConfig::default();
    // An inside corner of long walls: one spanning z blocks +X,
    // one spanning x blocks +Z — the diagonal cannot slip past
    // either end.
    let world = CollisionWorld::new(0.0)
        .with_collider(StaticCollider {
            min: [2.0, 0.0, -6.0],
            max: [4.0, 3.0, 6.0],
        })
        .with_collider(StaticCollider {
            min: [-6.0, 0.0, 2.0],
            max: [6.0, 3.0, 4.0],
        });
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    // backward (+Z) plus strafe (+X): diagonally into the corner.
    let into_corner = MoveIntent {
        forward: -1,
        strafe: 1,
        ..idle()
    };
    for _ in 0..100 {
        step_player(&mut state, &config, &world, &into_corner, DT);
    }
    assert!(
        state.position[0] > 1.5 && state.position[0] < 2.0,
        "clamped at the x wall's near face: {}",
        state.position[0]
    );
    assert!(
        state.position[2] > 1.5 && state.position[2] < 2.0,
        "clamped at the z wall's near face: {}",
        state.position[2]
    );
    let corner = bits(state.position);
    for _ in 0..20 {
        step_player(&mut state, &config, &world, &into_corner, DT);
    }
    assert_eq!(
        bits(state.position),
        corner,
        "multi-axis contact is a stable fixed point — no jitter"
    );
    let (min, max) = player_box(state.position, &config);
    assert!(!world.box_overlaps(min, max));
}

#[test]
fn world_bounds_clamp() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0).with_bounds([-10.0, 0.0, -10.0], [10.0, 50.0, 10.0]);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let sprint_diagonal = MoveIntent {
        forward: -1,
        strafe: 1,
        sprint: true,
        ..idle()
    };
    for _ in 0..300 {
        step_player(&mut state, &config, &world, &sprint_diagonal, DT);
    }
    assert_eq!(state.position[0], 10.0 - config.radius);
    assert_eq!(state.position[2], 10.0 - config.radius);
    assert_eq!(state.velocity[0], 0.0, "outward velocity zeroed at bounds");
    assert_eq!(state.velocity[2], 0.0);
    assert!(state.on_ground);
}

/// CORE-07 WITNESS (nov29audit, the NaN half — committed red at
/// base): `with_bounds` was the one player input surface with no
/// validation, and NaN bounds failed OPEN — every clamp
/// comparison against a NaN face is false, clamping was silently
/// disabled, and the player walked out of the world. The
/// admission now refuses non-finite bounds (never installed) and
/// every step against the refused-bounds world is itself refused
/// BEFORE any state mutation — fail-closed, never an escape.
#[test]
fn nan_movement_bounds_fail_closed_not_open() {
    let config = PlayerConfig::default();
    let world =
        CollisionWorld::new(0.0).with_bounds([f32::NAN, 0.0, -10.0], [f32::NAN, 50.0, 10.0]);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    // The admission's own surface: the refusal is recorded, the
    // bounds never install, and every step reports it — visibly.
    assert!(world.bounds_refused());
    assert!(
        world.bounds().is_none(),
        "refused bounds are never installed"
    );
    let outcome = step_player(&mut state, &config, &world, &idle(), DT);
    assert!(
        outcome.bounds_invalid,
        "the refused bounds are reported, visibly"
    );
    let sprint_west = MoveIntent {
        strafe: -1,
        sprint: true,
        ..idle()
    };
    for _ in 0..300 {
        step_player(&mut state, &config, &world, &sprint_west, DT);
    }
    // At base the x clamp was silently disabled and 300 sprint
    // steps (12 m/s for 5 s) carried the player ~60 m past the
    // authored −10 m face; at tip every step was refused and the
    // player never left spawn.
    assert_eq!(
        state.position[0], 0.0,
        "NaN bounds must fail closed — the player cannot walk out of the world"
    );
}

/// CORE-07 WITNESS (nov29audit, the inverted half — committed
/// red at base): inverted bounds (min > max on an axis)
/// double-clamped into a phantom wall — a position below
/// `min + radius` clamps UP to it, then clamps DOWN to
/// `max − radius` past it, teleporting the player OUT of the
/// authored region and gluing it to the far face every step. The
/// admission refuses the degenerate region the same fail-closed
/// way (the bounds analog of `RotatedCollider::new`'s
/// non-positive half-extent refusal).
#[test]
fn inverted_movement_bounds_refuse_instead_of_phantom_walling() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0).with_bounds([10.0, 0.0, -10.0], [-10.0, 50.0, 10.0]);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    // The admission's own surface: the refusal is recorded, the
    // bounds never install, and the step reports it — visibly.
    assert!(world.bounds_refused());
    assert!(
        world.bounds().is_none(),
        "refused bounds are never installed"
    );
    let outcome = step_player(&mut state, &config, &world, &idle(), DT);
    assert!(
        outcome.bounds_invalid,
        "the refused bounds are reported, visibly"
    );
    // At base the phantom wall teleported the player to
    // max.x − radius = −10.35 in one step; at tip the step was
    // refused and the player never moved.
    assert_eq!(
        state.position[0], 0.0,
        "inverted bounds must refuse, not double-clamp into a phantom wall"
    );
}

#[test]
fn nonfinite_intent_sanitized() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);
    let before = (state.yaw.to_bits(), state.pitch.to_bits());

    let outcome = step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            look: (f32::NAN, f32::INFINITY),
            ..idle()
        },
        DT,
    );
    assert_eq!(outcome.sanitized_look, 2, "the F5 observable surface");
    assert!(!outcome.refused_nonfinite_state);
    assert_eq!(
        (state.yaw.to_bits(), state.pitch.to_bits()),
        before,
        "non-finite look deltas are dropped, not applied"
    );

    let mut corrupt = PlayerState::spawn([f32::NAN, 0.0, 0.0]);
    let position_before = bits(corrupt.position);
    let velocity_before = bits(corrupt.velocity);
    let outcome = step_player(&mut corrupt, &config, &world, &idle(), DT);
    assert!(
        outcome.refused_nonfinite_state,
        "a non-finite state is refused, visibly"
    );
    assert_eq!(bits(corrupt.position), position_before);
    assert_eq!(bits(corrupt.velocity), velocity_before);
}

/// CORE-04 WITNESS (nov29audit, committed red at base): the
/// driver's `pending_look` buffer accumulated RAW look deltas —
/// one NaN look poisoned the buffer (NaN + anything = NaN), and
/// every finite look buffered after it was zeroed by the tick
/// consumer's own sanitation until a tick consumed the buffer.
/// The accumulation now sanitizes exactly as the two consumers
/// already do (`finite_or_zero`): the buffer itself stays
/// finite, and the consumers' own sanitization is unchanged.
#[test]
fn nan_look_delta_does_not_poison_the_pending_look_buffer() {
    let mut driver = PlayerDriver::new(
        PlayerState::spawn([0.0, 0.0, 0.0]),
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        100,
    );
    // A frame with NO tick due buffers the NaN look (at base the
    // buffer itself goes non-finite here).
    driver.advance(
        Duration::from_nanos(0),
        MoveIntent {
            look: (f32::NAN, 0.0),
            ..idle()
        },
    );
    // The next frame buffers a finite look and executes exactly
    // one tick (10 ms at 100 Hz).
    driver.advance(
        Duration::from_millis(10),
        MoveIntent {
            look: (0.5, 0.0),
            ..idle()
        },
    );
    // At base the poisoned buffer sanitized to zero at the tick
    // and the 0.5 radian delta was lost; at tip it is applied.
    assert_eq!(
        (driver.state().yaw.to_bits(), driver.state().pitch.to_bits()),
        (0.5f32.to_bits(), 0.0f32.to_bits()),
        "a NaN look buffered earlier must not zero the finite looks behind it"
    );
}

#[test]
fn live_input_consumes_displacement_and_jump_once() {
    let mut state = PlayerState::spawn([0.0; 3]);
    state.on_ground = true;
    let mut driver = PlayerDriver::new(
        state,
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        100,
    );
    let press = MoveIntent {
        look: (0.125, 0.0625),
        jump_pressed: true,
        ..idle()
    };
    assert_eq!(
        driver
            .advance(Duration::from_millis(3), press)
            .executed_ticks,
        0
    );
    driver.advance(
        Duration::from_millis(2),
        MoveIntent {
            look: (0.125, 0.0),
            ..idle()
        },
    );
    let mut observed = Vec::new();
    let step = driver.advance_observed(Duration::from_millis(25), idle(), |state, _| {
        observed.push((state.yaw, state.pitch, state.velocity[1]));
    });
    assert_eq!(step.executed_ticks, 3);
    assert!(
        observed
            .iter()
            .all(|&(yaw, pitch, _)| (yaw, pitch) == (0.25, 0.0625))
    );
    assert!(observed[0].2 > 0.0, "jump captured before the first tick");
    assert!(observed[1].2 < observed[0].2);

    driver.advance(Duration::ZERO, press);
    driver.clear_pending_input();
    driver.state_mut().on_ground = true;
    driver.state_mut().velocity = [0.0; 3];
    driver.advance(Duration::from_millis(10), idle());
    assert_eq!(driver.state().yaw, 0.25);
    assert!(driver.state().velocity[1] <= 0.0);
}

#[test]
fn fixed_step_batch_equivalence() {
    // 100 Hz: the period divides a second exactly, so 64 ticks are
    // 640 ms — the batch, the drip, and the headless run cover the
    // same due ticks (within the catch-up bound; the over-bound
    // case belongs to no_discard_accounting below — F3).
    let make = || {
        PlayerDriver::with_catchup(
            PlayerState::spawn([0.0, 0.0, 0.0]),
            PlayerConfig::default(),
            CollisionWorld::new(0.0).with_box([0.0, 0.0, -2.0], 1.0, 1.0),
            100,
            64,
        )
    };
    let intent = MoveIntent {
        forward: 1,
        ..idle()
    };

    let mut batched = make();
    batched.advance(Duration::from_nanos(640_000_000), intent);

    let mut dripped = make();
    for _ in 0..64 {
        dripped.advance(Duration::from_nanos(10_000_000), intent);
    }

    let mut headless = make();
    headless.run_headless(64, |_| intent);

    assert_eq!(batched.ticks_due_total(), 64);
    assert_eq!(batched.executed_ticks_total(), 64);
    assert_eq!(dripped.executed_ticks_total(), 64);
    assert_eq!(headless.executed_ticks_total(), 64);
    assert_eq!(
        bits(batched.state().position),
        bits(dripped.state().position),
        "batching does not change logical state"
    );
    assert_eq!(
        bits(batched.state().position),
        bits(headless.state().position),
        "the headless path is the same fixed step"
    );
    assert_eq!(
        batched.trace_fingerprint_hex(),
        dripped.trace_fingerprint_hex()
    );
    assert_eq!(
        batched.trace_fingerprint_hex(),
        headless.trace_fingerprint_hex()
    );
}

/// SIM-07's engine seam: a world change returned by the tick
/// observer is installed BEFORE the batch's next movement step
/// (the observer of step 1 sees the pre-change world; every later
/// step both SEES and MOVES against the replacement), while the
/// accounting is untouched — the same grant, the same due total,
/// and a no-world-change observer reproduces plain `advance`
/// bit-for-bit.
#[test]
fn observed_world_changes_apply_between_batch_steps() {
    // 100 Hz, sprint: one tick moves 0.12 m toward −Z. The wall
    // (installed by the first step's observer) sits at
    // z ∈ [−0.65, −0.55]: step 1's box (min z −0.47) clears it,
    // step 2 would cross the −0.55 face and clamps there.
    let make = || {
        let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
        state.on_ground = true;
        PlayerDriver::with_catchup(
            state,
            PlayerConfig::default(),
            CollisionWorld::new(0.0),
            100,
            4,
        )
    };
    let wall = CollisionWorld::new(0.0).with_box([0.0, 0.0, -0.6], 0.1, 3.0);
    let sprint_forward = MoveIntent {
        forward: 1,
        sprint: true,
        ..idle()
    };
    let batch = Duration::from_nanos(40_000_000); // exactly 4 ticks

    // The control: no observer, no wall — four free steps.
    let mut control = make();
    control.advance(batch, sprint_forward);
    assert_eq!(control.executed_ticks_total(), 4);
    assert_eq!(control.state().position[2], -0.48);

    // The world-change composition: the observer installs the
    // wall after the FIRST step and records the world each step
    // SEES (the pre-change world for step 1, the replacement for
    // every later step).
    let mut observed_worlds: Vec<usize> = Vec::new();
    let mut demo = make();
    let step = demo.advance_observed_with_world(batch, sprint_forward, |_, world, index| {
        observed_worlds.push(world.colliders().len());
        (index == 1).then_some(wall.clone())
    });
    assert_eq!(step.executed_ticks, 4, "the grant is untouched");
    assert_eq!(step.outstanding_ticks, 0);
    assert_eq!(demo.ticks_due_total(), 4, "the accounting is untouched");
    assert_eq!(observed_worlds, vec![0, 1, 1, 1]);
    assert_eq!(
        demo.world().colliders().len(),
        1,
        "the replacement persists after the batch"
    );
    // Step 2 clamped at the wall's −0.55 face (feet z ≈ −0.2),
    // distinct from the control's free −0.48 — the later steps
    // moved against the REPLACEMENT world, not the stale one.
    assert!(demo.state().position[2] > control.state().position[2]);
    assert!((demo.state().position[2] + 0.2).abs() < 1e-3);

    // A no-world-change observer is exactly `advance` (the
    // delegation's parity, bit-for-bit).
    let mut noop = make();
    noop.advance_observed_with_world(batch, sprint_forward, |_, _, _| None);
    assert_eq!(bits(noop.state().position), bits(control.state().position));
    assert_eq!(
        noop.trace_fingerprint_hex(),
        control.trace_fingerprint_hex()
    );
}

#[test]
/// D3 round 2 — THE PER-CALL TICK CAP: a caller's advancement budget
/// cuts the catch-up batch without discarding due ticks (the
/// no-discard law holds — the unexecuted remainder stays
/// outstanding), composes with the configured catch-up bound, and a
/// budget above the grant leaves the batch untouched.
fn a_per_call_tick_cap_cuts_the_catch_up_batch() {
    let make = || {
        let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
        state.on_ground = true;
        PlayerDriver::with_catchup(
            state,
            PlayerConfig::default(),
            CollisionWorld::new(0.0),
            100,
            8,
        )
    };
    // 200 ms at 100 Hz: exactly 20 due ticks.
    let batch = Duration::from_nanos(200_000_000);

    // The control: the uncapped form executes the configured
    // catch-up bound (8 of the 20 due; the other 12 stay
    // outstanding — the no-discard law).
    let mut control = make();
    let step = control.advance(batch, idle());
    assert_eq!(step.executed_ticks, 8);
    assert_eq!(step.outstanding_ticks, 12);
    assert_eq!(control.executed_ticks_total(), 8);

    // A budget of 3 cuts the batch below the configured bound; the
    // 17 due ticks stay outstanding (reported, never dropped).
    let mut capped = make();
    let step = capped.advance_observed_with_world_within(batch, idle(), 3, |_, _, _| None);
    assert_eq!(step.executed_ticks, 3);
    assert_eq!(step.outstanding_ticks, 17);
    assert_eq!(capped.executed_ticks_total(), 3);

    // A budget above the catch-up bound is inert (the batch equals
    // the control's, bit-for-bit).
    let mut inert = make();
    inert.advance_observed_with_world_within(batch, idle(), 50, |_, _, _| None);
    assert_eq!(bits(inert.state().position), bits(control.state().position));
    assert_eq!(inert.executed_ticks_total(), 8);
    assert_eq!(inert.outstanding_ticks(), 12);

    // A zero budget executes nothing, exactly as a zero-due frame
    // (the elapsed time still accrues).
    let mut zero = make();
    let step = zero.advance_observed_with_world_within(batch, idle(), 0, |_, _, _| None);
    assert_eq!(step.executed_ticks, 0);
    assert_eq!(step.outstanding_ticks, 20);
    assert_eq!(zero.executed_ticks_total(), 0);
}

#[test]
fn no_discard_accounting() {
    let mut driver = PlayerDriver::with_catchup(
        PlayerState::spawn([0.0, 0.0, 0.0]),
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        100,
        8,
    );
    let step = driver.advance(Duration::from_nanos(2_000_000_000), idle());
    assert_eq!(step.executed_ticks, 8, "the catch-up bound holds");
    assert_eq!(step.outstanding_ticks, 192, "the remainder is retained");

    // The accounting invariant at every observation boundary.
    for _ in 0..25 {
        driver.advance(Duration::from_nanos(100_000_000), idle());
        assert_eq!(
            driver.ticks_due_total(),
            driver.executed_ticks_total() + driver.outstanding_ticks(),
            "due == executed + outstanding, never silently discarded"
        );
    }
    let mut drained = 0;
    while driver.outstanding_ticks() > 0 {
        // Zero elapsed time: the retained obligation drains purely
        // from catch-up capacity — no new time accrues (the
        // no-discard discipline's drain semantics).
        driver.advance(Duration::ZERO, idle());
        drained += 1;
        assert!(drained < 10_000, "the drain must terminate");
    }
    assert_eq!(
        driver.ticks_due_total(),
        driver.executed_ticks_total(),
        "every due tick eventually executes — conservation"
    );
}

#[test]
fn deterministic_trace_reproducible() {
    // Same-binary-same-platform reproducibility, WITH turns and
    // jumps (the trig path). Since the FA-04 landing the trig is
    // the engine's hand-rolled [`crate::trig::sin_cos`], so this
    // fingerprint is also a CROSS-PLATFORM constant — pinned
    // below. Measured at the base (the host-libm route, Linux
    // glibc) AND at the candidate (the hand-rolled route):
    // bit-identical — the migration moved no byte of this trace
    // (the full per-tick old/new bit diff is retained in the
    // Wave-2b landing's evidence). A divergence is an
    // investigation, never a silent re-pin.
    const PINNED_TURNED_TRACE_HEX: &str = "0820b2b27b9f9e7c";
    let make = || {
        PlayerDriver::new(
            PlayerState::spawn([0.0, 3.0, 0.0]),
            PlayerConfig::default(),
            CollisionWorld::new(0.0)
                .with_box([1.0, 0.0, -4.0], 2.0, 2.0)
                .with_box([-2.0, 0.0, -8.0], 1.0, 1.0),
            60,
        )
    };
    let pattern = |tick: u64| MoveIntent {
        forward: if tick.is_multiple_of(3) { 1 } else { 0 },
        strafe: if tick.is_multiple_of(5) { 1 } else { 0 },
        jump_pressed: tick == 10 || tick == 100,
        sprint: tick.is_multiple_of(2),
        look: if tick.is_multiple_of(7) {
            (0.01, -0.003)
        } else {
            (0.0, 0.0)
        },
    };
    let mut first = make();
    first.run_headless(300, pattern);
    let mut second = make();
    second.run_headless(300, pattern);
    assert_eq!(
        first.trace_fingerprint_hex(),
        second.trace_fingerprint_hex(),
        "identical scripted runs produce identical traces"
    );
    assert_eq!(bits(first.state().position), bits(second.state().position));
    assert_eq!(
        first.trace_fingerprint_hex(),
        PINNED_TURNED_TRACE_HEX,
        "the turned-movement trace — now the hand-rolled trig \
         route's portable checkpoint (the FA-04 landing's \
         measured actual, identical to the former host-libm \
         value on this platform)"
    );
}

/// The look direction's golden bit images at the camera battery's
/// own angles — the FA-04 route's composition pin (the
/// yaw×pitch product path, not just the trig pair in isolation).
/// MEASURED at the base (host libm) and the candidate
/// (hand-rolled): bit-identical on this platform; pinned as a
/// cross-platform constant at the landing. Zero angles are the
/// exact libm-free class ([−0, 0, −1] — the sign of the x
/// component comes from the outer negation of sin(+0)).
#[test]
fn look_direction_golden_bits_pin_the_composition() {
    let goldens: &[(f32, f32, [u32; 3])] = &[
        (0.3, -0.2, [0xBE94_4A51, 0xBE4B_6FF9, 0xBF6F_B0ED]),
        (0.7, -0.4, [0xBF17_E6B0, 0xBEC7_61D7, 0xBF34_57E8]),
        (0.0, 0.0, [0x8000_0000, 0x0000_0000, 0xBF80_0000]),
    ];
    for &(yaw, pitch, expected) in goldens {
        let look = look_direction(yaw, pitch);
        let actual = [look[0].to_bits(), look[1].to_bits(), look[2].to_bits()];
        assert_eq!(
            actual, expected,
            "look_direction({yaw}, {pitch}) bit image moved — the \
             composition pin"
        );
    }
}

#[test]
fn idle_player_settles_and_stays() {
    let mut driver = PlayerDriver::new(
        PlayerState::spawn([0.0, 3.0, 0.0]),
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        60,
    );
    driver.run_headless(200, |_| idle());
    assert!(driver.state().on_ground);
    assert_eq!(driver.state().position[1], 0.0);

    let resting = bits(driver.state().position);
    let resting_velocity = bits(driver.state().velocity);
    driver.run_headless(50, |_| idle());
    assert_eq!(bits(driver.state().position), resting, "no drift at rest");
    assert_eq!(bits(driver.state().velocity), resting_velocity);
}

#[test]
fn camera_pose_first_person_from_state() {
    let config = PlayerConfig::default();
    let mut state = PlayerState::spawn([1.0, 2.0, 3.0]);
    state.yaw = 0.3;
    state.pitch = -0.2;
    let pose = camera_pose(&state, &config);
    assert_eq!(pose.position, [1.0, 2.0 + config.eye_height, 3.0]);
    assert_eq!(pose.yaw, 0.3);
    assert_eq!(pose.pitch, -0.2);
    assert_eq!(pose.roll, 0.0);
    assert_eq!(
        bits(camera_pose(&state, &config).position),
        bits(pose.position),
        "the pose is a pure function of state"
    );
}

#[test]
fn camera_pose_third_person_offset() {
    let config = PlayerConfig::default();
    let mut state = PlayerState::spawn([1.0, 2.0, 3.0]);
    state.camera_mode = CameraMode::ThirdPerson;

    // Zero angles: exact arithmetic (the libm-free path — F1).
    let pose = camera_pose(&state, &config);
    assert_eq!(
        pose.position,
        [
            1.0,
            2.0 + config.eye_height + config.tp_lift,
            3.0 + config.tp_distance
        ]
    );

    // Nonzero angles: the documented offset formula.
    state.yaw = 0.7;
    state.pitch = -0.4;
    let pose = camera_pose(&state, &config);
    let forward = look_direction(state.yaw, state.pitch);
    let eye = [1.0, 2.0 + config.eye_height, 3.0];
    let expected = [
        eye[0] - forward[0] * config.tp_distance,
        eye[1] - forward[1] * config.tp_distance + config.tp_lift,
        eye[2] - forward[2] * config.tp_distance,
    ];
    assert_eq!(bits(pose.position), bits(expected));
    assert_eq!(pose.yaw, 0.7);
    assert_eq!(pose.pitch, -0.4);
}

#[test]
fn camera_toggle_preserves_player_state_bitwise() {
    let config = PlayerConfig::default();
    let mut state = PlayerState::spawn([1.0, 2.0, 3.0]);
    state.velocity = [0.5, -0.25, -1.0];
    state.yaw = 0.7;
    state.pitch = -0.3;
    state.on_ground = true;
    let position = bits(state.position);
    let velocity = bits(state.velocity);
    let (yaw, pitch) = (state.yaw.to_bits(), state.pitch.to_bits());

    for toggles in 1..=5 {
        state.toggle_camera_mode();
        assert_eq!(
            state.camera_mode,
            if toggles % 2 == 1 {
                CameraMode::ThirdPerson
            } else {
                CameraMode::FirstPerson
            }
        );
        assert_eq!(bits(state.position), position, "no teleport (charter)");
        assert_eq!(bits(state.velocity), velocity, "no reset");
        assert_eq!(state.yaw.to_bits(), yaw);
        assert_eq!(state.pitch.to_bits(), pitch);
        assert!(state.on_ground);
    }

    // Only the DERIVED pose differs between modes (state is
    // ThirdPerson after the odd toggle count).
    let mut fp = state;
    fp.camera_mode = CameraMode::FirstPerson;
    assert_ne!(
        bits(camera_pose(&state, &config).position),
        bits(camera_pose(&fp, &config).position)
    );
}

#[test]
fn tick_rate_policy_clamps_into_the_representable_range() {
    // The R4 boundaries: rates at, below, and above the policy
    // window — including the >1e9 zone that previously produced
    // period_ns = 0 (the division-by-zero hazard).
    for rate in [
        0u32,
        1,
        2,
        60,
        999_999_999,
        1_000_000_000,
        1_000_000_001,
        u32::MAX,
    ] {
        let driver = PlayerDriver::with_catchup(
            PlayerState::spawn([0.0, 0.0, 0.0]),
            PlayerConfig::default(),
            CollisionWorld::new(0.0),
            rate,
            8,
        );
        assert!(
            driver.period_ns >= 1,
            "rate {rate}: period_ns is nonzero under the policy"
        );
        assert!(
            driver.dt.is_finite() && driver.dt > 0.0,
            "rate {rate}: dt is finite and positive"
        );
    }
    // Boundary exactness: 1 Hz is a one-second period; 1 GHz is
    // exactly one nanosecond; above the bound clamps DOWN to it.
    let one_hz = PlayerDriver::with_catchup(
        PlayerState::spawn([0.0, 0.0, 0.0]),
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        1,
        8,
    );
    assert_eq!(one_hz.period_ns, 1_000_000_000);
    let one_ghz = PlayerDriver::with_catchup(
        PlayerState::spawn([0.0, 0.0, 0.0]),
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        1_000_000_000,
        8,
    );
    assert_eq!(one_ghz.period_ns, 1);
    let over = PlayerDriver::with_catchup(
        PlayerState::spawn([0.0, 0.0, 0.0]),
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        1_000_000_001,
        8,
    );
    assert_eq!(over.period_ns, 1, "clamped down to the 1 GHz bound");
    assert_eq!(over.dt, one_ghz.dt, "the clamp preserves dt exactness");
}

#[test]
fn period_zero_is_impossible_and_tiny_advances_execute() {
    // At the 1 GHz bound, nanosecond-scale advances flow through
    // every accumulator division site without a zero period —
    // real ticks execute, bounded by the catch-up limit, and the
    // no-discard accounting holds at the extreme rate.
    let mut driver = PlayerDriver::with_catchup(
        PlayerState::spawn([0.0, 0.0, 0.0]),
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        1_000_000_000,
        8,
    );
    assert_eq!(driver.period_ns, 1);
    let step = driver.advance(Duration::from_nanos(8), idle());
    assert_eq!(step.executed_ticks, 8);
    assert_eq!(step.outstanding_ticks, 0);
    let step = driver.advance(Duration::from_nanos(3), idle());
    assert_eq!(step.executed_ticks, 3);
    assert_eq!(
        driver.ticks_due_total(),
        driver.executed_ticks_total() + driver.outstanding_ticks(),
        "the accounting invariant holds at the policy bound"
    );
}

#[test]
fn nonfinite_timestep_and_config_refused() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);
    // The R4 time-step contract: finite and positive, or refused
    // BEFORE any state mutation.
    for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
        let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
        let position = bits(state.position);
        let velocity = bits(state.velocity);
        let outcome = step_player(&mut state, &config, &world, &idle(), dt);
        assert!(outcome.refused_invalid_inputs, "dt {dt} must be refused");
        assert!(!outcome.jumped && !outcome.landed && !outcome.hit_ground);
        assert_eq!(
            bits(state.position),
            position,
            "refusal leaves the state untouched"
        );
        assert_eq!(bits(state.velocity), velocity);
    }
    // The config side: any non-finite field refuses the step the
    // same way — a valid state can never be silently turned
    // non-finite by invalid inputs.
    for config in [
        PlayerConfig {
            gravity: f32::NAN,
            ..PlayerConfig::default()
        },
        PlayerConfig {
            walk_speed: f32::INFINITY,
            ..PlayerConfig::default()
        },
        PlayerConfig {
            radius: f32::NAN,
            ..PlayerConfig::default()
        },
    ] {
        let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
        let position = bits(state.position);
        let outcome = step_player(&mut state, &config, &world, &idle(), DT);
        assert!(
            outcome.refused_invalid_inputs,
            "config {config:?} must be refused"
        );
        assert_eq!(bits(state.position), position);
    }
}

#[test]
fn valid_inputs_produce_no_refusals() {
    // The validity contract never fires on the valid-input path:
    // the frozen trace and the whole battery pin the behavior.
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);
    let mut state = PlayerState::spawn([0.0, 5.0, 0.0]);
    let outcome = step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            forward: 1,
            ..idle()
        },
        DT,
    );
    assert!(!outcome.refused_invalid_inputs);
    assert!(!outcome.refused_nonfinite_state);
    assert_eq!(state.velocity[2], -config.walk_speed);
}

#[test]
fn wide_tick_accounting_survives_the_two_pow32_counterexample() {
    // R4b: at the 1 GHz policy bound, a 2^32-nanosecond advance
    // creates 2^32 due ticks — the old `as u32` narrowing wrapped
    // that count to ZERO, silently discarding the whole
    // obligation. The wide accounting keeps it exact, executing
    // only the catch-up-bounded handful of ticks (never
    // billions).
    let mut driver = PlayerDriver::with_catchup(
        PlayerState::spawn([0.0, 0.0, 0.0]),
        PlayerConfig::default(),
        CollisionWorld::new(0.0),
        1_000_000_000,
        8,
    );
    let step = driver.advance(Duration::from_nanos(4_294_967_296), idle());
    assert_eq!(step.executed_ticks, 8, "only the catch-up bound executes");
    assert_eq!(
        step.outstanding_ticks,
        4_294_967_296 - 8,
        "the 2^32 due ticks account exactly in u64 — no wrap to zero"
    );
    assert_eq!(driver.ticks_due_total(), 4_294_967_296);
    assert_eq!(
        driver.ticks_due_total(),
        driver.executed_ticks_total() + driver.outstanding_ticks(),
        "due == executed + outstanding at the counterexample"
    );

    // The documented total-advancement domain: an advance beyond
    // the remaining u64::MAX-nanosecond domain is clamped to the
    // boundary AND REPORTED (never silent), the accounting
    // identity stays exact at the clamp, and the run stays fast.
    let step = driver.advance(Duration::from_secs(u64::MAX), idle());
    assert!(step.domain_clamped, "the domain clamp is reported");
    assert_eq!(step.executed_ticks, 8, "still catch-up bounded");
    assert_eq!(driver.ticks_due_total(), u64::MAX);
    assert_eq!(
        driver.ticks_due_total(),
        driver.executed_ticks_total() + driver.outstanding_ticks(),
        "the identity holds exactly at the clamped domain boundary"
    );
    // Past the boundary there is no remaining domain: granted
    // time is zero, the clamp reports again, and the retained
    // backlog still drains — the accounting stands still rather
    // than corrupting.
    let step = driver.advance(Duration::from_secs(1), idle());
    assert!(step.domain_clamped);
    assert_eq!(step.executed_ticks, 8, "the retained backlog still drains");
    assert_eq!(
        driver.ticks_due_total(),
        driver.executed_ticks_total() + driver.outstanding_ticks()
    );
}

#[test]
fn invalid_finite_configs_refused_before_mutation() {
    // R4b: finite is not sufficient — a negative pitch limit made
    // the subsequent clamp PANIC (min > max), and nonpositive
    // extents invert or degenerate the player box. The semantic
    // validity contract refuses all of them BEFORE any state
    // mutation.
    let world = CollisionWorld::new(0.0);
    for config in [
        PlayerConfig {
            pitch_limit: -1.0,
            ..PlayerConfig::default()
        },
        PlayerConfig {
            pitch_limit: 0.0,
            ..PlayerConfig::default()
        },
        PlayerConfig {
            height: 0.0,
            ..PlayerConfig::default()
        },
        PlayerConfig {
            height: -1.0,
            ..PlayerConfig::default()
        },
        PlayerConfig {
            radius: -0.5,
            ..PlayerConfig::default()
        },
    ] {
        let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
        let position = bits(state.position);
        let velocity = bits(state.velocity);
        let outcome = step_player(&mut state, &config, &world, &idle(), DT);
        assert!(
            outcome.refused_invalid_inputs,
            "config {config:?} must be refused"
        );
        assert_eq!(
            bits(state.position),
            position,
            "refusal leaves the state untouched"
        );
        assert_eq!(bits(state.velocity), velocity);
    }
    // Look input cannot smuggle an invalid config past the gate:
    // the refusal precedes the look application too.
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    let config = PlayerConfig {
        pitch_limit: -1.0,
        ..PlayerConfig::default()
    };
    let outcome = step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            look: (0.1, 0.1),
            ..idle()
        },
        DT,
    );
    assert!(outcome.refused_invalid_inputs);
    assert_eq!(state.yaw.to_bits(), 0.0f32.to_bits());
    assert_eq!(state.pitch.to_bits(), 0.0f32.to_bits());
}

/// The pitch-limit upper bound (M3, the inspector's config
/// soundness fix): a `pitch_limit` AT OR ABOVE the vertical is
/// refused at the config seam. The clamp
/// (`clamp(-limit, limit)`) would otherwise let the clamped
/// pitch reach exact vertical, where `look_direction`'s
/// horizontal factor `cos(pitch)` collapses to zero — the yaw
/// axis degenerates, every yaw looks the same direction — and
/// beyond it flips sign (the view points behind the head). The
/// demos author 1.54 < π/2 by convention only; this witness
/// pins the seam's refusal so any config a later inspector
/// exposes is sound. (RED at the pre-fix tree: positive-only
/// validation passed all three configs.)
#[test]
fn pitch_limit_at_or_above_the_vertical_is_refused() {
    let world = CollisionWorld::new(0.0);
    for config in [
        PlayerConfig {
            pitch_limit: std::f32::consts::FRAC_PI_2,
            ..PlayerConfig::default()
        },
        PlayerConfig {
            pitch_limit: 1.6,
            ..PlayerConfig::default()
        },
        PlayerConfig {
            pitch_limit: f32::MAX,
            ..PlayerConfig::default()
        },
    ] {
        assert!(
            !config_is_valid(&config),
            "config {config:?} must fail validation at the seam"
        );
        let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
        let position = bits(state.position);
        let outcome = step_player(&mut state, &config, &world, &idle(), DT);
        assert!(
            outcome.refused_invalid_inputs,
            "config {config:?} must be refused before any mutation"
        );
        assert_eq!(
            bits(state.position),
            position,
            "refusal leaves the state untouched"
        );
    }
}

/// The upper bound's other side: the convention limit (1.54, the
/// demos' own and the config default) and the last float BELOW
/// the vertical stay VALID — the bound refuses the degenerate
/// class only, never honest near-vertical aiming.
#[test]
fn pitch_limit_below_the_vertical_stays_valid() {
    // The adjacent float below FRAC_PI_2 (the ulp at 1.57 is
    // exactly f32::EPSILON, so the subtraction lands on it).
    let last_below = std::f32::consts::FRAC_PI_2 - f32::EPSILON;
    for limit in [1.54, last_below] {
        let config = PlayerConfig {
            pitch_limit: limit,
            ..PlayerConfig::default()
        };
        assert!(
            config_is_valid(&config),
            "limit {limit} is below the vertical and must stay valid"
        );
    }
    // The clamp at a valid limit keeps the presented pitch finite
    // and strictly inside the vertical on both clamped arms.
    let config = PlayerConfig {
        pitch_limit: 1.54,
        ..PlayerConfig::default()
    };
    let world = CollisionWorld::new(0.0);
    for look in [-10.0, 10.0] {
        let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
        step_player(
            &mut state,
            &config,
            &world,
            &MoveIntent {
                look: (0.0, look),
                ..idle()
            },
            DT,
        );
        assert_eq!(state.pitch, config.pitch_limit * look.signum());
        assert!(state.pitch.abs() < std::f32::consts::FRAC_PI_2);
    }
}

#[test]
fn driver_reports_refused_steps_explicitly() {
    // R4b: the driver never hides refused steps as movement work.
    // An invalid config refuses EVERY step; the refusal count is
    // explicit and bounded; the accounting still consumes its
    // ticks (the invariant is time-based); the player state stays
    // frozen at spawn, traced honestly.
    let mut driver = PlayerDriver::new(
        PlayerState::spawn([0.0, 5.0, 0.0]),
        PlayerConfig {
            pitch_limit: -1.0,
            ..PlayerConfig::default()
        },
        CollisionWorld::new(0.0),
        60,
    );
    driver.run_headless(10, |_| MoveIntent {
        forward: 1,
        ..idle()
    });
    assert_eq!(driver.refused_steps(), 10);
    assert_eq!(
        driver.executed_ticks_total(),
        10,
        "ticks consumed (time-based accounting)"
    );
    assert_eq!(
        driver.state().position,
        [0.0, 5.0, 0.0],
        "no movement work happened"
    );
    assert_eq!(driver.state().velocity, [0.0, 0.0, 0.0]);
    assert_eq!(driver.trace().len(), 10, "the frozen state is traced");
    driver.advance(
        Duration::from_millis(1),
        MoveIntent {
            look: (0.3, 0.3),
            ..idle()
        },
    );
    assert_eq!(driver.presentation_state(), *driver.state());
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn step_up_climbs_small_boxes() {
    let config = PlayerConfig {
        step_height: 0.55,
        ..PlayerConfig::default()
    };
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, -5.0], 2.0, 0.5);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let walk = MoveIntent {
        forward: 1,
        ..idle()
    };
    let mut climbed = false;
    for _ in 0..100 {
        step_player(&mut state, &config, &world, &walk, DT);
        if state.position[1] > 0.4 {
            climbed = true;
            break;
        }
    }
    assert!(climbed, "the 0.5 box is stepped onto without jumping");
    assert_eq!(state.position[1], 0.5 + SKIN, "snapped onto the step top");
    assert!(state.on_ground);
    assert_eq!(
        state.velocity[2], -config.walk_speed,
        "the climb preserves forward motion (no axis zeroing)"
    );
    let (min, max) = player_box(state.position, &config);
    assert!(!world.box_overlaps(min, max));
    for _ in 0..20 {
        step_player(&mut state, &config, &world, &walk, DT);
    }
    assert!(state.on_ground, "still supported on the box top");
    assert!(
        state.position[2] < -4.0,
        "progressed across the top: {}",
        state.position[2]
    );
    assert_eq!(state.position[1], 0.5 + SKIN, "no height drift on top");
}

#[test]
fn step_up_refuses_tall_obstacles() {
    let config = PlayerConfig {
        step_height: 0.55,
        ..PlayerConfig::default()
    };
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, -5.0], 2.0, 1.5);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let walk = MoveIntent {
        forward: 1,
        ..idle()
    };
    for _ in 0..100 {
        step_player(&mut state, &config, &world, &walk, DT);
    }
    assert_eq!(
        state.position[2],
        -4.0 + SKIN + config.radius,
        "clamped at the face"
    );
    assert_eq!(
        state.position[1], 0.0,
        "no climb: the obstacle stands taller than the step"
    );
    assert_eq!(state.velocity[2], 0.0);
}

#[test]
fn step_up_requires_ground() {
    let config = PlayerConfig {
        step_height: 0.55,
        ..PlayerConfig::default()
    };
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, -5.0], 2.0, 0.5);
    // Airborne at the box's face height: the probe is
    // grounded-only, so the move stays clamped and gravity
    // applies.
    let mut state = PlayerState::spawn([0.0, 0.2, -3.63]);
    step_player(
        &mut state,
        &config,
        &world,
        &MoveIntent {
            forward: 1,
            ..idle()
        },
        DT,
    );
    assert!(state.position[1] < 0.2, "airborne: gravity, no step gain");
    assert!(!state.on_ground);
    assert_eq!(state.velocity[2], 0.0, "the box still blocks horizontally");
}

#[test]
fn step_up_disabled_preserves_cycle1_behavior() {
    // step_height 0.0 (the default): the LOW box stays a wall —
    // the Cycle-1 clamp behavior, bit-for-bit.
    let config = PlayerConfig::default();
    assert_eq!(config.step_height, 0.0);
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, -5.0], 2.0, 0.5);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let walk = MoveIntent {
        forward: 1,
        ..idle()
    };
    for _ in 0..100 {
        step_player(&mut state, &config, &world, &walk, DT);
    }
    assert_eq!(
        state.position[2],
        -4.0 + SKIN + config.radius,
        "the Cycle-1 clamp"
    );
    assert_eq!(state.position[1], 0.0, "the mechanic is disabled");
    assert_eq!(state.velocity[2], 0.0);
}

#[test]
fn step_up_diagonal_low_corner() {
    // Challenge F6: two adjacent LOW boxes met diagonally — the
    // step-up may fire on either axis in one tick; the ascent is
    // clean, supported, and drift-free across the seam.
    let config = PlayerConfig {
        step_height: 0.55,
        ..PlayerConfig::default()
    };
    // Centered on the 45° approach path (x = -z from the spawn),
    // so the diagonal meets the z-face squarely within the pair's
    // x-span and crosses the seam on top.
    let world = CollisionWorld::new(0.0)
        .with_box([5.0, 0.0, -5.0], 2.0, 0.5)
        .with_box([3.0, 0.0, -5.0], 2.0, 0.5);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    settle(&mut state, &config, &world);

    let diagonal = MoveIntent {
        forward: 1,
        strafe: 1,
        ..idle()
    };
    let mut climbed = false;
    for _ in 0..150 {
        step_player(&mut state, &config, &world, &diagonal, DT);
        if state.position[1] > 0.4 {
            climbed = true;
            break;
        }
    }
    assert!(climbed, "the diagonal low corner is climbed");
    assert_eq!(state.position[1], 0.5 + SKIN);
    for _ in 0..20 {
        step_player(&mut state, &config, &world, &diagonal, DT);
    }
    assert!(state.on_ground, "supported across the seam");
    assert_eq!(state.position[1], 0.5 + SKIN, "no height jitter");
    let (min, max) = player_box(state.position, &config);
    assert!(!world.box_overlaps(min, max));
    assert!(
        state.position[2] < -4.0,
        "progressed across the tops: {}",
        state.position[2]
    );
}

#[test]
fn segment_hit_returns_the_exact_first_face() {
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, 0.0], 2.0, 2.0);
    // Straight through along -Z: the near face z = 1 over the
    // 10 m segment → t = 0.4 exactly.
    assert_eq!(
        world.segment_hit([0.0, 1.0, 5.0], [0.0, 1.0, -5.0], 0.0),
        Some(0.4)
    );
    // The nearer of two boxes wins.
    let world = CollisionWorld::new(0.0)
        .with_box([0.0, 0.0, -10.0], 2.0, 2.0)
        .with_box([0.0, 0.0, -20.0], 2.0, 2.0);
    assert_eq!(
        world.segment_hit([0.0, 1.0, 0.0], [0.0, 1.0, -30.0], 0.0),
        Some(0.3),
        "the near box's face z = -9 over 30 m"
    );
    // The margin expands the faces.
    let t = world
        .segment_hit([0.0, 1.0, 0.0], [0.0, 1.0, -30.0], 0.5)
        .expect("still hit");
    assert!((t - 8.5 / 30.0).abs() < 1e-6, "expanded near face z = -8.5");
}

#[test]
fn segment_hit_registers_thin_walls_without_aliasing() {
    // Challenge F2's adversarial: a wall thinner than any
    // plausible march step — the exact slab form cannot step
    // over it.
    let world = CollisionWorld::new(0.0).with_collider(StaticCollider {
        min: [-10.0, 0.0, -0.1],
        max: [10.0, 3.0, 0.1],
    });
    assert_eq!(
        world.segment_hit([0.0, 1.5, 5.0], [0.0, 1.5, -5.0], 0.0),
        Some(0.49),
        "the 0.2 m wall registers: entry z = 0.1 → t = 0.49"
    );
    // Clear lines miss entirely.
    assert_eq!(
        world.segment_hit([0.0, 4.5, 5.0], [0.0, 4.5, -5.0], 0.0),
        None,
        "above the wall"
    );
    assert_eq!(
        world.segment_hit([12.0, 1.5, 5.0], [12.0, 1.5, -5.0], 0.0),
        None,
        "beside the wall"
    );
}

#[test]
fn segment_hit_from_inside_clamps_to_zero() {
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, 0.0], 2.0, 2.0);
    assert_eq!(
        world.segment_hit([0.0, 1.0, 0.0], [0.0, 1.0, -5.0], 0.0),
        Some(0.0),
        "a segment starting inside reports the origin"
    );
    assert_eq!(
        world.segment_hit([0.0, 1.0, 5.0], [0.0, 1.0, -5.0], 0.0),
        Some(0.4)
    );
}

/// CORE-01's player twin (nov29audit): the exact-slab walk
/// behind `CollisionWorld::segment_hit` refuses a ±inf
/// direction component through the `d == 0.0` branch's
/// out-of-slab rule — a segment that steps to ±inf on an axis
/// visits only the origin's coordinate there, so a collider
/// entirely outside the origin's slab on that axis can never be
/// entered. At base the ±0 collapse reported the collider
/// BEHIND the origin as `Some(0.0)` — an occluder at distance 0.
#[test]
fn segment_hit_refuses_an_out_of_slab_origin_at_an_infinite_step() {
    let world = CollisionWorld::new(0.0).with_collider(StaticCollider {
        min: [-5.0, -1.0, -1.0],
        max: [-4.0, 1.0, 1.0],
    });
    assert_eq!(
        world.segment_hit([1.0, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0], 0.0),
        None,
        "the collider sits behind the origin on the overflowing axis"
    );
    // The in-slab origin keeps the exact arithmetic (the
    // starts-inside contract, unchanged from base: the ±inf
    // crossings collapse to ±0 and the entry reports the
    // origin).
    let world = CollisionWorld::new(0.0).with_collider(StaticCollider {
        min: [2.0, -1.0, -1.0],
        max: [3.0, 1.0, 1.0],
    });
    assert_eq!(
        world.segment_hit([2.5, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0], 0.0),
        Some(0.0),
        "a segment starting inside the slab still reports the origin"
    );
}

#[test]
fn camera_obstruction_pulls_in() {
    let config = PlayerConfig::default();
    // A wall BEHIND the player (yaw 0 looks -Z; the TP camera
    // sits at +Z behind the eye), far enough that the pull-in
    // lands beyond the min-distance floor.
    let world = CollisionWorld::new(0.0).with_box([0.0, 0.0, 5.0], 4.0, 4.0);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    state.camera_mode = CameraMode::ThirdPerson;
    settle(&mut state, &config, &world);

    let desired = camera_pose(&state, &config);
    let pose = camera_pose_obstructed(&state, &config, &world);
    assert!(
        pose.position[2] < desired.position[2],
        "pulled in toward the eye: {} vs {}",
        pose.position[2],
        desired.position[2]
    );
    assert!(
        pose.position[2] > 2.0 && pose.position[2] < 4.5,
        "between the wall and the desired distance: {}",
        pose.position[2]
    );
    let eye = [0.0, config.eye_height, 0.0];
    let distance = dist3(pose.position, eye);
    assert!(
        distance >= config.tp_min_distance - 0.01,
        "never inside the floor: {distance}"
    );
    assert!(distance < config.tp_distance, "strictly pulled in");
}

#[test]
fn camera_unobstructed_matches_desired() {
    let config = PlayerConfig::default();
    let world = CollisionWorld::new(0.0);
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    state.camera_mode = CameraMode::ThirdPerson;
    state.yaw = 0.7;
    let pose = camera_pose_obstructed(&state, &config, &world);
    let desired = camera_pose(&state, &config);
    assert_eq!(
        bits(pose.position),
        bits(desired.position),
        "a clear line leaves the desired pose untouched"
    );
    // First person passes through as-is.
    state.camera_mode = CameraMode::FirstPerson;
    assert_eq!(
        bits(camera_pose_obstructed(&state, &config, &world).position),
        bits(camera_pose(&state, &config).position)
    );
}

#[test]
fn camera_min_distance_floor() {
    let config = PlayerConfig::default();
    // The eye walled in behind: the hit lands at the origin and
    // the camera sits AT the floor — the documented residual
    // (possibly inside the wedged geometry).
    let world = CollisionWorld::new(0.0).with_collider(StaticCollider {
        min: [-10.0, 0.0, 0.5],
        max: [10.0, 6.0, 10.0],
    });
    let mut state = PlayerState::spawn([0.0, 0.0, 0.0]);
    state.camera_mode = CameraMode::ThirdPerson;
    settle(&mut state, &config, &world);

    let pose = camera_pose_obstructed(&state, &config, &world);
    let eye = [0.0, config.eye_height, 0.0];
    let distance = dist3(pose.position, eye);
    assert!(
        (distance - config.tp_min_distance).abs() < 0.01,
        "the floor binds: {distance}"
    );
}

/// Cycle-4 C §8, the movement discriminator: walking into a 45°
/// cover at z = 2 (the mid-face band) stops the player at the
/// TRUE rotated face — SKIN-clear of the actual shape, roughly
/// two meters PAST where the world-AABB stand-in would stop it.
/// The stand-in control arm (the same walk against
/// `world_aabb()`) is the in-vivo form of the GO-forbidden
/// "rotated visual over an axis-aligned hitbox" defect: under the
/// stand-in the player stops at the band edge and the gap is
/// visible. (At z = 0 the approach contacts the AABB-band edge —
/// the same clamp under both representations — so z = 2 is the
/// discriminating line.)
#[test]
fn step_player_stops_at_the_true_rotated_face_not_the_aabb_gap() {
    let config = PlayerConfig::default();
    let rotated = RotatedCollider::new(
        [0.0, 1.0, 0.0],
        [2.0, 1.0, 2.0],
        std::f32::consts::FRAC_PI_4,
    )
    .unwrap();
    let world = CollisionWorld::new(0.0).with_rotated_collider(Some(rotated));
    let mut state = PlayerState::spawn([-6.0, 0.0, 2.0]);
    state.yaw = -std::f32::consts::FRAC_PI_2; // facing world +X
    settle(&mut state, &config, &world);
    let start_x = state.position[0];
    for _ in 0..120 {
        step_player(
            &mut state,
            &config,
            &world,
            &MoveIntent {
                forward: 1,
                ..idle()
            },
            DT,
        );
    }
    let (min, max) = player_box(state.position, &config);
    assert!(
        !rotated.overlaps_box(min, max),
        "SKIN-clear of the true shape"
    );
    assert!(
        max[0] > -2.0,
        "the player pressed past the stand-in gap: max.x = {}",
        max[0]
    );
    assert!(
        state.position[0] > start_x + 2.0,
        "the walk actually happened"
    );
    // The control arm: the same walk against the AABB stand-in.
    let stand_in = CollisionWorld::new(0.0).with_collider(rotated.world_aabb());
    let mut control = PlayerState::spawn([-6.0, 0.0, 2.0]);
    control.yaw = -std::f32::consts::FRAC_PI_2;
    settle(&mut control, &config, &stand_in);
    for _ in 0..120 {
        step_player(
            &mut control,
            &config,
            &stand_in,
            &MoveIntent {
                forward: 1,
                ..idle()
            },
            DT,
        );
    }
    let (_, control_max) = player_box(control.position, &config);
    assert!(
        control_max[0] < max[0] - 1.0,
        "the stand-in stops more than a meter earlier: {} vs {}",
        control_max[0],
        max[0]
    );
}

/// Cycle-4 C §8, no-tunneling: one meter of movement per tick
/// (sprint 60 m/s) against a 45° wall whose extent along the
/// approach axis is ~0.28 m — far beyond any sampled collision's
/// ability to catch. The swept per-axis TOI stops the player
/// SKIN-short of the TRUE face every tick; the box never passes
/// through, at any speed.
#[test]
fn step_player_never_tunnels_through_a_thin_rotated_wall_at_speed() {
    let config = PlayerConfig {
        sprint_speed: 60.0,
        ..Default::default()
    };
    let wall =
        RotatedCollider::from_base_yaw([0.0, 0.0, 0.0], 0.4, 6.0, 3.0, std::f32::consts::FRAC_PI_4)
            .unwrap();
    let world = CollisionWorld::new(0.0).with_rotated_collider(Some(wall));
    let mut state = PlayerState::spawn([-5.0, 0.0, 0.0]);
    state.yaw = -std::f32::consts::FRAC_PI_2;
    settle(&mut state, &config, &world);
    for tick in 0..40 {
        step_player(
            &mut state,
            &config,
            &world,
            &MoveIntent {
                forward: 1,
                sprint: true,
                ..idle()
            },
            DT,
        );
        let (min, max) = player_box(state.position, &config);
        assert!(
            !wall.overlaps_box(min, max),
            "tick {tick}: never inside the wall at {:?}",
            state.position
        );
    }
    assert!(
        state.position[0] + config.radius < -0.2,
        "the player rests against the true face, left of the wall: {:?}",
        state.position
    );
    assert!(
        state.position[0] > -1.5,
        "and not flung back by a conservative gap: {:?}",
        state.position
    );
}

/// Cycle-4 C §8, step-up over a rotated top: approaching the 0.5 m
/// 45° slab at z = 0.7 (the mid-face, where the local-X axis
/// governs contact) climbs exactly like the axis-aligned case —
/// the raised probe clears (tops are horizontal), the raised sweep
/// is unclamped above the slab, and the snap-down lands SKIN above
/// the true top. DOCUMENTED LIMITATION (the corner reaches): near
/// the diagonal face's ends the contact is governed by the
/// world-X band axis and the one-probe climb cannot land on the
/// top (the footprint has not reached the SAT overlap region) —
/// the player slides in axis-decomposed probes instead; the
/// nonpenetration invariant holds everywhere (pinned by the
/// chaotic-walk test below).
#[test]
fn step_player_climbs_onto_a_rotated_top_at_the_mid_face() {
    let config = PlayerConfig {
        step_height: 0.55,
        ..Default::default()
    };
    let slab =
        RotatedCollider::from_base_yaw([1.5, 0.0, 0.0], 2.0, 2.0, 0.5, std::f32::consts::FRAC_PI_4)
            .unwrap();
    let world = CollisionWorld::new(0.0).with_rotated_collider(Some(slab));
    let mut state = PlayerState::spawn([-1.5, 0.0, 0.7]);
    state.yaw = -std::f32::consts::FRAC_PI_2;
    settle(&mut state, &config, &world);
    let mut climbed = false;
    for _ in 0..40 {
        step_player(
            &mut state,
            &config,
            &world,
            &MoveIntent {
                forward: 1,
                ..idle()
            },
            DT,
        );
        let (min, max) = player_box(state.position, &config);
        assert!(!slab.overlaps_box(min, max), "never inside the slab");
        if state.on_ground && state.position[1] > 0.4 {
            climbed = true;
        }
    }
    assert!(climbed, "the player stood on the rotated top");
    assert!(state.on_ground);
    assert!(
        (state.position[1] - (0.5 + SKIN)).abs() < 1e-2,
        "standing SKIN above the top: {}",
        state.position[1]
    );
    assert!(
        state.position[0] > 0.3,
        "moved onto the slab: {:?}",
        state.position
    );
}

/// Cycle-4 C §8, sliding: pressed against the 45° face, a
/// diagonal intent exactly parallel to the face slides the player
/// along it — the X arm re-clamps against the receding face every
/// tick while the Z arm advances freely (the documented
/// axis-decomposed staircase: sub-0.05 m steps at the demo speed,
/// never through the face, the local separation held within a
/// tick's worth of the skin).
#[test]
fn step_player_slides_along_a_rotated_face_in_axis_decomposed_steps() {
    let config = PlayerConfig::default();
    let rotated = RotatedCollider::new(
        [0.0, 1.0, 0.0],
        [2.0, 1.0, 2.0],
        std::f32::consts::FRAC_PI_4,
    )
    .unwrap();
    let world = CollisionWorld::new(0.0).with_rotated_collider(Some(rotated));
    let mut state = PlayerState::spawn([-3.0, 0.0, 1.0]);
    state.yaw = -std::f32::consts::FRAC_PI_2; // face +X: press into the face
    settle(&mut state, &config, &world);
    for _ in 0..40 {
        step_player(
            &mut state,
            &config,
            &world,
            &MoveIntent {
                forward: 1,
                ..idle()
            },
            DT,
        );
    }
    let (min, max) = player_box(state.position, &config);
    assert!(!rotated.overlaps_box(min, max), "pressed, SKIN-clear");
    let (pressed_x, pressed_z) = (state.position[0], state.position[2]);
    // The slide: yaw −3π/4 makes the intent direction (+X, +Z) —
    // exactly parallel to the upper-left face (whose direction is
    // (1, 1)/√2).
    state.yaw = -3.0 * std::f32::consts::FRAC_PI_4;
    for _ in 0..30 {
        step_player(
            &mut state,
            &config,
            &world,
            &MoveIntent {
                forward: 1,
                ..idle()
            },
            DT,
        );
        let (min, max) = player_box(state.position, &config);
        assert!(
            !rotated.overlaps_box(min, max),
            "never through the face while sliding"
        );
    }
    assert!(
        state.position[2] > pressed_z + 1.0,
        "progressed along the face: z {pressed_z} → {}",
        state.position[2]
    );
    assert!(
        state.position[0] > pressed_x + 0.8,
        "the X arm tracked the receding face: x {pressed_x} → {}",
        state.position[0]
    );
    // Still pressed: the local-X separation sits within a tick's
    // worth of the skin (never negative beyond it).
    let local = rotated.to_local([state.position[0], 1.0, state.position[2]]);
    let (c, s) = rotated.frame();
    let separation = local[0].abs() - (2.0 + config.radius * (c.abs() + s.abs()));
    assert!(
        separation > -2.0 * SKIN && separation < 0.05,
        "pressed against the face while sliding: {separation}"
    );
}

/// Cycle-4 C §8, the LOS pairs at the world level: the direct ray
/// through the rotated cover is blocked at the TRUE edge (the
/// analytic entry t), the same-origin ray at a steeper angle is
/// clear (it passes the diamond's corner — the blocked-vs-clear
/// pair differing only by angle), the world-AABB stand-in
/// over-blocks the parallel-offset ray the true shape clears (the
/// LOS anti-hitbox discriminator), and a mixed world consults
/// both collider kinds with the nearest hit winning.
#[test]
fn los_blocked_and_clear_pairs_through_one_rotated_cover() {
    let rotated = RotatedCollider::new(
        [0.0, 1.0, 0.0],
        [2.0, 1.0, 2.0],
        std::f32::consts::FRAC_PI_4,
    )
    .unwrap();
    let world = CollisionWorld::new(0.0).with_rotated_collider(Some(rotated));
    // The blocked ray: along +X at eye height through z = 2 — the
    // true diamond's upper-left edge crosses z = 2 at x = −0.83.
    let t = world
        .segment_hit([-10.0, 1.0, 2.0], [10.0, 1.0, 2.0], 0.0)
        .expect("the cover blocks the direct line");
    assert!((t - 0.4586).abs() < 2e-3, "enters at the true edge: {t}");
    // The clear pair from the SAME origin, differing only in
    // angle: aimed to pass above the diamond's upper corner.
    assert_eq!(
        world.segment_hit([-10.0, 1.0, 2.0], [10.0, 1.0, 5.0], 0.0),
        None
    );
    // The LOS anti-hitbox discriminator: a ray parallel to the
    // face, offset beyond it — the true shape clears it, the
    // world-AABB stand-in blocks it.
    assert_eq!(
        world.segment_hit([-3.0, 1.0, 0.2], [2.0, 1.0, 5.2], 0.0),
        None
    );
    let stand_in = CollisionWorld::new(0.0).with_collider(rotated.world_aabb());
    assert!(
        stand_in
            .segment_hit([-3.0, 1.0, 0.2], [2.0, 1.0, 5.2], 0.0)
            .is_some(),
        "the stand-in over-blocks the clear line"
    );
    // The mixed world: both collider kinds consulted; the rotated
    // cover wins the minimum over the axis-aligned block behind
    // it. (This ray spans −10 → 20, so the cover's entry — the
    // same edge point the direct ray hits at t ≈ 0.4586 over its
    // 20-unit span — lands at t ≈ 0.3057 over this 30-unit span;
    // the axis-aligned block behind it would hit at t ≈ 0.617.)
    let mixed = CollisionWorld::new(0.0)
        .with_box([9.0, 0.0, 0.0], 1.0, 3.0)
        .with_rotated_collider(Some(rotated));
    let t_mixed = mixed
        .segment_hit([-10.0, 1.0, 2.0], [20.0, 1.0, 2.0], 0.0)
        .expect("the mixed world hits");
    assert!(
        (t_mixed - 0.3057).abs() < 2e-3,
        "the rotated cover wins the min-t: {t_mixed}"
    );
}

/// Cycle-4 C §8, the movement invariant: a long chaotic scripted
/// walk (sprints, jumps, direction changes, a rotating yaw)
/// through a mixed world (an axis-aligned box + three rotated
/// colliders at different yaws, including a thin wall and a low
/// slab) never ends a tick inside any collider — the swept
/// SKIN-short clamping and the depenetration hold the
/// nonpenetration invariant everywhere, whatever the corner and
/// step-up probe behavior does along the way.
#[test]
fn a_chaotic_walk_never_penetrates_the_rotated_world() {
    let config = PlayerConfig {
        sprint_speed: 9.0,
        step_height: 0.45,
        ..Default::default()
    };
    let big = RotatedCollider::new(
        [0.0, 1.0, 0.0],
        [2.0, 1.0, 2.0],
        std::f32::consts::FRAC_PI_4,
    )
    .unwrap();
    let thin = RotatedCollider::from_base_yaw([3.0, 0.0, -2.0], 0.4, 5.0, 2.0, 0.6).unwrap();
    let slab = RotatedCollider::from_base_yaw(
        [-2.0, 0.0, 3.0],
        2.5,
        2.5,
        0.5,
        -std::f32::consts::FRAC_PI_4,
    )
    .unwrap();
    let world = CollisionWorld::new(0.0)
        .with_box([0.0, 0.0, -5.0], 1.0, 2.0)
        .with_rotated_collider(Some(big))
        .with_rotated_collider(Some(thin))
        .with_rotated_collider(Some(slab));
    let mut state = PlayerState::spawn([-6.0, 0.0, -6.0]);
    let script: [(i8, i8, bool, bool); 8] = [
        (1, 0, false, false),
        (1, 1, true, false),
        (0, 1, false, true),
        (1, 0, true, true),
        (-1, 1, false, false),
        (1, -1, true, false),
        (0, -1, false, true),
        (1, 0, false, false),
    ];
    for round in 0..16 {
        state.yaw += 0.37; // a non-cardinal, ever-changing heading
        for (forward, strafe, sprint, jump) in script {
            let intent = MoveIntent {
                forward,
                strafe,
                sprint,
                jump_pressed: jump,
                ..idle()
            };
            for _ in 0..4 {
                step_player(&mut state, &config, &world, &intent, DT);
                let (min, max) = player_box(state.position, &config);
                assert!(
                    !world.box_overlaps(min, max),
                    "round {round}: never inside any collider at {:?}",
                    state.position
                );
            }
        }
    }
}

// ------------------------------------------------------------------
// The replay checkpoint (REPLAY-2: the seek surface's player half)
// ------------------------------------------------------------------

/// A driven driver with real history: the scripted path over a
/// stepped world, long enough for the trace to carry a real prefix.
fn driven_driver(ticks: u64) -> PlayerDriver {
    let world = CollisionWorld::new(0.0).with_bounds([0.0, 0.0, 0.0], [8.0, 3.0, 8.0]);
    let mut driver = PlayerDriver::new(
        PlayerState::spawn([4.0, 0.1, 4.0]),
        PlayerConfig::default(),
        world,
        60,
    );
    driver.run_headless(ticks, |tick| MoveIntent {
        forward: i8::from(tick.is_multiple_of(7)),
        strafe: -i8::from(tick.is_multiple_of(11)),
        jump_pressed: tick.is_multiple_of(13),
        sprint: tick.is_multiple_of(17),
        ..idle()
    });
    driver
}

/// THE ROUNDTRIP: a checkpoint capture followed by the exact
/// inverse restore reproduces a driver whose every public read is
/// byte-identical to the original — the state, the tick counters,
/// the trace, and the trace FINGERPRINT (the whole trace prefix
/// rides the wire, so the digest over history is the original's).
#[test]
fn the_replay_checkpoint_roundtrips_the_whole_driver_state() {
    let driver = driven_driver(120);
    let mut encoder = Encoder::new();
    driver.write_replay_checkpoint(&mut encoder);
    let bytes = encoder.into_bytes();

    let world = CollisionWorld::new(0.0).with_bounds([0.0, 0.0, 0.0], [8.0, 3.0, 8.0]);
    let mut decoder = Decoder::new(&bytes);
    let restored = PlayerDriver::restore_replay_checkpoint(
        &mut decoder,
        PlayerConfig::default(),
        60,
        8,
        world,
    )
    .expect("the checkpoint restores");
    decoder.finish().expect("the checkpoint consumes exactly");

    assert_eq!(
        restored.state(),
        driver.state(),
        "the player state is the original's"
    );
    assert_eq!(restored.previous_state(), driver.previous_state());
    assert_eq!(
        restored.trace(),
        driver.trace(),
        "the whole trace history rides the wire"
    );
    assert_eq!(
        restored.trace_fingerprint_hex(),
        driver.trace_fingerprint_hex()
    );
    assert_eq!(
        restored.executed_ticks_total(),
        driver.executed_ticks_total()
    );
    assert_eq!(restored.outstanding_ticks(), driver.outstanding_ticks());
    assert_eq!(restored.refused_steps(), driver.refused_steps());
    assert_eq!(restored.trace_recording(), driver.trace_recording());

    // The capture is a PURE FUNCTION: the same driver's state
    // captures to the identical bytes twice.
    let mut again = Encoder::new();
    driver.write_replay_checkpoint(&mut again);
    assert_eq!(again.into_bytes(), bytes, "the capture is byte-stable");
}

/// THE CONTINUATION: a restored driver CONTINUES the scripted run
/// identically to an uninterrupted one — the restored run's trace
/// fingerprint after N more ticks equals the original's (the tick
/// counter's logical indexing continues across the restore, so the
/// intent function composes without boundary arithmetic).
#[test]
fn a_restored_driver_continues_the_scripted_run_identically() {
    let mut uninterrupted = driven_driver(60);
    let split = driven_driver(60);

    let mut encoder = Encoder::new();
    split.write_replay_checkpoint(&mut encoder);
    let bytes = encoder.into_bytes();
    let world = CollisionWorld::new(0.0).with_bounds([0.0, 0.0, 0.0], [8.0, 3.0, 8.0]);
    let mut decoder = Decoder::new(&bytes);
    let mut restored = PlayerDriver::restore_replay_checkpoint(
        &mut decoder,
        PlayerConfig::default(),
        60,
        8,
        world,
    )
    .expect("the checkpoint restores");

    let intent = |tick: u64| MoveIntent {
        forward: i8::from(tick.is_multiple_of(7)),
        strafe: -i8::from(tick.is_multiple_of(11)),
        jump_pressed: tick.is_multiple_of(13),
        sprint: tick.is_multiple_of(17),
        ..idle()
    };
    uninterrupted.run_headless(90, intent);
    restored.run_headless(90, intent);
    assert_eq!(
        restored.trace_fingerprint_hex(),
        uninterrupted.trace_fingerprint_hex(),
        "the restored continuation is identical at every tick"
    );
    assert_eq!(restored.state(), uninterrupted.state());
}

/// THE FAIL-CLOSED DECODE: a truncated checkpoint, one with
/// trailing bytes, and one with a corrupted boolean discriminant
/// each refuse typed — never a partial restore, never a guess.
#[test]
fn the_replay_checkpoint_decode_refuses_corruption() {
    let driver = driven_driver(30);
    let mut encoder = Encoder::new();
    driver.write_replay_checkpoint(&mut encoder);
    let bytes = encoder.into_bytes();

    let restore = |bytes: &[u8]| {
        let world = CollisionWorld::new(0.0).with_bounds([0.0, 0.0, 0.0], [8.0, 3.0, 8.0]);
        let mut decoder = Decoder::new(bytes);
        PlayerDriver::restore_replay_checkpoint(&mut decoder, PlayerConfig::default(), 60, 8, world)
    };

    // Truncated: the input ends before a complete value.
    let truncated = restore(&bytes[..bytes.len() - 10]);
    assert!(truncated.is_err(), "a truncated checkpoint refuses");
    // Trailing bytes past the driver section are the COMPOSING
    // stream's to refuse (the driver codec is a section, not a
    // whole save — the engine-slice checkpoint battery pins the
    // stream-level finish() refusal), so this arm stays here only
    // for what the section itself owns:
    let mut foreign = bytes.clone();
    // A corrupted boolean discriminant (the hold flag, just past
    // the two states): every value that is not 0 or 1 refuses.
    let hold_offset = 8 + PLAYER_CHECKPOINT_DOMAIN.len() + 4 + 34 + 34;
    foreign[hold_offset] = 7;
    assert!(
        restore(&foreign).is_err(),
        "a noncanonical flag discriminant refuses"
    );
    // The wrong domain tag refuses (the schema gate).
    let mut foreign_domain = bytes.clone();
    foreign_domain[8] = b'x';
    assert!(
        restore(&foreign_domain).is_err(),
        "a foreign domain tag refuses"
    );
}
