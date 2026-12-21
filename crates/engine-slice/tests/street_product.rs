//! The D6 STREET PRODUCT battery — the PURE legs (bigzip intake,
//! ANALYSIS.md §2 Lane C / DESKTOP-HANDOFF §C): the STREET PLAY CORE
//! (`engine_slice::app::street_play`) is pure CPU — and so is its
//! proof: the deterministic fixed-tick route (chartered: stops,
//! reversal, departure, teleport, return), real player collision
//! against the shop fronts AND props (the swept stop faces, the
//! no-penetration law over every trace entry, the curb step-up, the
//! bounds clamp), and the presentation separation (the E9 read is a
//! pure interpolation; the authoritative trace is a function of the
//! fixed tick alone). Feature-independent by E10 discipline — the
//! headless composition builds and runs it (the device legs live in
//! `render_street_product.rs`, presentation-gated).
//!
//! Every assertion names the invariant it protects; the route record
//! (segment table, teleport tick, entry-restore tick) is the route's
//! source of truth — two runs of the script must reproduce the
//! identical trace fingerprint (the house determinism pillar).

use engine_core::{MoveIntent, PlayerDriver, PlayerState, TraceEntry, player_box};
use engine_slice::app::street_play::{
    CURB_HEIGHT, DOOR_Z, SIDEWALK_DEPTH, STREET_LOT_PITCH, STREET_SPAWN, STREET_TELEPORT_TARGET,
    StreetPhase, StreetPlaySession, street_collision_world, street_entry_restore_tick,
    street_player_config, street_props, street_route_intent, street_route_segments,
    street_route_total_ticks, street_static_colliders, street_teleport_tick,
};
use engine_slice::player_demo::DEMO_TICK_HZ;

/// Collision tolerance (metres): the swept stop must land on the face
/// within this band — tight enough that a tunnelled player (a tenth
/// of a metre in) is caught, loose enough for the engine's own
/// contact arithmetic (the depenetration nudge is sub-millimetre).
const CONTACT_TOL: f32 = 5e-3;

fn lot_centre_x(lot: usize) -> f32 {
    STREET_LOT_PITCH * lot as f32
}

// ---- C1 — the fixed-tick route ----

/// THE ROUTE'S DETERMINISM: the recorded script (segment table + the
/// teleport + the entry-restore markers) run from a fresh session
/// reproduces the identical trace fingerprint bit for bit, under both
/// stepping cadences, and the recorded trace covers exactly the
/// chartered tick horizon (total ticks, minus the two snap ticks that
/// step nothing).
#[test]
fn the_street_route_is_deterministic_and_cadence_independent() {
    let total = street_route_total_ticks();
    let mut one_shot = StreetPlaySession::start();
    one_shot.run_route();
    let mut chunked = StreetPlaySession::start();
    chunked.run_route_chunked();

    assert_eq!(
        one_shot.fingerprint_hex(),
        chunked.fingerprint_hex(),
        "the route's trace must be cadence-independent: per-tick stepping and \
         per-segment stepping are the same execution"
    );
    assert_eq!(
        one_shot.trace().len(),
        (total - 2) as usize,
        "every stepped tick records one trace entry; the teleport and the \
         entry-restore snap ticks record none"
    );
    // A third independent run reproduces the first (the determinism
    // law is about the SCRIPT, not a warm cache).
    let mut third = StreetPlaySession::start();
    third.run_route();
    assert_eq!(third.fingerprint_hex(), one_shot.fingerprint_hex());
}

