//! Cycle 1 P3 — the reusable player movement and collision prototype.
//!
//! Kinematic, std-only, deterministic fixed-step mechanics: the first
//! player capability beyond the free-flight debug camera. This is a
//! REVERSIBLE PROTOTYPE and architectural-feedback instrument, not a
//! ratified production physics backend — the collision query surface
//! ([`CollisionWorld`]) is deliberately narrow so an established physics
//! library can slot behind the same contract in a later ratified cycle
//! (Rapier was the evaluated candidate; see the Cycle-1 P3 matrix).
//!
//! Determinism discipline (the spine's rules, mirrored): wall-clock time
//! never enters logical state — [`PlayerDriver`] accrues elapsed time
//! into due ticks exactly like `SimDriver` (bounded catch-up per frame,
//! no-discard accounting: due == executed + outstanding, always);
//! [`step_player`] is a function of state, intent, and the fixed tick
//! `dt` only. Traces are FNV-1a fingerprints over IEEE-754 bit patterns
//! under the NEW domain `engine-core/player-trace/1` — no historical
//! fingerprint domain is touched. Cross-platform bitwise determinism is
//! claimed for EVERY scripted workload, turned movement included (the
//! FA-04 landing): the look and movement frames derive their
//! sine/cosine from the engine's hand-rolled [`crate::trig::sin_cos`]
//! — pure, fixed-order IEEE `f64` arithmetic with one final
//! correctly-rounded narrowing to `f32` — so identical inputs
//! produce identical trace bytes on every platform, in debug and
//! release. At exactly zero angles the pair is exact (`sin(±0) =
//! ±0`, `cos(±0) = 1`), preserving bit-identity with the
//! historical zero-look pins (the libm-free class every frozen
//! fixture rides); at nonzero angles the values are the specified
//! hand-rolled route's, pinned by the trig battery's golden table
//! (the measured migration from the former host-libm values is
//! recorded in the Wave-2b landing's rationale).
//!
//! Engine/game boundary: this module owns MECHANICS — movement
//! integration, collision queries, camera-mode derivation. Game policy
//! (speeds, key bindings, world content, presentation) stays in the
//! application layer, which supplies [`PlayerConfig`] values.
//!
//! E9 (project-review) — the presentation interpolation contract:
//! the driver keeps the previous and current completed-tick poses
//! and exposes the accumulator's fractional remainder, so
//! presentation callers read [`PlayerDriver::presentation_state`] —
//! a PURE read over (previous, current, alpha) — instead of the last
//! completed tick directly. The authoritative surfaces (state,
//! traces, fingerprints, replay, interaction-ray inputs) are
//! untouched: rendering cadence cannot perturb the simulation. See
//! the E9 banner above [`interp_angle_shortest_arc`] for the full
//! contract.
//!
//! Collision model (prototype scope, documented): axis-aligned boxes
//! against a ground plane and optional world bounds; per-axis swept
//! resolution in a fixed Y→X→Z order with a [`SKIN`] contact margin, so
//! resting contact never blocks movement along a perpendicular axis and
//! no speed can tunnel through a wall thinner than one tick's travel.
//! Overlapping (spawned-inside) states depenetrate along the
//! minimal-penetration axis to the NEAR face, never through to the far
//! side. One depenetration pass per step (multi-box pile-ups are out of
//! prototype scope). The third-person camera has no collision of its
//! own (documented limitation).
//!
//! C2-P1 (the playable-world interaction loop): the grounded
//! step-up probe ([`PlayerConfig::step_height`], default 0 =
//! DISABLED, preserving the Cycle-1 clamp behavior bit-exactly — the
//! frozen trace's guarantee); the exact segment intersection query
//! [`CollisionWorld::segment_hit`] (ray–AABB slabs, no sampling
//! aliasing); the bounded TP-camera obstruction pull-in
//! [`camera_pose_obstructed`] (with documented residuals); and the
//! game-layer world swap [`PlayerDriver::set_world`]. The minimal
//! reusable interaction selection lives in `crate::interaction`.
//!
//! Input-validity contracts (the Cycle-1 R4/R4b correctives): tick
//! rates are clamped into [`MIN_TICK_HZ`]..=[`MAX_TICK_HZ`] — the
//! representable fixed-step range at nanosecond logical resolution
//! (`period_ns` ≥ 1 ns and `dt` finite and positive; a rate above one
//! billion would round the nanosecond period to zero — the
//! division-by-zero hazard this policy closes). [`step_player`]
//! refuses a non-finite or non-positive `dt` and any non-finite or
//! semantically invalid [`PlayerConfig`] BEFORE any state mutation,
//! reporting `refused_invalid_inputs`: a valid player state can
//! never be silently turned non-finite by invalid inputs (a
//! non-finite incoming STATE is refused separately,
//! `refused_nonfinite_state`). Movement bounds close the last input
//! surface (CORE-07, nov29audit): [`CollisionWorld::with_bounds`]
//! validates at admission — [`crate::collision::RotatedCollider::new`]'s
//! refusal shape — and non-finite or inverted bounds are refused,
//! never installed, with every step against the refused-bounds world
//! failing CLOSED (`bounds_invalid`); the NaN class previously
//! disabled clamping silently (the player walked out of the world)
//! and the inverted class double-clamped into a phantom wall. The
//! R4b semantic minimums
//! (positive `pitch_limit` below the vertical
//! [`PITCH_LIMIT_VERTICAL`] — a negative one inverts the pitch clamp
//! and panics, and one at or above the vertical lets the clamped
//! pitch reach where [`look_direction`]'s horizontal factor
//! collapses and flips, the M3 pitch-limit fix landed before any
//! inspector exposes player configuration — and positive
//! `height`/`radius` extents) and exact
//! u64 tick accounting across the whole tick-rate range: a 2³²-tick
//! obligation at the 1 GHz bound accounts exactly, and the driver's
//! total logical advancement is bounded to [`MAX_TOTAL_ADVANCE_NS`]
//! with any clamping REPORTED, never silent.
//!
//! P2 L5 — the static-world broad phase (the scalability objective:
//! engine work proportional to the relevant workload, not the global
//! population). [`CollisionWorld`] carries a persistent uniform grid
//! over BOTH collider lists (keyed by each collider's world AABB —
//! the rotated list's cached one, the axis-aligned list's per-axis
//! sorted interval), activated by a collider-count gate
//! ([`GRID_COLLIDER_GATE`]). Below the gate every query is the exact
//! linear walk, bit-identical, forever (the charter's retained
//! small-workload fast path; every current demo world sits far below
//! it). At or above it, each query gathers candidate collider INDICES
//! from the cells under its conservative extent, RE-SORTS them to
//! (list, index) insertion order, and runs the unchanged narrow
//! phases over that ordered candidate slice. The grid is a LOOKUP
//! STRUCTURE ONLY — never iterated — so the hash order is invisible,
//! and because the candidate set is a conservative superset of the
//! colliders that can affect any accumulator update (every update
//! rule is strict-<, so a skipped collider is provably a no-op)
//! evaluated in the linear walk's own order, EVERY result and EVERY
//! mathematical tie is bit-identical between the two paths.
//! Out-of-domain inputs (non-finite, or beyond [`GRID_CELL_LIMIT`])
//! fail CLOSED onto the exact linear path — behavior never depends
//! on the broad phase being available. Bounded construction (Q01):
//! a collider covering more than [`GRID_OVERSIZED_CELL_LIMIT`] cells
//! leaves the base grid — and, since SIM-08, enters a TWO-LEVEL
//! lane: a SECOND, coarser uniform grid
//! ([`GRID_OVERSIZED_CELL_SIZE`], the same 64-cell cap at the coarse
//! scale) localizes the oversized population (a remote megastructure
//! costs only the queries whose conservative extent overlaps its
//! coarse cells, not every query), and a capped RESIDUAL list
//! carries the colliders still beyond the coarse cap (the
//! whole-domain class) as one universally-consulted entry each.
//! Total resident entries stay bounded by (cap + 1) × collider
//! count — a collider is resident at exactly ONE level — and every
//! query walks BOTH levels under its own extent plus the residual,
//! then performs the SAME single re-sort to (list, index) insertion
//! order, so every result and every tie stays bit-identical to the
//! linear path (the oversized-equivalence battery pins the order tie
//! at K=2; the coarse-level batteries pin it at the audit's K=64
//! scale, with the K-slope measurement matrix recording the
//! fan-out's removal). The candidate gather runs into the grid's
//! REUSABLE scratch buffer (F-1, the `CensusIndexScratch`
//! caller-owned-reusable-buffer discipline applied to this funnel):
//! cleared and refilled in place per query, capacity retained — once
//! warm, a broad-phase query allocates NOTHING (the re-sort + dedup
//! stay verbatim: the canonical order IS the determinism pin).

