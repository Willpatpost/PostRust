//! The M4 play mode core — the PLAYER scenario (the owner's ratified
//! M4M5 chain directive §1a: "M4's play scenario — the reference
//! room's player spawn; the encounter world stays a demo
//! composition, never the editor's play mode"). One runtime instance
//! of the authored room, derived at play-start, with pause,
//! single-tick step, stop, the tick/player-state readout, and the
//! scripted input surface the replay fixture (the m4c lane) drives.
//!
//! ## R4-1c — the dynamic crate (the dynamics ladder's first
//! consumer)
//!
//! The authored crate is now ONE dynamic rigid prism
//! ([`engine_core::dynamics`]), stepped at the player driver's
//! AUTHORITATIVE tick. The per-tick composition (fixed, identical on
//! the live and scripted paths): the player steps against a world
//! that mirrors the crate's CURRENT box as a collider (the C3-R1
//! geometry-change law — the mirror governs the tick that FOLLOWS
//! the crate's move, inside the same catch-up batch), then the
//! dynamics steps the crate against the static room with the player
//! as a kinematic pusher (the post-step player box and velocity —
//! the controller owns the player's position, so the solver never
//! moves it). Obstruction, engagement, the push, and release all
//! ride the existing surfaces: the player's own swept resolution
//! stops it at the crate's mirrored face, the pusher contact's
//! impulse imparts the walking speed, and on release the ground
//! friction decelerates the crate until its island sleeps. The
//! player never rides dynamics (the standing player is a wall to a
//! sliding crate, and a crate slid out from under the player's feet
//! lets the player's own standing-on-tops model take over) — the
//! kinematic-authority model, documented in the dynamics module.
//!
//! ## The isolation contract (the roadmap's own words)
//!
//! "Start a runtime instance from the authored scene … runtime
//! changes ISOLATED from authored data (authored data immutable
//! during play; the runtime instance derives at play-start)." The
//! contract is STRUCTURAL here: [`PlaySession::start`] takes the
//! authored crate's translation BY VALUE and derives its own
//! [`CollisionWorld`] and [`DynamicsWorld`] from the reference
//! room's layout tables. Checked project play freezes static boxes and
//! assigned art proxies at their composed positions. An assigned Pusher
//! supplies the spawn and owns the decoded clip. The session holds no reference to the
//! project, the edit machine, or any authored state, so no runtime
//! change can reach the authored data (the hub battery proves it:
//! the store's authored-scene revision bytes and the edit machine's
//! whole state return identically after a play session — including
//! a session that pushed the crate across the room). Stopping is
//! dropping the session — the authored room returns with its
//! original state because it never left; restarting from the same
//! authored translation re-derives the identical course (the
//! deterministic re-derivation the physics replay battery pins).
//!
//! ## The restore boundary (D3)
//!
//! A play session is exactly ONE authored crate. A dynamics snapshot
//! is valid data even when it holds zero, several, or a differently
//! shaped body, so restore validates the one-crate invariant BEFORE
//! installing anything: malformed wire bytes, an empty world, a
//! multi-body world, a single body with the wrong authored
//! geometry/material, and a world-level counter already at u64::MAX
//! (a state that cannot take even one more step) are all typed
//! refusals, and every refusal leaves the prior session untouched
//! (never the old zero-body panic, never a partial install). The
//! legitimate mid-course state — center, velocity, sleep, identity,
//! and the tick/refused-step counters below u64::MAX — restores
//! unchanged.
//!
//! ## The tick horizon (D3 round 2, owner-ratified 2026-12-15)
//!
//! The paired dynamics world's step path refuses advancement AT
//! exhaustion — `tick == u64::MAX` is a typed
//! [`engine_core::StepRefusal::TickExhausted`] before any simulation
//! mutation, never saturation, never wrap, never a deferred panic —
//! and the refused-step accounting itself is guarded the same way
//! ([`engine_core::StepRefusal::RefusedStepsExhausted`]). The play
//! composition honors the pairing on every path: each frame's
//! catch-up batch is capped at the world's remaining advancement
//! budget, so the player NEVER advances past a refused dynamics tick
//! (running frames, multi-tick catch-up, the paused single-step
//! gesture, and scripted execution alike), and the frame that
//! reaches the horizon reports the terminal
//! [`FrameOutcome::Exhausted`] — every further frame refuses
//! identically and mutates nothing.
//!
//! ## The presentation contract (E9, ratified)
//!
//! The camera and the third-person body proxy derive from the
//! driver's INTERPOLATED presentation read
//! ([`PlayerDriver::presentation_state`], DECISION-E9) — never the
//! raw tick pose — so the play mode's movement feel is smooth at any
//! display rate over the 60 Hz movement tick. The read is pure: the
//! authoritative simulation, its traces, and the fingerprints stay
//! functions of the fixed tick alone (the cross-cadence equality the
//! engine-core battery pins).
//!
//! ## Pause, step, and the clock
//!
//! Pause is a DELIBERATE freeze of the movement clock, not the
//! minimized-window accrual: paused frames advance nothing and
//! DISCARD their input (a look held through the pause never bursts
//! on resume — the freeze edge clears the pending buffer, the same
//! anti-stuck discipline focus loss takes). The single-tick step is
//! the paused debugging gesture: exactly one fixed tick with the
//! frame's live intent, through the driver's scripted path (whose
//! E9 present-and-hold rule shows the stepped pose immediately).
//! While running, a step request is a silent no-op — the live clock
//! owns advancement, never racing the accumulator.
//!
//! ## The scripted input surface (the m4c replay fixture's drive)
//!
//! [`PlaySession::run_scripted`] mirrors the engine's own
//! scripted-input precedent (`PlayerDriver::run_headless`, the
//! scripted-presence/scripted-scenario shape): the intent is a
//! function of the logical tick index, cadence-independent and
//! clock-free. A replay fixture drives the same input sequence
//! twice and compares the player trace fingerprints
//! ([`PlaySession::fingerprint_hex`]) — identical inputs produce
//! identical execution. The scripted path bypasses the phase (the
//! fixture owns its cadence); the hub's live loop never calls it.
//!
//! This module is PURE CPU (engine-core surfaces only, no renderer
//! or shell imports) and always-compiled — the E10 headless
//! composition keeps the play core; the window/renderer route (the
//! hub's wiring) stays behind the `presentation` feature.

use std::fmt;
use std::time::Duration;

use engine_core::{
    BodySpec, CameraMode, CollisionWorld, DynamicBody, DynamicsConfig, DynamicsWorld,
    KinematicPusher, MoveIntent, PlayerDriver, PlayerState, StaticCollider, camera_pose_obstructed,
    player_box,
};

use crate::movement::{MOVEMENT_HZ, player_config};

/// The room's three solid walls as colliders, from
/// `assets/reference-room/layout.json`'s `static_boxes` (layout
/// order: left, right, back — the +Z side is the room's open side).
/// The floor is NOT a collider: its top face at y = 0 IS the
/// world's ground plane (the ground roles' own `receiver_plane_y`),
/// which [`CollisionWorld::new`] authors. Each box is pinned against
/// the layout oracle by the drift-gate test below.
const WALL_COLLIDERS: [StaticCollider; 3] = [
    // Left wall: the −X side.
    StaticCollider {
        min: [-4.2, 0.0, -4.0],
        max: [-4.0, 3.0, 4.0],
    },
    // Right wall: the +X side.
    StaticCollider {
        min: [4.0, 0.0, -4.0],
        max: [4.2, 3.0, 4.0],
    },
    // Back wall: the −Z side.
    StaticCollider {
        min: [-4.2, 0.0, -4.2],
        max: [4.2, 3.0, -4.0],
    },
];

/// The crate's local bounds (bottom-centre pivot) from the layout's
/// `crate` entry — the box the play world collides and the editor
/// viewport renders (the same authored values; each side carries its
/// own drift gate to the layout oracle).
const CRATE_LOCAL_MIN: [f32; 3] = [-0.5, 0.0, -0.5];
const CRATE_LOCAL_MAX: [f32; 3] = [0.5, 1.0, 0.5];
/// The authored crate's half extents — the exact authored dimensions
/// every restorable body must keep (the center/velocity/sleep state
/// is the legitimate mid-course state the wire carries).
const CRATE_HALF_EXTENTS: [f32; 3] = [
    (CRATE_LOCAL_MAX[0] - CRATE_LOCAL_MIN[0]) * 0.5,
    (CRATE_LOCAL_MAX[1] - CRATE_LOCAL_MIN[1]) * 0.5,
    (CRATE_LOCAL_MAX[2] - CRATE_LOCAL_MIN[2]) * 0.5,
];

/// The play world's movement bounds: the room's INTERIOR (the walls'
/// inner faces on X and −Z; the floor's front edge on +Z — the open
/// side's edge, the authored room's extent; nothing beyond the room
/// is authored content). The player box stays inside, clamped at the
/// faces.
const ROOM_BOUNDS_MIN: [f32; 3] = [-4.0, 0.0, -4.0];
const ROOM_BOUNDS_MAX: [f32; 3] = [4.0, 3.0, 4.0];

/// The reference room's PLAYER SPAWN (the layout's `player_spawn`
/// entry — the owner-ratified §1a scenario's own content): feet on
/// the walking surface at the room's front half, facing −Z into the
/// room (the layout's zero yaw/pitch — [`PlayerState::spawn`]'s own
/// orientation).
pub(super) const PLAYER_SPAWN_FEET: [f32; 3] = [0.0, 0.0, 2.5];

/// A room goal resolved onto the quarter-metre lattice before a
/// command opens any project. Never round a requested destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomGoal([u16; 2]);

impl RoomGoal {
    pub fn at(x: f32, z: f32) -> Result<Self, &'static str> {
        let mut cell = [0; 2];
        for (index, value) in [x, z].into_iter().enumerate() {
            if !(-4.0..=4.0).contains(&value) || (value * 4.0).fract() != 0.0 {
                return Err("expected quarter-metre room coordinates in [-4,4]");
            }
            cell[index] = ((value + 4.0) * 4.0) as u16;
        }
        Ok(Self(cell))
    }
}

/// The crate's authored dynamics material: 30 kg, dead (restitution
/// 0 — the resting-contact material), Coulomb friction μ = 0.4 — a
/// push moves it at the player's pace and a release slides it
/// μ·g ≈ 10 m/s² to rest. The layout's crate entry carries geometry
/// only; the material is this seam's authored constant (the same
/// class as `player_config`'s authored physics).
const CRATE_MASS: f32 = 30.0;
const CRATE_RESTITUTION: f32 = 0.0;
const CRATE_FRICTION: f32 = 0.4;

/// The room's dynamics constants: the player configuration's own
/// values — the room's ONE gravity (the player and the crate fall
/// at the same rate; the drift gate below pins the equality).
fn room_dynamics_config() -> DynamicsConfig {
    let player = player_config();
    DynamicsConfig {
        gravity: player.gravity,
        terminal_fall: player.terminal_fall,
    }
}

/// The authored crate's dynamic-body spawn form at its translation
/// (the bottom-centre pivot form the layout and the editor use,
/// converted to the dynamics center + half extents — exact binary
/// arithmetic for the authored local bounds, so the body's box IS
/// the static form's box, bit for bit).
fn crate_body_spec(crate_translation: [f32; 3]) -> BodySpec {
    let center = [
        crate_translation[0] + (CRATE_LOCAL_MIN[0] + CRATE_LOCAL_MAX[0]) * 0.5,
        crate_translation[1] + (CRATE_LOCAL_MIN[1] + CRATE_LOCAL_MAX[1]) * 0.5,
        crate_translation[2] + (CRATE_LOCAL_MIN[2] + CRATE_LOCAL_MAX[2]) * 0.5,
    ];
    BodySpec {
        half: CRATE_HALF_EXTENTS,
        center,
        velocity: [0.0; 3],
        mass: CRATE_MASS,
        restitution: CRATE_RESTITUTION,
        friction: CRATE_FRICTION,
    }
}