/// THE PHASE RECORD: every chartered phase of the D6 route
/// (approach, stops, reversal, departure, teleport, return, the exact
/// entry restoration) is present, and the segment table covers the
/// whole horizon contiguously — no tick belongs to no phase and no
/// segment overlaps another.
#[test]
fn the_route_visits_every_chartered_phase_in_order_without_gaps() {
    let segments = street_route_segments();
    let mut covered = 0_u64;
    let mut seen: Vec<StreetPhase> = Vec::new();
    for segment in segments {
        assert!(
            segment.from == covered,
            "segment {:?} must start where the previous ended (gap/overlap at tick {})",
            segment.phase,
            covered
        );
        assert!(
            segment.to > segment.from,
            "segment {:?} must span a tick",
            segment.phase
        );
        if seen.last() != Some(&segment.phase) {
            seen.push(segment.phase);
        }
        covered = segment.to;
    }
    assert_eq!(
        covered,
        street_route_total_ticks(),
        "the segment table must cover the whole route horizon exactly"
    );
    for phase in [
        StreetPhase::EntryApproach,
        StreetPhase::StopAtDoor,
        StreetPhase::Reversal,
        StreetPhase::Departure,
        StreetPhase::Teleport,
        StreetPhase::Return,
        StreetPhase::EntryRestore,
    ] {
        assert!(
            seen.contains(&phase),
            "the chartered route must contain {:?} (the D6 charter's stops/\
             reversal/departure/teleport/return); recorded phases: {:?}",
            phase,
            seen
        );
    }
}

/// THE TELEPORT IS A RECORDED DISCONTINUITY: between the departure
/// walk's last stepped pose and the next recorded pose the player's
/// position jumps to the recorded teleport target — the route never
/// fakes the jump with a long walk.
#[test]
fn the_route_teleport_is_recorded_as_a_metres_scale_jump() {
    let mut session = StreetPlaySession::start();
    session.run_route();
    let teleport = street_teleport_tick();
    assert!(teleport > 0 && teleport < street_route_total_ticks());
    let trace = session.trace();
    let before = &trace[(teleport - 2) as usize];
    let after = &trace[teleport as usize];
    let jump = ((after.position[0] - before.position[0]).powi(2)
        + (after.position[2] - before.position[2]).powi(2))
    .sqrt();
    assert!(
        jump > 5.0,
        "the teleport must displace the player by metres (got {jump} m) — a \
         gliding substitute would be a different route"
    );
    assert!(
        (after.position[0] - STREET_TELEPORT_TARGET[0]).abs() < CONTACT_TOL
            && (after.position[2] - STREET_TELEPORT_TARGET[2]).abs() < CONTACT_TOL,
        "the first recorded pose after the teleport must BE the target's pose"
    );
}

/// THE RETURN RESTORES THE ENTRY POSE EXACTLY: the final authoritative
/// state equals the spawn state bit for bit (position, velocity, yaw,
/// pitch) — the route's determinism witness (the camera path's
/// return-equals-entry law, on the player surface); the entry-restore
/// tick is the snapped endpoint, never a walk that APPROXIMATES home.
#[test]
fn the_return_restores_the_entry_pose_bit_for_bit() {
    let mut session = StreetPlaySession::start();
    session.run_route();
    assert_eq!(street_entry_restore_tick() + 1, street_route_total_ticks());
    let entry = PlayerState::spawn(STREET_SPAWN);
    let final_state = *session.state();
    assert_eq!(
        final_state.position, entry.position,
        "the route must end exactly at the entry spawn's position"
    );
    assert_eq!(final_state.velocity, entry.velocity);
    assert_eq!(final_state.yaw, entry.yaw);
    assert_eq!(final_state.pitch, entry.pitch);
}

/// THE ROUTE'S INPUT CONTRACT: the intent function is pure and total —
/// every tick of the horizon answers with a well-formed intent (the
/// scripted path's cadence-independent input surface).
#[test]
fn the_route_intent_is_well_formed_for_every_tick() {
    for tick in 0..street_route_total_ticks() {
        let intent: MoveIntent = street_route_intent(tick);
        assert!(intent.forward.abs() <= 1 && intent.strafe.abs() <= 1);
        assert!(intent.look.0.is_finite() && intent.look.1.is_finite());
    }
}

// ---- C1 — collision against the street ----

