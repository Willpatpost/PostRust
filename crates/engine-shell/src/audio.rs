//! The shell's two audio surfaces — ONE module, TWO capabilities
//! with independent consumers (the dec2 C4 first split, CD-02: the
//! register's §2.4 census row and the §2.5 F-28 dual-surface
//! finding; each submodule now changes for its own reasons, under
//! the second-consumer rule). Both submodules are PRIVATE: every
//! historical `engine_shell::audio::*` path is re-exported below,
//! so the split is invisible to every consumer.
//!
//! - `cue` — the Cycle 3 P2 one-shot cue surface: gameplay events
//!   routed to prebuilt procedural waveforms pushed through per-cue
//!   SDL streams (CA-22's bounded queue budget). Consumers: the
//!   gameplay demos (`combat_demo`, `encounter_demo` through
//!   `encounter_frame`) and the `tests/audio.rs` device-path smoke.
//! - `device` — the Era 2 package B part 2 SDL3 audio device layer:
//!   the trigger projection's owned mixer running on SDL's audio
//!   thread (the atomic publication, the bounded voice pool).
//!   Consumer: `corner_demo` alone.
//!
//! The module's former single-file header documentation moved with
//! its code: each submodule's own header carries its surface's
//! design record.

mod cue;
mod device;

pub use cue::{Audio, AudioStatus, CUES, Cue};
pub use device::{
    AudioDevice, AudioError, AudioStats, DEVICE_CHANNELS, DEVICE_SAMPLE_RATE, Listener,
    SOUND_CLASS_AMBIENCE, SOUND_CLASS_FOOTSTEP,
};
