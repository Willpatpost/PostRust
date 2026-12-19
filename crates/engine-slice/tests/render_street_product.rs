//! The D6 STREET PRODUCT battery — the production lane's proof file
//! (bigzip intake, ANALYSIS.md §2 Lane C / DESKTOP-HANDOFF §C).
//!
//! The pure legs (this file's default run) prove the STREET PLAY CORE
//! (`engine_slice::app::street_play`): the deterministic fixed-tick
//! route (chartered: stops, reversal, departure, teleport, return),
//! real player collision against the shop fronts AND props (the swept
//! stop faces, the no-penetration law over every trace entry, the
//! curb step-up), and the presentation separation (the E9 read is a
//! pure interpolation; the authoritative trace is a pure function of
//! the fixed tick alone). The device legs ride `#[ignore]` (the
//! lavapipe CI pattern): the C2 lot-residency ladder + the C4 check
//! expansion land here with their own evidence.
//!
//! Every assertion names the invariant it protects; the route record
//! (segment table, teleport tick, entry-restore tick) is the route's
//! source of truth — two runs of the script must reproduce the
//! identical trace fingerprint (the house determinism pillar).
//!
//! The DEVICE legs (C2 the residency ladder + C4 the check expansion)
//! ride below behind `#[ignore]` (the lavapipe CI pattern): the
//! ladder cooks the product row to REAL PRCOOK02 files, departs lots
//! through the ONLY interface the renderer has today (whole-program
//! replacement — the measured gap the contract documents), against an
//! all-resident reference at identical visibility, with the failed
//! replacement, last-good retention and rapid reverse all witnessed;
//! the check expansion adds occluding props, door access and adjacent
//! visible lots with structured counters by pose and quality, PPMs,
//! and timings kept separate from validation.

use engine_core::{MoveIntent, PlayerDriver, PlayerState, StaticCollider, TraceEntry, player_box};
use engine_slice::app::street_play::{
    CURB_HEIGHT, DOOR_Z, ROAD_FAR_Z, SHOP_FRONT_HALF_WIDTH, SHOP_SIGN_BOTTOM, SHOP_SIGN_HEIGHT,
    SIDEWALK_DEPTH, STREET_LOT_PITCH, STREET_LOTS, STREET_SPAWN, STREET_TELEPORT_TARGET,
    StreetPhase, StreetPlaySession, StreetProp, street_collision_world, street_entry_restore_tick,
    street_player_config, street_props, street_route_intent, street_route_segments,
    street_route_total_ticks, street_static_colliders, street_teleport_tick,
};
use engine_slice::player_demo::DEMO_TICK_HZ;

#[path = "common/street.rs"]
mod street;

use engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers;
use engine_renderer::cook::{CookError, load_cooked_artifact};
use engine_renderer::lit_scene::Material;
use engine_renderer::textures::{TextureRole, generate_mip_chain, plan_texture_upload};
use engine_renderer::{
    CapturedFrame, DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, LitVertex,
    OutputTarget, RenderConfig, Renderer, SceneBounds, SceneFrame, SceneMesh, SceneProgram,
    TextureAsset, TextureExtent, ValidationPreference,
};
use engine_shell::{DriverPreference, ShellApp, ShellConfig};
use street::{
    AWNING_EXTENT, BRICK_EXTENT, CURB_EXTENT, DOOR_EXTENT, FRAME_SIZE, MARKING_EXTENT,
    PAVING_EXTENT, ROAD_EXTENT, SIGN_EXTENT, SwatchBand, aim_at, aim_view_proj, bilinear_texel,
    channel_distance, cook_program_textures, decode_rgb, door_uv_lot, door_world_lot, ffi_extent,
    lit_pixel, module_lot_geometry, quad, sdl_lock, sign_uv_lot, sign_world_lot, street_asset,
    street_light, street_swatch_base,
};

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
// THE DEVICE LEGS (C2 the residency ladder + C4 the check expansion)
// ===================================================================

use street::SWATCH_PALETTE;

/// The product row's lot count (the street's own five).
const PRODUCT_LOTS: usize = STREET_LOTS;

/// The eight surface slots per lot, in the module's surface order:
/// brick, sign, awning, door, sidewalk, curb, road, marking. Slot 1
/// (the SIGN band) carries each lot's UNIQUE generated face; the
/// other seven are shared across the row (the shared-resource
/// substrate the charter's "one removable lot and shared resources"
/// rides).
const SLOT_COUNT: usize = 8;
const SIGN_SLOT: usize = 1;

/// Lot `lot`'s UNIQUE generated sign face: the street swatch's signage
/// base with a per-lot seeded glyph pass over its interior 2x2 blocks
/// (an LCG in the fixed-order, libm-free discipline). Every lot's
/// bytes differ from every other's — the ladder's unique identities —
/// and the tail row/column signature survives everywhere.
fn generated_sign_face(lot: usize) -> Vec<u8> {
    let (w, h) = SIGN_EXTENT;
    let mut bytes = street_swatch_base(w, h, SwatchBand::Signage);
    let mut state = 0x243F6A8885A308D3_u64 ^ (lot as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15);
    for block_y in 1..h / 2 {
        for block_x in 1..w / 2 - 1 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            if (state >> 60) >= 12 {
                continue;
            }
            let shade = SWATCH_PALETTE[8 + ((state >> 33) as usize % 8)];
            let px = 2 * block_x;
            let py = 2 * block_y;
            for dy in 0..2 {
                for dx in 0..2 {
                    let x = px + dx;
                    let y = py + dy;
                    if x >= w - 1 || y >= h - 1 {
                        continue;
                    }
                    let index = ((y * w + x) * 4) as usize;
                    bytes[index] = shade[0];
                    bytes[index + 1] = shade[1];
                    bytes[index + 2] = shade[2];
                    bytes[index + 3] = 255;
                }
            }
        }
    }
    bytes
}

fn product_texture(lot: usize, slot: usize) -> TextureAsset {
    match slot {
        0 => street_asset(BRICK_EXTENT, SwatchBand::Structure),
        SIGN_SLOT => TextureAsset {
            bytes: generated_sign_face(lot),
            extent: TextureExtent {
                width: SIGN_EXTENT.0,
                height: SIGN_EXTENT.1,
                bytes_per_texel: 4,
            },
            role: engine_renderer::textures::TextureRole::WorldMaterial,
            cooked: None,
        },
        2 => street_asset(AWNING_EXTENT, SwatchBand::Structure),
        3 => street_asset(DOOR_EXTENT, SwatchBand::Structure),
        4 => street_asset(PAVING_EXTENT, SwatchBand::Structure),
        5 => street_asset(CURB_EXTENT, SwatchBand::Structure),
        6 => street_asset(ROAD_EXTENT, SwatchBand::Structure),
        _ => street_asset(MARKING_EXTENT, SwatchBand::Signage),
    }
}

