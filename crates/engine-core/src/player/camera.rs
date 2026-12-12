//! Camera pose, obstruction and render interpolation.
use super::{CollisionWorld, PlayerConfig, PlayerState};

/// Camera mode: which derived view [`camera_pose`] produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    FirstPerson,
    ThirdPerson,
}

/// A derived camera pose — pure function of player state and config.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// Always zero in this prototype (the free-flight roll input stays
    /// with the debug camera; the player camera has no roll).
    pub roll: f32,
}

/// The look direction for yaw/pitch (Ry·Rx applied to −Z, matching the
/// application camera's convention: identity at zero angles). The
/// sine/cosine pair comes from the engine's hand-rolled
/// [`crate::trig::sin_cos`] — bit-portable across platforms (the
/// FA-04 landing: this site no longer rides host libm).
pub fn look_direction(yaw: f32, pitch: f32) -> [f32; 3] {
    let (sin_yaw, cos_yaw) = crate::trig::sin_cos(yaw);
    let (sin_pitch, cos_pitch) = crate::trig::sin_cos(pitch);
    [-cos_pitch * sin_yaw, sin_pitch, -cos_pitch * cos_yaw]
}

/// The camera pose derived from the player state: first person puts
/// the eye at the player's eye height; third person pulls it back
/// along the look direction with a lift. The third-person camera has
/// NO collision handling (documented prototype limitation).
pub fn camera_pose(state: &PlayerState, config: &PlayerConfig) -> CameraPose {
    let eye = [
        state.position[0],
        state.position[1] + config.eye_height,
        state.position[2],
    ];
    match state.camera_mode {
        CameraMode::FirstPerson => CameraPose {
            position: eye,
            yaw: state.yaw,
            pitch: state.pitch,
            roll: 0.0,
        },
        CameraMode::ThirdPerson => {
            let forward = look_direction(state.yaw, state.pitch);
            CameraPose {
                position: [
                    eye[0] - forward[0] * config.tp_distance,
                    eye[1] - forward[1] * config.tp_distance + config.tp_lift,
                    eye[2] - forward[2] * config.tp_distance,
                ],
                yaw: state.yaw,
                pitch: state.pitch,
                roll: 0.0,
            }
        }
    }
}

/// The obstruction query's camera clearance margin (m): the
/// [`camera_pose_obstructed`] pull-in treats geometry as expanded by
/// this much, so the drawn-in camera does not kiss the wall it stopped
/// at.
pub const CAMERA_MARGIN: f32 = 0.15;

/// The pull-in backoff (m): the camera sits this far short of the
/// first face crossing.
pub const CAMERA_BACKOFF: f32 = 0.05;

/// The camera pose with third-person obstruction handling (C2-P1):
/// the desired pose from [`camera_pose`], pulled in along the
/// eye→camera segment to the first collider crossing — the EXACT
/// slab intersection ([`CollisionWorld::segment_hit`], challenge F2:
/// no sample aliasing; a wall thinner than any march step still pulls
/// in) — never closer to the eye than `tp_min_distance`. First person
/// returns the desired pose as-is. Known residual (documented): when
/// the eye itself is under geometry, the hit lands at t = 0 and the
/// camera sits at the min-distance floor — possibly inside that
/// geometry; corner peeks can still clip briefly. This is a bounded
/// pull-in, not full camera collision.
pub fn camera_pose_obstructed(
    state: &PlayerState,
    config: &PlayerConfig,
    world: &CollisionWorld,
) -> CameraPose {
    constrain_camera_pose(camera_pose(state, config), state, config, world)
}

/// Apply the player's camera collision policy to a caller's desired world pose.
/// Shoulder offsets and other view translations must precede this query so
/// the complete eye-to-camera segment is tested against the same geometry.
pub fn constrain_camera_pose(
    mut pose: CameraPose,
    state: &PlayerState,
    config: &PlayerConfig,
    world: &CollisionWorld,
) -> CameraPose {
    if state.camera_mode != CameraMode::ThirdPerson {
        return pose;
    }
    let eye = [
        state.position[0],
        state.position[1] + config.eye_height,
        state.position[2],
    ];
    let segment = [
        pose.position[0] - eye[0],
        pose.position[1] - eye[1],
        pose.position[2] - eye[2],
    ];
    let full_length =
        (segment[0] * segment[0] + segment[1] * segment[1] + segment[2] * segment[2]).sqrt();
    if full_length <= 0.0 || !full_length.is_finite() {
        return pose;
    }
    if let Some(t) = world.segment_hit(eye, pose.position, CAMERA_MARGIN) {
        let hit_length = t * full_length;
        let floor = config.tp_min_distance.min(full_length);
        let allowed = (hit_length - CAMERA_BACKOFF).max(floor).min(full_length);
        let scale = allowed / full_length;
        pose.position = [
            eye[0] + segment[0] * scale,
            eye[1] + segment[1] * scale,
            eye[2] + segment[2] * scale,
        ];
    }
    pose
}

