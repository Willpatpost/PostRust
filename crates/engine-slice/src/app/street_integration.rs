//! The PRODUCT INTEGRATION mapping (wave 3, the desktop handoff's
//! "Product integration" item): the pure bridge between the D6
//! production street's RECORDED COLLISION ROUTE ([`super::street_play`])
//! and the rendered product row's camera surface — the real example
//! geometry's route, sampled into named witness poses an integration
//! battery (or an agent) can draw, capture and cross-check.
//!
//! ## What this module owns (and what it deliberately does not)
//!
//! The route itself stays with [`super::street_play`]: the walk this
//! mapping executes IS the recorded 1082-tick script through
//! [`StreetPlaySession::run_route`] — no re-scripted stand-in, no
//! special-cased physics. The project controller stays
//! `app::ProjectService` (the sqlite composition's agent-facing
//! service): the integration consumes the SAME
//! agent-facing edit/undo/restore surface the editor uses, so a
//! divergence between the agent path and the integration mode is
//! structurally impossible — this module adds only the mapping the
//! route never had: WHICH ticks are witnessed, and WHERE the camera
//! sits when they are.
//!
//! ## The mapping
//!
//! [`integration_walk`] runs the recorded route once and samples ONE
//! witness pose per route segment — the segment's last tick, where
//! the phase's consequence is fully present (the swept stop at the
//! door, the row's east end at the departure's tail, the snapped
//! entry restore at the last tick). The camera law is the product
//! street's own: a follow pose [`CAMERA_EYE_HEIGHT`] metres above the
//! route's own collision table — strictly above every collider top,
//! which the module test drift-gates against
//! [`street_static_colliders`], so the camera can never be embedded
//! in the geometry it witnesses (a lamp's top rising past the eye
//! height fails the pin, not the render). The pose is a pure function
//! of the authoritative route state (feet position + yaw through the
//! engine's own libm-free [`engine_core::sin_cos`]): identical inputs
//! produce bit-identical samples (the house determinism pillar).

use engine_core::PlayerState;

use super::street_play::{
    StreetPhase, StreetPlaySession, street_route_segments, street_route_total_ticks,
    street_static_colliders,
};

/// The camera's distance BEHIND the player along the route heading
/// (metres) — far enough back that the row the player walks past sits
/// in frame, short enough that the pose is still the player's own.
pub const CAMERA_BACK_DISTANCE: f32 = 6.0;
/// The camera's height above the route's ground datum (metres). The
/// law, drift-gated by the module test: strictly above the top of
/// EVERY collider in [`street_static_colliders`] (the row's 4.2 m
/// lamp posts are the tallest) — the witness floats above the whole
/// collision table and can never sit inside a collider.
pub const CAMERA_EYE_HEIGHT: f32 = 4.5;
/// The gaze target's distance AHEAD of the player (metres).
pub const CAMERA_TARGET_DISTANCE: f32 = 10.0;
/// The gaze target's height (metres): between the door top (2.2) and
/// the sign band's top (4.0) — the two legibility surfaces the street
/// product is about — so the horizontal follow gaze frames the front.
pub const CAMERA_TARGET_HEIGHT: f32 = 2.4;

/// The witness-pose names, ONE PER ROUTE SEGMENT, in route order.
/// `integration_pose_tails` pairs them with the segment table and
/// PANICS (loudly, at the pin) if the tables ever disagree in length
/// — a route-record change without a pose-name decision is a defect
/// the battery catches, not a silent index slip.
const POSE_NAMES: [&str; 10] = [
    "entry-approach",
    "door-stop",
    "reversal-turn",
    "reversal-walk",
    "departure-turn",
    "departure-walk",
    "teleport",
    "return-turn",
    "return-walk",
    "entry-restore",
];

/// One named witness pose: the route state at a sampled tick plus the
/// camera the integration law derives from it. All floats are f32
/// words of the recorded execution — two runs compare BIT for BIT
/// ([`RoutePoseSample::bitwise_eq`], the honest bit-equality form).
#[derive(Debug, Clone, Copy)]
pub struct RoutePoseSample {
    /// The pose's stable name (the segment's own, from `POSE_NAMES`).
    pub name: &'static str,
    /// The sampled tick (the segment's last tick).
    pub tick: u64,
    /// The phase the tick belongs to.
    pub phase: StreetPhase,
    /// The authoritative feet position at the sampled tick.
    pub feet: [f32; 3],
    /// The authoritative yaw at the sampled tick (radians).
    pub yaw: f32,
    /// The witness camera's eye.
    pub eye: [f32; 3],
    /// The witness camera's gaze target.
    pub target: [f32; 3],
}