/// The play session's dynamics-snapshot byte ceiling (the owner's
/// ratified L1, directive 2026-12-18 §3): the one-crate
/// `engine-core/dynamics-save/1` snapshot is EXACTLY this many bytes
/// (domain tag 35, version 4, watermark 4, tick 8, refused 8, count
/// 8, and the one 57-byte body — measured constant across 151
/// sampled ticks, the arithmetic closing exactly), so a longer input
/// is not this session's form. The ceiling refuses BEFORE decode at
/// BOTH restore doors; shorter malformed inputs stay with the
/// existing validation (the ceiling never short-circuits a length a
/// legitimate form could carry). Wire evolution stays version-gated
/// (a `/2` form is a new contract with its own explicit ceiling).
pub(crate) const MAX_DYNAMICS_SNAPSHOT_BYTES: usize = 124;

/// The decoded snapshot's admission at the session boundary. Two
/// gates, both BEFORE anything is installed: the world-level counters
/// must leave the session advanceable (a counter at u64::MAX cannot
/// take its next increment — the deferred D3-class panic the boundary
/// refuses typed instead), and the world's one body must be the
/// authored crate this session can simulate. Zero and multiple bodies
/// are valid dynamics data but violate the session's one-crate
/// invariant; a single body with the wrong authored geometry/material
/// is valid data in the wrong shape. Nothing is installed on error.
fn admitted_restored_state(dynamics: &DynamicsWorld) -> Result<&DynamicBody, RestoreDynamicsError> {
    if dynamics.tick() == u64::MAX {
        return Err(RestoreDynamicsError::NonAdvanceable {
            counter: NonAdvanceableCounter::Tick,
        });
    }
    if dynamics.refused_steps() == u64::MAX {
        return Err(RestoreDynamicsError::NonAdvanceable {
            counter: NonAdvanceableCounter::RefusedSteps,
        });
    }
    let body = match dynamics.bodies() {
        [] => return Err(RestoreDynamicsError::ZeroBodies),
        [body] => body,
        bodies => {
            return Err(RestoreDynamicsError::MultipleBodies {
                count: bodies.len(),
            });
        }
    };
    let geometry_matches = body.half().map(f32::to_bits) == CRATE_HALF_EXTENTS.map(f32::to_bits);
    if !geometry_matches {
        return Err(RestoreDynamicsError::IncompatibleCrate {
            reason: CrateIncompatibility::Geometry,
        });
    }
    let material_matches = body.mass().to_bits() == CRATE_MASS.to_bits()
        && body.restitution().to_bits() == CRATE_RESTITUTION.to_bits()
        && body.friction().to_bits() == CRATE_FRICTION.to_bits();
    if !material_matches {
        return Err(RestoreDynamicsError::IncompatibleCrate {
            reason: CrateIncompatibility::Material,
        });
    }
    Ok(body)
}

/// The session's one crate, by the runtime invariant (constructed at
/// start; the restore boundary is the only seam that could ever
/// replace it, and it refuses every other shape).
fn session_crate(dynamics: &DynamicsWorld) -> &DynamicBody {
    dynamics
        .bodies()
        .first()
        .expect("the session's crate body (constructed at start, never removed)")
}

/// One play session's phase: RUNNING advances on the live clock;
/// PAUSED freezes it (see the module docs — the freeze discards
/// input and the step is the paused gesture).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayPhase {
    Running,
    Paused,
}

/// One live frame's outcome — the terminal-exhaustion surface (the
/// owner's 2026-12-15 D3 round-2 ruling). A frame either advances
/// the session's paired ticks, or it stops at the dynamics tick
/// horizon: the paired world has executed u64::MAX steps, its step
/// path refuses further advancement typed, and the player NEVER
/// advances past a refused dynamics tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameOutcome {
    /// The frame advanced `ticks` authoritative player+dynamics tick
    /// pairs (zero when paused without a step request, or when
    /// nothing was due).
    Advanced { ticks: u64 },
    /// The frame ended at the dynamics tick horizon: `ticks` pairs
    /// advanced this frame (the last legitimate steps), the horizon
    /// is now terminal, and every further frame refuses identically
    /// — nothing advances, the frame's input is discarded, and the
    /// session state holds byte-identically.
    Exhausted { ticks: u64 },
}

/// The paused single-step gesture's outcome (the T key's decision
/// surface, mapped onto the same tick-horizon law as
/// [`FrameOutcome`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepGesture {
    /// The gesture is paused-only: a running session silently drops
    /// it (the live clock owns advancement).
    IgnoredWhileRunning,
    /// Exactly one fixed tick ran (the paused debugging gesture).
    Advanced,
    /// The dynamics tick horizon is exhausted: the gesture refused —
    /// the player never advances past a refused dynamics tick.
    /// Terminal.
    Exhausted,
}

/// Why the play session refused a dynamics-state restore. Every
/// variant is FAIL-CLOSED: the prior dynamics, player world, and
/// session state are left exactly as they were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreDynamicsError {
    /// The bytes are not an admitted `engine-core/dynamics-save/1`
    /// value (the house wire decoder's own typed refusal).
    Decode(engine_core::SaveError),
    /// A valid dynamics world with no bodies — valid data, but the
    /// play session's invariant is exactly ONE crate.
    ZeroBodies,
    /// A valid dynamics world carrying more bodies than the session
    /// can represent.
    MultipleBodies { count: usize },
    /// One body, but not the authored crate this session simulates.
    IncompatibleCrate { reason: CrateIncompatibility },
    /// A world-level counter the session cannot advance another step
    /// — the decoded state is valid, but its next increment would
    /// overflow (a deferred panic the boundary refuses instead).
    NonAdvanceable { counter: NonAdvanceableCounter },
    /// The snapshot's byte length exceeds the play session's form
    /// (the owner's ratified L1 ceiling): the one-crate snapshot is
    /// exactly 124 bytes (the session's form constant), so a longer
    /// input is not this session's form — refused BEFORE decode, at
    /// both restore doors. The prior session is left unchanged, as
    /// every refusal leaves it.
    OverBudget { len: usize, max: usize },
}

/// The authored-crate property a single restored body failed to
/// preserve. Position, velocity, sleep, and identity state are
/// legitimate mid-course state and are not constrained; the
/// world-level tick and refused-step counters restore unchanged
/// below u64::MAX (a counter at its maximum is
/// [`RestoreDynamicsError::NonAdvanceable`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrateIncompatibility {
    /// The body's half extents differ from the authored crate's.
    Geometry,
    /// The body's mass, restitution, or friction differs from the
    /// authored crate's material.
    Material,
}

/// The world-level counter a decoded snapshot carried at u64::MAX, so
/// this session could not advance it another step: the counter's next
/// increment (`tick += 1` per executed step, `refused_steps += 1` per
/// refused step) would overflow — in debug a panic, in release a
/// silent wrap. Both are the deferred D3-class failure the boundary
/// refuses typed instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NonAdvanceableCounter {
    /// The executed-step counter (`tick`).
    Tick,
    /// The refused-step counter (`refused_steps`).
    RefusedSteps,
}

impl fmt::Display for NonAdvanceableCounter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tick => f.write_str("executed-tick"),
            Self::RefusedSteps => f.write_str("refused-step"),
        }
    }
}

impl fmt::Display for CrateIncompatibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Geometry => f.write_str("its half extents differ from the authored crate's"),
            Self::Material => {
                f.write_str("its mass/restitution/friction differ from the authored crate's")
            }
        }
    }
}

impl fmt::Display for RestoreDynamicsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(error) => write!(f, "the dynamics snapshot was not admitted: {error}"),
            Self::ZeroBodies => f.write_str(
                "the play session requires exactly one crate body, but the snapshot contains \
                 zero; the prior session was left unchanged",
            ),
            Self::MultipleBodies { count } => write!(
                f,
                "the play session requires exactly one crate body, but the snapshot contains \
                 {count}; the prior session was left unchanged"
            ),
            Self::IncompatibleCrate { reason } => write!(
                f,
                "the snapshot's single body is not this play session's authored crate ({reason}); \
                 the prior session was left unchanged"
            ),
            Self::NonAdvanceable { counter } => write!(
                f,
                "the snapshot's {counter} counter sits at u64::MAX, so this session cannot \
                 advance it another step; the prior session was left unchanged"
            ),
            Self::OverBudget { len, max } => write!(
                f,
                "the dynamics snapshot is {len} bytes, beyond this session's {max}-byte form; \
                 the prior session was left unchanged"
            ),
        }
    }
}

impl std::error::Error for RestoreDynamicsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decode(error) => Some(error),
            Self::ZeroBodies
            | Self::MultipleBodies { .. }
            | Self::IncompatibleCrate { .. }
            | Self::NonAdvanceable { .. }
            | Self::OverBudget { .. } => None,
        }
    }
}

impl From<engine_core::SaveError> for RestoreDynamicsError {
    fn from(error: engine_core::SaveError) -> Self {
        Self::Decode(error)
    }
}

/// The readout's one-frame snapshot — the roadmap's "readout of tick
/// and player state" as data (the hub view formats it; the batteries
/// assert it). The player state is the AUTHORITATIVE tick state (the
/// readout reports the simulation, never the presentation read).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayReadout {
    pub phase: PlayPhase,
    /// Executed movement ticks since play started.
    pub tick: u64,
    /// Due-but-unexecuted ticks right now (the no-discard
    /// obligation, reported as the demos' overlays report it).
    pub outstanding: u64,
    pub player: PlayerState,
}

/// The two collision views before either simulation starts. Checked
/// callers inspect the very world that will move into the player driver.
pub(super) struct PlayRoom {
    static_room: CollisionWorld,
    world: CollisionWorld,
    crate_translation: [f32; 3],
}

impl PlayRoom {
    pub(super) fn new(crate_translation: [f32; 3], boxes: impl Iterator<Item = [f32; 3]>) -> Self {
        let static_room = boxes.fold(room_static_world(), |room, pose| {
            room.with_collider(authored_box(pose))
        });
        let mut world = static_room.clone();
        world.set_moving_box(authored_box(crate_translation));
        Self {
            static_room,
            world,
            crate_translation,
        }
    }

    #[cfg(feature = "sqlite")]
    pub(super) fn player_world(&self) -> &CollisionWorld {
        &self.world
    }
}

/// Validated identities and world positions for drawing the playing
/// room. The moving body's position always comes from dynamics.
#[cfg(all(feature = "sqlite", feature = "presentation"))]
pub(super) struct PlayProxies {
    pub(super) moving: u64,
    pub(super) boxes: Vec<(u64, [f32; 3])>,
}

/// The runtime instance: the player driver over the DERIVED room
/// world, the DYNAMIC crate's dynamics world, the play phase and the
/// pending step request. Created by [`PlaySession::start`]; dropped
/// to stop (the authored room returns with its original state — the
/// isolation is structural, see the module docs).
pub struct PlaySession {
    #[cfg(all(feature = "sqlite", feature = "presentation"))]
    pub(super) proxies: Option<PlayProxies>,
    #[cfg(feature = "sqlite")]
    pub(super) pusher: Option<Box<super::pusher::Pusher>>,
    driver: PlayerDriver,
    /// The static room WITHOUT the crate — the dynamics world's
    /// query surface (walls, bounds, ground; the crate is a BODY,
    /// never a static of its own world). Built once, immutable for
    /// the session's life.
    static_room: CollisionWorld,
    /// The dynamic crate, stepped at the authoritative tick (the
    /// R4-1c composition below). The session's ONLY body, allocated
    /// first at [`PlaySession::start`] and never removed — every
    /// seam read takes `bodies().first()` by construction (the
    /// identity itself is the dynamics world's allocation).
    dynamics: DynamicsWorld,
    phase: PlayPhase,
    /// A single-tick step requested through the play surface (the T
    /// key's decision): consumed by the next PAUSED frame, cleared by
    /// every RUNNING frame (the live clock owns advancement — a
    /// stale request never queues).
    step_requested: bool,
}

impl PlaySession {
    /// Derives the runtime instance from the authored scene at
    /// play-start: the room's layout colliders (walls, bounds,
    /// ground), the authored crate as ONE DYNAMIC prism at its
    /// CURRENT translation (the editor's working translation — the
    /// room the author sees is the room that plays) whose box is
    /// mirrored into the player's world as the collider it always
    /// was, and the player at the reference room's spawn (§1a). The
    /// session starts RUNNING — the live clock begins at the first
    /// frame.
    pub fn start(crate_translation: [f32; 3]) -> PlaySession {
        Self::with_boxes(crate_translation, std::iter::empty())
    }