// E9 — the presentation interpolation contract. The movement tick
// is fixed (60 Hz in the demos); displays present faster (144/240
// Hz). Reading only the last completed tick's state quantizes the
// rendered pose to the tick — on a 240 Hz display four consecutive
// frames reuse the same moving camera position (the audit's
// seven-distinct-in-24 native probe). The contract below keeps the
// AUTHORITATIVE simulation exactly as it is (state, traces,
// fingerprints, saves, replay, and interaction rays stay functions
// of the fixed tick alone) and adds a PURE PRESENTATION-SIDE read
// over (previous, current, alpha): the driver retains the previous
// completed tick's post-step state beside the current one and
// exposes the accumulator's fractional remainder as the
// interpolation fraction. Translation interpolates linearly;
// rotation takes the SHORTEST ARC. Local first-person look makes
// its own latency choice (see [`PlayerDriver::presentation_state`]
// and DECISION-E9-look); the third-person follow camera
// interpolates. Discontinuities never interpolate — a camera-mode
// change snaps the read, and teleports/resets/restores snap BOTH
// poses ([`PlayerDriver::snap_presentation`]; the constructor
// starts snapped, so a driver-rebuilding reset inherits it).
//
// The one documented presentation cost: interpolating between the
// last two tick poses renders the instant up to one movement tick
// behind the accumulator's current time — the standard
// no-extrapolation trade (the audit's own observation that ordinary
// interpolation adds up to a tick of presentation delay; the
// first-person look channel is exempted by its pending-look
// choice). Exact live tick boundaries start at the previous pose,
// continuing the prior window. Explicit scripted steps present the
// latest pose and hold it until live advancement executes a tick.

/// Interpolates one angle along the SHORTEST ARC from `from` toward
/// `to` at fraction `alpha`: the rotation delta is first mapped into
/// (−π, π] (a positive exact-π tie keeps the positive direction),
/// so a wrapped pair like 350°→10° rotates forward through 0° where
/// the naive lerp would walk backwards through 180°. A delta already
/// inside (−π, π] — the player's accumulating (never-wrapped) yaw
/// between adjacent ticks, always — is BITWISE the naive lerp
/// (`fmod` is exact there). Non-finite inputs propagate (the sim's
/// refusal contracts keep authoritative states finite; callers that
/// interpolate raw input sanitize it themselves).
pub fn interp_angle_shortest_arc(from: f32, to: f32, alpha: f32) -> f32 {
    let mut delta = (to - from) % std::f32::consts::TAU;
    if delta > std::f32::consts::PI {
        delta -= std::f32::consts::TAU;
    } else if delta < -std::f32::consts::PI {
        delta += std::f32::consts::TAU;
    }
    from + delta * alpha
}

/// The PRESENTATION-side interpolated player state (E9): a pure
/// read over the previous and current tick poses and the
/// interpolation fraction — NEVER an authoritative state, never an
/// input to [`super::step_player`], and never part of traces, fingerprints,
/// or saves. Translation lerps; yaw and pitch take the
/// [`interp_angle_shortest_arc`]; the non-presented fields
/// (velocity, ground contact, camera mode) come from `current`.
///
/// Snap rules (no interpolation across discontinuities): a
/// CAMERA-MODE mismatch between the two poses returns `current`
/// verbatim — the pose derivation switches with the mode, so a
/// mode change made through [`PlayerState::toggle_camera_mode`]
/// (which the driver cannot see) still presents the tick's true
/// pose. Endpoint alphas are VERBATIM: `alpha <= 0` (and any
/// non-finite alpha — a caller bug must never produce a NaN pose)
/// returns `previous`; `alpha >= 1` returns `current`.
pub fn interpolate_player_state(
    previous: &PlayerState,
    current: &PlayerState,
    alpha: f32,
) -> PlayerState {
    if previous.camera_mode != current.camera_mode {
        return *current;
    }
    if !alpha.is_finite() || alpha <= 0.0 {
        return *previous;
    }
    if alpha >= 1.0 {
        return *current;
    }
    PlayerState {
        position: [
            previous.position[0] + (current.position[0] - previous.position[0]) * alpha,
            previous.position[1] + (current.position[1] - previous.position[1]) * alpha,
            previous.position[2] + (current.position[2] - previous.position[2]) * alpha,
        ],
        yaw: interp_angle_shortest_arc(previous.yaw, current.yaw, alpha),
        pitch: interp_angle_shortest_arc(previous.pitch, current.pitch, alpha),
        velocity: current.velocity,
        on_ground: current.on_ground,
        camera_mode: current.camera_mode,
    }
}
