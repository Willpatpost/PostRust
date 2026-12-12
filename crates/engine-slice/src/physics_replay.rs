//! R4-1c — the behavior seam's SECOND consumer: the push-the-crate
//! physics course as a Rust-native behavior. The R4-1a gatehouse
//! (`behavior_replay.rs`) proved the seam with the scripted course;
//! this module drives the SAME `engine_core::behavior` machinery
//! over a [`PlaySession`] whose authored crate is the dynamic rigid
//! prism — engagement (the walk to the crate), the push (the
//! kinematic-pusher impulse transfer), release (the friction slide
//! to rest and sleep), the wake (the sleeping island woken by the
//! next push), all through the normal play loop's `frame` surface
//! at the authoritative tick, with the crate's whole dynamics state
//! inside the per-tick fingerprint (the checkpoint comparison
//! material).
//!
//! The capture mirrors the gatehouse capture's discipline: the
//! capture side may run conditions (CAPTURE TOOLING ONLY); replay
//! consumes only the flat [`PhysicsInput`] records. The mid-course
//! save/restore battery exercises the dynamics wire form through
//! the session's own surface — the save mid-contact, the restore
//! into a fresh session (re-derived to the same point through the
//! deterministic prefix — the replay pillar), and the continuation
//! identical at every checkpoint.

use std::time::Duration;

use engine_core::behavior::{self, Behavior, Replay, ReplayDivergence};
use engine_core::{Fingerprinter, MoveIntent};

use crate::app::play::PlaySession;

/// The physics behavior's own state-encoding tag, inside the generic
/// replay domain. New and separate — it reinterprets no historical
/// fingerprint domain.
pub const PHYSICS_BEHAVIOR_DOMAIN: &str = "engine-slice/physics-behavior/1";

/// The course's authored crate placement: directly ahead of the
/// reference room's player spawn, the push line running clear to the
/// back wall — the room the author sees is the room that plays.
pub const COURSE_CRATE_TRANSLATION: [f32; 3] = [0.0, 0.0, -1.0];

/// One 60 Hz movement tick's period — the exact nanosecond logical
/// time the driver's own accounting uses (one frame of exactly this
/// length grants exactly one tick from an empty accumulator).
const TICK_PERIOD_NS: u64 = 16_666_666;

/// The physics course's complete per-tick input record: the play
/// loop's movement intent (the course uses no look, jump, or camera
/// commands — the movement surface is the whole course).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PhysicsInput {
    pub intent: MoveIntent,
}

/// The push-the-crate course as a Rust-native behavior: the real
/// [`PlaySession`] (the normal play loop) stepping one authoritative
/// tick per input.
pub struct PhysicsBehavior {
    pub session: PlaySession,
}

impl PhysicsBehavior {
    /// The course behavior over a session derived from the authored
    /// crate translation.
    pub fn new(crate_translation: [f32; 3]) -> Self {
        Self {
            session: PlaySession::start(crate_translation),
        }
    }

    /// The course behavior at the course's own authored placement.
    pub fn new_course() -> Self {
        Self::new(COURSE_CRATE_TRANSLATION)
    }

    /// One authoritative tick through the normal play loop.
    fn tick(&mut self, intent: MoveIntent) {
        self.session
            .frame(Duration::from_nanos(TICK_PERIOD_NS), intent);
    }
}

impl Default for PhysicsBehavior {
    fn default() -> Self {
        Self::new_course()
    }
}

impl Behavior for PhysicsBehavior {
    type Input = PhysicsInput;

    fn step(&mut self, input: &PhysicsInput) {
        self.tick(input.intent);
    }

    fn fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str(PHYSICS_BEHAVIOR_DOMAIN);

        // The authoritative player side: the tick accounting and the
        // player state (the readout's own snapshot fields, in readout
        // order — phase, tick, outstanding, state).
        let readout = self.session.readout();
        fp.write_u8(match readout.phase {
            crate::app::play::PlayPhase::Running => 1,
            crate::app::play::PlayPhase::Paused => 2,
        });
        fp.write_u64(readout.tick);
        fp.write_u64(readout.outstanding);
        let player = readout.player;
        for component in player.position {
            fp.write_u32(component.to_bits());
        }
        for component in player.velocity {
            fp.write_u32(component.to_bits());
        }
        fp.write_u32(player.yaw.to_bits());
        fp.write_u32(player.pitch.to_bits());
        fp.write_u8(u8::from(player.on_ground));
        fp.write_u8(match player.camera_mode {
            engine_core::CameraMode::FirstPerson => 1,
            engine_core::CameraMode::ThirdPerson => 2,
        });

