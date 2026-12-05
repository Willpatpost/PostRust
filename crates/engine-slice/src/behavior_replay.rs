//! R4-1a — the Rust-native behavior seam's FIRST consumer: the
//! gatehouse's real gameplay loop, captured as flat per-tick inputs
//! and replayed through `engine_core::behavior` with per-tick
//! FNV-1a fingerprints. The sample project is the ladder's second
//! consumer; it is deliberately not part of this module.
//!
//! The capture below mirrors the existing scripted gatehouse course
//! (`playable_demo::run_playable_headless`): the same movement, E
//! edges, world swap, and goal contact, plus the one camera-mode
//! command the script performs between ticks. Replay itself executes
//! no script: it consumes only [`GatehouseInput`] records, and the
//! verifier runs that captured sequence through two fresh
//! [`GatehouseBehavior`] instances.

use engine_core::behavior::{self, Behavior, Replay, ReplayDivergence};
use engine_core::{CameraMode, Fingerprinter, MoveIntent, PlayerConfig};

use crate::playable_demo::PlayableDemo;

/// The concrete behavior's own state-encoding tag, inside the generic
/// replay domain.
pub const GATEHOUSE_BEHAVIOR_DOMAIN: &str = "engine-slice/gatehouse-behavior/1";

/// The gatehouse's complete per-tick input record.
///
/// `toggle_camera` is a command edge, not a held state: replay applies
/// it immediately before this tick's movement, matching the scripted
/// course's between-tick camera command and the live path's
/// toggle-before-advance order.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GatehouseInput {
    pub intent: MoveIntent,
    pub interact: bool,
    pub toggle_camera: bool,
}

/// The gatehouse gameplay loop as a Rust-native behavior: the real
/// [`PlayableDemo`] owns movement, the E-edge interaction, the gate
/// world swap, pickups, and goal contact.
pub struct GatehouseBehavior {
    pub demo: PlayableDemo,
}

impl GatehouseBehavior {
    pub fn new() -> Self {
        Self {
            demo: PlayableDemo::new(),
        }
    }
}

impl Default for GatehouseBehavior {
    fn default() -> Self {
        Self::new()
    }
}

fn write_f32(fp: &mut Fingerprinter, value: f32) {
    fp.write_u32(value.to_bits());
}

fn write_vec3(fp: &mut Fingerprinter, value: [f32; 3]) {
    for component in value {
        write_f32(fp, component);
    }
}

fn write_bool(fp: &mut Fingerprinter, value: bool) {
    fp.write_u8(u8::from(value));
}

fn write_config(fp: &mut Fingerprinter, config: &PlayerConfig) {
    write_f32(fp, config.walk_speed);
    write_f32(fp, config.sprint_speed);
    write_f32(fp, config.gravity);
    write_f32(fp, config.jump_speed);
    write_f32(fp, config.terminal_fall);
    write_f32(fp, config.height);
    write_f32(fp, config.radius);
    write_f32(fp, config.eye_height);
    write_f32(fp, config.tp_distance);
    write_f32(fp, config.tp_lift);
    write_f32(fp, config.tp_min_distance);
    write_f32(fp, config.pitch_limit);
    write_f32(fp, config.step_height);
}

impl Behavior for GatehouseBehavior {
    type Input = GatehouseInput;

    fn step(&mut self, input: &GatehouseInput) {
        if input.toggle_camera {
            self.demo.driver.state_mut().toggle_camera_mode();
        }
        self.demo.tick(input.intent, input.interact);
    }

    fn fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str(GATEHOUSE_BEHAVIOR_DOMAIN);