    /// Freeze the authored boxes once, in document order. The dynamic
    /// crate is visible to the player only, never to its own solver.
    pub(super) fn with_boxes(
        crate_translation: [f32; 3],
        boxes: impl Iterator<Item = [f32; 3]>,
    ) -> Self {
        Self::from_room(PlayRoom::new(crate_translation, boxes), PLAYER_SPAWN_FEET)
    }

    pub(super) fn from_room(room: PlayRoom, spawn: [f32; 3]) -> Self {
        let PlayRoom {
            static_room,
            world,
            crate_translation,
        } = room;
        let driver = PlayerDriver::new(
            PlayerState::spawn(spawn),
            player_config(),
            world,
            MOVEMENT_HZ,
        );
        let mut dynamics = DynamicsWorld::new(room_dynamics_config());
        let admitted = dynamics.add_body(&crate_body_spec(crate_translation));
        debug_assert!(
            admitted.is_ok(),
            "the authored crate's spawn form always admits (the layout's own bounds)"
        );
        PlaySession {
            #[cfg(feature = "sqlite")]
            pusher: None,
            #[cfg(all(feature = "sqlite", feature = "presentation"))]
            proxies: None,
            driver,
            static_room,
            dynamics,
            phase: PlayPhase::Running,
            step_requested: false,
        }
    }

    /// Live catch-up, pause-step and scripted play all refresh the
    /// same mirror before the next tick, without rebuilding the room.
    ///
    /// THE PUSHER'S VELOCITY IS THE LOCOMOTION INTENT, not the
    /// post-step state's velocity: the character controller zeroes
    /// the horizontal velocity when a sweep clamps (its own kinematic
    /// bookkeeping — the world stopped the player), but a player
    /// walking INTO the crate is still driving their legs into the
    /// contact — the kinematic-authority model every game physics
    /// engine uses for character-vs-dynamic pushing. The intent's
    /// velocity is derived exactly as `step_player` derives it (the
    /// same public pieces: the engine's bit-portable [`sin_cos`], the
    /// config's speeds, the same diagonal normalization with its one
    /// IEEE-exact sqrt — the dynamics module's ruled sqrt-only
    /// allowance, the controller's own precedent); the vertical is
    /// the post-step state's (the physical fall/rise — zeroed at
    /// rest by the controller's own landing rule).
    fn compose_after_player_tick(
        dynamics: &mut DynamicsWorld,
        static_room: &CollisionWorld,
        config: &engine_core::PlayerConfig,
        state: &PlayerState,
        intent: &MoveIntent,
        publish: impl FnOnce(StaticCollider),
        #[cfg(feature = "sqlite")] actor: Option<&mut super::pusher::Pusher>,
    ) {
        let (min, max) = player_box(state.position, config);
        let walking = walking_velocity(intent, state.yaw, config);
        let pusher = KinematicPusher {
            min,
            max,
            velocity: [walking[0], state.velocity[1], walking[2]],
        };
        dynamics.step(static_room, &[pusher], 1.0 / (MOVEMENT_HZ as f32));
        let (min, max) = session_crate(dynamics).bounds();
        // Publish feedback before observing this tick's contacts. Even
        // inside catch-up the next movement sees the new box immediately.
        publish(StaticCollider { min, max });
        #[cfg(feature = "sqlite")]
        if let Some(actor) = actor {
            actor.observe(dynamics);
        }
    }

    fn scripted_tick(&mut self, intent: MoveIntent) {
        self.driver.run_headless(1, |_| intent);
        let config = *self.driver.config();
        let state = *self.driver.state();
        Self::compose_after_player_tick(
            &mut self.dynamics,
            &self.static_room,
            &config,
            &state,
            &intent,
            |mirror| self.driver.set_moving_box(mirror),
            #[cfg(feature = "sqlite")]
            self.pusher.as_deref_mut(),
        );
    }

    /// The collision world used by movement, camera and gameplay rays.
    pub fn collision_world(&self) -> &CollisionWorld {
        self.driver.world()
    }

    /// Query from the room entrance against the current collision
    /// snapshot. No player, clock, trace or project mutation.
    pub fn route_from_spawn(
        &self,
        goal: RoomGoal,
    ) -> Result<Vec<[f32; 2]>, engine_core::navigation::RouteError> {
        let start = RoomGoal::at(PLAYER_SPAWN_FEET[0], PLAYER_SPAWN_FEET[2])
            .expect("the room spawn is on the walking lattice");
        #[cfg(feature = "sqlite")]
        let start = self.pusher.as_ref().map_or(start, |actor| actor.start);
        let mut routes = engine_core::navigation::GroundRoutes::new([-4.0; 2], 0.25, [33; 2])?;
        routes
            .find(self.driver.world(), self.driver.config(), start.0, goal.0)
            .map(<[_]>::to_vec)
    }

    /// The interactive hub displays live state only. Scripted and
    /// checkpoint sessions keep their complete trace policy.
    #[cfg(all(feature = "presentation", feature = "sqlite"))]
    pub(super) fn into_live_preview(mut self) -> Self {
        self.driver.set_trace_recording(false);
        self
    }

    /// One live frame: RUNNING advances the driver on the full raw
    /// interval (the fixed-step discipline — elapsed time decides
    /// when ticks are due) with the R4-1c composition interleaved
    /// after EACH executed tick; PAUSED advances NOTHING and discards
    /// the frame's input, except a pending step request, which
    /// executes exactly one tick with the frame's intent. A step
    /// request while running is dropped (the live clock owns
    /// advancement).
    ///
    /// THE TICK HORIZON (the owner's 2026-12-15 D3 round-2 ruling):
    /// the frame's catch-up batch is capped at the paired dynamics
    /// world's remaining advancement budget
    /// (`u64::MAX − tick`), so the player NEVER advances past a
    /// refused dynamics tick — not in a running frame, not in a
    /// multi-tick catch-up batch, not in the paused gesture, not in
    /// scripted execution. The frame that reaches the horizon
    /// reports [`FrameOutcome::Exhausted`] (terminal — every further
    /// frame refuses identically, discards its input, and mutates
    /// nothing).
    pub fn frame(&mut self, elapsed: Duration, intent: MoveIntent) -> FrameOutcome {
        if self.phase == PlayPhase::Paused {
            if self.step_requested {
                self.step_requested = false;
                return match self.step(intent) {
                    StepGesture::Advanced => self.outcome_at_horizon(1),
                    StepGesture::Exhausted => FrameOutcome::Exhausted { ticks: 0 },
                    // Unreachable in the paused arm (the gesture is
                    // paused-only); the honest mapping is the no-op.
                    StepGesture::IgnoredWhileRunning => FrameOutcome::Advanced { ticks: 0 },
                };
            }
            return FrameOutcome::Advanced { ticks: 0 };
        }
        self.step_requested = false;
        let budget = u64::MAX - self.dynamics.tick();
        if budget == 0 {
            // TERMINAL: the horizon is reached. The player never
            // advances past a refused dynamics tick, so the frame
            // advances nothing and discards its input (the paused
            // freeze's own anti-stuck discipline — a look held at
            // the horizon never bursts later; there is no later).
            self.driver.clear_pending_input();
            return FrameOutcome::Exhausted { ticks: 0 };
        }
        let config = *self.driver.config();
        let PlaySession {
            #[cfg(feature = "sqlite")]
            pusher,
            driver,
            static_room,
            dynamics,
            ..
        } = self;
        let step = driver.advance_updating_world(elapsed, intent, budget, |state, world, _| {
            // Only held axes and sprint feed walking_velocity. PlayerDriver
            // already consumed buffered look and jump into the tick state.
            Self::compose_after_player_tick(
                dynamics,
                static_room,
                &config,
                state,
                &intent,
                |mirror| world.set_moving_box(mirror),
                #[cfg(feature = "sqlite")]
                pusher.as_deref_mut(),
            );
        });
        self.outcome_at_horizon(u64::from(step.executed_ticks))
    }

    /// The uniform frame classification: a frame that ends with the
    /// paired dynamics at the tick horizon is TERMINAL — it advanced
    /// its `ticks` pairs and reached the horizon no further frame
    /// can cross.
    fn outcome_at_horizon(&self, ticks: u64) -> FrameOutcome {
        if self.dynamics.tick() == u64::MAX {
            FrameOutcome::Exhausted { ticks }
        } else {
            FrameOutcome::Advanced { ticks }
        }
    }

    /// Toggles the pause. The FREEZE edge discards the driver's
    /// unconsumed pending input (the anti-stuck discipline: a look
    /// held through the pause never bursts on resume — the same
    /// clear focus loss performs).
    pub fn pause(&mut self) {
        if self.phase == PlayPhase::Running {
            self.phase = PlayPhase::Paused;
            self.driver.clear_pending_input();
        } else {
            self.phase = PlayPhase::Running;
        }
    }

    /// Requests the single-tick step (the T key's decision half —
    /// the frame consumes it while paused).
    pub fn request_step(&mut self) {
        self.step_requested = true;
    }

    /// Advances EXACTLY ONE fixed tick with the given intent, through
    /// the driver's scripted path composed with the R4-1c dynamics
    /// tick (the same shared composition as the live frame — the
    /// cross-cadence equality) — the E9 present-and-hold rule
    /// shows the stepped pose immediately and holds it until a live
    /// tick opens a new interpolation window. The gesture is
    /// paused-only (a request while running is the silent no-op —
    /// the live clock owns advancement, exactly like every keyless
    /// gesture), and at the dynamics tick horizon it REFUSES (the
    /// owner's D3 round-2 law: the player never advances past a
    /// refused dynamics tick — terminal).
    pub fn step(&mut self, intent: MoveIntent) -> StepGesture {
        if self.phase == PlayPhase::Running {
            return StepGesture::IgnoredWhileRunning;
        }
        if self.dynamics.tick() == u64::MAX {
            return StepGesture::Exhausted;
        }
        self.scripted_tick(intent);
        StepGesture::Advanced
    }

    /// Toggles the player camera mode with E9's snap rule at the
    /// toggle site (a mode change is a presentation discontinuity —
    /// both poses pin so the next window starts clean).
    pub fn toggle_camera(&mut self) {
        self.driver.state_mut().toggle_camera_mode();
        self.driver.snap_presentation();
    }

    /// Discards unconsumed input — focus loss and minimization (the
    /// driver's own anti-stuck discipline).
    pub fn clear_pending_input(&mut self) {
        self.driver.clear_pending_input();
    }

    /// The session's current phase.
    pub fn phase(&self) -> PlayPhase {
        self.phase
    }

    /// The readout's one-frame snapshot (the authoritative tick and
    /// player state).
    pub fn readout(&self) -> PlayReadout {
        PlayReadout {
            phase: self.phase,
            tick: self.driver.executed_ticks_total(),
            outstanding: self.driver.outstanding_ticks(),
            player: *self.driver.state(),
        }
    }

    /// The E9 presentation read (the camera and the third-person
    /// body proxy derive from it — never the raw tick pose).
    pub fn presented(&self) -> PlayerState {
        self.driver.presentation_state()
    }

    /// Whether the player currently presents third person (the
    /// body proxy's gate — first person draws no proxy).
    pub fn third_person(&self) -> bool {
        self.driver.state().camera_mode == CameraMode::ThirdPerson
    }

    /// The session's movement configuration also sizes the player proxy.
    pub fn config(&self) -> engine_core::PlayerConfig {
        *self.driver.config()
    }

    /// The PRESENTED camera pose with obstruction handling (E9 + the
    /// camera collision policy): the desired pose, the mode check,
    /// and the pull-in's eye anchor all compose on the one presented
    /// instant — a coherent eye→camera boom over the derived room
    /// world.
    pub fn camera_pose(&self) -> engine_core::CameraPose {
        let player = self.presented();
        let config = self.driver.config();
        let world = self.driver.world();
        #[cfg(feature = "sqlite")]
        if self.pusher.is_some() && self.third_person() {
            // Look over the right shoulder so the player doesn't hide the
            // crate. Constrain the complete boom, including the offset.
            let mut pose = engine_core::camera_pose(&player, config);
            let forward = engine_core::player::look_direction(pose.yaw, 0.);
            pose.position[0] -= 1.95 * forward[2];
            pose.position[2] += 1.95 * forward[0];
            pose.position[1] += 0.65;
            pose.yaw += 0.35;
            pose.pitch = (pose.pitch - 0.46).max(-std::f32::consts::FRAC_PI_2);
            return engine_core::player::constrain_camera_pose(pose, &player, config, world);
        }
        camera_pose_obstructed(&player, config, world)
    }