/// The prop kinds' swatch extents (all ODD — the chain law): the
/// lamp post, the planter, the sandwich board. GENERATED assets on
/// the street's own palette.
fn prop_asset(kind: &str) -> TextureAsset {
    match kind {
        "lamp" => street_asset((9, 33), SwatchBand::Structure),
        "planter" => street_asset((17, 17), SwatchBand::Structure),
        _ => street_asset((17, 9), SwatchBand::Structure),
    }
}

fn prop_kind(prop: &StreetProp) -> &'static str {
    if prop.name.starts_with("lamp") {
        "lamp"
    } else if prop.name.starts_with("planter") {
        "planter"
    } else {
        "board"
    }
}

/// Emits a prop's collision box as generated render geometry: five
/// quads (the four vertical faces plus the top — the bottom rests on
/// its support and is never drawn), the collider's own extents the
/// ONLY dimensions (the collision table is the source of truth).
fn push_prop_geometry(prop: &StreetProp, vertices: &mut Vec<LitVertex>) {
    let c = &prop.collider;
    let mut quad_face = |corners: [[f32; 3]; 4], normal: [f32; 3]| {
        quad(vertices, corners, normal, |pos| {
            [pos[2] * 2.0, pos[1] * 2.0]
        });
    };
    // +X
    quad_face(
        [
            [c.max[0], c.min[1], c.max[2]],
            [c.max[0], c.min[1], c.min[2]],
            [c.max[0], c.max[1], c.min[2]],
            [c.max[0], c.max[1], c.max[2]],
        ],
        [1.0, 0.0, 0.0],
    );
    // −X
    quad_face(
        [
            [c.min[0], c.min[1], c.min[2]],
            [c.min[0], c.min[1], c.max[2]],
            [c.min[0], c.max[1], c.max[2]],
            [c.min[0], c.max[1], c.min[2]],
        ],
        [-1.0, 0.0, 0.0],
    );
    // +Y (top)
    quad_face(
        [
            [c.min[0], c.max[1], c.max[2]],
            [c.max[0], c.max[1], c.max[2]],
            [c.max[0], c.max[1], c.min[2]],
            [c.min[0], c.max[1], c.min[2]],
        ],
        [0.0, 1.0, 0.0],
    );
    // +Z
    quad_face(
        [
            [c.min[0], c.min[1], c.max[2]],
            [c.max[0], c.min[1], c.max[2]],
            [c.max[0], c.max[1], c.max[2]],
            [c.min[0], c.max[1], c.max[2]],
        ],
        [0.0, 0.0, 1.0],
    );
    // −Z
    quad_face(
        [
            [c.max[0], c.min[1], c.min[2]],
            [c.min[0], c.min[1], c.min[2]],
            [c.min[0], c.max[1], c.min[2]],
            [c.max[0], c.max[1], c.min[2]],
        ],
        [0.0, 0.0, -1.0],
    );
}

/// The product scene: the five-lot row with PER-LOT UNIQUE sign faces
/// over the shared structure substrate; `excluded` names the lots the
/// program DOES NOT carry (the departure forms — the remaining lots
/// keep their ORIGINAL positions, a departure is unloading, never a
/// repack); `with_props` appends the street's props as generated
/// geometry drawn from the collision table's own extents.
///
/// Returns the program plus the SOURCE PLAN: for every texture entry,
/// the index it occupies in the FULL row's cooked file set (the
/// departure forms load their textures from the full set's retained
/// identities — the real-files story the demo's traversal pins).
fn product_scene_excluded(excluded: &[usize], with_props: bool) -> (SceneProgram, Vec<usize>) {
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    let mut materials = Vec::new();
    let mut source_plan = Vec::new();
    for lot in 0..PRODUCT_LOTS {
        if excluded.contains(&lot) {
            continue;
        }
        let (lot_vertices, lot_draws) = module_lot_geometry();
        let offset = vertices.len() as u32;
        for mut vertex in lot_vertices {
            vertex.pos[0] += STREET_LOT_PITCH * lot as f32;
            vertices.push(vertex);
        }
        for (slot, draw) in lot_draws.iter().enumerate() {
            draws.push(offset + draw.start..offset + draw.end);
            materials.push(Material {
                texture: source_plan.len() as u32,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            });
            source_plan.push(lot * SLOT_COUNT + slot);
        }
    }
    let mut textures: Vec<TextureAsset> = source_plan
        .iter()
        .map(|&index| product_texture(index / SLOT_COUNT, index % SLOT_COUNT))
        .collect();
    if with_props {
        let mut kind_assets: Vec<(String, u32)> = Vec::new();
        for prop in street_props() {
            let kind = prop_kind(prop);
            let texture = match kind_assets.iter().find(|(name, _)| name == kind) {
                Some((_, index)) => *index,
                None => {
                    textures.push(prop_asset(kind));
                    let index = textures.len() as u32 - 1;
                    kind_assets.push((kind.to_string(), index));
                    index
                }
            };
            let start = vertices.len();
            push_prop_geometry(prop, &mut vertices);
            draws.push(start as u32..vertices.len() as u32);
            materials.push(Material {
                texture,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            });
        }
    }
    let program = SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials,
        textures,
        bounds: SceneBounds {
            min: [-SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            max: [
                STREET_LOT_PITCH * (PRODUCT_LOTS as f32 - 1.0) + SHOP_FRONT_HALF_WIDTH,
                SHOP_SIGN_BOTTOM + SHOP_SIGN_HEIGHT,
                ROAD_FAR_Z,
            ],
        },
        ground: None,
    };
    (program, source_plan)
}

fn product_scene(with_props: bool) -> SceneProgram {
    product_scene_excluded(&[], with_props).0
}

/// Loads one entry of the full row's cooked set back as a texture
/// (the retained-digest load — the departure forms' texture source).
fn loaded_from_cooked(cooked: &street::CookedSet, index: usize) -> TextureAsset {
    load_cooked_artifact(
        &cooked.entries[index].artifact,
        Some(cooked.entries[index].digest),
    )
    .expect("the retained-digest load succeeds")
    .asset
}

// ---- the device reporting helpers (the demo's own pattern, local) ----

fn json_str(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn json_obj(fields: &[(&str, String)]) -> String {
    let body: Vec<String> = fields
        .iter()
        .map(|(k, v)| format!("{}:{}", json_str(k), v))
        .collect();
    format!("{{{}}}", body.join(","))
}

fn hex32(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn peak_resident_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        let value = line.strip_prefix("VmHWM:")?;
        value.trim().trim_end_matches("kB").trim().parse().ok()
    })
}

fn evidence_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("STREET_EVIDENCE_DIR").map(std::path::PathBuf::from)
}