mod camera;
mod collision;
pub use camera::*;
pub use collision::*;
use std::time::Duration;

use crate::fingerprint::Fingerprinter;
use crate::wire::{Decoder, Encoder, SaveError};

/// Contact separation skin: swept targets clamp this far short of a
/// face, so resting contact (overlap of exactly [`SKIN`]) never counts
/// as a perpendicular-axis block and the nonpenetration invariant has a
/// strict margin to rest on.
pub const SKIN: f32 = 1e-4;

/// The pitch clamp's upper bound (radians): the VERTICAL, π/2. A
/// `pitch_limit` at or above it is refused at the config seam —
/// the clamped pitch would reach exact vertical, where
/// [`look_direction`]'s horizontal factor `cos(pitch)` collapses
/// to zero (the yaw axis degenerates: every yaw aims the same
/// direction) and beyond it flips sign (the view points behind
/// the head). The nearest-f32 subtlety: `FRAC_PI_2` itself
/// (1.5707964) sits slightly ABOVE the real vertical, and the
/// adjacent float below (1.5707963) sits slightly under it, so
/// the strict `<` comparison admits exactly the floats below the
/// real vertical — honest near-vertical aiming stays valid. The
/// demos and [`PlayerConfig::default`] author 1.54 by convention.
pub const PITCH_LIMIT_VERTICAL: f32 = std::f32::consts::FRAC_PI_2;

/// The tick-rate policy's lower bound (the sim driver's own
/// `.max(1)` precedent): rates below one tick per second are
/// degenerate and clamp up.
pub const MIN_TICK_HZ: u32 = 1;

/// The tick-rate policy's upper bound: one billion ticks per second
/// is the finest cadence nanosecond logical time can represent
/// (`period_ns` = 1 ns exactly; `dt` = 1 ns⁻¹, finite and positive —
/// 10⁹ is exactly representable in f32). Rates above this would make
/// the nanosecond period round to zero — a division-by-zero hazard
/// at every accumulator site — so they clamp down.
pub const MAX_TICK_HZ: u32 = 1_000_000_000;

/// The driver's total-logical-advancement domain (R4b): u64::MAX
/// nanoseconds (≈584 years at nanosecond resolution — beyond any
/// conceivable session). Within the domain the tick accounting is
/// exact in u64 for every representable input (`due == executed +
/// outstanding`, including a 2³²-tick obligation at the 1 GHz tick
/// bound — u32 arithmetic would wrap it to zero); an advance
/// that would exceed the remaining domain is clamped to the boundary
/// and REPORTED via [`DriveStep::domain_clamped`] — never silently
/// discarded.
pub const MAX_TOTAL_ADVANCE_NS: u128 = u64::MAX as u128;

/// Movement intent for one tick — the application maps its input
/// snapshots onto this; the engine never sees keys or devices.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MoveIntent {
    /// +1 forward, −1 backward (W/S axes cancel at the shell).
    pub forward: i8,
    /// +1 right, −1 left (D/A axes cancel at the shell).
    pub strafe: i8,
    /// A fresh jump press this tick (edge-triggered; holding is not a
    /// new press).
    pub jump_pressed: bool,
    pub sprint: bool,
    /// Look delta for this tick in radians: (yaw, pitch).
    pub look: (f32, f32),
}

/// Player mechanics parameters — policy values supplied by the
/// application layer (the engine/game boundary).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerConfig {
    /// Horizontal speed cap when walking (m/s).
    pub walk_speed: f32,
    /// Horizontal speed cap when sprinting (m/s).
    pub sprint_speed: f32,
    /// Downward acceleration (m/s²).
    pub gravity: f32,
    /// Jump impulse: the exact upward velocity a grounded jump sets.
    pub jump_speed: f32,
    /// Maximum downward speed (terminal velocity clamp).
    pub terminal_fall: f32,
    /// Player AABB height (m).
    pub height: f32,
    /// Player AABB half-extent in x and z (m).
    pub radius: f32,
    /// First-person eye height above the feet (m).
    pub eye_height: f32,
    /// Third-person camera distance behind the eye (m).
    pub tp_distance: f32,
    /// Third-person camera lift above the eye (m).
    pub tp_lift: f32,
    /// The TP camera's minimum distance from the eye under
    /// obstruction pull-in (m) — the floor below which the camera
    /// never draws in (C2-P1; a documented residual: at the floor the
    /// camera may still sit inside geometry wedged against the eye).
    pub tp_min_distance: f32,
    /// Pitch clamp (radians, symmetric). Must be positive and
    /// strictly below [`PITCH_LIMIT_VERTICAL`] — the config seam
    /// refuses anything else before any state mutation.
    pub pitch_limit: f32,
    /// The grounded step-up height (m): obstacles at or below this
    /// height are climbed without jumping (C2-P1). Zero (the default)
    /// DISABLES the mechanic, preserving the Cycle-1 clamp behavior
    /// bit-exactly — the frozen player trace's guarantee.
    pub step_height: f32,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        PlayerConfig {
            walk_speed: 4.0,
            sprint_speed: 12.0,
            gravity: 25.0,
            jump_speed: 8.0,
            terminal_fall: 50.0,
            height: 1.7,
            radius: 0.35,
            eye_height: 1.6,
            tp_distance: 4.5,
            tp_lift: 1.2,
            tp_min_distance: 1.2,
            pitch_limit: 1.54,
            step_height: 0.0,
        }
    }
}

/// The player's authoritative kinematic state. Independent of camera
/// placement: camera poses are DERIVED from this (see [`camera_pose`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerState {
    /// Feet-center position.
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub camera_mode: CameraMode,
}

impl PlayerState {
    pub fn spawn(position: [f32; 3]) -> PlayerState {
        PlayerState {
            position,
            velocity: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            camera_mode: CameraMode::FirstPerson,
        }
    }

    /// Toggles the camera mode — single-call semantics (one toggle per
    /// key press edge; the application's job). Player state is
    /// otherwise untouched: switching cameras never teleports or resets
    /// the player (the charter invariant, proven by test).
    pub fn toggle_camera_mode(&mut self) {
        self.camera_mode = match self.camera_mode {
            CameraMode::FirstPerson => CameraMode::ThirdPerson,
            CameraMode::ThirdPerson => CameraMode::FirstPerson,
        };
    }
}