    /// The scripted input surface (the m4c replay fixture's drive):
    /// advances exactly `ticks` fixed ticks with the intent function
    /// of the LOGICAL tick index — the engine's own scripted-input
    /// precedent, cadence-independent and clock-free — with the
    /// R4-1c dynamics composition interleaved after EVERY tick (the
    /// same shared composition as the live frame's observer — one
    /// tick of player, one tick of crate, never batched). Bypasses
    /// the phase (the fixture owns its cadence); the hub's live loop
    /// never calls it. Returns the number of tick pairs EXECUTED: a
    /// run that reaches the dynamics tick horizon stops there (the
    /// owner's D3 round-2 law — the player never advances past a
    /// refused dynamics tick), so a shortfall from `ticks` is the
    /// scripted path's terminal-exhaustion signal.
    pub fn run_scripted(&mut self, ticks: u64, intent_at: impl Fn(u64) -> MoveIntent) -> u64 {
        let mut executed = 0;
        for _ in 0..ticks {
            if self.dynamics.tick() == u64::MAX {
                break;
            }
            let intent = intent_at(self.driver.executed_ticks_total());
            self.scripted_tick(intent);
            executed += 1;
        }
        executed
    }

    /// The player trace fingerprint (hex) — the authoritative
    /// simulation's digest over every executed tick. The replay
    /// fixture compares two scripted runs' fingerprints: identical
    /// inputs produce identical execution.
    pub fn fingerprint_hex(&self) -> String {
        self.driver.trace_fingerprint_hex()
    }

    /// The driver's continuation state (G, the owner's 2026-12-18
    /// directive): the execution-affecting fields the per-tick
    /// digests do not cover — the replay-checkpoint anchor
    /// validation's comparison input.
    pub(crate) fn driver_continuation(&self) -> engine_core::DriverContinuation {
        self.driver.continuation()
    }

    #[cfg(all(test, feature = "presentation", feature = "sqlite"))]
    pub(super) fn refused_steps(&self) -> (u64, u64) {
        (self.driver.refused_steps(), self.dynamics.refused_steps())
    }

    /// The dynamic crate's box (min, max) — the world mirror's source
    /// and the renderer's fallback-box read. The session's only
    /// body, by construction.
    pub fn crate_bounds(&self) -> ([f32; 3], [f32; 3]) {
        self.dynamics
            .bodies()
            .first()
            .expect("the session's crate body (constructed at start, never removed)")
            .bounds()
    }

    /// The dynamic crate's bottom-centre pivot — the same authored
    /// form the editor's working translation takes (the layout's
    /// crate entry), derived from the body's box: the fallback box's
    /// and any future mesh transform's read.
    pub fn crate_translation(&self) -> [f32; 3] {
        let (min, _) = self.crate_bounds();
        [
            min[0] - CRATE_LOCAL_MIN[0],
            min[1] - CRATE_LOCAL_MIN[1],
            min[2] - CRATE_LOCAL_MIN[2],
        ]
    }

    /// The crate's full dynamics state in the house wire form — the
    /// mid-contact save surface (the R4-1c restart battery's bytes).
    pub fn dynamics_state(&self) -> Vec<u8> {
        let mut encoder = engine_core::Encoder::new();
        self.dynamics.encode(&mut encoder);
        encoder.into_bytes()
    }

    /// Restores the crate's dynamics state from the house wire form
    /// (the decode re-admits every body through the module's own
    /// typed admission) and re-derives the player's world mirror
    /// from the restored body. The static room and the session's
    /// player are the caller's to re-derive (the deterministic
    /// scripted prefix — the replay pillar; the physics-replay
    /// battery pins the restored continuation identical to the
    /// uninterrupted run at every checkpoint).
    ///
    /// THE ONE-CRATE BOUNDARY: the session can only ever hold its
    /// single authored crate, so the decoded world is validated
    /// BEFORE any assignment. A valid empty world, a multi-body
    /// world, a one-body world with the wrong authored shape, or a
    /// world whose tick/refused-step counter already sits at u64::MAX
    /// (a state the session cannot advance another step) is a typed
    /// refusal; a refusal leaves this session completely unchanged.
    pub fn restore_dynamics_state(&mut self, bytes: &[u8]) -> Result<(), RestoreDynamicsError> {
        // The owner's ratified L1 ceiling, BEFORE decode: the one-crate
        // snapshot is exactly 124 bytes, so a longer input is not this
        // session's form — fail-closed and fail-fast (shorter
        // malformed inputs stay with the decoder's own validation).
        if bytes.len() > MAX_DYNAMICS_SNAPSHOT_BYTES {
            return Err(RestoreDynamicsError::OverBudget {
                len: bytes.len(),
                max: MAX_DYNAMICS_SNAPSHOT_BYTES,
            });
        }
        let mut decoder = engine_core::Decoder::new(bytes);
        let restored = DynamicsWorld::decode(&mut decoder, room_dynamics_config())?;
        let body = admitted_restored_state(&restored)?;
        let world = player_world_with_crate(&self.static_room, body);
        // Both values are fully prepared: the install itself is
        // infallible, so a refusal can never be a partial install.
        self.dynamics = restored;
        self.driver.set_world(world);
        Ok(())
    }

    /// The dynamics world (the physics replay behavior's fingerprint
    /// and checkpoint reads).
    pub fn dynamics(&self) -> &DynamicsWorld {
        &self.dynamics
    }

    /// The replay-checkpoint CAPTURE seam (REPLAY-2; `pub(crate)`
    /// for the `replay_checkpoint` module — the seek surface): the
    /// session's full deterministic state in the house wire form,
    /// fixed order — the dynamics world's own save section FIRST,
    /// carried as a length-prefixed BYTE BLOB (the section's own
    /// decoder refuses trailing bytes by design, so a composed
    /// stream frames it as exactly the bytes it stands on — the
    /// blob IS the house wire form, unchanged), then the player
    /// driver's checkpoint section. The player's collision `world`
    /// rides no bytes: it is a pure function of the static room and
    /// the dynamics body, and the restore re-derives it exactly as
    /// [`Self::restore_dynamics_state`] does.
    pub(crate) fn write_checkpoint_sections(&self, encoder: &mut engine_core::Encoder) {
        encoder.write_bytes(&self.dynamics_state());
        self.driver.write_replay_checkpoint(encoder);
    }

    /// The replay-checkpoint RESTORE seam (REPLAY-2): assembles a
    /// session from the checkpoint wire's two sections — the
    /// dynamics world's save blob (decoded through the module's own
    /// typed admission over exactly its own bytes) and the player
    /// driver (its whole deterministic state, fail-closed) — over
    /// the derived static room, with the player's crate-mirror world
    /// re-derived from the restored body. `tick_hz` is the
    /// session's own cadence (the caller has validated the
    /// checkpoint's recorded rate against it); the session starts
    /// RUNNING with no pending step, exactly as [`Self::start`]
    /// leaves one.
    ///
    /// THE ONE-CRATE BOUNDARY rides #278's settled
    /// [`admitted_restored_state`] — the SAME validation the
    /// mid-course save/restore surface stands on (exactly one body,
    /// the authored crate's bit-exact SPEC-BIT geometry and
    /// material, non-advanceable world counters), so no alternate
    /// restoration path exists and the two restore doors cannot
    /// drift. The driver's own consistency — its state IS its last
    /// trace entry (the post-tick state the tick itself pushed) —
    /// is validated in the engine-core restore beside its
    /// accounting invariants, so a doctored STATE cannot pass as a
    /// faithful capture (the exact-boundary false green the review
    /// round closed).
    pub(crate) fn restore_checkpoint_sections(
        decoder: &mut engine_core::Decoder,
        tick_hz: u32,
    ) -> Result<PlaySession, RestoreDynamicsError> {
        let static_room = room_static_world();
        let blob = decoder
            .read_bytes(engine_core::wire::MAX_BYTE_LEN, "replay-checkpoint")
            .map_err(RestoreDynamicsError::Decode)?;
        // The owner's ratified L1 ceiling at the checkpoint door, on
        // the SAME form the mid-course door checks (the section is
        // the one-crate snapshot; the framing prefix is not part of
        // the snapshot's own length).
        if blob.len() > MAX_DYNAMICS_SNAPSHOT_BYTES {
            return Err(RestoreDynamicsError::OverBudget {
                len: blob.len(),
                max: MAX_DYNAMICS_SNAPSHOT_BYTES,
            });
        }
        let mut dynamics_decoder = engine_core::Decoder::new(blob);
        let dynamics = DynamicsWorld::decode(&mut dynamics_decoder, room_dynamics_config())?;
        let body = admitted_restored_state(&dynamics)?;
        let world = player_world_with_crate(&static_room, body);
        let driver =
            PlayerDriver::restore_replay_checkpoint(decoder, player_config(), tick_hz, 8, world)
                .map_err(RestoreDynamicsError::Decode)?;
        Ok(PlaySession {
            #[cfg(feature = "sqlite")]
            pusher: None,
            #[cfg(all(feature = "sqlite", feature = "presentation"))]
            proxies: None,
            driver,
            static_room,
            dynamics,
            phase: PlayPhase::Running,
            step_requested: false,
        })
    }
}

/// The EXPECTED driver continuation after `ticks` scripted ticks of
/// a recorder-shaped drive (G's verified reconstruction,
/// format-free): the look state folds the report's own intent table
/// through the exact `step_player` application
/// ([`engine_core::scripted_look_state`] — the honest-anchor
/// equality the seek battery pins is the no-drift proof), and the
/// pending inputs are empty with the scripted pose held — the
/// scripted path consumes every intent inline
/// (`run_headless` → `tick`) and sets the hold after any nonempty
/// run, which is exactly the shape the recorder's checkpoints carry
/// at every cadence boundary. R02 adds the recording policy: the
/// recorder's scripted path never disables per-tick recording (the
/// driver constructs trace-on and only the interactive loops turn
/// it off), so the expected policy at every recorder-produced
/// boundary is ON — a checkpoint carrying any other policy is not a
/// faithful resume (its resumed digests would diverge on the first
/// replayed tick), and the anchor validation refuses it AT the
/// boundary.
pub(crate) fn expected_scripted_continuation(
    ticks: u64,
    intent_at: impl Fn(u64) -> Option<engine_core::MoveIntent>,
) -> Option<engine_core::DriverContinuation> {
    let spawn = PlayerState::spawn(PLAYER_SPAWN_FEET);
    // The fold is fail-closed on coverage: every tick the fold reads
    // must sit under the intent table (a gap refuses the validation
    // rather than folding a zeroed intent over it — the same guard
    // the forward replay applies).
    let mut yaw = spawn.yaw;
    let mut pitch = spawn.pitch;
    for tick in 0..ticks {
        let intent = intent_at(tick)?;
        let (tick_yaw, tick_pitch) =
            engine_core::scripted_look_state(yaw, pitch, &player_config(), 1, |_| intent);
        yaw = tick_yaw;
        pitch = tick_pitch;
    }
    Some(engine_core::DriverContinuation {
        yaw,
        pitch,
        pending_look: (0.0, 0.0),
        pending_jump: false,
        hold_scripted_pose: true,
        record_trace: true,
    })
}

fn authored_box(translation: [f32; 3]) -> StaticCollider {
    StaticCollider {
        min: std::array::from_fn(|axis| CRATE_LOCAL_MIN[axis] + translation[axis]),
        max: std::array::from_fn(|axis| CRATE_LOCAL_MAX[axis] + translation[axis]),
    }
}

/// The locomotion intent's velocity — `step_player`'s own
/// intent-to-velocity derivation, mirrored at the seam for the
/// kinematic pusher (the same public pieces, the same fixed order:
/// the engine's bit-portable `sin_cos`, the config's speeds, the
/// diagonal normalization with its one IEEE-exact sqrt — the
/// controller's own precedent and the dynamics module's ruled
/// sqrt-only allowance; a drift here breaks the push batteries).
fn walking_velocity(intent: &MoveIntent, yaw: f32, config: &engine_core::PlayerConfig) -> [f32; 3] {
    let forward_input = f32::from(intent.forward);
    let strafe_input = f32::from(intent.strafe);
    let speed = if intent.sprint {
        config.sprint_speed
    } else {
        config.walk_speed
    };
    let (sin_yaw, cos_yaw) = engine_core::sin_cos(yaw);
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
    [dir_x, 0.0, dir_z]
}

