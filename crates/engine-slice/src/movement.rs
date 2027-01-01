//! Player movement policy shared by project Play, replay and demos.
//! The campaign scheduler has a separate rate and accumulator.

use engine_core::PlayerConfig;

/// Fixed movement steps per second. Replay headers and pose sampling
/// use this same clock even when a frame consumes several steps.
pub const MOVEMENT_HZ: u32 = 60;

/// Radians per pixel before user sensitivity scaling.
pub const LOOK_SENSITIVITY: f32 = 0.0025;

/// Reference room tuning. Street and gatehouse callers opt into step-up.
pub fn player_config() -> PlayerConfig {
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