        // Logical tick accounting and the authoritative player state.
        let driver = &self.demo.driver;
        fp.write_u64(self.demo.tick_index());
        fp.write_u64(driver.ticks_due_total());
        fp.write_u64(driver.executed_ticks_total());
        fp.write_u64(driver.outstanding_ticks());
        fp.write_u64(driver.refused_steps());
        let state = driver.state();
        write_vec3(fp, state.position);
        write_vec3(fp, state.velocity);
        write_f32(fp, state.yaw);
        write_f32(fp, state.pitch);
        write_bool(fp, state.on_ground);
        fp.write_u8(match state.camera_mode {
            CameraMode::FirstPerson => 1,
            CameraMode::ThirdPerson => 2,
        });
        write_config(fp, driver.config());

        // The collision world is behavior state too: the switch's
        // world swap (gate removed) must be part of the replay.
        let world = driver.world();
        fp.write_usize(world.colliders().len());
        for collider in world.colliders() {
            write_vec3(fp, collider.min);
            write_vec3(fp, collider.max);
        }
        fp.write_usize(world.rotated().len());
        for collider in world.rotated() {
            write_vec3(fp, collider.center());
            write_vec3(fp, collider.half());
            write_f32(fp, collider.yaw());
        }
        match world.bounds() {
            Some(bounds) => {
                fp.write_u8(1);
                write_vec3(fp, bounds.min);
                write_vec3(fp, bounds.max);
            }
            None => fp.write_u8(0),
        }
        write_bool(fp, world.bounds_refused());
        write_f32(fp, world.ground_y());

        // The gameplay state and its visible event record.
        let gatehouse = &self.demo.gatehouse;
        write_bool(fp, gatehouse.switch_on);
        for collected in gatehouse.pickups {
            write_bool(fp, collected);
        }
        match gatehouse.complete {
            Some(tick) => {
                fp.write_u8(1);
                fp.write_u64(tick);
            }
            None => fp.write_u8(0),
        }
        fp.write_usize(gatehouse.events.len());
        for (tick, line) in &gatehouse.events {
            fp.write_u64(*tick);
            fp.write_str(line);
        }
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

fn strafe_right() -> MoveIntent {
    MoveIntent {
        strafe: 1,
        ..idle()
    }
}

fn strafe_left() -> MoveIntent {
    MoveIntent {
        strafe: -1,
        ..idle()
    }
}

/// The capture-side script recorder. Conditions here are CAPTURE
/// tooling only; the replay path never sees them.
struct GatehouseCapture {
    demo: PlayableDemo,
    inputs: Vec<GatehouseInput>,
    camera_toggle_pending: bool,
}

impl GatehouseCapture {
    fn new() -> Self {
        Self {
            demo: PlayableDemo::new(),
            inputs: Vec::new(),
            camera_toggle_pending: false,
        }
    }

    fn tick(&mut self, intent: MoveIntent, interact: bool) {
        self.inputs.push(GatehouseInput {
            intent,
            interact,
            toggle_camera: std::mem::take(&mut self.camera_toggle_pending),
        });
        self.demo.tick(intent, interact);
    }

    fn toggle_camera(&mut self) {
        assert!(
            !self.camera_toggle_pending,
            "one camera command may be pending between ticks"
        );
        self.camera_toggle_pending = true;
        self.demo.driver.state_mut().toggle_camera_mode();
    }

    fn run_until(
        &mut self,
        intent: MoveIntent,
        condition: impl Fn(&PlayableDemo) -> bool,
        label: &str,
    ) {
        for _ in 0..3_000 {
            if condition(&self.demo) {
                return;
            }
            self.tick(intent, false);
        }
        panic!("the gatehouse capture stalled at '{label}'");
    }