/// THE COLLISION WITH THE SHOP FRONT: the entry approach walks the
/// player straight into lot 2's front wall inside the door's span;
/// the swept stop lands the player flush against the front plane
/// (z = 0) within the contact tolerance, holding lot 2's centre line.
#[test]
fn the_player_stops_at_the_shop_front_inside_the_door_span() {
    let mut session = StreetPlaySession::start();
    session.run_route();
    let approach = street_route_segments()
        .iter()
        .find(|segment| segment.phase == StreetPhase::EntryApproach)
        .expect("the approach segment exists");
    // The trace entry for the approach segment's LAST stepped tick —
    // the pose the swept stop produced.
    let entry = &session.trace()[(approach.to - 1) as usize];
    let centre_x = lot_centre_x(2);
    assert!(
        (entry.position[0] - centre_x).abs() < 0.02,
        "the approach must hold lot 2's door centre line x={centre_x} (got {})",
        entry.position[0]
    );
    assert!(
        (0.30..0.40).contains(&entry.position[2]),
        "the swept stop must land the player flush against the front plane \
         z=0 within the contact tolerance (got z={})",
        entry.position[2]
    );
    let (min, _) = player_box(entry.position, &street_player_config());
    assert!(
        min[2] <= DOOR_Z + 0.35,
        "the door plane must be reachable: the player's front face is at or \
         before the door plane (got front face z={})",
        min[2]
    );
}

/// THE NO-PENETRATION LAW: no recorded pose of the chartered route
/// ever overlaps a static collider (walls, sidewalk strips, props)
/// beyond the contact tolerance — the tunnelled-walk prohibition over
/// the WHOLE route (every phase, every prop), the law the swept
/// resolution exists to guarantee.
#[test]
fn the_route_never_penetrates_a_static_collider() {
    let mut session = StreetPlaySession::start();
    session.run_route();
    let colliders = street_static_colliders();
    let config = street_player_config();
    for (index, entry) in session.trace().iter().enumerate() {
        let (min, max) = player_box(entry.position, &config);
        for collider in &colliders {
            let overlaps = (0..3).all(|axis| {
                min[axis] < collider.max[axis] - CONTACT_TOL
                    && max[axis] > collider.min[axis] + CONTACT_TOL
            });
            assert!(
                !overlaps,
                "trace entry {index} (position {:?}) overlaps the collider \
                 {:?} beyond the contact tolerance",
                entry.position, collider
            );
        }
    }
}

/// THE CURB STEP-UP: the entry approach climbs the 0.12 m curb from
/// the road onto the sidewalk over the chartered step height — the
/// step mechanic engaged on the street's own geometry (a zero step
/// height would wall the player at the curb instead).
#[test]
fn the_player_steps_up_the_curb_onto_the_sidewalk() {
    let mut session = StreetPlaySession::start();
    session.run_route();
    let approach = street_route_segments()
        .iter()
        .find(|segment| segment.phase == StreetPhase::EntryApproach)
        .expect("the approach segment exists");
    let trace = session.trace();
    // The curb's face stands at z = 2.5; at the walk speed the
    // crossing falls near tick 100 — SCAN for it (the climb is the
    // step mechanic's own, never a pinned tick), then stand on the
    // sidewalk top for the approach's remainder.
    let first_climbed = (80..140)
        .find(|&tick| trace[tick].position[1] > CURB_HEIGHT / 2.0)
        .expect("the approach must climb the curb within its horizon");
    assert!(
        (90..125).contains(&first_climbed),
        "the curb crossing falls near tick 100 (got {first_climbed})"
    );
    let late = &trace[(approach.to - 3) as usize];
    assert!(
        (late.position[1] - CURB_HEIGHT).abs() < 0.02,
        "the late approach must stand on the sidewalk top y={CURB_HEIGHT} (got {})",
        late.position[1]
    );
}