fn write_evidence(name: &str, content: &[u8]) -> Option<std::path::PathBuf> {
    let dir = evidence_dir()?;
    std::fs::create_dir_all(&dir).expect("the evidence dir creates");
    let path = dir.join(name);
    std::fs::write(&path, content).expect("the evidence file writes");
    Some(path)
}

/// Writes one capture as a PPM (P6 — the desktop-viewable form the
/// charter's C4 item asks for) from the raw tightly-packed BGRA8
/// rows; returns its SHA-256.
fn write_evidence_ppm(name: &str, frame: &CapturedFrame) -> Option<String> {
    let dir = evidence_dir()?;
    std::fs::create_dir_all(&dir).expect("the evidence dir creates");
    let (w, h) = FRAME_SIZE;
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    out.reserve(frame.bytes.len());
    for chunk in frame.bytes.chunks_exact((w * 4) as usize) {
        for pixel in chunk.as_chunks::<4>().0 {
            out.push(pixel[2]); // R from BGRA
            out.push(pixel[1]);
            out.push(pixel[0]);
        }
    }
    let path = dir.join(name);
    std::fs::write(&path, &out).expect("the PPM writes");
    Some(hex32(&engine_core::sha256::digest(&out)))
}

fn write_evidence_capture(name: &str, frame: &CapturedFrame) -> Option<String> {
    write_evidence(name, &frame.bytes).map(|_| hex32(&engine_core::sha256::digest(&frame.bytes)))
}

fn fresh_renderer(app: &mut ShellApp) -> Renderer {
    let renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    assert!(renderer.stats().validation_active);
    renderer
}

fn submit_product_frame(
    renderer: &mut Renderer,
    app: &mut ShellApp,
    aim: street::Aim,
    capture: bool,
) -> Option<CapturedFrame> {
    if capture {
        renderer.request_frame_capture().expect("capture requested");
    }
    let presented = renderer
        .submit_frame(FrameSubmission {
            camera: FrameCamera {
                view_proj: aim_view_proj(aim),
                eye: aim.eye,
            },
            output: OutputTarget {
                window_size: FRAME_SIZE,
            },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light: street_light(),
                shadows: None,
                population_snapshot: None,
                population: None,
                sky: None,
                post: false,
                wet: None,
            }),
        })
        .expect("the product frame presents")
        .presented;
    assert!(presented);
    let _ = app.frame();
    if capture {
        Some(
            renderer
                .take_frame_capture()
                .expect("the capture is read back")
                .expect("one capture per request"),
        )
    } else {
        None
    }
}

fn hardware_of(renderer: &Renderer) -> (String, String, String) {
    let stats = renderer.stats();
    (
        stats.gpu_name.clone(),
        stats.device_type.clone(),
        stats.api_version.clone(),
    )
}

// ---- the projection machinery (the occlusion bbox law) ----

/// Projects one world point through the pose's view-projection to its
/// pixel (top-left origin, y-down framebuffer); `None` when the point
/// sits behind the camera plane (w ≤ 0 — such a point can never cover
/// a pixel).
fn project_point(aim: street::Aim, world: [f32; 3]) -> Option<(f32, f32)> {
    let view_proj = aim_view_proj(aim);
    let p = [world[0], world[1], world[2], 1.0];
    let mut clip = [0.0_f32; 4];
    for row in 0..4 {
        clip[row] = (0..4).map(|col| view_proj[col][row] * p[col]).sum();
    }
    if clip[3] <= 1e-6 {
        return None;
    }
    let ndc_x = clip[0] / clip[3];
    let ndc_y = clip[1] / clip[3];
    Some((
        (ndc_x + 1.0) / 2.0 * FRAME_SIZE.0 as f32,
        (1.0 - ndc_y) / 2.0 * FRAME_SIZE.1 as f32,
    ))
}

/// The axis-aligned pixel bounding box of a collider under the pose
/// (all eight corners projected). Returns `None` when ANY corner sits
/// behind the camera plane — the box straddles the camera and the
/// battery treats it as non-excludable (conservative).
fn collider_pixel_bounds(
    aim: street::Aim,
    collider: &StaticCollider,
) -> Option<(u32, u32, u32, u32)> {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for x in [collider.min[0], collider.max[0]] {
        for y in [collider.min[1], collider.max[1]] {
            for z in [collider.min[2], collider.max[2]] {
                let (px, py) = project_point(aim, [x, y, z])?;
                min_x = min_x.min(px);
                min_y = min_y.min(py);
                max_x = max_x.max(px);
                max_y = max_y.max(py);
            }
        }
    }
    Some((
        min_x.floor().max(0.0) as u32,
        min_y.floor().max(0.0) as u32,
        (max_x.ceil() as u32).min(FRAME_SIZE.0 - 1),
        (max_y.ceil() as u32).min(FRAME_SIZE.1 - 1),
    ))
}