    fn finish(self) -> Vec<GatehouseInput> {
        assert!(
            !self.camera_toggle_pending,
            "the capture ended with an unapplied camera command"
        );
        assert!(self.demo.gatehouse.switch_on, "the switch opened the gate");
        assert_eq!(
            self.demo.gatehouse.collected_count(),
            3,
            "the capture collects all three pickups"
        );
        assert!(
            self.demo.gatehouse.complete.is_some(),
            "the capture reaches goal-pad contact"
        );
        self.inputs
    }
}

/// Captures the existing scripted gatehouse course as a flat per-tick
/// input sequence. The result is deterministic and can be replayed
/// without running any of these conditions.
pub fn capture_gatehouse_inputs() -> Vec<GatehouseInput> {
    let mut capture = GatehouseCapture::new();

    // 1. Settle to the courtyard ground.
    capture.run_until(idle(), |demo| demo.driver.state().on_ground, "settle");

    // 2. Climb the staircase and cross to the switch.
    capture.run_until(
        forward(),
        |demo| demo.driver.state().position[2] <= -4.4,
        "approach the switch",
    );
    capture.tick(idle(), true);

    // 3. Third person for the corridor (the script's camera command).
    capture.toggle_camera();

    // 4. Detour around the switch pillar, walk off the platform, land.
    capture.run_until(
        strafe_left(),
        |demo| demo.driver.state().position[0] <= -0.5,
        "detour past the switch pillar",
    );
    capture.run_until(
        forward(),
        |demo| demo.driver.state().position[2] <= -7.2,
        "reach the platform edge",
    );
    capture.run_until(idle(), |demo| demo.driver.state().on_ground, "land");

    // 5. Through the lintel and pickup 1.
    capture.run_until(
        forward(),
        |demo| demo.driver.state().position[2] <= -14.7,
        "reach the lintel",
    );
    capture.run_until(
        forward(),
        |demo| demo.driver.state().position[2] <= -15.5,
        "reach pickup 1",
    );
    capture.tick(idle(), true);

    // 6. Cross the occluder's line, strafe past it, then pickups 2/3.
    capture.run_until(
        forward(),
        |demo| demo.driver.state().position[2] <= -16.0,
        "close on the occluder",
    );
    capture.run_until(
        strafe_right(),
        |demo| demo.driver.state().position[0] >= 0.8,
        "strafe past the occluder",
    );
    capture.run_until(
        forward(),
        |demo| demo.driver.state().position[2] <= -16.4,
        "reach pickup 2",
    );
    capture.tick(idle(), true);
    capture.run_until(
        forward(),
        |demo| demo.driver.state().position[2] <= -17.9,
        "reach pickup 3",
    );
    capture.tick(idle(), true);

    // 7. The goal-pad contact, plus the script's five settling ticks.
    capture.run_until(
        forward(),
        |demo| demo.gatehouse.complete.is_some(),
        "reach the goal",
    );
    for _ in 0..5 {
        capture.tick(idle(), false);
    }

    capture.finish()
}

/// Replays a captured sequence twice from fresh gatehouse behaviors
/// and returns the verified per-tick record.
pub fn replay_gatehouse_inputs(inputs: &[GatehouseInput]) -> Result<Replay, ReplayDivergence> {
    behavior::verify_replay(inputs, GatehouseBehavior::new)
}

/// Captures and verifies the gatehouse course in one call.
pub fn verify_gatehouse_replay() -> Result<Replay, ReplayDivergence> {
    replay_gatehouse_inputs(&capture_gatehouse_inputs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::Fingerprinter;
    use engine_core::behavior::{self, Behavior};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn captured_inputs() -> Vec<GatehouseInput> {
        capture_gatehouse_inputs()
    }

    /// THE SEAM CONTRACT: the captured gatehouse input sequence,
    /// replayed twice from fresh behavior instances, must produce
    /// byte-identical per-tick fingerprints at every tick. This is
    /// the seam's first consumer — the replay fixture.
    #[test]
    fn the_gatehouse_capture_replays_byte_identically() {
        let inputs = captured_inputs();
        assert!(inputs.len() > 100, "the capture is a real course run");
        assert!(
            inputs.iter().any(|input| input.interact),
            "the capture carries the interaction edges"
        );
        assert_eq!(
            inputs.iter().filter(|input| input.interact).count(),
            4,
            "one E edge for the switch and one for each pickup"
        );
        assert_eq!(
            inputs.iter().filter(|input| input.toggle_camera).count(),
            1,
            "the scripted third-person command is captured, not re-scripted"
        );

        let mut first_behavior = GatehouseBehavior::new();
        let first = behavior::replay(&mut first_behavior, &inputs);
        let mut second_behavior = GatehouseBehavior::new();
        let second = behavior::replay(&mut second_behavior, &inputs);
        assert_eq!(first, second, "both runs' per-tick fingerprints agree");

        let verified = behavior::verify_replay(&inputs, GatehouseBehavior::new)
            .expect("a deterministic behavior must verify");
        assert_eq!(verified, first, "the verifier returns the first run");
        assert_eq!(
            verified.ticks().len(),
            inputs.len(),
            "one fingerprint per captured input tick"
        );
        assert!(
            verified
                .ticks()
                .iter()
                .enumerate()
                .all(|(index, tick)| tick.tick == index as u64 + 1),
            "tick numbers are 1-based (0 is the initial-state fingerprint)"
        );
        assert_eq!(
            first_behavior.demo.driver.trace_fingerprint_hex(),
            "8f6b490648326d26",
            "the capture drives the same real course as the frozen gatehouse trace"
        );
        assert!(
            first_behavior.demo.gatehouse.complete.is_some(),
            "the capture reaches the goal-pad contact trigger"
        );
        assert!(
            first_behavior.demo.gatehouse.switch_on,
            "the switch opened the gate"
        );
        assert_eq!(
            first_behavior.demo.gatehouse.collected_count(),
            3,
            "all three pickups are collected"
        );
        let events = &first_behavior.demo.gatehouse.events;
        assert_eq!(events.len(), 5, "switch, three pickups, and the goal");
        assert_eq!(events[0].1, "switch toggled — the gate opens");
        assert_eq!(events[1].1, "pickup 1 collected (1/3)");
        assert_eq!(events[2].1, "pickup 2 collected (2/3)");
        assert_eq!(events[3].1, "pickup 3 collected (3/3)");
        assert!(
            events[4].1.starts_with("GOAL — scenario complete ("),
            "the goal event carries the completion evidence"
        );
        assert_eq!(
            Some(events[4].0),
            first_behavior.demo.gatehouse.complete,
            "the goal event is stamped with the completion tick"
        );
    }

    /// THE FAIL-VISIBLE TEETH: a behavior whose state depends on
    /// something OUTSIDE the captured inputs must be caught by the
    /// verifier, at the exact tick the observation diverges — never
    /// silently accepted.
    #[test]
    fn uncaptured_state_is_fail_visible_at_the_diverging_tick() {
        static UNCAPTURED: AtomicU64 = AtomicU64::new(0);

        struct Leaky(u64);
        impl Behavior for Leaky {
            type Input = ();

            fn step(&mut self, _input: &()) {
                self.0 = UNCAPTURED.fetch_add(1, Ordering::Relaxed) + 1;
            }

            fn fingerprint(&self, fp: &mut Fingerprinter) {
                fp.write_u64(self.0);
            }
        }

        let divergence = behavior::verify_replay(&[(), (), ()], || Leaky(0))
            .expect_err("uncaptured state must not replay clean");
        assert_eq!(divergence.tick, 1, "the first step observes the leak");
        assert_ne!(
            divergence.expected, divergence.actual,
            "the typed divergence carries both fingerprints"
        );

        // The same verifier also catches a DIVERGENT INITIAL STATE,
        // reported at tick 0 (the initial-state fingerprint).
        let mut builds = 0u64;
        let initial = behavior::verify_replay(&[()], || {
            builds += 1;
            Leaky(builds)
        })
        .expect_err("a different initial state must not replay clean");
        assert_eq!(initial.tick, 0, "0 names the initial-state fingerprint");
    }
}