impl RoutePoseSample {
    /// Bit-for-bit equality of two samples (every f32 compared by its
    /// bit pattern; NaN-free by construction, but the bit comparison
    /// states the law instead of trusting it).
    #[must_use]
    pub fn bitwise_eq(&self, other: &RoutePoseSample) -> bool {
        let words_eq =
            |a: &[f32; 3], b: &[f32; 3]| a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits());
        self.name == other.name
            && self.tick == other.tick
            && self.phase == other.phase
            && words_eq(&self.feet, &other.feet)
            && self.yaw.to_bits() == other.yaw.to_bits()
            && words_eq(&self.eye, &other.eye)
            && words_eq(&self.target, &other.target)
    }
}

/// The route heading the movement frame uses (the engine's own
/// convention, [`engine_core::player`]'s intent frame: forward input
/// advances along `(-sin yaw, 0, -cos yaw)` — the recorded route's
/// yaw-0 walk goes -Z into lot 2's front).
#[must_use]
pub fn route_heading(yaw: f32) -> [f32; 3] {
    let (sin_yaw, cos_yaw) = engine_core::sin_cos(yaw);
    [-sin_yaw, 0.0, -cos_yaw]
}

/// The witness camera derived from one authoritative route state:
/// the follow pose above the collision table, gazing forward along
/// the player's own heading. Pure and fixed-order (no libm, no
/// host-math divergence).
#[must_use]
pub fn route_pose(
    name: &'static str,
    tick: u64,
    phase: StreetPhase,
    state: &PlayerState,
) -> RoutePoseSample {
    let heading = route_heading(state.yaw);
    let scale = |h: [f32; 3], k: f32| [h[0] * k, h[1] * k, h[2] * k];
    let back = scale(heading, -CAMERA_BACK_DISTANCE);
    let ahead = scale(heading, CAMERA_TARGET_DISTANCE);
    RoutePoseSample {
        name,
        tick,
        phase,
        feet: state.position,
        yaw: state.yaw,
        eye: [
            state.position[0] + back[0],
            CAMERA_EYE_HEIGHT,
            state.position[2] + back[2],
        ],
        target: [
            state.position[0] + ahead[0],
            CAMERA_TARGET_HEIGHT,
            state.position[2] + ahead[2],
        ],
    }
}

/// The sampled pose ticks: one per route segment — the segment's LAST
/// tick — zipped with `POSE_NAMES` in route order. The pair function
/// is the drift gate: a segment-table change that does not carry its
/// pose-name decision with it refuses HERE, deterministically.
#[must_use]
pub fn integration_pose_tails() -> Vec<(&'static str, u64)> {
    let segments = street_route_segments();
    assert_eq!(
        segments.len(),
        POSE_NAMES.len(),
        "the route record changed its segment count without the pose-name table"
    );
    segments
        .iter()
        .zip(POSE_NAMES)
        .map(|(segment, name)| (name, segment.to - 1))
        .collect()
}

/// One full integration walk: the sampled witness poses IN ROUTE
/// ORDER plus the executed route's trace fingerprint — the parity
/// witness that the integration mode walked the SAME recorded route
/// the agent path walks ([`StreetPlaySession::run_route`]'s own
/// cadence is not reused here because the walk samples per tick; the
/// fingerprint is the route's execution identity, so the two paths'
/// equality is the "same controller" proof at the trace level).
#[must_use]
pub fn integration_walk() -> IntegrationWalk {
    let tails = integration_pose_tails();
    let mut session = StreetPlaySession::start();
    let mut samples = Vec::with_capacity(tails.len());
    let mut next = 0;
    for tick in 0..street_route_total_ticks() {
        session.execute_tick(tick);
        while next < tails.len() && tails[next].1 == tick {
            let segment = street_route_segments()[next];
            samples.push(route_pose(
                tails[next].0,
                tick,
                segment.phase,
                session.state(),
            ));
            next += 1;
        }
    }
    IntegrationWalk {
        samples,
        fingerprint: session.fingerprint_hex(),
    }
}