/// Observable per-step outcome — the fail-visible surface for input
/// sanitization (F5): non-finite look deltas are zeroed AND counted;
/// invalid `dt`/config inputs, non-finite states, and worlds whose
/// movement bounds were refused at admission are refused AND
/// flagged. Never silent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StepOutcome {
    pub jumped: bool,
    /// Ground contact regained this step (was airborne).
    pub landed: bool,
    pub hit_x: bool,
    pub hit_z: bool,
    /// Upward motion clamped by a collider underside.
    pub hit_ceiling: bool,
    /// Downward motion clamped by ground or a box top.
    pub hit_ground: bool,
    /// Non-finite look-delta components zeroed this step.
    pub sanitized_look: u32,
    /// The step was refused BEFORE any state mutation: the time step
    /// was non-finite or non-positive, or a config field was
    /// non-finite (the R4 input-validity contract — a valid state can
    /// never be silently turned non-finite by invalid inputs).
    pub refused_invalid_inputs: bool,
    /// The step was refused: the incoming state was non-finite and is
    /// left untouched for the caller to handle.
    pub refused_nonfinite_state: bool,
    /// The step was refused: the world's movement bounds were refused
    /// at admission ([`CollisionWorld::with_bounds`]'s validation —
    /// non-finite or inverted bounds never install), so the step
    /// fails CLOSED before any state mutation rather than letting
    /// the player walk an unconfined world (CORE-07, nov29audit).
    pub bounds_invalid: bool,
}

/// The player's AABB (feet-center position, config extents).
pub fn player_box(position: [f32; 3], config: &PlayerConfig) -> ([f32; 3], [f32; 3]) {
    let r = config.radius;
    (
        [position[0] - r, position[1], position[2] - r],
        [
            position[0] + r,
            position[1] + config.height,
            position[2] + r,
        ],
    )
}

fn state_is_finite(state: &PlayerState) -> bool {
    state
        .position
        .iter()
        .chain(state.velocity.iter())
        .all(|v| v.is_finite())
        && state.yaw.is_finite()
        && state.pitch.is_finite()
}

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

/// The driver's continuation state — the execution-affecting fields
/// the per-tick trace digest does not cover (G, the owner's
/// 2026-12-18 directive, extended by R02's 2026-12-19 handoff: the
/// replay-checkpoint anchor validation compares exactly these
/// against its verified reconstruction). The look state (yaw,
/// pitch) steers every subsequent tick's movement frame; the
/// pending inputs are the next tick's queued look/jump; the pose
/// hold governs the presentation's scripted-pose carry; the trace
/// policy decides whether the next executed tick appends the entry
/// the per-tick digests hash. Bit-comparable end to end (the
/// anchor validation compares f32 bit patterns, never `==` on
/// floats).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DriverContinuation {
    /// The state's yaw (radians) — the movement frame's rotation.
    pub yaw: f32,
    /// The state's pitch (radians), clamped to ±`pitch_limit`.
    pub pitch: f32,
    /// The queued look delta for the next tick (the scripted path
    /// always consumes fully; the live path accumulates here).
    pub pending_look: (f32, f32),
    /// The queued jump edge for the next tick.
    pub pending_jump: bool,
    /// Whether the latest scripted pose is held for presentation.
    pub hold_scripted_pose: bool,
    /// Whether the driver appends a trace entry per executed tick
    /// (the recording policy, R02): a resumed session whose policy
    /// disagrees with the recorder's stops appending, so every
    /// subsequent per-tick digest diverges — an incompatible
    /// recording policy is continuation-affecting state, compared
    /// at the anchor like the rest.
    pub record_trace: bool,
}

/// The look state (yaw, pitch) a scripted drive reaches after
/// `ticks` ticks from the given spawn values under `config` — the
/// EXACT application [`step_player`](crate::player) performs per
/// tick (the sanitized look delta added to yaw; the pitch clamped
/// to ±`pitch_limit`), factored so the replay-checkpoint anchor's
/// verified reconstruction derives the expectation WITHOUT
/// replaying the physics (G: the report's own segment table plus
/// the spawn constants determine these values for every package
/// this build's recorder writes; the honest-anchor equality the
/// seek battery pins is the no-drift proof — this fold and
/// `step_player` cannot disagree without a green seek going red).
pub fn scripted_look_state(
    spawn_yaw: f32,
    spawn_pitch: f32,
    config: &PlayerConfig,
    ticks: u64,
    intent_at: impl Fn(u64) -> MoveIntent,
) -> (f32, f32) {
    let mut yaw = spawn_yaw;
    let mut pitch = spawn_pitch;
    for tick in 0..ticks {
        let intent = intent_at(tick);
        yaw += finite_or_zero(intent.look.0);
        pitch =
            (pitch + finite_or_zero(intent.look.1)).clamp(-config.pitch_limit, config.pitch_limit);
    }
    (yaw, pitch)
}

/// The config side of the R4/R4b input-validity contract: every
/// parameter finite, plus the semantic minimums the kinematic
/// implementation depends on — a POSITIVE `pitch_limit` BELOW the
/// vertical (a negative one inverts the pitch clamp's bounds, which
/// panics; zero locks pitch and is refused by the same positive-only
/// policy; one at or above [`PITCH_LIMIT_VERTICAL`] lets the clamped
/// pitch reach the vertical, where the camera math degenerates) and
/// POSITIVE `height`/`radius` extents (nonpositive values invert or
/// degenerate the player box).
fn config_is_valid(config: &PlayerConfig) -> bool {
    config.walk_speed.is_finite()
        && config.sprint_speed.is_finite()
        && config.gravity.is_finite()
        && config.jump_speed.is_finite()
        && config.terminal_fall.is_finite()
        && config.height.is_finite()
        && config.radius.is_finite()
        && config.eye_height.is_finite()
        && config.tp_distance.is_finite()
        && config.tp_lift.is_finite()
        && config.pitch_limit.is_finite()
        && config.pitch_limit > 0.0
        && config.pitch_limit < PITCH_LIMIT_VERTICAL
        && config.height > 0.0
        && config.radius > 0.0
        && config.tp_min_distance.is_finite()
        && config.tp_min_distance >= 0.0
        && config.step_height.is_finite()
        && config.step_height >= 0.0
}

/// The horizontal sweep's context for one step-up probe: the axis,
/// the intended displacement, the clamped result it produced, and the
/// grounded state snapshot from before the tick's vertical phase.
struct StepProbe {
    axis: usize,
    want: f32,
    clamped: f32,
    was_on_ground: bool,
}

/// The C2-P1 grounded step-up probe for one horizontal axis: when the
/// GROUNDED player's move is clamped and `step_height` > 0, retry the
/// same move one step-height higher — if the raised box is clear at
/// the current position (no low ceiling) and the raised move is
/// unblocked, take it and snap down onto the step (up to
/// step_height + [`SKIN`]). One probe per axis per tick (a multi-step
/// staircase climbs one box per contact — smooth at 60 Hz). Returns
/// `true` when the climb was taken; `false` leaves the clamped
/// behavior EXACTLY as Cycle 1 (and with `step_height` 0.0 the probe
/// never runs — the disabled path is bit-identical).
fn try_step_up(
    state: &mut PlayerState,
    config: &PlayerConfig,
    world: &CollisionWorld,
    probe: StepProbe,
    outcome: &mut StepOutcome,
) -> bool {
    let StepProbe {
        axis,
        want,
        clamped,
        was_on_ground,
    } = probe;
    if !was_on_ground || config.step_height <= 0.0 || want == 0.0 {
        return false;
    }
    let (min, max) = player_box(state.position, config);
    let mut raised_min = min;
    let mut raised_max = max;
    raised_min[1] += config.step_height;
    raised_max[1] += config.step_height;
    if world.box_overlaps(raised_min, raised_max) {
        return false; // a low ceiling over the current position
    }
    let (raised_move, raised_hit) = world.sweep_axis(raised_min, raised_max, axis, want);
    if raised_hit || raised_move.abs() <= clamped.abs() {
        return false; // the obstacle stands taller than the step
    }
    state.position[axis] += raised_move;
    state.position[1] += config.step_height;
    let (min, max) = player_box(state.position, config);
    let (down, down_hit) = world.sweep_axis(min, max, 1, -(config.step_height + SKIN));
    state.position[1] += down;
    if down_hit {
        state.on_ground = true;
        state.velocity[1] = 0.0;
        outcome.hit_ground = true;
    }
    true
}