/// Whether the lot's bounds are GUARANTEED outside the frame under the
/// pose. The rule, conservative in both directions: EVERY corner in
/// front of the camera and every projected pixel outside the frame
/// rect → excluded; EVERY corner behind the camera plane → excluded
/// (the box is wholly behind the viewer — it covers no pixel); a box
/// STRADDLING the camera plane (some corners in front, some behind) →
/// NOT excluded (it may still cover pixels, and the projection of the
/// hidden part is undefined).
fn lot_outside_frame(aim: street::Aim, lot: usize) -> bool {
    let centre = STREET_LOT_PITCH * lot as f32;
    let collider = StaticCollider {
        min: [centre - SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
        max: [
            centre + SHOP_FRONT_HALF_WIDTH,
            SHOP_SIGN_BOTTOM + SHOP_SIGN_HEIGHT,
            ROAD_FAR_Z,
        ],
    };
    let view_proj = aim_view_proj(aim);
    let mut any_front = false;
    let mut any_behind = false;
    for x in [collider.min[0], collider.max[0]] {
        for y in [collider.min[1], collider.max[1]] {
            for z in [collider.min[2], collider.max[2]] {
                let p = [x, y, z, 1.0];
                let mut clip = [0.0_f32; 4];
                for row in 0..4 {
                    clip[row] = (0..4).map(|col| view_proj[col][row] * p[col]).sum();
                }
                if clip[3] <= 1e-6 {
                    any_behind = true;
                    continue;
                }
                any_front = true;
                let ndc_x = clip[0] / clip[3];
                let ndc_y = clip[1] / clip[3];
                let px = (ndc_x + 1.0) / 2.0 * FRAME_SIZE.0 as f32;
                let py = (1.0 - ndc_y) / 2.0 * FRAME_SIZE.1 as f32;
                if px >= 0.0 && px < FRAME_SIZE.0 as f32 && py >= 0.0 && py < FRAME_SIZE.1 as f32 {
                    return false;
                }
            }
        }
    }
    // Excluded when nothing in front lands in the frame; a straddling
    // box is never excluded.
    !(any_front && any_behind)
}

// ---- the camera poses ----

fn product_overview_pose() -> street::Aim {
    aim_at([16.0, 1.82, 38.0], [16.0, 2.0, 0.0])
}

fn product_close_pose(lot: usize) -> street::Aim {
    let centre = STREET_LOT_PITCH * lot as f32;
    aim_at([centre, 3.6, 1.2], [centre, 3.6, 0.0])
}

fn product_lateral_pose() -> street::Aim {
    aim_at([10.0, 1.82, 1.3], [14.0, 1.5, 0.0])
}

fn product_far_pose() -> street::Aim {
    aim_at([16.0, 1.7, 40.0], [30.0, 1.5, 0.0])
}

/// The all-resident reference pose set: the overview plus every lot's
/// sign close plus the lateral dolly plus the far LOD (the demo's
/// shape on the product row).
fn reference_poses() -> Vec<(&'static str, street::Aim)> {
    let mut poses = vec![
        ("overview", product_overview_pose()),
        ("lateral", product_lateral_pose()),
        ("far", product_far_pose()),
    ];
    for lot in 0..PRODUCT_LOTS {
        poses.push((
            match lot {
                0 => "close-lot0",
                1 => "close-lot1",
                2 => "close-lot2",
                3 => "close-lot3",
                _ => "close-lot4",
            },
            product_close_pose(lot),
        ));
    }
    poses
}

// ---- C2 — the residency ladder ----

/// One deterministic fact pair of the ladder (census + identity facts;
/// NEVER wall-clock timings — the cross-pass comparison is over
/// deterministic figures only).
type LadderFact = (String, String);

/// The PRINTED-NEVER-PINNED class (the E2 law): wall-clock attach,
/// the fence-wait counter, and the host peak are run-dependent
/// software-device observables — reported in the evidence JSON, never
/// compared pass-to-pass.
const PRINT_ONLY_FACT_KEYS: [&str; 3] = [
    "rung1_attach_wall_ms_software",
    "rung1_upload_wait_ns_delta",
    "host_peak_kib",
];

fn deterministic_facts(facts: &[LadderFact]) -> Vec<LadderFact> {
    facts
        .iter()
        .filter(|(key, _)| !PRINT_ONLY_FACT_KEYS.contains(&key.as_str()))
        .cloned()
        .collect()
}

/// Runs the whole ladder on a fresh renderer and returns the fact set
/// (the census + identity facts + the compared capture hashes). All
/// correctness assertions live inside; the caller compares two runs.
fn run_ladder(app: &mut ShellApp, tag: &str) -> Vec<LadderFact> {
    let mut facts: Vec<LadderFact> = Vec::new();
    let fact = |facts: &mut Vec<LadderFact>, key: &str, value: String| {
        facts.push((key.to_string(), value));
    };

    // The scene: the product row, cooked to REAL PRCOOK02 files.
    let mut scene = product_scene(false);
    let cooked = cook_program_textures(&mut scene, tag);
    fact(
        &mut facts,
        "unique_identities",
        cooked.unique_identities().to_string(),
    );
    assert_eq!(
        cooked.unique_identities(),
        12,
        "the product row carries 12 unique identities: the 5 unique lot \
         signs over the 7 shared structure assets"
    );
    fact(
        &mut facts,
        "cooked_bytes",
        format!(
            "{}artifact+{}manifest",
            cooked.artifact_bytes, cooked.manifest_bytes
        ),
    );

    let mut renderer = fresh_renderer(app);
    let (gpu_name, device_type, api_version) = hardware_of(&renderer);
    // The device floor BEFORE any scene (the demo's own convention):
    // the departure ladder's resident census may fall toward it but
    // never below it.
    let floor = renderer.allocations().texture_bytes;
    renderer
        .attach_program_experimental(scene, PerMaterialSamplers)
        .expect("the product row attaches under explicit B");
    for _ in 0..2 {
        let _ = submit_product_frame(&mut renderer, app, product_overview_pose(), false);
    }
    assert!(
        renderer.stats().validation_errors == 0,
        "validation clean at attach: {:?}",
        renderer.stats().recent_validation
    );

    // ---- the all-resident reference ----
    let mut reference_hashes = Vec::new();
    for (name, aim) in reference_poses() {
        let frame = submit_product_frame(&mut renderer, app, aim, true).expect("the pose draws");
        reference_hashes.push(hex32(&engine_core::sha256::digest(&frame.bytes)));
        let _ = name;
    }
    let r_ref = renderer.allocations();
    fact(
        &mut facts,
        "reference_texture_bytes",
        r_ref.texture_bytes.to_string(),
    );
    assert!(r_ref.samplers >= 1);
    let reference_overview = &reference_hashes[0];

    // ---- RUNG 1: one removable lot (lot 2 — its unique sign) ----
    let (mut departed, plan) = product_scene_excluded(&[2], false);
    departed.textures = plan
        .iter()
        .map(|&i| loaded_from_cooked(&cooked, i))
        .collect();
    let before = renderer.allocations();
    let attach_started = std::time::Instant::now();
    renderer
        .attach_program_experimental(departed, PerMaterialSamplers)
        .expect("rung 1: the departure replacement attaches");
    let attach_ms = attach_started.elapsed().as_secs_f64() * 1000.0;
    let after = renderer.allocations();
    let texture_delta = before.texture_bytes.saturating_sub(after.texture_bytes);
    fact(
        &mut facts,
        "rung1_texture_before",
        before.texture_bytes.to_string(),
    );
    fact(
        &mut facts,
        "rung1_texture_after",
        after.texture_bytes.to_string(),
    );
    fact(&mut facts, "rung1_texture_delta", texture_delta.to_string());
    fact(
        &mut facts,
        "rung1_descriptor_delta",
        (after.descriptor_sets - before.descriptor_sets).to_string(),
    );
    fact(
        &mut facts,
        "rung1_staging_delta",
        (after.staging_pool_bytes - before.staging_pool_bytes).to_string(),
    );
    fact(
        &mut facts,
        "rung1_upload_wait_ns_delta",
        (after.upload_blocking_wait_ns - before.upload_blocking_wait_ns).to_string(),
    );
    fact(
        &mut facts,
        "rung1_attach_wall_ms_software",
        format!("{attach_ms:.3}"),
    );
    assert!(
        texture_delta > 0,
        "the departure must release resident bytes (got delta {texture_delta})"
    );
    assert!(
        after.texture_bytes >= floor,
        "the resident census never drops below the device floor"
    );

    // ---- identical visibility: a pose that CANNOT see lot 2 ----
    // (the selection is deterministic: the first candidate pose whose
    // lot-2 bounds are GUARANTEED outside the frame)
    let excl_candidates = [
        ("east-look", aim_at([22.0, 2.5, 3.0], [44.0, 2.0, 3.4])),
        ("down-row-west", aim_at([38.0, 1.8, 5.0], [4.0, 2.2, 1.0])),
    ];
    let excl = excl_candidates
        .iter()
        .find(|(_, aim)| lot_outside_frame(*aim, 2))
        .expect("a candidate pose must exclude lot 2 (the ladder's visibility law)");
    let excl_aim = excl.1;
    let post_excl = submit_product_frame(&mut renderer, app, excl_aim, true).expect("draws");
    // The all-resident reference at the SAME pose: a fresh renderer
    // over the full row, its textures loaded from the SAME retained
    // cooked identities (the real-files story, one source).
    let mut reference_renderer = fresh_renderer(app);
    let (mut reference_scene, reference_plan) = product_scene_excluded(&[], false);
    reference_scene.textures = reference_plan
        .iter()
        .map(|&i| loaded_from_cooked(&cooked, i))
        .collect();
    reference_renderer
        .attach_program_experimental(reference_scene, PerMaterialSamplers)
        .expect("the all-resident reference attaches");
    for _ in 0..2 {
        let _ = submit_product_frame(&mut reference_renderer, app, excl_aim, false);
    }
    let reference_excl =
        submit_product_frame(&mut reference_renderer, app, excl_aim, true).expect("draws");
    assert_eq!(
        post_excl.bytes, reference_excl.bytes,
        "the identical-visibility law: at the same pose with lot 2 \
         guaranteed outside the frame, the departure and the all-resident \
         reference capture BYTE FOR BYTE"
    );
    fact(&mut facts, "identical_visibility_byte_equal", "true".into());
    let _ = write_evidence_capture(&format!("{tag}-post-departure.rgba"), &post_excl);

    // ---- RUNG 2: the remaining lots are removable too (lots 1, 3) ----
    for (rung, extra_excluded) in [("rung2a", vec![2_usize, 1]), ("rung2b", vec![2, 1, 3])] {
        let (mut shrunk, plan) = product_scene_excluded(&extra_excluded, false);
        shrunk.textures = plan
            .iter()
            .map(|&i| loaded_from_cooked(&cooked, i))
            .collect();
        let before = renderer.allocations();
        renderer
            .attach_program_experimental(shrunk, PerMaterialSamplers)
            .expect("the rung-2 departure attaches");
        let after = renderer.allocations();
        let delta = before.texture_bytes.saturating_sub(after.texture_bytes);
        fact(
            &mut facts,
            &format!("{rung}_texture_delta"),
            delta.to_string(),
        );
        fact(
            &mut facts,
            &format!("{rung}_descriptor_delta"),
            (after.descriptor_sets - before.descriptor_sets).to_string(),
        );
        assert!(delta > 0, "every further departure releases bytes");
    }

    // ---- rapid reverse: re-admit the FULL row immediately ----
    let (mut restored, plan) = product_scene_excluded(&[], false);
    restored.textures = plan
        .iter()
        .map(|&i| loaded_from_cooked(&cooked, i))
        .collect();
    renderer
        .attach_program_experimental(restored, PerMaterialSamplers)
        .expect("the rapid reverse re-admits the full row");
    let restored_frame =
        submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
    assert_eq!(
        hex32(&engine_core::sha256::digest(&restored_frame.bytes)),
        *reference_overview,
        "the rapid reverse must restore the all-resident overview BYTE FOR \
         BYTE (the last-good law under fast re-admission)"
    );
    fact(&mut facts, "rapid_reverse_byte_equal", "true".into());

    // ---- failed replacement: corrupt lot 2's SIGN artifact ----
    let sign_index = 2 * SLOT_COUNT + SIGN_SLOT;
    let good_bytes =
        std::fs::read(&cooked.entries[sign_index].artifact).expect("the artifact reads");
    let mut corrupt = good_bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0xFF;
    std::fs::write(&cooked.entries[sign_index].artifact, &corrupt).expect("the corruption writes");
    let refusal = load_cooked_artifact(
        &cooked.entries[sign_index].artifact,
        Some(cooked.entries[sign_index].digest),
    )
    .expect_err("the corrupted artifact must refuse");
    assert!(
        matches!(refusal, CookError::DigestMismatch { .. }),
        "the corrupted lot's artifact must refuse TYPED (got {refusal:?})"
    );
    // The last-good scene (the re-admitted full row) still draws.
    let last_good =
        submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
    assert_eq!(
        hex32(&engine_core::sha256::digest(&last_good.bytes)),
        *reference_overview,
        "the last-good scene must still draw the overview byte-for-byte \
         while the replacement's artifact is corrupt"
    );
    fact(&mut facts, "failed_reload_refusal", "DigestMismatch".into());
    fact(&mut facts, "last_good_byte_equal", "true".into());
    // The heal: restore the good bytes, reload (the retained digest
    // proves the healed artifact is the ORIGINAL one).
    std::fs::write(&cooked.entries[sign_index].artifact, &good_bytes).expect("the heal writes");
    let healed = load_cooked_artifact(
        &cooked.entries[sign_index].artifact,
        Some(cooked.entries[sign_index].digest),
    )
    .expect("the healed artifact reloads");
    let _ = healed;

    // ---- validation + reporting ----
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the ladder must leave validation clean: {:?}",
        renderer.stats().recent_validation
    );
    fact(&mut facts, "validation_errors", "0".into());
    fact(
        &mut facts,
        "host_peak_kib",
        peak_resident_kib().unwrap_or(0).to_string(),
    );

    // The machine-readable result line + evidence (timings labeled
    // SOFTWARE-DEVICE; the comparison facts never carry them).
    let adapter = format!("{gpu_name} — {device_type}, Vulkan {api_version}");
    println!("PRODUCT: ladder {tag}: adapter {adapter}");
    println!(
        "PRODUCT: ladder {tag} host peak {} KiB",
        peak_resident_kib().unwrap_or(0)
    );
    let _ = write_evidence(
        &format!("result-product-ladder-{tag}.json"),
        format!(
            "{}\n",
            json_obj(&[
                ("workload", json_str(&format!("product-ladder-{tag}"))),
                ("adapter", json_str(&adapter)),
                (
                    "build",
                    json_str(if cfg!(debug_assertions) {
                        "debug"
                    } else {
                        "release"
                    }),
                ),
                (
                    "device_note",
                    json_str("software device (llvmpipe) — software timings")
                ),
                (
                    "facts",
                    json_str(
                        &facts
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join(";")
                    ),
                ),
                ("reference_hashes", json_str(&reference_hashes.join(","))),
            ])
        )
        .as_bytes(),
    );
    facts
}

