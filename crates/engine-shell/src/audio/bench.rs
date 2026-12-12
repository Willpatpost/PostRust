//! # dec2 W10 — the audio-callback HARNESS SURFACE
//! (dec2audit.md §8.2's missing "standalone audio callback timing
//! benchmark", §8.5's W10 row, §8.6-1's baseline/oracle layer)
//!
//! MEASUREMENT PLUMBING ONLY. This module exposes the REAL device
//! layer's producer/consumer pair — the same [`SharedAudio`] cell +
//! [`MixerCore`] mixer [`AudioDevice::try_new`] constructs — to the
//! standalone release harness (`scripts/perf-w10-audio-callback`,
//! the dec2 w2w5 wrapper precedent: its own workspace root under
//! `scripts/`, never a workspace member, so the root member list,
//! the clippy/fmt census, and the CI count census stay untouched).
//! Every method forwards to the identical production body; nothing
//! here runs on any product path, and no runtime behavior of the
//! device layer changes — the `pub(super)` relaxations in `device`
//! are compile-time visibility only, and the crate's public API
//! grows by exactly this module's re-exported names.
//!
//! WHY A SEAM AT ALL (the documented choice, finding 11's precedent
//! inverted to a release harness): SDL's audio thread is the only
//! production caller of the callback body, and this pod has no
//! audio hardware — the real-device callback-timing arm is
//! OWNER-RIG (the manifest records it as such). What IS decidable
//! pod-side, env-free, in the release profile: the callback body's
//! COST DISTRIBUTION and its counters, driven through the same
//! boolean sink the in-file device tests use
//! ([`MixerCore::run_callback`] with `put` standing in for
//! `AudioStream::put_data_i16` — the identical code SDL's audio
//! thread runs, minus SDL itself). The debug-only device battery
//! proves the invariants; this surface lets the release harness
//! MEASURE the distributions, drops/deferrals, voice counts, and
//! allocations the W10 row names, under the host-allocation
//! counting allocator installed in the HARNESS process (never the
//! product binary's).
//!
//! The SPSC shape is preserved by construction: the harness holds
//! [`AudioCallbackBench`] on its measuring thread (the consumer,
//! `run_callback`) while a contender thread may hold an
//! [`AudioSubmitHandle`] (the producer, `submit` — an empty batch
//! takes and releases the same command lock, the real contention
//! the drain's `try_lock` must survive).

use std::sync::Arc;

use engine_core::audio_triggers::SoundTrigger;

use super::Listener;
use super::device::{MixerCore, SharedAudio};

/// The mix chunk and ring bounds the harness sizes its request
/// ladder and overflow batches with — the REAL device-layer bounds,
/// re-exported so the harness never restates them (they are `pub`
/// in the private `device` module and reach the crate boundary only
/// through this module's own re-export in `audio`).
pub use super::device::{MIX_CHUNK_FRAMES, TRIGGER_QUEUE_CAPACITY};

/// The real mixer + command cell, constructed exactly as the device
/// open constructs them (minus the SDL stream): the harness's
/// consumer handle. `run_callback` is the production callback body;
/// `stats` is the production counter read.
pub struct AudioCallbackBench {
    mixer: MixerCore,
    shared: Arc<SharedAudio>,
}

impl Default for AudioCallbackBench {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioCallbackBench {
    /// Constructs the real pair (the same construction
    /// [`AudioDevice::try_new`](crate::audio::AudioDevice::try_new) performs after its device checks:
    /// `SharedAudio::new` + `MixerCore::new` with the
    /// Arc-shared cell).
    pub fn new() -> AudioCallbackBench {
        let shared = Arc::new(SharedAudio::new());
        AudioCallbackBench {
            mixer: MixerCore::new(Arc::clone(&shared)),
            shared,
        }
    }

    /// THE ATOMIC PUBLICATION (the producer side, main-thread shape):
    /// forwards to the real `SharedAudio::submit` — one lock
    /// acquisition, the bounded admitted-prefix copy, the refused
    /// tail accounted fail-visibly in `triggers_dropped`.
    pub fn submit(&self, triggers: &[SoundTrigger], listener: Listener) {
        self.shared.submit(triggers, listener);
    }

    /// A producer-only handle for the contention arm: shares the
    /// real command cell (an empty `submit` takes and releases the
    /// same command lock — the contender the device tests hammer
    /// with, expressed through the real publication path so the
    /// drain's `try_lock` deferral is exercised by production code).
    pub fn submit_handle(&self) -> AudioSubmitHandle {
        AudioSubmitHandle {
            shared: Arc::clone(&self.shared),
        }
    }

    /// THE CALLBACK BODY (the consumer side, the audio-thread shape):
    /// the identical `run_callback` SDL's audio thread runs — drain
    /// with `try_lock`, bounded multi-chunk mixing through the
    /// pre-allocated scratch, the fail-visible counters — with the
    /// caller's boolean sink standing in for the device stream.
    /// Synchronous: the harness times each invocation from outside.
    pub fn run_callback(&mut self, requested: i32, put: &mut dyn FnMut(&[i16]) -> bool) {
        self.mixer.run_callback(requested, put);
    }

    /// The production diagnostics read (the same seven counters
    /// [`AudioDevice::stats`](crate::audio::AudioDevice::stats) serves).
    pub fn stats(&self) -> super::AudioStats {
        self.shared.stats()
    }

    /// The audio state's counted residency (sources + pool +
    /// scratch + ring — constant after construction, §4.4).
    pub fn resident_bytes(&self) -> u64 {
        self.mixer.resident_bytes()
    }
}

/// The producer-side handle (see [`AudioCallbackBench::
/// submit_handle`]): `Send + Sync` because the cell is — the real
/// SPSC pairing, one producer thread against the harness's single
/// consumer thread.
pub struct AudioSubmitHandle {
    shared: Arc<SharedAudio>,
}

impl AudioSubmitHandle {
    /// The real atomic publication from any thread (the contention
    /// arm's empty-batch hammering and the deferral arm's live
    /// publications).
    pub fn submit(&self, triggers: &[SoundTrigger], listener: Listener) {
        self.shared.submit(triggers, listener);
    }
}