/// One fixed-dt movement step. Order: refuse invalid inputs (a
/// non-finite or non-positive `dt`, or a config that is non-finite
/// or semantically invalid — nothing mutated, the outcome reports
/// it); refuse a non-finite
/// state; sanitize and apply look; set horizontal velocity from the
/// intent in the yaw frame (diagonal normalized to the speed cap);
/// gravity (terminal-clamped), then a grounded jump's exact impulse;
/// depenetrate; swept per-axis moves Y→X→Z with velocity zeroed on the
/// clamped axis; bounds clamp. `on_ground` is true exactly when the
/// downward move clamped this step — resting contact re-clamps every
/// tick, so the resting state is a stable fixed point.
pub fn step_player(
    state: &mut PlayerState,
    config: &PlayerConfig,
    world: &CollisionWorld,
    intent: &MoveIntent,
    dt: f32,
) -> StepOutcome {
    let mut outcome = StepOutcome::default();

    if !dt.is_finite() || dt <= 0.0 || !config_is_valid(config) {
        outcome.refused_invalid_inputs = true;
        return outcome;
    }

    if !state_is_finite(state) {
        outcome.refused_nonfinite_state = true;
        return outcome;
    }

    // CORE-07: a world whose movement bounds were refused at
    // admission fails CLOSED — no state mutation, the refusal
    // reported (the NaN class previously walked out of the world).
    if world.bounds_refused() {
        outcome.bounds_invalid = true;
        return outcome;
    }

    if !intent.look.0.is_finite() {
        outcome.sanitized_look += 1;
    }
    if !intent.look.1.is_finite() {
        outcome.sanitized_look += 1;
    }
    let look = (finite_or_zero(intent.look.0), finite_or_zero(intent.look.1));
    state.yaw += look.0;
    state.pitch = (state.pitch + look.1).clamp(-config.pitch_limit, config.pitch_limit);

    let forward_input = f32::from(intent.forward);
    let strafe_input = f32::from(intent.strafe);
    let speed = if intent.sprint {
        config.sprint_speed
    } else {
        config.walk_speed
    };
    // The turned-movement frame — the engine's hand-rolled,
    // bit-portable sine/cosine (FA-04: no host libm on this path).
    let (sin_yaw, cos_yaw) = crate::trig::sin_cos(state.yaw);
    let mut dir_x = -sin_yaw * forward_input + cos_yaw * strafe_input;
    let mut dir_z = -cos_yaw * forward_input - sin_yaw * strafe_input;
    let magnitude_sq = dir_x * dir_x + dir_z * dir_z;
    if magnitude_sq > 1.0 {
        let scale = speed / magnitude_sq.sqrt();
        dir_x *= scale;
        dir_z *= scale;
    } else {
        dir_x *= speed;
        dir_z *= speed;
    }
    state.velocity[0] = dir_x;
    state.velocity[2] = dir_z;

    state.velocity[1] = (state.velocity[1] - config.gravity * dt).max(-config.terminal_fall);
    if intent.jump_pressed && state.on_ground {
        state.velocity[1] = config.jump_speed;
        outcome.jumped = true;
    }

    let (min, max) = player_box(state.position, config);
    if let Some(push) = world.depenetration(min, max) {
        for (position, component) in state.position.iter_mut().zip(push) {
            *position += component;
        }
    }

    let was_on_ground = state.on_ground;
    state.on_ground = false;

    let (min, max) = player_box(state.position, config);
    let (dy, hit_y) = world.sweep_axis(min, max, 1, state.velocity[1] * dt);
    state.position[1] += dy;
    if hit_y {
        if state.velocity[1] < 0.0 {
            state.on_ground = true;
            outcome.hit_ground = true;
            if !was_on_ground {
                outcome.landed = true;
            }
        } else {
            outcome.hit_ceiling = true;
        }
        state.velocity[1] = 0.0;
    }

    let (min, max) = player_box(state.position, config);
    let want_x = state.velocity[0] * dt;
    let (dx, hit_x) = world.sweep_axis(min, max, 0, want_x);
    let climbed_x = hit_x
        && try_step_up(
            state,
            config,
            world,
            StepProbe {
                axis: 0,
                want: want_x,
                clamped: dx,
                was_on_ground,
            },
            &mut outcome,
        );
    if !climbed_x {
        state.position[0] += dx;
        if hit_x {
            outcome.hit_x = true;
            state.velocity[0] = 0.0;
        }
    }

    let (min, max) = player_box(state.position, config);
    let want_z = state.velocity[2] * dt;
    let (dz, hit_z) = world.sweep_axis(min, max, 2, want_z);
    let climbed_z = hit_z
        && try_step_up(
            state,
            config,
            world,
            StepProbe {
                axis: 2,
                want: want_z,
                clamped: dz,
                was_on_ground,
            },
            &mut outcome,
        );
    if !climbed_z {
        state.position[2] += dz;
        if hit_z {
            outcome.hit_z = true;
            state.velocity[2] = 0.0;
        }
    }

    let clamped = world.clamp_to_bounds(&mut state.position, config);
    if clamped[0] {
        outcome.hit_x = true;
        state.velocity[0] = 0.0;
    }
    if clamped[1] {
        if state.velocity[1] < 0.0 {
            state.on_ground = true;
            outcome.hit_ground = true;
            if !was_on_ground {
                outcome.landed = true;
            }
        }
        state.velocity[1] = 0.0;
    }
    if clamped[2] {
        outcome.hit_z = true;
        state.velocity[2] = 0.0;
    }

    outcome
}

/// One recorded tick of the deterministic trace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraceEntry {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub on_ground: bool,
    pub camera_mode: CameraMode,
}

/// One `advance` call's outcome (the no-discard accounting view).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveStep {
    pub executed_ticks: u32,
    /// Due ticks retained (not yet executed) — a reported obligation,
    /// never silently discarded; drains when catch-up capacity
    /// allows. u64 (R4b): exact across the whole tick-rate range —
    /// a 2³²-tick obligation at the 1 GHz tick bound accounts
    /// exactly (u32 accounting would wrap it to zero).
    pub outstanding_ticks: u64,
    /// The advance was clamped to the remaining
    /// [`MAX_TOTAL_ADVANCE_NS`] domain — reported, never silent.
    pub domain_clamped: bool,
}