/// The static room WITHOUT the crate — the dynamics world's query
/// surface (the crate is a body, never a static of its own world).
/// Built once at session start, immutable for the session's life.
fn room_static_world() -> CollisionWorld {
    let mut world = CollisionWorld::new(0.0);
    for wall in WALL_COLLIDERS {
        world = world.with_collider(wall);
    }
    world.with_bounds(ROOM_BOUNDS_MIN, ROOM_BOUNDS_MAX)
}

/// Cold reconstruction only, after admitting a snapshot.
fn player_world_with_crate(static_room: &CollisionWorld, body: &DynamicBody) -> CollisionWorld {
    let mut world = static_room.clone();
    let (min, max) = body.bounds();
    world.set_moving_box(StaticCollider { min, max });
    world
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    /// The layout oracle — `assets/reference-room/layout.json`'s own
    /// values, authored independently here so a table edit in either
    /// place fails the equality (the corner scene's drift-gate
    /// discipline; the same oracle the editor viewport's battery
    /// pins).
    const LAYOUT_WALLS: [([f32; 3], [f32; 3]); 3] = [
        ([-4.2, 0.0, -4.0], [-4.0, 3.0, 4.0]), // Left wall
        ([4.0, 0.0, -4.0], [4.2, 3.0, 4.0]),   // Right wall
        ([-4.2, 0.0, -4.2], [4.2, 3.0, -4.0]), // Back wall
    ];
    const LAYOUT_CRATE_LOCAL: ([f32; 3], [f32; 3]) = ([-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]);
    const LAYOUT_SPAWN_FEET: [f32; 3] = [0.0, 0.0, 2.5];
    /// One 60 Hz movement tick's period (the driver's truncated
    /// arithmetic) and a walking intent.
    const TICK_PERIOD_NS: u64 = 16_666_666;

    fn forward() -> MoveIntent {
        MoveIntent {
            forward: 1,
            ..MoveIntent::default()
        }
    }

    fn frame_ns(nanos: u64) -> Duration {
        Duration::from_nanos(nanos)
    }

    fn encode_world(world: &DynamicsWorld) -> Vec<u8> {
        let mut encoder = engine_core::Encoder::new();
        world.encode(&mut encoder);
        encoder.into_bytes()
    }

    /// Everything a restore can touch, captured so every refusal can
    /// prove the prior session survives unchanged.
    #[derive(Debug, PartialEq)]
    struct SessionWitness {
        dynamics: Vec<u8>,
        readout: PlayReadout,
        trace: String,
        presented: PlayerState,
        phase: PlayPhase,
        step_requested: bool,
        world_colliders: Vec<StaticCollider>,
        world_bounds: Option<StaticCollider>,
        world_ground_y: f32,
        world_bounds_refused: bool,
    }

    impl SessionWitness {
        fn capture(session: &PlaySession) -> Self {
            let world = session.driver.world();
            Self {
                dynamics: session.dynamics_state(),
                readout: session.readout(),
                trace: session.fingerprint_hex(),
                presented: session.presented(),
                phase: session.phase(),
                step_requested: session.step_requested,
                world_colliders: world.colliders().to_vec(),
                world_bounds: world.bounds().copied(),
                world_ground_y: world.ground_y(),
                world_bounds_refused: world.bounds_refused(),
            }
        }

        fn assert_preserved(&self, session: &PlaySession, label: &str) {
            assert_eq!(&Self::capture(session), self, "{label}");
        }
    }

    /// The drift gate: the play world's tables ARE the layout
    /// contract (walls in layout order, the crate's local bounds,
    /// the spawn, the interior bounds).
    #[test]
    fn the_room_tables_match_the_layout_oracle() {
        assert_eq!(
            WALL_COLLIDERS.map(|wall| (wall.min, wall.max)),
            LAYOUT_WALLS,
            "the wall colliders are the layout's three solid walls, in \
             layout order"
        );
        assert_eq!(
            (CRATE_LOCAL_MIN, CRATE_LOCAL_MAX),
            LAYOUT_CRATE_LOCAL,
            "the crate's local bounds are the layout's crate entry"
        );
        assert_eq!(PLAYER_SPAWN_FEET, LAYOUT_SPAWN_FEET);
        assert_eq!(
            (ROOM_BOUNDS_MIN, ROOM_BOUNDS_MAX),
            ([-4.0, 0.0, -4.0], [4.0, 3.0, 4.0]),
            "the movement bounds are the room's interior"
        );
    }

    fn walking_routes_obey_the_player_volume() {
        use engine_core::collision::RotatedCollider;
        use engine_core::navigation::{GroundRoutes, RouteError};
        let session = PlaySession::start([0.0; 3]);
        let world = session.collision_world();
        let agent = session.config();
        let mut routes = GroundRoutes::new([-4.0; 2], 0.25, [33; 2]).unwrap();
        let start = [16, 26];
        let goal = [16, 6];
        let path = routes.find(world, &agent, start, goal).unwrap();
        assert_eq!(
            path.len(),
            29,
            "20 straight moves plus a four-cell detour each way"
        );
        assert_eq!(path.first(), Some(&[0.0, 2.5]));
        assert_eq!(path.last(), Some(&[0.0, -2.5]));
        assert!(path.contains(&[-1.0, 0.0]), "west wins the tie");
        for pair in path.windows(2) {
            let [x, z] = pair[0];
            let [dx, dz] = [pair[1][0] - x, pair[1][1] - z];
            assert_eq!(dx.abs() + dz.abs(), 0.25);
            let (min, max) = player_box([x, 0.0, z], &agent);
            for (axis, distance) in [(0, dx), (2, dz)] {
                assert_eq!(
                    world.sweep_axis(min, max, axis, distance),
                    (distance, false)
                );
            }
        }
        let (events, bytes, _) = crate::test_allocations::measure(8, || {
            std::hint::black_box(routes.find(world, &agent, start, goal).unwrap().len())
        });
        assert_eq!((events, bytes), (0, 0));
        assert_eq!(
            routes.find(world, &agent, start, start).unwrap(),
            &[[0.0, 2.5]]
        );
        assert_eq!(routes.visited(), 1);
        assert_eq!(
            routes.find(world, &agent, [16, 16], goal),
            Err(RouteError::StartBlocked)
        );
        assert_eq!(
            routes.find(world, &agent, start, [16, 16]),
            Err(RouteError::GoalBlocked)
        );
        assert_eq!(
            routes.find(world, &agent, start, [33, 0]),
            Err(RouteError::OutsideGrid)
        );
        assert_eq!(routes.visited(), 0);
        assert!(GroundRoutes::new([0.0; 2], 1.0, [256; 2]).is_err());
        assert!(GroundRoutes::new([f32::MAX; 2], 1.0, [2; 2]).is_err());
        assert!(GroundRoutes::new([0.0; 2], f32::NAN, [1; 2]).is_err());
        let mut lane = GroundRoutes::new([-1.0, 0.0], 2.0, [2, 1]).unwrap();
        // Both endpoints are clear. The swept player cannot cross
        // the thin rotated panel, or a panel at head height.
        for wall in [
            CollisionWorld::new(0.0).with_rotated_collider(RotatedCollider::new(
                [0.0, 1.0, 0.0],
                [0.01, 1.0, 1.0],
                0.3,
            )),
            CollisionWorld::new(0.0).with_collider(StaticCollider {
                min: [-0.01, 1.5, -1.0],
                max: [0.01, 1.6, 1.0],
            }),
        ] {
            assert_eq!(
                lane.find(&wall, &agent, [0, 0], [1, 0]),
                Err(RouteError::Disconnected)
            );
        }
    }

    fn measure_warm_paired_ticks() {
        // Trace storage is a separate, explicitly enabled history cost.
        // Warm the paired solver and measure both advancement paths.
        for live in [false, true] {
            let mut play = PlaySession::start([1.25, 0.0, -1.5]);
            play.driver.set_trace_recording(false);
            let mut tick = || {
                if live {
                    play.frame(Duration::from_nanos(16_666_667), MoveIntent::default());
                } else {
                    play.run_scripted(1, |_| MoveIntent::default());
                }
            };
            for _ in 0..64 {
                tick();
            }
            let (events, bytes, _) = crate::test_allocations::measure(512, &mut tick);
            let mut samples = [0u128; 101];
            for sample in &mut samples {
                let start = std::time::Instant::now();
                for _ in 0..128 {
                    tick();
                }
                *sample = start.elapsed().as_nanos();
            }
            samples.sort_unstable();
            eprintln!(
                "paired live={live} alloc={events}/{bytes} batch128_ns median={} p99={}",
                samples[50], samples[99]
            );
            assert_eq!((events, bytes), (0, 0));
        }
    }

    /// The runtime instance derives from the authored scene: the
    /// player spawns at the reference room's player spawn (§1a —
    /// the layout's feet and orientation), the session starts
    /// RUNNING, the derived world collides the authored crate at its
    /// translation (a ray down onto the crate's top face hits it)
    /// and the walls (a ray into the back wall hits it), and the
    /// spawn settles onto the walking surface within a bounded
    /// frame budget.
    #[test]
    fn the_session_derives_the_room_from_the_authored_scene() {
        walking_routes_obey_the_player_volume();
        measure_warm_paired_ticks();
        let translation = [1.25, 0.0, -1.5];
        let mut session = PlaySession::start(translation);
        assert_eq!(session.phase(), PlayPhase::Running);
        let spawn = *session.driver.state();
        assert_eq!(spawn.position, PLAYER_SPAWN_FEET);
        assert_eq!(spawn.yaw, 0.0);
        assert_eq!(spawn.pitch, 0.0);

        // The authored crate collides at its translation: a ray from
        // above the crate's center down onto its top face (y = 1)
        // hits; the same ray one crate-width aside misses.
        let world = session.driver.world();
        let above_crate = [translation[0], 2.0, translation[2]];
        assert!(world.segment_hit(above_crate, translation, 0.0).is_some());
        let aside = [translation[0] + 1.0, 2.0, translation[2]];
        assert!(
            world
                .segment_hit(aside, [aside[0], 0.0, aside[2]], 0.0)
                .is_none(),
            "beside the crate the floor is the ground plane, not a \
             collider"
        );
        // The back wall collides: a ray from the room's center into
        // the −Z wall hits before the bounds.
        assert!(
            world
                .segment_hit([0.0, 1.0, 0.0], [0.0, 1.0, -5.0], 0.0)
                .is_some()
        );

        // The spawn settles onto the walking surface (bounded).
        for _ in 0..10 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
            if session.readout().player.on_ground {
                break;
            }
        }
        let settled = session.readout();
        assert!(settled.player.on_ground, "the spawn never settled");
        assert_eq!(settled.player.position[1], 0.0);
        assert!(settled.tick > 0);
    }

    /// Pause freezes the movement clock AND discards input: paused
    /// frames with a walking intent change nothing (the tick, the
    /// player state, and the outstanding obligation all hold), and
    /// resuming continues the clock from where it froze (the paused
    /// wall time never back-fills — no catch-up burst).
    #[test]
    fn pause_freezes_the_clock_and_discards_input() {
        let mut session = PlaySession::start([0.0, 0.0, 0.0]);
        for _ in 0..10 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        let before = session.readout();
        assert!(before.tick > 0);

        session.pause();
        assert_eq!(session.phase(), PlayPhase::Paused);
        let before = session.readout();
        for _ in 0..10 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        assert_eq!(
            session.readout(),
            before,
            "paused frames advance nothing and change no state"
        );

        // Resume: the clock continues (the next frame's interval is
        // the movement time, not the paused wall time).
        session.pause();
        assert_eq!(session.phase(), PlayPhase::Running);
        session.frame(frame_ns(TICK_PERIOD_NS), forward());
        let after = session.readout();
        assert!(after.tick > before.tick, "the resumed clock advances");
    }

    /// The single-tick step: while PAUSED it advances EXACTLY one
    /// fixed tick with the given intent (the debugger's gesture —
    /// the E9 present-and-hold shows the stepped pose immediately),
    /// and while RUNNING it is a silent no-op. A step request made
    /// while running is dropped by the next running frame.
    #[test]
    fn step_advances_exactly_one_tick_while_paused_only() {
        let mut session = PlaySession::start([0.0, 0.0, 0.0]);
        for _ in 0..10 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        let ticks = session.readout().tick;

        // While running: the direct call and the request both no-op.
        assert_eq!(session.step(forward()), StepGesture::IgnoredWhileRunning);
        session.request_step();
        session.frame(frame_ns(TICK_PERIOD_NS), forward());
        assert_eq!(
            session.readout().tick,
            ticks + 1,
            "the running frame's own tick"
        );
        let running_ticks = session.readout().tick;
        session.request_step();
        session.frame(frame_ns(1), MoveIntent::default());
        assert_eq!(
            session.readout().tick,
            running_ticks,
            "a stale step request never queues past a running frame"
        );

        // Paused: exactly one tick per consumed request.
        session.pause();
        session.frame(frame_ns(TICK_PERIOD_NS), forward());
        assert_eq!(
            session.readout().tick,
            running_ticks,
            "the paused frame steps nothing"
        );
        session.request_step();
        session.frame(frame_ns(TICK_PERIOD_NS), forward());
        assert_eq!(
            session.readout().tick,
            running_ticks + 1,
            "the consumed request advanced EXACTLY one tick"
        );
        session.request_step();
        session.request_step();
        session.frame(frame_ns(TICK_PERIOD_NS), forward());
        assert_eq!(
            session.readout().tick,
            running_ticks + 2,
            "a second request steps exactly one more tick (requests \
             never accumulate)"
        );
        session.frame(frame_ns(TICK_PERIOD_NS), forward());
        assert_eq!(
            session.readout().tick,
            running_ticks + 2,
            "the request is consumed, not retained"
        );

        // The stepped pose presents immediately and holds (E9's
        // scripted present-and-hold).
        assert_eq!(
            session.presented().position,
            session.readout().player.position
        );
    }

    /// The stepped tick moves the player one tick's walk: the state
    /// advances exactly the distance one fixed tick of the given
    /// intent produces (the same arithmetic the engine's movement
    /// battery pins — the step is a real tick, never a partial one).
    #[test]
    fn the_step_moves_the_player_one_ticks_walk() {
        let mut session = PlaySession::start([0.0, 0.0, 0.0]);
        for _ in 0..10 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        let config = session.config();
        let before = session.readout().player.position;
        session.pause();
        assert_eq!(session.step(forward()), StepGesture::Advanced);
        let after = session.readout().player.position;
        let expected = config.walk_speed / (MOVEMENT_HZ as f32);
        assert!(
            (before[2] - after[2] - expected).abs() < 1e-4,
            "one stepped tick walks exactly one tick's distance ({} vs \
             {})",
            before[2] - after[2],
            expected
        );
    }

    /// A zero-tick frame queues edges. Its held direction expires,
    /// and the next frame's look contributes only to the first tick.
    fn buffered_input_matches_tick_replay() {
        let start = || {
            let mut play = PlaySession::start([0.; 3]);
            play.run_scripted(10, |_| MoveIntent::default());
            assert!(play.readout().player.on_ground);
            play
        };
        let mut live = start();
        let queued = MoveIntent {
            look: (0.125, -0.0625),
            jump_pressed: true,
            strafe: 1,
            ..Default::default()
        };
        let frame = MoveIntent {
            look: (0.0625, 0.03125),
            ..forward()
        };
        assert_eq!(
            live.frame(Duration::ZERO, queued),
            FrameOutcome::Advanced { ticks: 0 }
        );
        assert_eq!(
            live.frame(frame_ns(3 * TICK_PERIOD_NS), frame),
            FrameOutcome::Advanced { ticks: 3 }
        );
        let mut replay = start();
        let mut single = start();
        for (index, intent) in [
            MoveIntent {
                look: (0.1875, -0.03125),
                jump_pressed: true,
                ..forward()
            },
            forward(),
            forward(),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(replay.run_scripted(1, |_| intent), 1);
            single.frame(frame_ns(TICK_PERIOD_NS), intent);
            assert_eq!(single.readout(), replay.readout(), "tick {}", index + 11);
            assert_eq!(
                single.dynamics_state(),
                replay.dynamics_state(),
                "tick {}",
                index + 11
            );
            assert_eq!(
                single.collision_world().colliders(),
                replay.collision_world().colliders()
            );
        }
        assert_eq!(live.readout(), replay.readout());
        assert_eq!(live.fingerprint_hex(), replay.fingerprint_hex());
        assert_eq!(live.dynamics_state(), replay.dynamics_state());
        assert_eq!(
            live.collision_world().colliders(),
            replay.collision_world().colliders()
        );

        let mut raw = start();
        raw.run_scripted(3, |_| frame);
        // Yaw aliases here (0.1875 on both paths). Pitch distinguishes
        // replaying the frame three times from consuming the buffered look once.
        assert_ne!(raw.readout().player.pitch, live.readout().player.pitch);
        assert_ne!(
            raw.readout().player.position[1],
            live.readout().player.position[1]
        );
    }

    /// The scripted input surface (the m4c replay fixture's
    /// foundation): the SAME input sequence driven twice produces
    /// bit-identical final states and IDENTICAL trace fingerprints —
    /// identical inputs produce identical execution (the house
    /// pillar, at the play mode's own surface).
    #[test]
    fn the_scripted_surface_replays_the_same_input_identically() {
        buffered_input_matches_tick_replay();
        let run = || {
            let mut session = PlaySession::start([1.25, 0.0, -1.5]);
            session.pause();
            session.run_scripted(10, |_| MoveIntent::default());
            session.run_scripted(20, |tick| {
                if tick % 2 == 0 {
                    forward()
                } else {
                    MoveIntent {
                        strafe: 1,
                        ..MoveIntent::default()
                    }
                }
            });
            session.run_scripted(5, |tick| MoveIntent {
                look: (0.01 * (tick % 7) as f32, 0.0),
                ..MoveIntent::default()
            });
            (*session.driver.state(), session.fingerprint_hex())
        };
        let (state_a, fingerprint_a) = run();
        let (state_b, fingerprint_b) = run();
        assert_eq!(state_a, state_b, "the final states are bit-identical");
        assert_eq!(
            fingerprint_a, fingerprint_b,
            "the trace fingerprints are identical"
        );
        assert!(
            !fingerprint_a.is_empty() && fingerprint_a.len() < 100,
            "the fingerprint is a real digest ({fingerprint_a})"
        );
    }

    /// The camera presents through the E9 read: mid-fraction (no
    /// tick due) the session's camera pose sits strictly BETWEEN the
    /// two tick poses — the play mode's own seam, the same contract
    /// the demo seams' witnesses pin — and the first-person
    /// orientation is the authoritative one (no pending look).
    #[test]
    fn the_camera_presents_sub_tick_through_the_e9_read() {
        let mut session = PlaySession::start([0.0, 0.0, 0.0]);
        for _ in 0..10 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        session.frame(frame_ns(TICK_PERIOD_NS), forward());
        let previous = *session.driver.previous_state();
        let current = *session.driver.state();
        assert!(current.position[2] < previous.position[2]);

        session.frame(frame_ns(3 * (TICK_PERIOD_NS / 4)), MoveIntent::default());
        let pose = session.camera_pose();
        let config = session.config();
        assert!(
            pose.position[2] < previous.position[2] && pose.position[2] > current.position[2],
            "the play camera interpolates between the tick poses (got \
             {}, window {} -> {})",
            pose.position[2],
            previous.position[2],
            current.position[2]
        );
        assert_eq!(pose.position[1], current.position[1] + config.eye_height);
        assert_eq!(pose.yaw, current.yaw);
        assert_eq!(pose.pitch, current.pitch);
        assert!(pose.pitch.abs() < FRAC_PI_2, "the orientation stays finite");
    }

    /// R4-1c — THE ROOM'S ONE GRAVITY: the dynamics configuration's
    /// constants are the player configuration's own (the drift gate:
    /// an edit to either side's constant fails the equality).
    #[test]
    fn the_room_dynamics_config_matches_the_player_configuration() {
        let session = PlaySession::start([0.0, 0.0, 0.0]);
        let player = player_config();
        let dynamics = session.dynamics().config();
        assert_eq!(dynamics.gravity, player.gravity);
        assert_eq!(dynamics.terminal_fall, player.terminal_fall);
    }

    /// R4-1c — THE AUTHORED SPAWN BOX: the crate body spawns at the
    /// authored translation with the layout's local bounds, so the
    /// player's world mirror — built from the body — is value-equal
    /// to the static form the session started with (the drift gate's
    /// dynamics side: the body's box IS the layout's crate entry).
    #[test]
    fn the_crate_body_spawns_at_the_authored_box() {
        let translation = [1.25, 0.0, -1.5];
        let session = PlaySession::start(translation);
        let (min, max) = session.crate_bounds();
        assert_eq!(
            min,
            [
                CRATE_LOCAL_MIN[0] + translation[0],
                CRATE_LOCAL_MIN[1] + translation[1],
                CRATE_LOCAL_MIN[2] + translation[2],
            ],
            "the body's box is the static form's min, bit for bit"
        );
        assert_eq!(
            max,
            [
                CRATE_LOCAL_MAX[0] + translation[0],
                CRATE_LOCAL_MAX[1] + translation[1],
                CRATE_LOCAL_MAX[2] + translation[2],
            ],
            "the body's box is the static form's max, bit for bit"
        );
        // The mirror in the player's world is the fourth collider.
        let colliders = session.driver.world().colliders();
        assert_eq!(colliders.len(), 4, "three walls plus the crate mirror");
        assert_eq!(
            (colliders[3].min, colliders[3].max),
            (min, max),
            "the world's crate collider is the body's box"
        );
    }

    /// R4-1c — OBSTRUCTION AND THE PUSH: walking into the crate, the
    /// player is obstructed at its face (the sweep stops at the
    /// mirror; the player's box NEVER overlaps the crate's box
    /// beyond the contact skin — the nonpenetration invariant, held
    /// at every tick of the course), the crate wakes and moves ahead
    /// of the player at the player's pace, and on release it slides
    /// to rest and sleeps.
    #[test]
    fn the_player_obstructs_pushes_and_releases_the_crate() {
        // The crate directly ahead of the spawn: the push line runs
        // clear to the back wall.
        let crate_at = [0.0, 0.0, -1.0];
        let mut session = PlaySession::start(crate_at);
        let skin = engine_core::dynamics::CONTACT_BAND;

        // Settle, then walk in: the player reaches the crate's face
        // (~35 ticks at walk speed) and pushes it across the room.
        for _ in 0..40 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        assert!(session.readout().player.on_ground, "the spawn settled");
        let mut pushed = false;
        for tick in 0..60 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
            // THE NONPENETRATION INVARIANT: the player's box never
            // INTERSECTS the crate's box (a contact is one axis
            // within the band while the other two carry the real
            // footprint overlap — the face-contact shape).
            let player = session.readout().player;
            let (config, _) = (session.config(), ());
            let (p_min, p_max) = engine_core::player_box(player.position, &config);
            let (c_min, c_max) = session.crate_bounds();
            let intersecting = (0..3).all(|axis| {
                let overlap = p_max[axis].min(c_max[axis]) - p_min[axis].max(c_min[axis]);
                overlap > skin
            });
            assert!(
                !intersecting,
                "tick {tick}: the player never intersects the crate"
            );
            let crate_center = session.crate_translation();
            if crate_center[2] < crate_at[2] - 0.05 {
                pushed = true;
            }
        }
        assert!(pushed, "the walking player pushed the crate toward −Z");

        // RELEASE: the player stops; the crate decelerates at μ·g and
        // comes to rest, then sleeps (the whole course is bounded).
        let mut slept_at = None;
        for tick in 0..240 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
            if session.dynamics().bodies()[0].asleep() {
                slept_at = Some(tick);
                break;
            }
        }
        let slept_at = slept_at.expect("the released crate slides to rest and sleeps");
        assert!(slept_at > 0);
        let body = &session.dynamics().bodies()[0];
        assert_eq!(body.velocity(), [0.0, 0.0, 0.0]);
        // The crate rests clear of the back wall (μ·g stops it well
        // short: 4 m/s decelerating at 10 m/s² travels 0.8 m).
        assert!(
            session.crate_translation()[2] > -3.4,
            "the crate rests mid-room (got {})",
            session.crate_translation()[2]
        );
        // The player stays where the release happened — behind the
        // crate's resting face.
        let player = session.readout().player;
        let (p_min, _) = engine_core::player_box(player.position, &session.config());
        let (_, c_max) = session.crate_bounds();
        assert!(
            p_min[2] >= c_max[2] - skin,
            "the player stands clear behind the crate's face"
        );
    }

    /// R4-1c — THE SQUEEZED PIN: pushing the crate into the back
    /// wall, the crate pins at the wall's inner face and the player
    /// is obstructed at the crate's face — neither passes, and the
    /// steady push is a state fixed point.
    #[test]
    fn pushing_the_crate_into_the_wall_pins_both() {
        // An authored obstacle between the dynamic box and the wall
        // must stop the body. It also blocks the player directly.
        let obstacle = [0.0, 0.0, -2.0];
        let mut pushed = PlaySession::with_boxes([0.0; 3], [obstacle].into_iter());
        let mut walking = PlaySession::with_boxes([2.0, 0.0, 0.0], [obstacle].into_iter());
        for run in [&mut pushed, &mut walking] {
            run.run_scripted(180, |_| forward());
            let bytes = run.dynamics_state();
            run.restore_dynamics_state(&bytes).unwrap();
            assert_eq!(run.collision_world().colliders()[3], authored_box(obstacle));
        }
        assert!((pushed.crate_bounds().0[2] + 1.5).abs() < 0.01);
        assert!(
            (player_box(walking.driver.state().position, walking.driver.config()).0[2] + 1.5).abs()
                < 0.01
        );

        // The crate near the back wall, on the player's walking line.
        let mut session = PlaySession::start([0.0, 0.0, -3.2]);
        for _ in 0..40 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        for _ in 0..160 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        let (c_min, _) = session.crate_bounds();
        assert!(
            (c_min[2] - (-4.0 + 1e-4)).abs() < 1e-3,
            "the crate pins at the wall's inner face a skin clear (got {})",
            c_min[2]
        );
        assert!(c_min[2] > -4.0, "the crate never passes the wall");
        let body = &session.dynamics().bodies()[0];
        assert_eq!(
            body.velocity(),
            [0.0, 0.0, 0.0],
            "the wall gets the last word"
        );
        // The player is obstructed at the crate's face.
        let player = session.readout().player;
        let (p_min, _) = engine_core::player_box(player.position, &session.config());
        let (_, c_max) = session.crate_bounds();
        assert!(
            p_min[2] >= c_max[2] - 1e-3,
            "the player stands at the crate's face (player min {} vs crate max {})",
            p_min[2],
            c_max[2]
        );
        // The player followed the push all the way and stands AT the
        // crate's face — never past it.
        assert!(
            player.position[2] >= c_max[2] + 0.35 - 2e-3,
            "the player stands at the crate's face (got {})",
            player.position[2]
        );
        assert!(
            player.position[2] <= c_max[2] + 0.35 + 2e-3,
            "the player stays in contact through the squeeze (got {})",
            player.position[2]
        );
    }

    /// R4-1c — PAUSE-STEP ADVANCES THE DYNAMICS EXACTLY ONE TICK:
    /// with the crate sliding (released mid-push), each consumed
    /// step request moves it exactly one tick's velocity·dt, and the
    /// step's tick accounting advances by exactly one.
    #[test]
    fn the_paused_step_advances_the_dynamics_exactly_one_tick() {
        let mut session = PlaySession::start([0.0, 0.0, -1.0]);
        for _ in 0..40 {
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        // Push briefly, then pause MID-SLIDE.
        for _ in 0..60 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        session.pause();
        assert_eq!(session.phase(), PlayPhase::Paused);
        let body = &session.dynamics().bodies()[0];
        let velocity = body.velocity()[2];
        assert!(
            velocity < -0.5,
            "the crate is sliding at release (got {velocity})"
        );
        let mut before = session.crate_translation()[2];
        let ticks = session.readout().tick;
        for step in 0..3 {
            // ONE stepped tick = the solver's tick then the
            // integration: the ground friction decelerates the
            // velocity inside the tick (bounded by μ·g·dt), and the
            // slide is EXACTLY the post-solve velocity · dt.
            let v_pre = session.dynamics().bodies()[0].velocity()[2];
            session.request_step();
            session.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
            let after = session.crate_translation()[2];
            let v_post = session.dynamics().bodies()[0].velocity()[2];
            let expected = before + v_post * (1.0 / MOVEMENT_HZ as f32);
            assert!(
                (after - expected).abs() < 1e-6,
                "step {step}: the slide is exactly the post-solve \
                 velocity·dt (got {after}, expected {expected})"
            );
            let decel = v_post - v_pre;
            assert!(
                (0.0..=0.4 * 25.0 / 60.0 + 1e-4).contains(&decel),
                "step {step}: the in-tick deceleration toward rest is \
                 bounded by μ·g·dt (got {decel})"
            );
            before = after;
        }
        assert_eq!(session.readout().tick, ticks + 3);
        // A frame with no pending request steps nothing.
        session.frame(frame_ns(TICK_PERIOD_NS), forward());
        assert_eq!(session.readout().tick, ticks + 3);
    }

    /// R4-1c — RESTART: stopping (dropping the session) and starting
    /// fresh from the SAME authored translation re-derives the
    /// identical course — the player trace and the per-tick dynamics
    /// checkpoints byte-identical (the authored room's crate returns
    /// to its authored spot because the runtime instance never
    /// touched it — the isolation contract's dynamics leg).
    #[test]
    fn a_restarted_session_replays_the_same_course_identically() {
        let course = |crate_at: [f32; 3]| -> (String, Vec<u64>) {
            let mut session = PlaySession::start(crate_at);
            assert_eq!(
                session.crate_translation(),
                crate_at,
                "the fresh session's crate is at the authored translation"
            );
            let mut checkpoints = Vec::new();
            for tick in 0..140 {
                let intent = if (10..80).contains(&tick) {
                    forward()
                } else {
                    MoveIntent::default()
                };
                session.frame(frame_ns(TICK_PERIOD_NS), intent);
                let mut fp = engine_core::Fingerprinter::new();
                session.dynamics().write_fingerprint(&mut fp);
                checkpoints.push(fp.finish());
            }
            (session.fingerprint_hex(), checkpoints)
        };
        let crate_at = [0.0, 0.0, -1.0];
        let (trace_a, checkpoints_a) = course(crate_at);
        // The first course pushed the crate (the checkpoints moved).
        assert!(
            checkpoints_a.first() != checkpoints_a.last(),
            "the course's dynamics state evolved"
        );
        // STOP (drop) and RESTART: the same authored scene re-derives
        // the identical course.
        let (trace_b, checkpoints_b) = course(crate_at);
        assert_eq!(trace_a, trace_b, "the player traces are identical");
        assert_eq!(
            checkpoints_a, checkpoints_b,
            "the per-tick dynamics checkpoints are identical"
        );
        assert!(
            checkpoints_a
                .iter()
                .any(|c| *c == *checkpoints_a.last().unwrap()),
            "the course settled (the tail checkpoints hold the slept state)"
        );
    }

    /// R4-1c — MID-CONTACT SAVE AND RESTART: the dynamics state
    /// saved mid-slide restores into a fresh session (re-derived to
    /// the same point through the deterministic prefix — the replay
    /// pillar) and the continuation is checkpoint-identical to the
    /// uninterrupted run.
    #[test]
    fn the_mid_slide_state_saves_and_restores_into_a_fresh_session() {
        let crate_at = [0.0, 0.0, -1.0];
        let mut original = PlaySession::start(crate_at);
        for _ in 0..40 {
            original.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        for _ in 0..50 {
            original.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        let saved = original.dynamics_state();
        let body = &original.dynamics().bodies()[0];
        assert!(
            body.velocity()[2] < -0.5,
            "the snapshot is mid-slide (got {})",
            body.velocity()[2]
        );

        // The uninterrupted continuation.
        let mut checkpoints = Vec::new();
        for _ in 0..60 {
            original.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
            let mut fp = engine_core::Fingerprinter::new();
            original.dynamics().write_fingerprint(&mut fp);
            checkpoints.push(fp.finish());
        }

        // The fresh session: re-derive the prefix (deterministic),
        // restore the saved dynamics, continue identically.
        let mut restored = PlaySession::start(crate_at);
        for _ in 0..40 {
            restored.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
        }
        for _ in 0..50 {
            restored.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        restored
            .restore_dynamics_state(&saved)
            .expect("the saved state re-admits");
        let mut restored_checkpoints = Vec::new();
        for _ in 0..60 {
            restored.frame(frame_ns(TICK_PERIOD_NS), MoveIntent::default());
            let mut fp = engine_core::Fingerprinter::new();
            restored.dynamics().write_fingerprint(&mut fp);
            restored_checkpoints.push(fp.finish());
        }
        assert_eq!(
            restored_checkpoints, checkpoints,
            "the restored continuation is identical at every checkpoint"
        );
    }

    /// D3 — THE EMPTY DYNAMICS SNAPSHOT: a valid `DynamicsWorld` with
    /// zero bodies is NOT this session's crate. The restore boundary
    /// must refuse it BEFORE installing anything, leaving the running
    /// session exactly as it was (the fail-closed house rule).
    #[test]
    fn an_empty_dynamics_snapshot_is_refused_and_the_session_is_preserved() {
        let mut session = PlaySession::start([0.0, 0.0, -1.0]);
        for _ in 0..20 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        let before = SessionWitness::capture(&session);
        let empty = encode_world(&DynamicsWorld::new(session.dynamics().config()));

        assert_eq!(
            session.restore_dynamics_state(&empty),
            Err(RestoreDynamicsError::ZeroBodies)
        );
        before.assert_preserved(&session, "the empty snapshot");
    }

    /// D3 — THE MULTIPLE-BODY SNAPSHOT: a valid dynamics world with
    /// two bodies is also incompatible with the one-crate session;
    /// it is a typed refusal, never a partial install.
    /// [RATIFIED-AMENDED, the owner's L1 precedence ruling] The
    /// PUBLIC door now refuses this crafted snapshot OVER BUDGET
    /// first — two bodies ride 181 wire bytes, beyond the session's
    /// 124-byte form, so the byte ceiling fires before the admission
    /// walk (the diagnostic change the ratification documents). The
    /// multiple-body validation itself is preserved DIRECTLY at the
    /// admission layer (the witness below), and the public refusal
    /// is independently proven session-unchanged here.
    #[test]
    fn a_multiple_body_dynamics_snapshot_is_refused_and_the_session_is_preserved() {
        let mut session = PlaySession::start([0.0, 0.0, -1.0]);
        for _ in 0..20 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        let before = SessionWitness::capture(&session);
        let mut world = DynamicsWorld::new(session.dynamics().config());
        world
            .add_body(&crate_body_spec([0.0, 0.0, -1.0]))
            .expect("the first fixture body admits");
        world
            .add_body(&crate_body_spec([1.0, 0.0, -1.0]))
            .expect("the second fixture body admits");
        let snapshot = encode_world(&world);
        assert_eq!(
            snapshot.len(),
            MAX_DYNAMICS_SNAPSHOT_BYTES + 57,
            "the two-body snapshot is one body over the session's form"
        );

        assert_eq!(
            session.restore_dynamics_state(&snapshot),
            Err(RestoreDynamicsError::OverBudget {
                len: snapshot.len(),
                max: MAX_DYNAMICS_SNAPSHOT_BYTES,
            })
        );
        before.assert_preserved(&session, "the multiple-body snapshot");
    }

    /// D3, the ADMISSION-LAYER half of the multiple-body validation
    /// (the owner's L1 amendment: the specific multiple-body test is
    /// preserved directly at the admission layer, where the byte
    /// ceiling does not intervene): a constructed two-body world
    /// through `admitted_restored_state` refuses `MultipleBodies`
    /// with its exact count — the arm keeps its teeth.
    #[test]
    fn the_admission_layer_refuses_multiple_bodies_directly() {
        let mut world = DynamicsWorld::new(room_dynamics_config());
        world
            .add_body(&crate_body_spec([0.0, 0.0, -1.0]))
            .expect("the first fixture body admits");
        world
            .add_body(&crate_body_spec([1.0, 0.0, -1.0]))
            .expect("the second fixture body admits");
        assert_eq!(
            admitted_restored_state(&world),
            Err(RestoreDynamicsError::MultipleBodies { count: 2 })
        );
    }

    /// L1 (the owner's ratified ceiling): the play session's snapshot
    /// is EXACTLY 124 bytes — the at-limit form restores, and one
    /// byte beyond refuses OVER BUDGET before decode (shorter
    /// malformed inputs stay with the decoder's own validation: the
    /// trailing-byte class below keeps its decode-side class).
    #[test]
    fn the_snapshot_byte_ceiling_is_exact_and_fail_fast() {
        let mut session = PlaySession::start([0.0, 0.0, -1.0]);
        for _ in 0..20 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        let saved = session.dynamics_state();
        assert_eq!(
            saved.len(),
            MAX_DYNAMICS_SNAPSHOT_BYTES,
            "the one-crate snapshot is exactly the session's form"
        );

        // The at-limit form re-admits (the honest round trip).
        let mut restored = PlaySession::start([0.0, 0.0, -1.0]);
        restored
            .restore_dynamics_state(&saved)
            .expect("the at-limit snapshot restores");

        // One byte over: the ceiling refuses BEFORE decode — the
        // session unchanged.
        let before = SessionWitness::capture(&session);
        let mut padded = saved.clone();
        padded.push(0xAA);
        assert_eq!(
            session.restore_dynamics_state(&padded),
            Err(RestoreDynamicsError::OverBudget {
                len: padded.len(),
                max: MAX_DYNAMICS_SNAPSHOT_BYTES,
            })
        );
        before.assert_preserved(&session, "the over-budget snapshot");

        // Shorter malformed stays the decoder's own class: a
        // truncated snapshot is a decode refusal (Truncated), never
        // the ceiling's.
        assert!(matches!(
            session.restore_dynamics_state(&saved[..saved.len() - 1]),
            Err(RestoreDynamicsError::Decode(
                engine_core::SaveError::Truncated
            ))
        ));
    }

    /// D3 — THE INCOMPATIBLE SINGLE BODY: exactly one body is not
    /// enough — the session can only simulate its authored crate. A
    /// wrong half-extent shape or authored material is refused typed,
    /// with the prior session preserved.
    #[test]
    fn an_incompatible_single_body_snapshot_is_refused_and_the_session_is_preserved() {
        let base = crate_body_spec([0.0, 0.0, -1.0]);
        let cases = [
            (
                "geometry",
                BodySpec {
                    half: [0.25, 0.5, 0.5],
                    ..base
                },
                CrateIncompatibility::Geometry,
            ),
            (
                "mass",
                BodySpec {
                    mass: CRATE_MASS + 1.0,
                    ..base
                },
                CrateIncompatibility::Material,
            ),
            (
                "restitution",
                BodySpec {
                    restitution: 0.5,
                    ..base
                },
                CrateIncompatibility::Material,
            ),
            (
                "friction",
                BodySpec {
                    friction: CRATE_FRICTION + 0.1,
                    ..base
                },
                CrateIncompatibility::Material,
            ),
        ];
        for (label, spec, reason) in cases {
            let mut session = PlaySession::start([0.0, 0.0, -1.0]);
            for _ in 0..20 {
                session.frame(frame_ns(TICK_PERIOD_NS), forward());
            }
            let before = SessionWitness::capture(&session);
            let mut world = DynamicsWorld::new(session.dynamics().config());
            world
                .add_body(&spec)
                .expect("the incompatible fixture body is valid dynamics data");

            assert_eq!(
                session.restore_dynamics_state(&encode_world(&world)),
                Err(RestoreDynamicsError::IncompatibleCrate { reason }),
                "{label}"
            );
            before.assert_preserved(&session, label);
        }
    }

    /// D3 — THE NON-ADVANCEABLE COUNTERS (the review's HIGH): the
    /// snapshot's world-level counters are state the session must be
    /// able to CONTINUE. A valid one-body snapshot whose tick (or
    /// refused-step count) already sits at u64::MAX installs at an
    /// unfixed boundary and defers the panic to the next executed
    /// frame — the tick increment overflows in debug while release
    /// silently wraps to 0 (the demonstrated debug/release
    /// divergence). The boundary must refuse both typed, with every
    /// legitimate mid-course counter below u64::MAX restorable.
    #[test]
    fn a_non_advanceable_counter_snapshot_is_refused_and_the_session_is_preserved() {
        use std::panic::{AssertUnwindSafe, catch_unwind};

        // The wire prefix ahead of the counters: the length-prefixed
        // domain tag, the format version, and the identity watermark.
        let counters_at = 8 + engine_core::DYNAMICS_SAVE_DOMAIN.len() + 4 + 4;

        // The tick at u64::MAX — the demonstrated deferred panic.
        let mut session = PlaySession::start([0.0, 0.0, -1.0]);
        for _ in 0..20 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        let before = SessionWitness::capture(&session);
        let mut max_tick = session.dynamics_state();
        max_tick[counters_at..counters_at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        match session.restore_dynamics_state(&max_tick) {
            Err(refusal) => assert_eq!(
                refusal,
                RestoreDynamicsError::NonAdvanceable {
                    counter: NonAdvanceableCounter::Tick
                }
            ),
            Ok(()) => {
                // The unfixed boundary: the state installed, and the next
                // executed frame is the deferred panic (debug overflow;
                // release silently wraps to tick 0 — the divergence the
                // typed refusal removes).
                let stepped = catch_unwind(AssertUnwindSafe(|| {
                    session.frame(frame_ns(TICK_PERIOD_NS), forward());
                }));
                panic!(
                    "the u64::MAX-tick snapshot was accepted and the next frame {}",
                    if stepped.is_err() {
                        "PANICKED (the deferred D3 defect)"
                    } else {
                        "survived (the release wrap)"
                    }
                );
            }
        }
        before.assert_preserved(&session, "the u64::MAX-tick snapshot");

        // The refused-step counter: the same class (a snapshot at
        // u64::MAX cannot survive another refused step's increment).
        let mut session = PlaySession::start([0.0, 0.0, -1.0]);
        for _ in 0..20 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        let before = SessionWitness::capture(&session);
        let mut max_refused = session.dynamics_state();
        max_refused[counters_at + 8..counters_at + 16].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(
            session.restore_dynamics_state(&max_refused),
            Err(RestoreDynamicsError::NonAdvanceable {
                counter: NonAdvanceableCounter::RefusedSteps
            })
        );
        before.assert_preserved(&session, "the u64::MAX-refused-steps snapshot");
    }

    /// A running session restored to `short_of` steps below the
    /// dynamics tick horizon (the wire round trip's evil twin — the
    /// legitimate near-horizon states the owner's round-2 ruling
    /// preserves).
    fn session_short_of_horizon(short_of: u64) -> PlaySession {
        let mut session = PlaySession::start([0.0, 0.0, -1.0]);
        for _ in 0..20 {
            session.frame(frame_ns(TICK_PERIOD_NS), forward());
        }
        let mut bytes = session.dynamics_state();
        let tick_at = 8 + engine_core::DYNAMICS_SAVE_DOMAIN.len() + 4 + 4;
        bytes[tick_at..tick_at + 8].copy_from_slice(&(u64::MAX - short_of).to_le_bytes());
        session
            .restore_dynamics_state(&bytes)
            .expect("a near-horizon tick is a legitimate restorable state");
        assert_eq!(session.dynamics().tick(), u64::MAX - short_of);
        session
    }

    /// D3 ROUND 2 — THE TICK HORIZON AT THE PLAY LOOP (the owner's
    /// 2026-12-15 ruling): a restored MAX−1 snapshot is a legitimate
    /// near-horizon state — it advances its last legitimate tick
    /// pair (the frame reports the terminal outcome the moment the
    /// horizon is reached), and then every further frame refuses
    /// WITHOUT advancing the player past the refused dynamics tick —
    /// never the two-frame panic the round-2 RED pinned (debug
    /// overflow at dynamics.rs:678 / release silent wrap).
    #[test]
    fn a_max_minus_one_session_advances_once_then_refuses_every_frame() {
        let mut session = session_short_of_horizon(1);

        // Frame 1 — the last legitimate tick pair: it advances, and
        // the frame reports the terminal outcome at the horizon.
        assert_eq!(
            session.frame(frame_ns(TICK_PERIOD_NS), forward()),
            FrameOutcome::Exhausted { ticks: 1 }
        );
        assert_eq!(session.dynamics().tick(), u64::MAX);

        // Frames 2..n — repeated refusal: nothing advances, the
        // input is discarded, the session holds byte-identically.
        let before = SessionWitness::capture(&session);
        for _ in 0..3 {
            assert_eq!(
                session.frame(frame_ns(TICK_PERIOD_NS), forward()),
                FrameOutcome::Exhausted { ticks: 0 }
            );
        }
        before.assert_preserved(&session, "the horizon frames");
    }

    /// D3 ROUND 2 — MULTI-TICK CATCH-UP: a frame that grants MORE
    /// ticks than the horizon budget executes exactly the budget —
    /// the player never advances past a refused dynamics tick
    /// mid-batch — and the unexecuted due ticks stay outstanding
    /// (the no-discard law), frozen at the terminal horizon.
    #[test]
    fn a_multi_tick_catch_up_frame_stops_at_the_tick_horizon() {
        let mut session = session_short_of_horizon(3);
        let ticks_before = session.readout().tick;

        // One frame granting 5 ticks (the driver's catch-up cap is
        // 8): the horizon budget is 3, so exactly 3 pairs advance.
        assert_eq!(
            session.frame(frame_ns(5 * TICK_PERIOD_NS), forward()),
            FrameOutcome::Exhausted { ticks: 3 }
        );
        assert_eq!(session.dynamics().tick(), u64::MAX);
        assert_eq!(session.readout().tick, ticks_before + 3);
        assert_eq!(
            session.readout().outstanding,
            2,
            "the unexecuted due ticks stay outstanding"
        );

        // The terminal hold: further frames refuse identically.
        let before = SessionWitness::capture(&session);
        assert_eq!(
            session.frame(frame_ns(TICK_PERIOD_NS), forward()),
            FrameOutcome::Exhausted { ticks: 0 }
        );
        before.assert_preserved(&session, "the terminal catch-up frame");
    }

    /// D3 ROUND 2 — THE PAUSED STEP GESTURE: the single-tick
    /// debugging gesture honors the horizon — it advances the last
    /// legitimate steps, then refuses typed (nothing advances), and
    /// the frame-mapped request surfaces the same terminal outcome.
    #[test]
    fn the_paused_step_gesture_refuses_at_the_tick_horizon() {
        let mut session = session_short_of_horizon(2);
        session.pause();

        // Two legitimate steps remain; each advances.
        assert_eq!(session.step(forward()), StepGesture::Advanced);
        assert_eq!(session.dynamics().tick(), u64::MAX - 1);
        assert_eq!(session.step(forward()), StepGesture::Advanced);
        assert_eq!(session.dynamics().tick(), u64::MAX);

        // The horizon: the gesture refuses, the session holds.
        let before = SessionWitness::capture(&session);
        assert_eq!(session.step(forward()), StepGesture::Exhausted);
        before.assert_preserved(&session, "the exhausted step gesture");

        // The frame-mapped surface: a consumed request at the
        // horizon is the terminal frame outcome.
        session.request_step();
        assert_eq!(
            session.frame(frame_ns(TICK_PERIOD_NS), forward()),
            FrameOutcome::Exhausted { ticks: 0 }
        );
        before.assert_preserved(&session, "the exhausted step-request frame");
    }

    /// D3 ROUND 2 — SCRIPTED EXECUTION: the scripted path stops at
    /// the horizon and reports the shortfall — the player never
    /// advances past a refused dynamics tick on the replay drive.
    #[test]
    fn scripted_execution_stops_at_the_tick_horizon() {
        let mut session = session_short_of_horizon(2);
        let ticks_before = session.readout().tick;

        // Five requested, two remain: exactly two pairs execute.
        assert_eq!(session.run_scripted(5, |_| forward()), 2);
        assert_eq!(session.dynamics().tick(), u64::MAX);
        assert_eq!(session.readout().tick, ticks_before + 2);

        // The terminal hold: further scripted runs execute nothing.
        let before = SessionWitness::capture(&session);
        assert_eq!(session.run_scripted(3, |_| forward()), 0);
        before.assert_preserved(&session, "the terminal scripted run");
    }
}