        // The player trace digest (every executed tick so far).
        fp.write_str(&self.session.fingerprint_hex());

        // The crate: the WHOLE future-influencing dynamics state —
        // every body (id, geometry, velocity, material, sleep) and
        // the tick accounting (the module's own encoding, under its
        // own domain tag; the live contact set is a derived per-step
        // view the module deliberately keeps fingerprint-invisible).
        self.session.dynamics().write_fingerprint(fp);
    }
}

fn idle() -> MoveIntent {
    MoveIntent::default()
}

fn forward() -> MoveIntent {
    MoveIntent {
        forward: 1,
        ..idle()
    }
}

/// The capture-side course recorder. Conditions here are CAPTURE
/// tooling only; the replay path never sees them.
struct PhysicsCapture {
    behavior: PhysicsBehavior,
    inputs: Vec<PhysicsInput>,
}

impl PhysicsCapture {
    fn new() -> Self {
        Self {
            behavior: PhysicsBehavior::new_course(),
            inputs: Vec::new(),
        }
    }

    fn tick(&mut self, intent: MoveIntent) {
        self.inputs.push(PhysicsInput { intent });
        self.behavior.tick(intent);
    }

    fn run_until(
        &mut self,
        intent: MoveIntent,
        condition: impl Fn(&PhysicsBehavior) -> bool,
        label: &str,
    ) {
        for _ in 0..3_000 {
            if condition(&self.behavior) {
                return;
            }
            self.tick(intent);
        }
        panic!("the physics capture stalled at '{label}'");
    }

    fn finish(self) -> Vec<PhysicsInput> {
        assert!(
            self.behavior.session.dynamics().bodies()[0].asleep(),
            "the course ends with the crate asleep"
        );
        assert!(
            self.behavior.session.crate_translation()[2] < COURSE_CRATE_TRANSLATION[2] - 0.5,
            "the course pushed the crate clear across the room"
        );
        self.inputs
    }
}

/// Captures the push-the-crate physics course as a flat per-tick
/// input sequence: settle, walk in (the engagement), push the crate
/// across the room (the wake and the sustained push), release (the
/// friction slide), and the settling to sleep; then a second brief
/// push (the sleeping island woken on impulse) and the final settle.
/// The result is deterministic and replays without any of these
/// conditions.
pub fn capture_physics_inputs() -> Vec<PhysicsInput> {
    let mut capture = PhysicsCapture::new();

    // 1. Settle onto the walking surface.
    capture.run_until(idle(), |b| b.session.readout().player.on_ground, "settle");

    // 2. Walk in and engage: push until the crate has crossed most
    //    of the room (the crate moves at the player's pace).
    capture.run_until(
        forward(),
        |b| b.session.crate_translation()[2] < COURSE_CRATE_TRANSLATION[2] - 0.9,
        "push the crate across the room",
    );

    // 3. Release: stop walking; the crate slides to rest on the
    //    ground friction and its island sleeps.
    capture.run_until(
        idle(),
        |b| b.session.dynamics().bodies()[0].asleep(),
        "the released crate slides to rest and sleeps",
    );

    // 4. The wake: push again — the sleeping island wakes on the
    //    impulse and the push resumes.
    capture.run_until(
        forward(),
        |b| {
            !b.session.dynamics().bodies()[0].asleep()
                && b.session.crate_translation()[2] < COURSE_CRATE_TRANSLATION[2] - 1.0
        },
        "the second push wakes the sleeping crate",
    );

    // 5. Final release and settle (plus five settling ticks).
    capture.run_until(
        idle(),
        |b| b.session.dynamics().bodies()[0].asleep(),
        "the final settle",
    );
    for _ in 0..5 {
        capture.tick(idle());
    }

    capture.finish()
}

/// Replays a captured physics course twice from fresh behaviors and
/// returns the verified per-tick record.
pub fn replay_physics_inputs(inputs: &[PhysicsInput]) -> Result<Replay, ReplayDivergence> {
    behavior::verify_replay(inputs, PhysicsBehavior::new_course)
}