/// Fixed-step movement driver — the SimDriver discipline applied to
/// the player: elapsed monotonic time decides WHEN ticks are due;
/// logical state ever sees only the fixed tick. `advance` is the
/// live-input path. Held movement applies to every tick in the frame.
/// Mouse displacement and jump presses accumulate until the next tick
/// and are consumed once. `run_headless`
/// is the scripted deterministic path: the intent is a function of the
/// logical tick index, so trace history is cadence-independent.
pub struct PlayerDriver {
    state: PlayerState,
    /// E9: the PREVIOUS completed tick's post-step state — the
    /// presentation interpolation's left endpoint. Updated at the
    /// top of every executed tick (so it is the state the CURRENT
    /// pose was stepped FROM); never read by the simulation, the
    /// trace, or any fingerprint — presentation only.
    previous_state: PlayerState,
    /// A scripted step presents its resulting pose immediately. Hold
    /// that pose until a live tick opens a new interpolation window.
    hold_scripted_pose: bool,
    config: PlayerConfig,
    world: CollisionWorld,
    dt: f32,
    period_ns: u128,
    max_catchup_per_frame: u32,
    accumulator_ns: u128,
    pending_look: (f32, f32),
    pending_jump: bool,
    total_advanced_ns: u128,
    headless_ticks: u64,
    executed_ticks: u64,
    /// Steps refused by the input-validity contracts (R4/R4b —
    /// invalid dt/config/state, or a world whose movement bounds
    /// were refused at admission): counted and reported, never
    /// hidden as movement work. The tick itself is still consumed —
    /// the accounting invariant is time-based.
    refused_steps: u64,
    record_trace: bool,
    trace: Vec<TraceEntry>,
}

impl PlayerDriver {
    pub fn new(
        state: PlayerState,
        config: PlayerConfig,
        world: CollisionWorld,
        tick_hz: u32,
    ) -> PlayerDriver {
        Self::with_catchup(state, config, world, tick_hz, 8)
    }

    /// Constructs the driver under the documented tick-rate policy
    /// (R4): the rate is clamped into
    /// [`MIN_TICK_HZ`]..=[`MAX_TICK_HZ`] — the representable
    /// fixed-step range at nanosecond logical resolution. This
    /// guarantees `period_ns` ≥ 1 (never zero — the >1 GHz
    /// division-by-zero hazard is structurally closed) and `dt`
    /// finite, positive, ≥ 1 ns⁻¹. Valid rates (the demo's 60, the
    /// tests' 100) are unaffected.
    pub fn with_catchup(
        state: PlayerState,
        config: PlayerConfig,
        world: CollisionWorld,
        tick_hz: u32,
        max_catchup_per_frame: u32,
    ) -> PlayerDriver {
        let rate = tick_hz.clamp(MIN_TICK_HZ, MAX_TICK_HZ);
        PlayerDriver {
            state,
            // E9: the presentation starts SNAPPED (previous == current)
            // — a fresh construction is a restore, never a glide from
            // some pre-construction pose. A reset that rebuilds the
            // driver (the encounter's full-round reset) inherits this.
            previous_state: state,
            hold_scripted_pose: false,
            config,
            world,
            dt: 1.0 / (rate as f32),
            period_ns: 1_000_000_000u128 / u128::from(rate),
            max_catchup_per_frame: max_catchup_per_frame.max(1),
            accumulator_ns: 0,
            pending_look: (0.0, 0.0),
            pending_jump: false,
            total_advanced_ns: 0,
            headless_ticks: 0,
            executed_ticks: 0,
            refused_steps: 0,
            record_trace: true,
            trace: Vec::new(),
        }
    }

    pub fn state(&self) -> &PlayerState {
        &self.state
    }

    /// E9: the PREVIOUS completed tick's post-step state — the
    /// presentation interpolation's left endpoint. Equal to
    /// [`Self::state`] at construction (a restore starts snapped),
    /// after [`Self::snap_presentation`], and whenever no tick has
    /// executed since. Presentation-only: no simulation surface
    /// reads it.
    pub fn previous_state(&self) -> &PlayerState {
        &self.previous_state
    }

    pub fn state_mut(&mut self) -> &mut PlayerState {
        &mut self.state
    }

    pub fn config(&self) -> &PlayerConfig {
        &self.config
    }

    pub fn world(&self) -> &CollisionWorld {
        &self.world
    }

    /// Refresh the same moving obstacle between scripted ticks.
    pub fn set_moving_box(&mut self, collider: StaticCollider) {
        self.world.set_moving_box(collider);
    }

    pub fn trace(&self) -> &[TraceEntry] {
        &self.trace
    }

    /// The driver's continuation state (the fields the per-tick
    /// digests do not cover — see [`DriverContinuation`]); the
    /// replay-checkpoint anchor validation's comparison input.
    pub fn continuation(&self) -> DriverContinuation {
        DriverContinuation {
            yaw: self.state.yaw,
            pitch: self.state.pitch,
            pending_look: self.pending_look,
            pending_jump: self.pending_jump,
            hold_scripted_pose: self.hold_scripted_pose,
            record_trace: self.record_trace,
        }
    }

    pub fn set_trace_recording(&mut self, on: bool) {
        self.record_trace = on;
    }

    /// The current trace-recording policy (E7's session-policy read):
    /// a caller that rebuilds a driver — a gameplay reset, a round
    /// restart — can INHERIT the previous policy instead of silently
    /// re-enabling per-tick recording (the interactive loops disable
    /// it at startup; the scripted replay path never does).
    pub fn trace_recording(&self) -> bool {
        self.record_trace
    }

    /// Swaps the collision world (C2-P1): an explicit GAME-LAYER act —
    /// the demo owns world content, and opening a gate or spawning
    /// geometry replaces the whole static box set at a logical moment.
    /// Player state, config, the input contracts, and the tick
    /// accounting are untouched: the swap never teleports or resets
    /// the player (regression-pinned in the playable-world battery).
    pub fn set_world(&mut self, world: CollisionWorld) {
        self.world = world;
    }

    /// Discards unconsumed mouse and jump input when the window loses focus.
    pub fn clear_pending_input(&mut self) {
        self.pending_look = (0.0, 0.0);
        self.pending_jump = false;
    }

    /// Advances by elapsed monotonic time (frame-sampled live
    /// intent). R4b: the due-tick arithmetic is u128-wide with u64
    /// public accounting — exact across the whole tick-rate range
    /// (the 2³²-tick counterexample at the 1 GHz bound included;
    /// u32 narrowing would wrap it to zero) — and an advance
    /// beyond the remaining [`MAX_TOTAL_ADVANCE_NS`] domain is
    /// clamped to the boundary and REPORTED via `domain_clamped`.
    pub fn advance(&mut self, elapsed: Duration, intent: MoveIntent) -> DriveStep {
        self.advance_observed(elapsed, intent, |_state, _index| {})
    }

    /// Advances by elapsed monotonic time — IDENTICAL accounting to
    /// [`Self::advance`] (the accumulator's bounded catch-up, the
    /// domain clamp, the no-discard drain, the per-step input
    /// validity inside `Self::tick`) — with `after_step` invoked
    /// after EACH executed movement step, receiving the POST-STEP
    /// player state and the 1-based step count within this call.
    /// The fixed-step composition seam (the C3-R1 corrective):
    /// gameplay logic that must observe each logical tick's own
    /// resulting state interleaves HERE, between the driver's
    /// steps — never against the frame's final state. The observer
    /// receives a read-only state snapshot and cannot reach the
    /// driver, so the movement accounting is structurally
    /// untouched (a no-op observer makes this exactly `advance`).
    pub fn advance_observed(
        &mut self,
        elapsed: Duration,
        intent: MoveIntent,
        mut after_step: impl FnMut(&PlayerState, u64),
    ) -> DriveStep {
        self.advance_observed_with_world(elapsed, intent, |state, _world, index| {
            after_step(state, index);
            None
        })
    }