/// The result of [`integration_walk`].
#[derive(Debug, Clone)]
pub struct IntegrationWalk {
    /// The sampled witness poses, in route order.
    pub samples: Vec<RoutePoseSample>,
    /// The trace fingerprint of the executed recorded route (the run's
    /// identity — the determinism + controller-parity witness).
    pub fingerprint: String,
}

/// The camera law's floor: the tallest collider top in the street's
/// own collision table (the drift-gate quantity —
/// [`CAMERA_EYE_HEIGHT`] must stay strictly above it).
#[must_use]
pub fn collider_ceiling() -> f32 {
    street_static_colliders()
        .iter()
        .map(|collider| collider.max[1])
        .fold(0.0_f32, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THE POSE TABLE: one named witness pose per route segment, at
    /// the segment's last tick, in route order — the drift gate pairs
    /// the names with the segment table and the phases come from the
    /// table itself.
    #[test]
    fn the_pose_table_samples_every_route_segment_exactly_once() {
        let tails = integration_pose_tails();
        let segments = street_route_segments();
        assert_eq!(tails.len(), segments.len());
        for ((name, tick), segment) in tails.iter().zip(segments) {
            assert!(!name.is_empty());
            assert_eq!(*tick, segment.to - 1, "pose {name} is the segment tail");
        }
        let mut strictly_increasing = true;
        for pair in tails.windows(2) {
            strictly_increasing &= pair[0].1 < pair[1].1;
        }
        assert!(
            strictly_increasing,
            "the sampled ticks ascend with the route"
        );
    }

    /// THE WALK IS THE ROUTE: two integration walks are BIT-identical
    /// sample for sample (f32 words compared by bit pattern), and the
    /// executed route's fingerprint equals the plain recorded-route
    /// execution's — the integration mode walks the same controller
    /// script the agent path walks, so its witness poses describe the
    /// real route, never a stand-in.
    #[test]
    fn the_integration_walk_is_deterministic_and_shares_the_recorded_fingerprint() {
        let first = integration_walk();
        let second = integration_walk();
        assert_eq!(first.samples.len(), POSE_NAMES.len());
        for (a, b) in first.samples.iter().zip(&second.samples) {
            assert!(a.bitwise_eq(b), "sample {} must be bit-identical", a.name);
        }
        assert_eq!(first.fingerprint, second.fingerprint);
        let mut agent = StreetPlaySession::start();
        agent.run_route();
        assert_eq!(
            first.fingerprint,
            agent.fingerprint_hex(),
            "the integration walk's trace fingerprint IS the recorded route's"
        );
    }

    /// THE CAMERA LAW ABOVE THE GEOMETRY: the eye height sits
    /// strictly above the collision table's tallest collider top (the
    /// drift gate), and EVERY sampled pose satisfies the law: finite
    /// floats, the eye at exactly the law height, the gaze horizontal
    /// and along the player's own heading (the movement frame's
    /// convention), and the eye above every collider top — never
    /// embedded in the geometry it witnesses.
    #[test]
    fn the_camera_law_floats_above_the_whole_collision_table() {
        let ceiling = collider_ceiling();
        assert!(
            CAMERA_EYE_HEIGHT > ceiling,
            "the eye height {CAMERA_EYE_HEIGHT} must clear the collider ceiling {ceiling}"
        );
        for sample in integration_walk().samples {
            for v in sample
                .feet
                .iter()
                .chain(sample.eye.iter())
                .chain(sample.target.iter())
            {
                assert!(v.is_finite());
            }
            assert_eq!(sample.eye[1].to_bits(), CAMERA_EYE_HEIGHT.to_bits());
            let dx = sample.target[0] - sample.eye[0];
            let dy = sample.target[1] - sample.eye[1];
            let dz = sample.target[2] - sample.eye[2];
            assert!(
                dy.is_finite() && dy < 0.0,
                "the gaze dips slightly to frame the front"
            );
            let heading = route_heading(sample.yaw);
            // The horizontal gaze is along the player's own heading
            // (same direction, positive cross term, collinear dot).
            let horizontal = (dx * dx + dz * dz).sqrt();
            assert!(horizontal > 0.0);
            let dot = (dx * heading[0] + dz * heading[2]) / horizontal;
            assert!(
                dot > 0.999_99,
                "the gaze follows the route heading (dot {dot})"
            );
            assert!(
                sample.eye[1] > ceiling,
                "the eye of pose {} sits above the collider ceiling",
                sample.name
            );
        }
    }
}
