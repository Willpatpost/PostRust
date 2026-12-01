//! The M4 play mode core — the PLAYER scenario (the owner's ratified
//! M4M5 chain directive §1a: "M4's play scenario — the reference
//! room's player spawn; the encounter world stays a demo
//! composition, never the editor's play mode"). One runtime instance
//! of the authored room, derived at play-start, with pause,
//! single-tick step, stop, the tick/player-state readout, and the
//! scripted input surface the replay fixture (the m4c lane) drives.
//!
//! ## The isolation contract (the roadmap's own words)
//!
//! "Start a runtime instance from the authored scene … runtime
//! changes ISOLATED from authored data (authored data immutable
//! during play; the runtime instance derives at play-start)." The
//! contract is STRUCTURAL here: [`PlaySession::start`] takes the
//! authored crate's translation BY VALUE and derives its own
//! [`CollisionWorld`] from the reference room's layout tables — the
//! session holds no reference to the project, the edit machine, or
//! any authored state, so no runtime change can reach the authored
//! data (the hub battery proves it: the store's authored-scene
//! revision bytes and the edit machine's whole state return
//! identically after a play session). Stopping is dropping the
//! session — the authored room returns with its original state
//! because it never left.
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

use std::time::Duration;

use engine_core::{
    CameraMode, CollisionWorld, MoveIntent, PlayerDriver, PlayerState, StaticCollider,
    camera_pose_obstructed,
};

use crate::player_demo::{DEMO_TICK_HZ, demo_player_config};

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
const PLAYER_SPAWN_FEET: [f32; 3] = [0.0, 0.0, 2.5];

/// One play session's phase: RUNNING advances on the live clock;
/// PAUSED freezes it (see the module docs — the freeze discards
/// input and the step is the paused gesture).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayPhase {
    Running,
    Paused,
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

/// The runtime instance: the player driver over the DERIVED room
/// world, plus the play phase and the pending step request. Created
/// by [`PlaySession::start`]; dropped to stop (the authored room
/// returns with its original state — the isolation is structural,
/// see the module docs).
pub struct PlaySession {
    driver: PlayerDriver,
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
    /// ground), the authored crate as a collider at its CURRENT
    /// translation (the editor's working translation — the room the
    /// author sees is the room that plays), and the player at the
    /// reference room's spawn (§1a). The session starts RUNNING —
    /// the live clock begins at the first frame.
    pub fn start(crate_translation: [f32; 3]) -> PlaySession {
        let driver = PlayerDriver::new(
            PlayerState::spawn(PLAYER_SPAWN_FEET),
            demo_player_config(),
            room_collision_world(crate_translation),
            DEMO_TICK_HZ,
        );
        PlaySession {
            driver,
            phase: PlayPhase::Running,
            step_requested: false,
        }
    }

    /// One live frame: RUNNING advances the driver on the full raw
    /// interval (the fixed-step discipline — elapsed time decides
    /// when ticks are due); PAUSED advances NOTHING and discards the
    /// frame's input, except a pending step request, which executes
    /// exactly one tick with the frame's intent. A step request
    /// while running is dropped (the live clock owns advancement).
    pub fn frame(&mut self, elapsed: Duration, intent: MoveIntent) {
        if self.phase == PlayPhase::Paused {
            if self.step_requested {
                self.step_requested = false;
                self.step(intent);
            }
            return;
        }
        self.step_requested = false;
        self.driver.advance(elapsed, intent);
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
    /// the driver's scripted path — the E9 present-and-hold rule
    /// shows the stepped pose immediately and holds it until a live
    /// tick opens a new interpolation window. Returns `true` when a
    /// tick ran (the paused gesture); `false` while running (the
    /// silent no-op — the live clock owns advancement, exactly like
    /// every keyless gesture).
    pub fn step(&mut self, intent: MoveIntent) -> bool {
        if self.phase == PlayPhase::Running {
            return false;
        }
        self.driver.run_headless(1, |_| intent);
        true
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

    /// The player configuration (the proxy's dimensions — the
    /// engine's own player machinery values, the demos' config).
    pub fn config(&self) -> engine_core::PlayerConfig {
        *self.driver.config()
    }

    /// The PRESENTED camera pose with obstruction handling (E9 + the
    /// camera collision policy): the desired pose, the mode check,
    /// and the pull-in's eye anchor all compose on the one presented
    /// instant — a coherent eye→camera boom over the derived room
    /// world.
    pub fn camera_pose(&self) -> engine_core::CameraPose {
        camera_pose_obstructed(
            &self.driver.presentation_state(),
            self.driver.config(),
            self.driver.world(),
        )
    }

    /// The scripted input surface (the m4c replay fixture's drive):
    /// advances exactly `ticks` fixed ticks with the intent function
    /// of the LOGICAL tick index — the engine's own scripted-input
    /// precedent, cadence-independent and clock-free. Bypasses the
    /// phase (the fixture owns its cadence); the hub's live loop
    /// never calls it.
    pub fn run_scripted(&mut self, ticks: u64, intent_at: impl Fn(u64) -> MoveIntent) {
        self.driver.run_headless(ticks, intent_at);
    }

    /// The player trace fingerprint (hex) — the authoritative
    /// simulation's digest over every executed tick. The replay
    /// fixture compares two scripted runs' fingerprints: identical
    /// inputs produce identical execution.
    pub fn fingerprint_hex(&self) -> String {
        self.driver.trace_fingerprint_hex()
    }
}

/// The play world derived from the authored scene: the ground plane
/// at the floor's walking surface, the three walls, the authored
/// crate at its translation, and the room's interior as the movement
/// bounds. A fresh value every call — the session's own copy, never
/// shared with the editor (the isolation contract's construction).
fn room_collision_world(crate_translation: [f32; 3]) -> CollisionWorld {
    let mut world = CollisionWorld::new(0.0);
    for wall in WALL_COLLIDERS {
        world = world.with_collider(wall);
    }
    world = world.with_collider(StaticCollider {
        min: std::array::from_fn(|axis| CRATE_LOCAL_MIN[axis] + crate_translation[axis]),
        max: std::array::from_fn(|axis| CRATE_LOCAL_MAX[axis] + crate_translation[axis]),
    });
    world.with_bounds(ROOM_BOUNDS_MIN, ROOM_BOUNDS_MAX)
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
        assert!(!session.step(forward()));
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
        assert!(session.step(forward()));
        let after = session.readout().player.position;
        let expected = config.walk_speed / (DEMO_TICK_HZ as f32);
        assert!(
            (before[2] - after[2] - expected).abs() < 1e-4,
            "one stepped tick walks exactly one tick's distance ({} vs \
             {})",
            before[2] - after[2],
            expected
        );
    }

    /// The scripted input surface (the m4c replay fixture's
    /// foundation): the SAME input sequence driven twice produces
    /// bit-identical final states and IDENTICAL trace fingerprints —
    /// identical inputs produce identical execution (the house
    /// pillar, at the play mode's own surface).
    #[test]
    fn the_scripted_surface_replays_the_same_input_identically() {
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
}