/// THE RESIDENCY LADDER (the C2 charter item): the measured departure
/// ladder against the all-resident reference — one removable lot then
/// more, the identical-visibility byte law, the rapid reverse, the
/// failed replacement with last-good retention and the heal. TWO full
/// passes must agree on every deterministic fact (the ladder is
/// measured, and its measurements are deterministic).
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_lot_residency_ladder_measures_departure_against_the_all_resident_reference() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "C2 lot residency ladder".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let pass_a = run_ladder(&mut app, "product-ladder-a");
    let pass_b = run_ladder(&mut app, "product-ladder-b");
    assert_eq!(
        deterministic_facts(&pass_a),
        deterministic_facts(&pass_b),
        "the ladder's deterministic facts must reproduce pass for pass \
         (the measurements are deterministic, not approximate; the \
         printed-never-pinned class is excluded by name)"
    );
    println!(
        "PRODUCT: ladder determinism: {} facts, pass A == pass B",
        pass_a.len()
    );
}

// ---- C4 — the check expansion ----

/// Collects the pixels whose center rays hit the lot's sign band,
/// with their UVs (the adjacent-lot visibility + occlusion checks'
/// candidate sets).
fn sign_pixels(lot_x: f32, aim: street::Aim) -> Vec<((u32, u32), [f32; 2])> {
    let mut pixels = Vec::new();
    for y in 8..FRAME_SIZE.1 - 8 {
        for x in 8..FRAME_SIZE.0 - 8 {
            if let Some(uv) = sign_uv_lot(lot_x, aim, (x, y)) {
                pixels.push(((x, y), uv));
            }
        }
    }
    pixels
}