    /// Advances by elapsed monotonic time — IDENTICAL accounting to
    /// [`Self::advance`] and [`Self::advance_observed`] (ONE shared
    /// implementation: the accumulator's bounded catch-up, the
    /// domain clamp, the no-discard drain, the per-step input
    /// validity inside `Self::tick`), with `after_step` invoked
    /// after EACH executed movement step, receiving the POST-STEP
    /// player state, the collision world that governed that step,
    /// and the 1-based step count within this call, and returning an
    /// optional REPLACEMENT collision world: `Some(world)` is
    /// installed before the NEXT movement step of this same call
    /// (and persists after it) — the game layer's world swap
    /// interleaved at the logical tick boundary. This is the
    /// SIM-07 world-change form of the C3-R1 seam: a gate toggle (or
    /// any geometry change a tick's gameplay transition makes) must
    /// govern the steps that FOLLOW it inside the same catch-up
    /// batch, never only the frames after the batch — a frame hitch
    /// that grants several ticks must not run them all against the
    /// stale world. The observer still cannot reach the driver (the
    /// state and the world arrive as snapshots), so the movement
    /// accounting is structurally untouched; an observer returning
    /// `None` makes this exactly [`Self::advance_observed`]. This is
    /// the UNCAPPED form of
    /// [`Self::advance_observed_with_world_within`] (the maximal
    /// per-call budget).
    /// Non-finite look deltas are zeroed at accumulation (CORE-04,
    /// nov29audit — the two consumers' own `finite_or_zero`
    /// discipline, extended to the buffer itself): the pending
    /// buffer can no longer be poisoned by one NaN look zeroing
    /// every subsequently buffered look until a tick consumes it.
    pub fn advance_observed_with_world(
        &mut self,
        elapsed: Duration,
        intent: MoveIntent,
        after_step: impl FnMut(&PlayerState, &CollisionWorld, u64) -> Option<CollisionWorld>,
    ) -> DriveStep {
        self.advance_observed_with_world_within(elapsed, intent, u64::MAX, after_step)
    }

    /// Advances by elapsed monotonic time — IDENTICAL accounting to
    /// [`Self::advance_observed_with_world`] (one shared
    /// implementation), with the frame's catch-up batch additionally
    /// capped at `max_ticks`: the caller's own advancement budget, a
    /// paired simulation whose steps this frame must not outrun (the
    /// D3 round-2 play composition: a session at a paired tick
    /// horizon may not run player ticks the pairing cannot advance).
    /// The cap COMPOSES with the configured per-frame catch-up bound
    /// — the batch executes at most
    /// `min(max_ticks, max_catchup_per_frame)` ticks — and the
    /// no-discard law holds exactly: due ticks the cap leaves
    /// unexecuted stay outstanding (reported via
    /// [`DriveStep::outstanding_ticks`]), never dropped. `max_ticks`
    /// of zero executes nothing (the elapsed time still accrues to
    /// the accumulator, exactly as a zero-due frame).
    pub fn advance_observed_with_world_within(
        &mut self,
        elapsed: Duration,
        intent: MoveIntent,
        max_ticks: u64,
        mut after_step: impl FnMut(&PlayerState, &CollisionWorld, u64) -> Option<CollisionWorld>,
    ) -> DriveStep {
        self.advance_updating_world(elapsed, intent, max_ticks, |state, world, index| {
            if let Some(replacement) = after_step(state, world, index) {
                *world = replacement;
            }
        })
    }

    /// Mutable counterpart for interleaved physics. Changes take effect
    /// before the next tick, including within the same catch-up batch.
    pub fn advance_updating_world(
        &mut self,
        elapsed: Duration,
        intent: MoveIntent,
        max_ticks: u64,
        mut after_step: impl FnMut(&PlayerState, &mut CollisionWorld, u64),
    ) -> DriveStep {
        let requested = elapsed.as_nanos();
        let remaining = MAX_TOTAL_ADVANCE_NS - self.total_advanced_ns;
        let granted = requested.min(remaining);
        let domain_clamped = granted < requested;
        self.total_advanced_ns += granted;
        self.accumulator_ns += granted;
        let due = self.accumulator_ns / self.period_ns;
        // The batch bound: the configured catch-up cap, composed
        // with the caller's per-call advancement budget.
        let executed = due
            .min(u128::from(self.max_catchup_per_frame))
            .min(u128::from(max_ticks));
        // CORE-04 (nov29audit): sanitize at accumulation, exactly as
        // the two consumers already do (`finite_or_zero` in
        // `step_player` and `presentation_state`) — the buffer
        // itself stays finite. A raw NaN delta otherwise poisons the
        // buffer (NaN + anything = NaN) and zeroes every
        // subsequently buffered look until a tick consumes it.
        self.pending_look.0 += finite_or_zero(intent.look.0);
        self.pending_look.1 += finite_or_zero(intent.look.1);
        self.pending_jump |= intent.jump_pressed;
        for index in 0..executed {
            let tick_intent = MoveIntent {
                look: std::mem::take(&mut self.pending_look),
                jump_pressed: std::mem::take(&mut self.pending_jump),
                ..intent
            };
            self.tick(tick_intent);
            after_step(&self.state, &mut self.world, index as u64 + 1);
        }
        self.accumulator_ns -= executed * self.period_ns;
        if executed > 0 {
            self.hold_scripted_pose = false;
        }
        DriveStep {
            executed_ticks: executed as u32,
            outstanding_ticks: (self.accumulator_ns / self.period_ns) as u64,
            domain_clamped,
        }
    }

    /// Runs exactly `ticks` fixed ticks with scripted intents — the
    /// headless deterministic path (`intent_at` receives the global
    /// headless tick index). A nonempty run presents the latest
    /// scripted pose until live advancement executes another tick.
    pub fn run_headless(&mut self, ticks: u64, intent_at: impl Fn(u64) -> MoveIntent) {
        for _ in 0..ticks {
            let intent = intent_at(self.headless_ticks);
            self.headless_ticks += 1;
            self.tick(intent);
        }
        self.hold_scripted_pose |= ticks > 0;
    }

    fn tick(&mut self, intent: MoveIntent) {
        // E9: the presentation's left endpoint is the pose this tick
        // steps FROM — snapshotted before the mutation, so both
        // render transforms always belong to completed ticks.
        self.previous_state = self.state;
        let outcome = step_player(&mut self.state, &self.config, &self.world, &intent, self.dt);
        self.executed_ticks += 1;
        if outcome.refused_invalid_inputs
            || outcome.refused_nonfinite_state
            || outcome.bounds_invalid
        {
            self.refused_steps += 1;
        }
        if self.record_trace {
            self.trace.push(TraceEntry {
                position: self.state.position,
                velocity: self.state.velocity,
                on_ground: self.state.on_ground,
                camera_mode: self.state.camera_mode,
            });
        }
    }

    /// Ticks due from every source: elapsed-time advancement (executed
    /// or outstanding) plus headless execution. Saturating only beyond
    /// the documented [`MAX_TOTAL_ADVANCE_NS`] domain (u64::MAX ticks
    /// — never wraps).
    pub fn ticks_due_total(&self) -> u64 {
        ((self.total_advanced_ns / self.period_ns) as u64).saturating_add(self.headless_ticks)
    }

    pub fn executed_ticks_total(&self) -> u64 {
        self.executed_ticks
    }

    /// Due-but-unexecuted ticks right now — u64 (R4b): exact across
    /// the whole tick-rate range, never a wrapped u32.
    pub fn outstanding_ticks(&self) -> u64 {
        (self.accumulator_ns / self.period_ns) as u64
    }

    /// Steps refused by the input-validity contracts (R4b): explicit,
    /// bounded, never hidden as movement work.
    pub fn refused_steps(&self) -> u64 {
        self.refused_steps
    }