/// EVERY PROP PRESENTS A REAL WALKED-INTO FACE: from each of the four
/// compass approach directions, a scripted walk into the prop stops
/// the player ON that prop's swept face within the contact tolerance
/// — the props are collision geometry the player actually meets, not
/// decoration the route drives through.
#[test]
fn every_street_prop_presents_a_real_walked_into_face() {
    for prop in street_props() {
        // (name, heading yaw, the prop face presented to the approach
        // side, which player-box edge meets it: 0 = min, 1 = max)
        for (name, yaw, face, front_edge) in [
            (
                "south",
                0.0_f32, // faces −Z: walking −Z into the prop's max-z face
                prop.collider.max[2],
                0usize,
            ),
            (
                "north",
                std::f32::consts::PI, // faces +Z: walking +Z into min-z
                prop.collider.min[2],
                1usize,
            ),
            (
                "west",
                -std::f32::consts::PI / 2.0, // faces +X: walking +X into min-x
                prop.collider.min[0],
                1usize,
            ),
            (
                "east",
                std::f32::consts::PI / 2.0, // faces −X: walking −X into max-x
                prop.collider.max[0],
                0usize,
            ),
        ] {
            let centre_x = (prop.collider.min[0] + prop.collider.max[0]) / 2.0;
            let centre_z = (prop.collider.min[2] + prop.collider.max[2]) / 2.0;
            let approach_axis = matches!(name, "west" | "east");
            // The approach side is the face's own side: the north and
            // west walks start on the NEGATIVE side of their axis and
            // walk into the prop's min face (south/east: the positive
            // side into the max face).
            let negative_side = matches!(name, "north" | "west");
            let offset = 1.2_f32;
            let start_xz = if approach_axis {
                if negative_side {
                    (centre_x - offset, centre_z)
                } else {
                    (centre_x + offset, centre_z)
                }
            } else if negative_side {
                (centre_x, centre_z - offset)
            } else {
                (centre_x, centre_z + offset)
            };
            // The start stands on the walking surface under it: the
            // sidewalk top over the sidewalk plate, the road plane
            // elsewhere.
            let surface = if start_xz.1 <= SIDEWALK_DEPTH {
                CURB_HEIGHT
            } else {
                0.0
            };
            let mut driver = PlayerDriver::new(
                PlayerState::spawn([start_xz.0, surface, start_xz.1]),
                street_player_config(),
                street_collision_world(),
                DEMO_TICK_HZ,
            );
            driver.state_mut().yaw = yaw;
            driver.run_headless(120, |_| MoveIntent {
                forward: 1,
                ..MoveIntent::default()
            });
            let (min, max) = player_box(driver.state().position, &street_player_config());
            let front = if front_edge == 0 { min } else { max };
            let axis_value = if approach_axis { 0 } else { 2 };
            let gap = (front[axis_value] - face).abs();
            assert!(
                gap <= CONTACT_TOL,
                "the {name} walk into {:?} must stop ON the swept face (got \
                 front {:?} vs face {face}, gap {gap})",
                prop.name,
                front,
            );
        }
    }
}

/// THE BOUNDS LAW: walking outward clamps the player INSIDE the
/// street's movement bounds (the face clamp zeroes the outward
/// velocity) — the unconfined-world guard's live behaviour on the
/// street's own bounds.
#[test]
fn the_street_bounds_confine_the_player() {
    let mut driver = PlayerDriver::new(
        PlayerState::spawn([43.0, 0.0, 12.5]),
        street_player_config(),
        street_collision_world(),
        DEMO_TICK_HZ,
    );
    driver.run_headless(240, |_| MoveIntent {
        strafe: 1,
        ..MoveIntent::default()
    });
    let bounds = street_collision_world()
        .bounds()
        .copied()
        .expect("the street world carries bounds");
    let (min, max) = player_box(driver.state().position, &street_player_config());
    assert!(
        max[0] <= bounds.max[0] + CONTACT_TOL && min[0] >= bounds.min[0],
        "the player box must stay inside the street bounds (box x [{}, {}], \
         bounds [{}, {}])",
        min[0],
        max[0],
        bounds.min[0],
        bounds.max[0]
    );
    assert_eq!(
        driver.state().velocity[0],
        0.0,
        "the bounds clamp zeroes the outward velocity on the contact tick"
    );
}

// ---- C1 — the presentation separation ----