/// The safe pixel among candidates: the largest texel-boundary margin
/// (the demo's own selection rule, over a caller-filtered set).
fn safe_sign_pixel(candidates: &[((u32, u32), [f32; 2])]) -> Option<((u32, u32), [f32; 2], f32)> {
    candidates
        .iter()
        .map(|(pixel, uv)| {
            let margin = {
                let axis = |value: f32, extent: u32| {
                    let texel_space = value * extent as f32 - 0.5;
                    0.5 - (texel_space - texel_space.round()).abs()
                };
                axis(uv[0], SIGN_EXTENT.0).min(axis(uv[1], SIGN_EXTENT.1))
            };
            (*pixel, *uv, margin)
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))
}

/// The served-chain envelope's per-channel tolerance: the LOD blend
/// and the sRGB decode rounding live inside this band; the envelope
/// itself is the hard law.
const ENVELOPE_TOL: u8 = 16;

/// The lit envelope of the lot's WHOLE served chain: the per-channel
/// range of lit colours across EVERY texel of EVERY chain level at
/// the given surface point and eye (the demo's own far-pose law on
/// the product signs). At distance the renderer serves the chain
/// rather than level 0 — legibility at distance is an ENVELOPE claim,
/// never a pixel-exact one (the served level depends on the LOD; the
/// house law never requires pixels the device is not obliged to serve).
fn sign_chain_envelope(
    lot: usize,
    normal: [f32; 3],
    pos: [f32; 3],
    eye: [f32; 3],
) -> [(u8, u8); 4] {
    let face = generated_sign_face(lot);
    let plan = plan_texture_upload(TextureRole::WorldMaterial, SIGN_EXTENT);
    let chain = generate_mip_chain(plan.semantics, ffi_extent(SIGN_EXTENT), &face)
        .expect("the generated sign faces are tightly packed");
    let mut envelope = [(u8::MAX, u8::MIN); 4];
    for level in &chain {
        for texel in level.texels.as_chunks::<4>().0 {
            let lit = lit_pixel(decode_rgb(*texel), normal, pos, eye);
            for channel in 0..4 {
                envelope[channel].0 = envelope[channel].0.min(lit[channel]);
                envelope[channel].1 = envelope[channel].1.max(lit[channel]);
            }
        }
    }
    envelope
}

fn assert_pixel_in_envelope(
    pixel: (u32, u32),
    sampled: [u8; 4],
    envelope: [(u8, u8); 4],
    lot: usize,
) {
    for channel in 0..4 {
        let (lo, hi) = envelope[channel];
        assert!(
            sampled[channel] >= lo.saturating_sub(ENVELOPE_TOL)
                && sampled[channel] <= hi.saturating_add(ENVELOPE_TOL),
            "lot {lot}'s pixel {pixel:?} (sampled {sampled:?}, channel {channel} = {}) must \
             serve the chain envelope [{lo}, {hi}] within the {ENVELOPE_TOL} tolerance",
            sampled[channel]
        );
    }
}