    /// E9: the fixed-step accumulator's FRACTIONAL REMAINDER as an
    /// interpolation fraction in [0, 1) — how far into the NEXT due
    /// tick the presented instant sits. Raw and honest: computed
    /// from the same `accumulator_ns`/`period_ns` the tick accounting
    /// uses, and reported even while ticks are outstanding (callers
    /// own that policy via [`Self::render_alpha`]). Zero exactly on
    /// completed-tick boundaries (including a fresh driver).
    pub fn interpolation_fraction(&self) -> f32 {
        (self.accumulator_ns % self.period_ns) as f32 / self.period_ns as f32
    }

    /// The fractional remainder for live interpolation, including
    /// zero at the start of each new tick window. Outstanding ticks
    /// and explicit scripted steps present the current pose. Leaving
    /// either hold requires a live tick, so interpolation resumes
    /// with a new pair of poses.
    pub fn render_alpha(&self) -> f32 {
        if self.outstanding_ticks() > 0 || self.hold_scripted_pose {
            1.0
        } else {
            self.interpolation_fraction()
        }
    }

    /// E9: the PRESENTED player state — the per-frame presentation
    /// read (the audit's "camera follow / remote actor" surface). A
    /// pure read: [`interpolate_player_state`] over (previous,
    /// current, [`Self::render_alpha`]), never an input to
    /// [`step_player`], never recorded, never fingerprinted.
    ///
    /// DECISION-E9-look (the local first-person latency choice,
    /// OWNER-RATIFICATION REQUESTED — see
    /// `DECISIONS.md#e9-presentation-interpolation`): in FIRST PERSON
    /// the presented orientation is the FRESHEST authoritative
    /// orientation plus the unconsumed [`Self::advance`]-buffered
    /// pending look, pitch-clamped exactly as the tick clamps it —
    /// the view responds the same frame the mouse moves (zero
    /// presentation-added latency on the perceptually dominant
    /// channel), and when the tick consumes the pending look the
    /// presented orientation carries across the boundary bit-exactly
    /// (no double-apply, no snap). In THIRD PERSON the follow camera
    /// takes the plain interpolation (smooth follow, at most one
    /// tick of presentation lag — the accepted camera-follow trade;
    /// pending look is NOT applied ahead of the tick there).
    /// An invalid config leaves the first-person orientation at the
    /// authoritative pose, matching the simulation's refusal to apply
    /// input. Non-finite pending-look components are zeroed for the
    /// presentation read only — defense in depth since CORE-04: the
    /// accumulation itself already sanitizes (`finite_or_zero`), so
    /// the buffer is always finite and this arm cannot fire; the
    /// tick's own sanitation (F5) and its counters are untouched, and
    /// a focus-loss [`Self::clear_pending_input`] discards the
    /// presentation lead alongside the sim's own discard (no
    /// presented frame shows it: focus-lost frames do not present).
    pub fn presentation_state(&self) -> PlayerState {
        let mut presented =
            interpolate_player_state(&self.previous_state, &self.state, self.render_alpha());
        if presented.camera_mode == CameraMode::FirstPerson {
            presented.yaw = self.state.yaw;
            presented.pitch = self.state.pitch;
            if config_is_valid(&self.config) {
                presented.yaw += finite_or_zero(self.pending_look.0);
                presented.pitch = (presented.pitch + finite_or_zero(self.pending_look.1))
                    .clamp(-self.config.pitch_limit, self.config.pitch_limit);
            }
        }
        presented
    }

    /// E9: pins the presentation's PREVIOUS pose to the current
    /// state — the snap rule for discontinuities the driver cannot
    /// see: a teleport or gameplay reset written through
    /// [`Self::state_mut`], a save-restore, anything that moves the
    /// player without a tick. Call it AT the discontinuity; the next
    /// presented frame shows the new pose verbatim instead of
    /// gliding across it. Camera-mode changes need no call —
    /// [`interpolate_player_state`] snaps the read on a mode
    /// mismatch — and a driver REBUILD (a full reset that constructs
    /// a fresh driver) starts snapped by construction.
    pub fn snap_presentation(&mut self) {
        self.previous_state = self.state;
    }

    /// FNV-1a over the recorded trace (bit patterns, domain
    /// `engine-core/player-trace/1`). Empty when trace recording is
    /// off.
    pub fn trace_fingerprint_hex(&self) -> String {
        let mut fp = Fingerprinter::new();
        fp.write_str("engine-core/player-trace/1");
        fp.write_usize(self.trace.len());
        for entry in &self.trace {
            for value in entry.position {
                fp.write_u32(value.to_bits());
            }
            for value in entry.velocity {
                fp.write_u32(value.to_bits());
            }
            fp.write_u8(u8::from(entry.on_ground));
            fp.write_u8(match entry.camera_mode {
                CameraMode::FirstPerson => 1,
                CameraMode::ThirdPerson => 2,
            });
        }
        fp.finish_hex()
    }

    // ------------------------------------------------------------------
    // The replay checkpoint (REPLAY-2: the seek surface's player half)
    // ------------------------------------------------------------------

    /// Captures the driver's FULL deterministic state in the house
    /// wire form — fixed-order, byte-packed bit patterns, the same
    /// discipline the trace fingerprint and the dynamics save use.
    /// The wire carries: the authoritative player state, the
    /// presentation pair's previous state and the scripted-pose
    /// hold, the pending live input, the tick counters, the trace
    /// recording policy, and the WHOLE trace history (the per-tick
    /// digests hash the trace from tick 1, so a resumed session
    /// reproduces them only from the full prefix — the reason the
    /// checkpoint is linear in executed ticks, bounded by the
    /// retention policy the recording side enforces).
    ///
    /// Deliberately NOT carried: the collision `world` (the restore
    /// re-derives it from the restored dynamics body — the same
    /// re-derivation the session's own restore performs), the
    /// cadence constants `dt`/`period_ns` (reconstructed from the
    /// `tick_hz` the restore is given, exactly as construction
    /// does), and the live-clock accumulator state (the checkpoint
    /// is a scripted-replay artifact: `run_headless` advances no
    /// clock, so the accumulator is structurally zero on this
    /// surface and carries no fingerprint input).
    pub fn write_replay_checkpoint(&self, encoder: &mut Encoder) {
        encoder.write_str(PLAYER_CHECKPOINT_DOMAIN);
        encoder.write_u32(PLAYER_CHECKPOINT_VERSION);
        write_player_state(encoder, &self.state);
        write_player_state(encoder, &self.previous_state);
        encoder.write_u8(u8::from(self.hold_scripted_pose));
        encoder.write_u32(self.pending_look.0.to_bits());
        encoder.write_u32(self.pending_look.1.to_bits());
        encoder.write_u8(u8::from(self.pending_jump));
        encoder.write_u64(self.headless_ticks);
        encoder.write_u64(self.executed_ticks);
        encoder.write_u64(self.refused_steps);
        encoder.write_u8(u8::from(self.record_trace));
        encoder.write_count(self.trace.len());
        for entry in &self.trace {
            for value in entry.position {
                encoder.write_u32(value.to_bits());
            }
            for value in entry.velocity {
                encoder.write_u32(value.to_bits());
            }
            encoder.write_u8(u8::from(entry.on_ground));
            encoder.write_u8(camera_mode_wire(entry.camera_mode));
        }
    }