/// Captures and verifies the physics course in one call.
pub fn verify_physics_replay() -> Result<Replay, ReplayDivergence> {
    replay_physics_inputs(&capture_physics_inputs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::behavior::{self, Behavior};

    /// THE SEAM CONTRACT, R4-1c LEG: the captured push-the-crate
    /// course, replayed twice from fresh behaviors, must produce
    /// byte-identical per-tick fingerprints at every tick — the
    /// player state, the tick accounting, AND the whole
    /// future-influencing dynamics state inside one digest (the
    /// derived per-step contact set rides the module's matched-step
    /// accessor comparisons, never the digest — the wire-invisible
    /// law). The course itself is real: the crate pushed clear
    /// across the room, slept, was woken by the second push, and
    /// slept again.
    #[test]
    fn the_physics_course_replays_byte_identically() {
        let inputs = capture_physics_inputs();
        assert!(
            inputs.len() > 100,
            "the capture is a real course run ({} ticks)",
            inputs.len()
        );
        assert!(
            inputs.iter().any(|input| input.intent.forward == 1),
            "the capture carries the walking legs"
        );

        let mut first_behavior = PhysicsBehavior::new_course();
        let first = behavior::replay(&mut first_behavior, &inputs);
        let mut second_behavior = PhysicsBehavior::new_course();
        let second = behavior::replay(&mut second_behavior, &inputs);
        assert_eq!(first, second, "both runs' per-tick fingerprints agree");

        let verified = behavior::verify_replay(&inputs, PhysicsBehavior::new_course)
            .expect("a deterministic behavior must verify");
        assert_eq!(verified, first, "the verifier returns the first run");
        assert_eq!(
            verified.ticks().len(),
            inputs.len(),
            "one fingerprint per captured input tick"
        );
        // The course's end state: the crate slept again after the
        // wake push, pushed clear across the room.
        assert!(first_behavior.session.dynamics().bodies()[0].asleep());
        assert_eq!(
            first_behavior.session.dynamics().bodies()[0].velocity(),
            [0.0, 0.0, 0.0]
        );
        assert!(
            first_behavior.session.crate_translation()[2] < COURSE_CRATE_TRANSLATION[2] - 0.5,
            "the crate crossed the room"
        );
        // The waking leg is inside the record: some checkpoint
        // carries an awake, moving crate after a sleeping one.
        let fingerprints: Vec<u64> = verified.ticks().iter().map(|t| t.fingerprint).collect();
        assert!(
            fingerprints.windows(2).any(|w| w[0] != w[1]),
            "the course's state evolved across ticks"
        );
    }

    /// STATE/CONTACTS AT EVERY CHECKPOINT: two independent runs of the
    /// captured course agree on the derived per-step contact set at
    /// every tick (the plan's cross-platform checkpoint comparison
    /// form — the contact set is fingerprint-invisible by design, so
    /// it is compared through its own accessor at matched steps).
    #[test]
    fn the_course_contacts_replay_identically_at_every_checkpoint() {
        let inputs = capture_physics_inputs();
        let mut first = PhysicsBehavior::new_course();
        let mut second = PhysicsBehavior::new_course();
        let mut saw_contact = false;
        for (tick, input) in inputs.iter().enumerate() {
            first.step(input);
            second.step(input);
            let a = first.session.dynamics().contacts();
            let b = second.session.dynamics().contacts();
            saw_contact |= !a.is_empty();
            assert_eq!(a, b, "tick {tick}: the contact sets agree");
        }
        assert!(saw_contact, "the course really exercised live contacts");
    }

    /// THE MID-COURSE SAVE AND RESTART: the dynamics state saved
    /// mid-push (velocity nonzero, contacts live) restores into a
    /// fresh behavior — re-derived to the same point through the
    /// deterministic prefix, the replay pillar — and the continuation
    /// is checkpoint-identical to the uninterrupted run at EVERY
    /// tick. This is the R4-1c restart cell at the seam: the save is
    /// the session's own wire surface.
    #[test]
    fn the_mid_course_save_restores_and_continues_identically() {
        let inputs = capture_physics_inputs();
        // The snapshot point: mid-push (the first forward leg, past
        // the engagement, the crate moving).
        let split = inputs
            .iter()
            .position(|input| input.intent.forward == 1)
            .expect("the course has a walking leg")
            + 45;
        assert!(
            inputs[split].intent.forward == 1,
            "the split sits inside the walking leg"
        );

        // The uninterrupted run's whole checkpoint record.
        let mut uninterrupted = PhysicsBehavior::new_course();
        let whole = behavior::replay(&mut uninterrupted, &inputs);
        let expected: Vec<(u64, u64)> = whole
            .ticks()
            .iter()
            .skip(split)
            .map(|t| (t.tick, t.fingerprint))
            .collect();

        // The fresh behavior: re-derive the prefix, save mid-contact,
        // restore, continue.
        let mut original = PhysicsBehavior::new_course();
        for input in &inputs[..split] {
            original.step(input);
        }
        let body = &original.session.dynamics().bodies()[0];
        assert!(
            body.velocity()[2] < -0.5,
            "the snapshot is mid-push (got {})",
            body.velocity()[2]
        );
        assert!(
            !original.session.dynamics().contacts().is_empty(),
            "the snapshot is mid-contact"
        );
        let saved = original.session.dynamics_state();

        let mut restored = PhysicsBehavior::new_course();
        for input in &inputs[..split] {
            restored.step(input);
        }
        restored
            .session
            .restore_dynamics_state(&saved)
            .expect("the saved state re-admits");
        let mut continued = Vec::new();
        for (n, input) in inputs[split..].iter().enumerate() {
            restored.step(input);
            // The replay domain's own per-tick digest form (the same
            // construction `behavior::replay` applies: the domain
            // tag, the tick number, then the behavior state).
            let mut fp = Fingerprinter::new();
            fp.write_str(engine_core::behavior::BEHAVIOR_REPLAY_DOMAIN);
            fp.write_u64(split as u64 + n as u64 + 1);
            restored.fingerprint(&mut fp);
            continued.push(fp.finish());
        }
        assert_eq!(
            continued,
            expected.iter().map(|(_, fp)| *fp).collect::<Vec<_>>(),
            "the restored continuation is identical at EVERY checkpoint"
        );
    }

    /// STOPPING AND RESTARTING: dropping the behavior (stopping the
    /// play session) and building a fresh one from the SAME authored
    /// translation re-derives the crate at its authored spot — the
    /// runtime instance never touched the authored room — and the
    /// same course replays byte-identically (the restart identity at
    /// the seam; the hub battery proves the store side, and the
    /// session's structural isolation — the translation BY VALUE, no
    /// project reference — is what composes them).
    #[test]
    fn stopping_and_restarting_replays_the_authored_course_identically() {
        let inputs = capture_physics_inputs();
        let mut first = PhysicsBehavior::new_course();
        let first_run = behavior::replay(&mut first, &inputs);
        // The pushed end state (the runtime instance diverged).
        assert!(first.session.crate_translation()[2] < COURSE_CRATE_TRANSLATION[2] - 0.5);
        // STOP: drop the session; the fresh behavior's crate is back
        // at the AUTHORED translation.
        let mut second = PhysicsBehavior::new_course();
        assert_eq!(
            second.session.crate_translation(),
            COURSE_CRATE_TRANSLATION,
            "the fresh session's crate returns to the authored spot"
        );
        // RESTART: the same course, byte-identical.
        let second_run = behavior::replay(&mut second, &inputs);
        assert_eq!(first_run, second_run, "the restart replays identically");
    }

    /// THE FAIL-VISIBLE TEETH (the seam's own law, re-pinned at this
    /// consumer): a behavior whose state depends on something
    /// OUTSIDE the captured inputs is caught at the exact diverging
    /// tick — the dynamics state is inside the fingerprint, so an
    /// uncaptured physics input is as fail-visible as an uncaptured
    /// movement input.
    #[test]
    fn an_uncaptured_dynamics_input_is_fail_visible_at_the_diverging_tick() {
        use std::sync::atomic::{AtomicU64, Ordering};

        static UNCAPTURED: AtomicU64 = AtomicU64::new(0);

        // A behavior that mutates the crate's velocity from outside
        // the input record — the stand-in for any uncaptured physics
        // influence (a stray force, a script, a world edit).
        struct Leaky(PhysicsBehavior);
        impl Behavior for Leaky {
            type Input = PhysicsInput;

            fn step(&mut self, input: &PhysicsInput) {
                self.0.step(input);
                let n = UNCAPTURED.fetch_add(1, Ordering::Relaxed);
                if n == 40 {
                    // An uncaptured impulse: the crate's velocity
                    // doctored through the session's own save surface
                    // (the only route state can enter from outside
                    // the input record — the honest stand-in for any
                    // uncaptured physics influence).
                    let mut doctored = self.0.session.dynamics_state();
                    // The first body's velocity X follows the domain,
                    // version, watermark, tick, refusals, count, id,
                    // half extents, and center on the wire.
                    let at =
                        8 + "engine-core/dynamics-save/1".len() + 4 + 4 + 8 + 8 + 8 + 4 + 12 + 12;
                    doctored[at..at + 4].copy_from_slice(&2.5f32.to_bits().to_le_bytes());
                    self.0.session.restore_dynamics_state(&doctored).unwrap();
                }
            }

            fn fingerprint(&self, fp: &mut Fingerprinter) {
                self.0.fingerprint(fp);
            }
        }

        let inputs = capture_physics_inputs();
        let divergence = behavior::verify_replay(&inputs, || Leaky(PhysicsBehavior::new_course()))
            .expect_err("uncaptured state must not replay clean");
        assert_eq!(
            divergence.tick, 41,
            "the divergence surfaces at the tick after the uncaptured impulse"
        );
    }
}