/// THE PRESENTATION READ IS PURE AND SEPARATE: `presented()` is a
/// pure read of the interpolated pose — repeated calls agree, and the
/// authoritative fingerprint before and after the read is unchanged;
/// the route's finish (the entry-restore snap) presents the entry pose
/// exactly (the restore snaps, never glides).
#[test]
fn the_presentation_read_is_pure_and_interpolation_is_the_only_seam() {
    let mut session = StreetPlaySession::start();
    session.run_route();
    let fingerprint = session.fingerprint_hex();
    let first = session.presented();
    let second = session.presented();
    assert_eq!(first, second, "the presentation read must be pure");
    assert!(
        (0.0..=1.0).contains(&session.render_alpha()),
        "the render alpha must live in [0, 1] (got {})",
        session.render_alpha()
    );
    assert_eq!(
        session.fingerprint_hex(),
        fingerprint,
        "the presentation read must never touch the authoritative trace"
    );
    let entry = PlayerState::spawn(STREET_SPAWN);
    assert_eq!(
        first.position, entry.position,
        "the final presented pose must equal the entry pose (the restore \
         snaps, never glides)"
    );
}

/// THE SNAP-RULE IS THE DOCUMENTED TELEPORT DISCIPLINE: a position
/// written outside a tick (the documented discontinuity class: a
/// teleport, a restore) pins the presentation's previous pose with
/// `snap_presentation` — the next presented frame shows the new pose
/// verbatim (no glide across the discontinuity). The glide is only
/// observable inside a LIVE interpolation window, so the test drives
/// the live path (a half-second-plus of elapsed time: 30 ticks plus a
/// fractional remainder).
#[test]
fn the_documented_snap_rule_pins_a_position_written_outside_a_tick() {
    let mut session = StreetPlaySession::start();
    // A 0.11 s slice: 6.6 tick periods — under the driver's per-frame
    // catch-up cap, so all due ticks execute and the accumulator's
    // remainder leaves a live fractional interpolation window.
    session.driver_mut().advance(
        std::time::Duration::from_secs_f32(0.11),
        MoveIntent::default(),
    );
    let alpha = session.render_alpha();
    assert!(
        (0.05..0.95).contains(&alpha),
        "the live path must leave a fractional interpolation window (got alpha {alpha})"
    );
    let without_snap = session.presented();
    let moved = [
        without_snap.position[0] + 9.0,
        without_snap.position[1],
        without_snap.position[2],
    ];
    session.driver_mut().state_mut().position = moved;
    let glided = session.presented();
    assert!(
        (glided.position[0] - moved[0]).abs() > 1.0,
        "without the snap the presentation GLIDES from the old pose (got x {}, expected \
         x={}): alpha {alpha}",
        glided.position[0],
        moved[0]
    );
    session.driver_mut().snap_presentation();
    let with_snap = session.presented();
    assert!(
        with_snap
            .position
            .iter()
            .zip(moved)
            .all(|(a, b)| (a - b).abs() < 1e-6),
        "the snap must present the new pose immediately (got {:?}, expected \
         x={})",
        with_snap.position,
        moved[0]
    );
}

// The trace type is referenced as the battery's stance: the trace IS
// the recorded execution (the fingerprint's input).
const _: Option<&[TraceEntry]> = None;

// ===================================================================
// PRODUCT INTEGRATION (wave 3) — the pure legs: the integration
// mapping ([`engine_slice::app::street_integration`]) samples the
// RECORDED route into named witness poses over the real example
// geometry's collision table. These legs prove the mapping is a
// faithful mirror of the route the agent path walks — feature-
// independent by the same E10 discipline as the rest of this file.
// ===================================================================

mod product_integration {
    use super::*;
    use engine_slice::app::street_integration::{
        CAMERA_EYE_HEIGHT, collider_ceiling, integration_pose_tails, integration_walk,
        route_heading,
    };