/// THE CHECK EXPANSION (the C4 charter item): occluding props, door
/// access, adjacent visible lots — with structured counters grouped by
/// pose and quality, PPMs for the desktop, and timings kept SEPARATE
/// from validation and readback.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_check_expansion_covers_occluding_props_door_access_and_adjacent_lots() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "C4 street check expansion".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");

    // The scenes: the row WITHOUT props (the occlusion reference) and
    // WITH props; both cooked to real files, both attached under
    // explicit B (never the default flip).
    let mut plain_scene = product_scene(false);
    let _plain_cooked = cook_program_textures(&mut plain_scene, "product-checks-plain");
    let mut props_scene = product_scene(true);
    let props_cooked = cook_program_textures(&mut props_scene, "product-checks-props");
    assert_eq!(
        props_cooked.unique_identities(),
        15,
        "the props scene adds the three prop kinds to the row's 12 identities"
    );

    // ---- the plain reference at the occlusion pose ----
    // The occlusion witness pose: near-perpendicular to the seam at
    // x = 12 (lamp-1's column), from 25 m out at eye height — the
    // rays to lot 2's sign edge pass THROUGH the lamp's box (the
    // geometry is verified: from this eye the sign point x ≈ 12
    // crosses z = 3.05 at x ≈ 12.04, inside the lamp's 0.18 m span).
    let occlusion_pose = aim_at([12.0, 2.0, 25.0], [12.2, 3.4, 0.0]);
    let mut renderer = fresh_renderer(&mut app);
    let (gpu_name, device_type, api_version) = hardware_of(&renderer);
    renderer
        .attach_program_experimental(plain_scene, PerMaterialSamplers)
        .expect("the plain row attaches");
    for _ in 0..2 {
        let _ = submit_product_frame(&mut renderer, &mut app, occlusion_pose, false);
    }
    let plain_frame =
        submit_product_frame(&mut renderer, &mut app, occlusion_pose, true).expect("draws");

    // ---- the props scene at the same pose ----
    // (a fresh renderer: one live scene per renderer — the demo's
    // own per-form pattern)
    let mut props_renderer = fresh_renderer(&mut app);
    props_renderer
        .attach_program_experimental(props_scene, PerMaterialSamplers)
        .expect("the props row attaches under explicit B");
    for _ in 0..2 {
        let _ = submit_product_frame(&mut props_renderer, &mut app, occlusion_pose, false);
    }
    let props_frame =
        submit_product_frame(&mut props_renderer, &mut app, occlusion_pose, true).expect("draws");

    // ---- the occlusion law ----
    // (1) the changed pixels all lie inside the props' projected
    // bounding boxes (the props explain every difference);
    // (2) at least one changed pixel lies on lot 2's sign band (the
    // SEAM lamp occludes the sign itself — the occluding-prop witness);
    // (3) legibility: the sign pixels OUTSIDE every prop's projection
    // still match their oracles (the occlusion is partial, the street
    // stays legible).
    let mut changed = Vec::new();
    for y in 0..FRAME_SIZE.1 {
        for x in 0..FRAME_SIZE.0 {
            let a = plain_frame.pixel_rgba(x, y);
            let b = props_frame.pixel_rgba(x, y);
            if a != b {
                changed.push((x, y));
            }
        }
    }
    assert!(
        !changed.is_empty(),
        "the props must OCCLUDE something at the witness pose (a scene \
         without props must differ — an empty diff would make the check \
         vacuous)"
    );
    let bounds_only: Vec<(u32, u32, u32, u32)> = street_props()
        .iter()
        .filter_map(|prop| collider_pixel_bounds(occlusion_pose, &prop.collider))
        .collect();
    for &(x, y) in &changed {
        let inside = bounds_only
            .iter()
            .copied()
            .any(|(min_x, min_y, max_x, max_y)| {
                x >= min_x.saturating_sub(1)
                    && x <= max_x + 1
                    && y >= min_y.saturating_sub(1)
                    && y <= max_y + 1
            });
        assert!(
            inside,
            "changed pixel ({x},{y}) lies OUTSIDE every prop's projected \
             bounds — an unexplained difference (the props must explain \
             every pixel)"
        );
    }
    // The lamp-over-sign witness: at least one changed pixel whose ray
    // hits lot 2's sign band.
    let sign_pixels_lot2 = sign_pixels(STREET_LOT_PITCH * 2.0, occlusion_pose);
    let sign_pixel_set: std::collections::BTreeSet<(u32, u32)> =
        sign_pixels_lot2.iter().map(|(p, _)| *p).collect();
    let occluded_sign_pixels = changed
        .iter()
        .filter(|(x, y)| sign_pixel_set.contains(&(*x, *y)))
        .count();
    assert!(
        occluded_sign_pixels > 0,
        "the seam lamp must occlude at least one pixel of lot 2's SIGN band \
         (the occluding-prop witness at the seam)"
    );
    let _ = write_evidence_ppm("product-checks-occlusion-plain.ppm", &plain_frame);
    let _ = write_evidence_ppm("product-checks-occlusion-props.ppm", &props_frame);

    // (3) legibility: safe sign pixels outside EVERY prop's projection
    // keep matching their oracles on the PROPS capture.
    let outside_bounds = |x: u32, y: u32| {
        !bounds_only
            .iter()
            .copied()
            .any(|(min_x, min_y, max_x, max_y)| {
                x >= min_x.saturating_sub(1)
                    && x <= max_x + 1
                    && y >= min_y.saturating_sub(1)
                    && y <= max_y + 1
            })
    };
    let mut legibility_checked = 0_usize;
    for lot in 0..PRODUCT_LOTS {
        let centre = STREET_LOT_PITCH * lot as f32;
        let aim = occlusion_pose;
        let candidates: Vec<((u32, u32), [f32; 2])> = sign_pixels(centre, aim)
            .into_iter()
            .filter(|((x, y), _)| outside_bounds(*x, *y))
            .collect();
        let Some((pixel, uv, margin)) = safe_sign_pixel(&candidates) else {
            continue;
        };
        assert!(
            margin >= 0.25,
            "the legibility pixel must keep its texel margin (got {margin})"
        );
        // The distance law: the served-CHAIN envelope (the exact
        // level-0 oracle belongs to the close poses only — at this
        // distance the renderer may serve a derived level).
        let envelope =
            sign_chain_envelope(lot, [0.0, 0.0, 1.0], sign_world_lot(centre, uv), aim.eye);
        let sampled = props_frame.pixel_rgba(pixel.0, pixel.1);
        assert_pixel_in_envelope(pixel, sampled, envelope, lot);
        legibility_checked += 1;
    }
    assert!(
        legibility_checked >= 3,
        "the legibility check must cover at least three lots (got {legibility_checked})"
    );

    // ---- the door access (lot 1's door, from the street) ----
    let door_aim = aim_at([8.0, 1.82, 1.3], [8.0, 1.5, DOOR_Z]);
    let door_frame =
        submit_product_frame(&mut props_renderer, &mut app, door_aim, true).expect("draws");
    let door_candidates = {
        let mut pixels = Vec::new();
        for y in 8..FRAME_SIZE.1 - 8 {
            for x in 8..FRAME_SIZE.0 - 8 {
                if let Some(uv) = door_uv_lot(8.0, door_aim, (x, y)) {
                    pixels.push(((x, y), uv));
                }
            }
        }
        pixels
    };
    let door_safe = door_candidates
        .iter()
        .map(|(pixel, uv)| {
            let margin = {
                let axis = |value: f32, extent: u32| {
                    let texel_space = value * extent as f32 - 0.5;
                    0.5 - (texel_space - texel_space.round()).abs()
                };
                axis(uv[0], DOOR_EXTENT.0).min(axis(uv[1], DOOR_EXTENT.1))
            };
            (*pixel, *uv, margin)
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .expect("the door must be visible from its street pose");
    assert!(door_safe.2 >= 0.25, "the door pixel keeps its texel margin");
    let door_bytes = street_asset(DOOR_EXTENT, SwatchBand::Structure).bytes;
    let door_expected = lit_pixel(
        bilinear_texel(&door_bytes, DOOR_EXTENT, door_safe.1),
        [0.0, 0.0, 1.0],
        door_world_lot(8.0, door_safe.1),
        door_aim.eye,
    );
    let door_sampled = door_frame.pixel_rgba(door_safe.0.0, door_safe.0.1);
    assert!(
        channel_distance(door_sampled, door_expected) <= 2,
        "lot 1's door must be REACHABLE AND LEGIBLE from the street pose \
         (sampled {door_sampled:?} vs expected {door_expected:?})"
    );
    let _ = write_evidence_ppm("product-checks-door-lot1.ppm", &door_frame);

    // ---- adjacent visible lots (lot 2's close-ish pose: lots 1 and 3) ----
    let adjacent_aim = aim_at([16.0, 2.2, 20.0], [16.0, 2.6, 0.0]);
    let adjacent_frame =
        submit_product_frame(&mut props_renderer, &mut app, adjacent_aim, true).expect("draws");
    let mut adjacent_checked = 0_usize;
    for neighbour_lot in [1_usize, 3] {
        let centre = STREET_LOT_PITCH * neighbour_lot as f32;
        let candidates = sign_pixels(centre, adjacent_aim);
        assert!(
            candidates.len() >= 20,
            "neighbour lot {neighbour_lot}'s sign must be VISIBLE at the \
             adjacent pose (got {} pixels)",
            candidates.len()
        );
        let (pixel, uv, margin) =
            safe_sign_pixel(&candidates).expect("the neighbour sign keeps a safe pixel");
        assert!(margin >= 0.25, "the neighbour pixel keeps its margin");
        // The adjacent poses are also distance views: the served-chain
        // envelope is the law (the exact oracle stays with the close
        // and door poses).
        let envelope = sign_chain_envelope(
            neighbour_lot,
            [0.0, 0.0, 1.0],
            sign_world_lot(centre, uv),
            adjacent_aim.eye,
        );
        let sampled = adjacent_frame.pixel_rgba(pixel.0, pixel.1);
        assert_pixel_in_envelope(pixel, sampled, envelope, neighbour_lot);
        adjacent_checked += 1;
    }
    let _ = write_evidence_ppm("product-checks-adjacent.ppm", &adjacent_frame);

    // ---- the own-lot sign close (the demo's close-pose law, product signs) ----
    let close_aim = product_close_pose(2);
    let close_frame =
        submit_product_frame(&mut props_renderer, &mut app, close_aim, true).expect("draws");
    let close_candidates = sign_pixels(STREET_LOT_PITCH * 2.0, close_aim);
    let (close_pixel, close_uv, close_margin) =
        safe_sign_pixel(&close_candidates).expect("lot 2's sign is visible at its close pose");
    assert!(close_margin >= 0.25);
    let close_expected = lit_pixel(
        bilinear_texel(&generated_sign_face(2), SIGN_EXTENT, close_uv),
        [0.0, 0.0, 1.0],
        sign_world_lot(STREET_LOT_PITCH * 2.0, close_uv),
        close_aim.eye,
    );
    let close_sampled = close_frame.pixel_rgba(close_pixel.0, close_pixel.1);
    assert!(
        channel_distance(close_sampled, close_expected) <= 2,
        "lot 2's own sign close oracle must hold on the product row \
         (sampled {close_sampled:?} vs expected {close_expected:?})"
    );
    let _ = write_evidence_ppm("product-checks-close-lot2.ppm", &close_frame);

    // ---- the structured counters: BY POSE and BY QUALITY ----
    let mut counter_rows: Vec<(&str, &str, &str)> = vec![
        ("close-lot2", "sign-oracle", "tolerance2"),
        ("door-lot1", "door-access", "tolerance2"),
        ("adjacent", "neighbour-lot1", "envelope"),
        ("adjacent", "neighbour-lot3", "envelope"),
        ("occlusion", "changed-pixels-inside-prop-bounds", "bbox-law"),
        ("occlusion", "lamp-over-lot2-sign", "diff-witness"),
    ];
    for _ in 0..legibility_checked {
        counter_rows.push(("occlusion", "legibility-pixel", "envelope"));
    }
    for _ in 0..occluded_sign_pixels {
        counter_rows.push(("occlusion", "occluded-sign-pixel", "diff-witness"));
    }
    let mut by_pose: std::collections::BTreeMap<&str, usize> = Default::default();
    let mut by_quality: std::collections::BTreeMap<&str, usize> = Default::default();
    for (pose, _, quality) in &counter_rows {
        *by_pose.entry(pose).or_default() += 1;
        *by_quality.entry(quality).or_default() += 1;
    }
    let pose_summary = by_pose
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",");
    let quality_summary = by_quality
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",");

    // ---- timings SEPARATE from validation: a capture-free loop ----
    let mut cpu_ms = Vec::new();
    for (name, aim) in reference_poses() {
        let started = std::time::Instant::now();
        let _ = submit_product_frame(&mut props_renderer, &mut app, aim, false);
        cpu_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        let _ = name;
    }
    let gpu_stats = props_renderer.stats();
    let gpu_tail = if gpu_stats.gpu_sample_count() > 0 {
        format!(
            "{{\"p50\":{:.2},\"p99\":{:.2},\"samples\":{}}}",
            gpu_stats.gpu_ms_p50(),
            gpu_stats.gpu_ms_p99(),
            gpu_stats.gpu_sample_count()
        )
    } else {
        "{\"samples\":0}".to_string()
    };
    let cpu_p50 = {
        let mut s = cpu_ms.clone();
        s.sort_by(|a, b| a.total_cmp(b));
        s[s.len() / 2]
    };
    let cpu_p99 = {
        let mut s = cpu_ms.clone();
        s.sort_by(|a, b| a.total_cmp(b));
        s[(s.len() as f64 * 0.99).ceil() as usize - 1]
    };

    assert_eq!(
        props_renderer.stats().validation_errors,
        0,
        "the check expansion must leave validation clean: {:?}",
        props_renderer.stats().recent_validation
    );

    let adapter = format!("{gpu_name} — {device_type}, Vulkan {api_version}");
    let result = json_obj(&[
        ("workload", json_str("product-check-expansion")),
        ("adapter", json_str(&adapter)),
        (
            "device_note",
            json_str("software device (llvmpipe) — software timings"),
        ),
        (
            "build",
            json_str(if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            }),
        ),
        ("counters_by_pose", json_str(&pose_summary)),
        ("counters_by_quality", json_str(&quality_summary)),
        ("changed_pixels", changed.len().to_string()),
        ("occluded_sign_pixels", occluded_sign_pixels.to_string()),
        ("legibility_lots", legibility_checked.to_string()),
        ("adjacent_lots_checked", adjacent_checked.to_string()),
        ("validation_errors", "0".into()),
        (
            "timings_software_device",
            json_str(&format!(
                "cpu_ms {{\"p50\":{cpu_p50:.2},\"p99\":{cpu_p99:.2}}}, gpu {gpu_tail}"
            )),
        ),
    ]);
    println!("STREET-RESULT-PRODUCT-CHECKS: {result}");
    let _ = write_evidence("result-product-checks.json", result.as_bytes());
    println!(
        "PRODUCT: checks: occlusion {} changed pixels ({} on lot 2's sign), \
         legibility {legibility_checked} lots, adjacent 2 lots, door 1 lot, \
         close 1 lot; validation 0; host peak {} KiB",
        changed.len(),
        occluded_sign_pixels,
        peak_resident_kib().unwrap_or(0)
    );
}