    /// Restores a driver from the checkpoint wire — the exact
    /// inverse of [`Self::write_replay_checkpoint`], fail-closed on
    /// every field (domain, version, booleans, enum discriminants,
    /// and a trace count bounded by the bytes that remain before
    /// any allocation may trust it). `config`, `tick_hz`, and
    /// `max_catchup_per_frame` reconstruct the driver's constants
    /// exactly as [`Self::with_catchup`] does — the checkpoint wire
    /// deliberately carries no copy of them (the caller has already
    /// validated the checkpoint's recorded cadence against its own
    /// session shape); `world` is the collision world the restored
    /// driver runs against (the caller re-derives it from the
    /// restored dynamics body).
    pub fn restore_replay_checkpoint(
        decoder: &mut Decoder,
        config: PlayerConfig,
        tick_hz: u32,
        max_catchup_per_frame: u32,
        world: CollisionWorld,
    ) -> Result<PlayerDriver, SaveError> {
        decoder.read_domain(PLAYER_CHECKPOINT_DOMAIN)?;
        let version = decoder.read_u32()?;
        if version != PLAYER_CHECKPOINT_VERSION {
            return Err(SaveError::Version {
                observed: version,
                supported: PLAYER_CHECKPOINT_VERSION,
            });
        }
        let state = read_player_state(decoder)?;
        let previous_state = read_player_state(decoder)?;
        let hold_scripted_pose = read_flag(decoder, "player-checkpoint hold")? == 1;
        let pending_look = (
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        );
        let pending_jump = read_flag(decoder, "player-checkpoint pending-jump")? == 1;
        let headless_ticks = decoder.read_u64()?;
        let executed_ticks = decoder.read_u64()?;
        let refused_steps = decoder.read_u64()?;
        let record_trace = read_flag(decoder, "player-checkpoint trace-policy")? == 1;
        // The trace count is bounded by the bytes that remain
        // BEFORE the allocation: each entry is a fixed 26-byte
        // record, so a corrupted count cannot reserve memory it
        // cannot read (the wire module's own law).
        let max_entries = decoder.remaining() as u64 / TRACE_ENTRY_WIRE_BYTES;
        let trace_len = decoder.read_count(max_entries, "player-checkpoint", "trace-entries")?;
        let mut trace = Vec::with_capacity(trace_len as usize);
        for _ in 0..trace_len {
            let mut position = [0f32; 3];
            for value in &mut position {
                *value = f32::from_bits(decoder.read_u32()?);
            }
            let mut velocity = [0f32; 3];
            for value in &mut velocity {
                *value = f32::from_bits(decoder.read_u32()?);
            }
            let on_ground = read_flag(decoder, "player-checkpoint trace-on-ground")? == 1;
            let camera_mode = read_camera_mode(decoder, "player-checkpoint trace-camera")?;
            trace.push(TraceEntry {
                position,
                velocity,
                on_ground,
                camera_mode,
            });
        }
        let rate = tick_hz.clamp(MIN_TICK_HZ, MAX_TICK_HZ);
        // The driver's own accounting invariants, fail-closed at the
        // restore: every trace entry was pushed by an executed tick,
        // every refusal was counted on an executed tick, and the
        // headless index never exceeds the executed count — a
        // doctored counter cannot enter a session (its next
        // increment, its intent indexing, and the caller's boundary
        // arithmetic all stand on these).
        if trace.len() as u64 > executed_ticks
            || refused_steps > executed_ticks
            || headless_ticks > executed_ticks
        {
            return Err(SaveError::Integrity(
                "the checkpoint's tick accounting is inconsistent",
            ));
        }
        // The state IS the last trace entry (the post-tick state the
        // tick itself pushed while recording) — a capture whose
        // state disagrees with its own history is not a faithful
        // session (the doctored-STATE class: internally
        // inconsistent, refused at the restore rather than replayed).
        if let Some(entry) = trace.last()
            && (entry.position != state.position
                || entry.velocity != state.velocity
                || entry.on_ground != state.on_ground
                || entry.camera_mode != state.camera_mode)
        {
            return Err(SaveError::Integrity(
                "the driver's state is not its last trace entry",
            ));
        }
        Ok(PlayerDriver {
            state,
            previous_state,
            hold_scripted_pose,
            config,
            world,
            dt: 1.0 / (rate as f32),
            period_ns: 1_000_000_000u128 / u128::from(rate),
            max_catchup_per_frame: max_catchup_per_frame.max(1),
            accumulator_ns: 0,
            pending_look,
            pending_jump,
            total_advanced_ns: 0,
            headless_ticks,
            executed_ticks,
            refused_steps,
            record_trace,
            trace,
        })
    }
}

/// The player driver's replay-checkpoint domain tag — new and
/// separate; it reinterprets no historical fingerprint or save
/// domain (the physics-behavior precedent's law).
pub const PLAYER_CHECKPOINT_DOMAIN: &str = "engine-core/player-checkpoint/1";

/// The player checkpoint wire's version.
pub const PLAYER_CHECKPOINT_VERSION: u32 = 1;

/// One trace entry's fixed wire size: three position words, three
/// velocity words, the on-ground flag, and the camera-mode
/// discriminant.
const TRACE_ENTRY_WIRE_BYTES: u64 = 26;

/// The camera-mode discriminant (the wire's own spelling; the
/// fingerprint uses the same mapping).
const fn camera_mode_wire(mode: CameraMode) -> u8 {
    match mode {
        CameraMode::FirstPerson => 1,
        CameraMode::ThirdPerson => 2,
    }
}

/// Reads a camera-mode discriminant, refusing any other value (the
/// house fail-closed enum rule — never a guess across values).
fn read_camera_mode(decoder: &mut Decoder, section: &'static str) -> Result<CameraMode, SaveError> {
    match decoder.read_u8()? {
        1 => Ok(CameraMode::FirstPerson),
        2 => Ok(CameraMode::ThirdPerson),
        discriminant => Err(SaveError::Enum {
            section,
            discriminant: u64::from(discriminant),
        }),
    }
}

/// Reads a boolean flag: exactly 0 or 1 (the house 0/1 fail-closed
/// flag rule; anything else is corruption, not a value).
fn read_flag(decoder: &mut Decoder, section: &'static str) -> Result<u8, SaveError> {
    let value = decoder.read_u8()?;
    match value {
        0 | 1 => Ok(value),
        discriminant => Err(SaveError::Enum {
            section,
            discriminant: u64::from(discriminant),
        }),
    }
}

/// Writes one player state in the checkpoint wire form: three
/// position words, three velocity words, yaw, pitch (all f32 bit
/// patterns — bits in, bits out), the on-ground flag, and the
/// camera-mode discriminant.
fn write_player_state(encoder: &mut Encoder, state: &PlayerState) {
    for value in state.position {
        encoder.write_u32(value.to_bits());
    }
    for value in state.velocity {
        encoder.write_u32(value.to_bits());
    }
    encoder.write_u32(state.yaw.to_bits());
    encoder.write_u32(state.pitch.to_bits());
    encoder.write_u8(u8::from(state.on_ground));
    encoder.write_u8(camera_mode_wire(state.camera_mode));
}

/// Reads one player state (the exact inverse of
/// [`write_player_state`]; the flags and the discriminant refuse
/// noncanonical values).
fn read_player_state(decoder: &mut Decoder) -> Result<PlayerState, SaveError> {
    let mut position = [0f32; 3];
    for value in &mut position {
        *value = f32::from_bits(decoder.read_u32()?);
    }
    let mut velocity = [0f32; 3];
    for value in &mut velocity {
        *value = f32::from_bits(decoder.read_u32()?);
    }
    let yaw = f32::from_bits(decoder.read_u32()?);
    let pitch = f32::from_bits(decoder.read_u32()?);
    let on_ground = read_flag(decoder, "player-checkpoint on-ground")? == 1;
    let camera_mode = read_camera_mode(decoder, "player-checkpoint camera")?;
    Ok(PlayerState {
        position,
        velocity,
        yaw,
        pitch,
        on_ground,
        camera_mode,
    })
}

#[cfg(test)]
mod tests;