    /// THE POSE MIRROR: the integration walk answers one named,
    /// well-formed witness pose per route segment, in route order, and
    /// the whole sample set is BIT-identical across runs (every f32
    /// compared by bit pattern — the house determinism pillar).
    #[test]
    fn the_integration_walk_mirrors_the_route_into_bitwise_stable_witness_poses() {
        let first = integration_walk();
        let second = integration_walk();
        let tails = integration_pose_tails();
        assert_eq!(first.samples.len(), tails.len());
        for (sample, (name, tick)) in first.samples.iter().zip(&tails) {
            assert_eq!(sample.name, *name);
            assert_eq!(sample.tick, *tick);
            // The camera law holds at every sampled pose: the eye at
            // the law height, strictly above the collision table's
            // own ceiling (the drift gate), finite everywhere.
            assert_eq!(sample.eye[1].to_bits(), CAMERA_EYE_HEIGHT.to_bits());
            assert!(sample.eye[1] > collider_ceiling());
            assert!(
                sample
                    .feet
                    .iter()
                    .chain(sample.eye.iter())
                    .all(|v| v.is_finite())
                    && sample.yaw.is_finite()
            );
            // The gaze is horizontal-forward in the player's frame.
            let heading = route_heading(sample.yaw);
            let dx = sample.target[0] - sample.eye[0];
            let dz = sample.target[2] - sample.eye[2];
            let horizontal = (dx * dx + dz * dz).sqrt();
            assert!(horizontal > 0.0);
            assert!(
                (dx * heading[0] + dz * heading[2]) / horizontal > 0.999_99,
                "pose {} gazes along the route heading",
                sample.name
            );
        }
        for (a, b) in first.samples.iter().zip(&second.samples) {
            assert!(a.bitwise_eq(b), "sample {} diverged across runs", a.name);
        }
        assert_eq!(first.fingerprint, second.fingerprint);
    }

    /// THE SAME-CONTROLLER PARITY (the charter's law: no special-
    /// casing for the mode): the integration walk's trace fingerprint
    /// is IDENTICAL to the plain agent-path executions at both
    /// cadences, and every sampled pose's feet/yaw are the very words
    /// a fresh per-tick session reaches at that tick — the mapping
    /// witnesses the route, it never moves it.
    #[test]
    fn the_integration_walk_shares_the_agent_paths_route_word_for_word() {
        let walk = integration_walk();
        let mut per_tick = StreetPlaySession::start();
        per_tick.run_route();
        assert_eq!(
            walk.fingerprint,
            per_tick.fingerprint_hex(),
            "the integration mode and the per-tick agent path are the SAME execution"
        );
        let mut chunked = StreetPlaySession::start();
        chunked.run_route_chunked();
        assert_eq!(
            walk.fingerprint,
            chunked.fingerprint_hex(),
            "and the same as the per-segment cadence (the C1 cadence law)"
        );
        // A FRESH per-tick session, stepped tick by tick, reaches the
        // sampled feet/yaw bit for bit (the poses describe the route,
        // not a re-derivation of it).
        let mut live = StreetPlaySession::start();
        let mut next = 0;
        for tick in 0..street_route_total_ticks() {
            step_tick(&mut live, tick);
            while next < walk.samples.len() && walk.samples[next].tick == tick {
                let sample = &walk.samples[next];
                let state = live.state();
                assert_eq!(
                    sample.feet.map(f32::to_bits),
                    state.position.map(f32::to_bits),
                    "pose {} feet are the route's own words",
                    sample.name
                );
                assert_eq!(sample.yaw.to_bits(), state.yaw.to_bits());
                next += 1;
            }
        }
        assert_eq!(next, walk.samples.len());
    }

    /// The battery's per-tick stepper over the PUBLIC driver surface
    /// (the C1 live-path test's own door): walk ticks push the
    /// recorded intent, the two snap ticks write the recorded poses
    /// and snap — the route's execution, never a re-derivation.
    fn step_tick(session: &mut StreetPlaySession, tick: u64) {
        let segment = street_route_segments()
            .iter()
            .find(|s| s.from <= tick && tick < s.to)
            .expect("the tick lies in a segment");
        match segment.phase {
            StreetPhase::Teleport => {
                let state = session.driver_mut().state_mut();
                state.position = STREET_TELEPORT_TARGET;
                state.velocity = [0.0; 3];
                session.driver_mut().snap_presentation();
            }
            StreetPhase::EntryRestore => {
                *session.driver_mut().state_mut() = PlayerState::spawn(STREET_SPAWN);
                session.driver_mut().snap_presentation();
            }
            _ => {
                let intent = street_route_intent(tick);
                session.driver_mut().run_headless(1, |_| intent);
            }
        }
    }
}
