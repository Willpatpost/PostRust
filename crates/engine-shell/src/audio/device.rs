//! # Era 2 package B part 2 — the SDL3 AUDIO DEVICE LAYER
//! (the vertical slice's §2.1 device I/O, under the map's law)
//!
//! [`AudioDevice`] (beside the cue surface, in the sibling `cue`
//! submodule) is the deterministic audio
//! cores' device boundary: the trigger projection's output
//! (`engine_core::audio_triggers::SoundTrigger`) becomes audible
//! through an owned mixer running on SDL3's audio thread. The design
//! follows `docs/AUDIO-SUBSYSTEM-MAP.md` exactly (swept 2026-11-28;
//! recoverable at `ba46501`):
//!
//! - **Stream get-callback, not push:** the device opens through
//!   SDL3's `SDL_OpenAudioDeviceStream` callback model (the sdl3
//!   crate's `AudioSubsystem::open_playback_stream` +
//!   [`sdl3::audio::AudioCallback`] safe wrapper — the workspace
//!   denies `unsafe_code`, and this layer owns none). SDL calls the
//!   mixer on ITS audio thread with the exact amount it needs; the
//!   application never pushes or polls. The app-side stream format is
//!   48 kHz stereo S16 — the documented constants matching
//!   `audio_synth`'s pinned i16 output and `audio_mix::to_i16`'s
//!   boundary (SDL converts to whatever the hardware provides).
//! - **The audio-thread allocation law (§1.2):** the callback mixes
//!   into PRE-ALLOCATED buffers only — the fixed voice pool (the
//!   trigger projection's `TRIGGER_POOL_BOUND`), the f32 mix
//!   scratch, the i16 output scratch, and the resident bed PCM are
//!   all built at construction (asset time, where allocation is
//!   legal). The callback allocates nothing on the Rust side (the
//!   in-file test seam MEASURES this under contention and across
//!   multi-chunk requests, through the identical callback body with
//!   a test sink; the one boundary exception is SDL's own
//!   error-string construction inside the pinned sdl3 crate on a
//!   REJECTED write — failure path only, stated at the sink). It
//!   waits on no lock (the command cell is drained with `try_lock`
//!   — a failed attempt defers the drain by one device period; it
//!   never blocks), and does bounded work (at most the fixed ring's
//!   worth of voice starts plus a fixed chunk of mixing per
//!   invocation).
//! - **The atomic publication (the finding-9 law):** the trigger
//!   batch and the listener snapshot publish TOGETHER, in ONE
//!   command-cell acquisition, and keep that association through
//!   the bounded queue — every drained trigger is spatialized
//!   against the listener it was published with (emission-time
//!   spatialization: the gains are fixed when the voice starts, so
//!   a transient can never spend its entire audible lifetime on the
//!   wrong side of a turned camera, and a callback that drains two
//!   batched frames never collapses both onto the latest listener).
//! - **Fail-visible counters (§4):** write rejections (the device
//!   stream refused a mixed chunk — SDL plays silence for the
//!   shortfall; NOT a device-underrun count — SDL's callback API
//!   does not expose actual underruns), the callback count and the
//!   worst callback cost in nanoseconds (the separate timing
//!   metrics), the live voice count, voice steals, dropped
//!   triggers, and listener-path non-finite refusals (CD-03, dec2
//!   F-08: a poisoned camera/pose feed is refused to the mixer
//!   math's guarded center/no-attenuation answers and counted —
//!   the voice stays audible, never a NaN gain) are Relaxed
//!   atomics — the truncation-counter pattern; [`AudioStats`]
//!   reads them.
//! - **Lazy + typed degradation (§1.5, §4.6):** [`AudioDevice::try_new`]
//!   runs when the application first asks for audio — never at
//!   startup — and a machine with no playback device gets
//!   [`AudioError::NoDevice`]: typed silence, no crash, no frame-path
//!   impact (the shell's dummy-driver precedent).

use std::fmt;
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use engine_core::audio_mix::{attenuation, mix_into, pan_from_listener, pan_gains, to_i16};
use engine_core::audio_synth::{synthesize_ambience_bed, synthesize_footstep};
use engine_core::audio_triggers::{SoundClass, SoundEmitter, SoundTrigger, TRIGGER_POOL_BOUND};
use engine_core::lod::LodLevel;

use crate::platform::Platform;
use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};

/// The device sample rate (Hz) — the documented constant: the rate
/// `audio_synth`'s digest pins and `audio_mix`'s i16 boundary are
/// measured at, so the synthesized PCM reaches the device unresampled
/// when the hardware matches (SDL's stream model converts otherwise).
pub const DEVICE_SAMPLE_RATE: i32 = 48_000;

/// The device channel count: stereo (the pan law's two outputs).
pub const DEVICE_CHANNELS: i32 = 2;

/// The vertical slice's sound-class vocabulary — the POLICY shared
/// between the demo's `ClassMapping` table (`audio_triggers`'s
/// engine/policy boundary: the engine carries classes as data) and
/// this layer's class→source table below.
pub const SOUND_CLASS_FOOTSTEP: SoundClass = 1;

/// The looping city-hum ambience bed's class.
pub const SOUND_CLASS_AMBIENCE: SoundClass = 2;

/// The footstep's synthesis seed (`audio_synth`'s digest-pin seed —
/// the same campaign sounds the same, forever).
const FOOTSTEP_SEED: u64 = 0x1234_5678;

/// The bed's synthesis seed (`audio_synth`'s digest-pin seed).
const BED_SEED: u64 = 0x9ABC_DEF0;

/// The bed's length in seconds (the pinned 2 s loop-clean bed).
const BED_SECONDS: u32 = 2;

/// The fixed voice count — the trigger projection's pool bound: at
/// most [`TRIGGER_POOL_BOUND`] sounds are ever concurrently audible
/// (bounded work BY CONSTRUCTION). A pool under pressure STEALS the
/// round-robin victim voice, counted fail-visibly — never a silent
/// drop, never unbounded growth.
const VOICE_COUNT: usize = TRIGGER_POOL_BOUND;

/// The trigger ring's capacity: four ticks at the pool bound. The
/// callback drains the whole ring every device period (tens of
/// milliseconds) while the projection fires at tick cadence, so a
/// full ring means the audio thread stopped draining — refused
/// fail-visibly in [`AudioStats::triggers_dropped`], never a silent
/// drop.
///
/// `pub` (still crate-external-invisible: `mod device` is private,
/// re-exported only through the harness surface) so the W10
/// measurement module can size its overflow batches with the REAL
/// ring bound instead of restating it.
pub const TRIGGER_QUEUE_CAPACITY: usize = TRIGGER_POOL_BOUND * 4;

/// The mix chunk: the fixed frame count one callback pass mixes per
/// iteration. Any SDL request size is served in whole chunks of at
/// most this many frames — the callback's work is bounded no matter
/// what the device asks for.
///
/// `pub` (still crate-external-invisible: `mod device` is private,
/// re-exported only through the harness surface) so the W10
/// measurement module can size its request ladder with the REAL
/// chunk bound instead of restating it.
pub const MIX_CHUNK_FRAMES: usize = 2048;

/// One resident synthesized source (the class→source table's target —
/// POLICY data: which sound class plays which PCM).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceSlot {
    Footstep,
    AmbienceBed,
}

impl SourceSlot {
    fn index(self) -> usize {
        match self {
            SourceSlot::Footstep => 0,
            SourceSlot::AmbienceBed => 1,
        }
    }
}

/// The class→source mapping (the vertical slice's POLICY table: the
/// footstep class plays the procedural footstep, the ambience class
/// plays the looping bed). Unmapped classes are silence — the
/// policy's table is authoritative (the trigger core's own law).
const CLASS_TO_SOURCE: [(SoundClass, SourceSlot); 2] = [
    (SOUND_CLASS_FOOTSTEP, SourceSlot::Footstep),
    (SOUND_CLASS_AMBIENCE, SourceSlot::AmbienceBed),
];

fn source_for_class(class: SoundClass) -> Option<SourceSlot> {
    CLASS_TO_SOURCE
        .iter()
        .find(|&&(mapped, _)| mapped == class)
        .map(|&(_, slot)| slot)
}

/// The listener snapshot the mixer pans and attenuates against —
/// supplied by the application (the camera/pose layer's data; the
/// `pan_from_listener` contract: PRE-NORMALIZED, ORTHOGONAL `forward`
/// and `right` — the caller owns normalization, it may use sqrt
/// there).
///
/// The falloff parameters are the slice's spatial POLICY, carried per
/// snapshot so the application owns them. The defaults: reference
/// distance 4 (a crowd-conversation reach) and rolloff 1 (the
/// inverse-distance law's classic slope — gain exactly 0.5 at double
/// the reference distance).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub right: [f32; 3],
    pub ref_distance: f32,
    pub rolloff: f32,
}

impl Default for Listener {
    fn default() -> Listener {
        Listener {
            position: [0.0, 0.0, 0.0],
            // The animation core's convention: +Z forward, +X right.
            forward: [0.0, 0.0, 1.0],
            right: [1.0, 0.0, 0.0],
            ref_distance: 4.0,
            rolloff: 1.0,
        }
    }
}

/// The typed device-layer refusal (the degradation gate's shape):
/// audio is NEVER a prerequisite — every variant degrades to silence,
/// and `NoDevice` is the deviceless-machine path the CI pod runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    /// No playback device exists (SDL enumerates zero — the
    /// deviceless pod's shape). The caller's answer is typed
    /// silence: print it, keep the frame.
    NoDevice,
    /// The audio subsystem refused to initialize, or a device
    /// exists but the callback stream could not be opened or
    /// started (SDL's reason carried — a rig/configuration failure
    /// worth seeing; degrades identically). SHELL-24 (nov29audit):
    /// the subsystem-init arm formerly folded into `NoDevice` and
    /// discarded SDL's reason string; it rides here so the reason
    /// is always carried.
    StreamOpen(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::NoDevice => write!(f, "no audio playback device"),
            AudioError::StreamOpen(reason) => {
                write!(f, "the audio subsystem or stream: {reason}")
            }
        }
    }
}

impl std::error::Error for AudioError {}

/// The fail-visible diagnostics the §4 gates read (the
/// truncation-counter pattern: every anomaly is COUNTED, never
/// swallowed). All counters are Relaxed atomics written on the audio
/// thread and read here — diagnostics, never synchronization.
///
/// WHAT EACH STAT MEANS, PRECISELY (the finding-11 naming
/// corrective): SDL's callback API does not expose actual device
/// underruns (periods where the hardware ran out of buffered
/// audio), so no counter here claims that name. `write_rejections`
/// counts what IS observable on our side of the boundary: mixed
/// chunks the device stream refused. `callbacks` and
/// `worst_callback_ns` are the separate timing/deadline metrics —
/// the worst cost is only meaningful against the invocation count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioStats {
    /// Callback invocations observed (the denominator behind
    /// `worst_callback_ns` — the deadline metric's context).
    pub callbacks: u64,
    /// Writes the device stream REFUSED (SDL's put returned an
    /// error): the rejected chunk's already-mixed audio is DROPPED —
    /// the device plays silence for those frames — and the callback
    /// stops submitting for that invocation; the next invocation
    /// mixes and submits afresh (the dropped frames are never
    /// re-submitted: their voices' cursors advanced when the chunk
    /// was rendered). This is a count of refused writes on OUR side
    /// of the device boundary, NOT of device underruns (SDL's
    /// callback API does not expose those). Zero across warmed
    /// frames is the §4.1 gate.
    pub write_rejections: u64,
    /// The worst (maximum) callback wall cost in nanoseconds — the
    /// §4.2 gate's tail metric, budgeted against the device period
    /// and read against [`AudioStats::callbacks`].
    pub worst_callback_ns: u64,
    /// Voices currently audible (the one-shot pool plus the bed, if
    /// playing).
    pub voices_active: u32,
    /// One-shot triggers that arrived while the voice pool was full —
    /// each stole the pool's next round-robin voice (bounded work
    /// guaranteed; the steal is the audible anomaly to see).
    pub voices_stolen: u64,
    /// Triggers refused because the ring was full — the audio thread
    /// had stopped draining (an engine bug, not a workload).
    pub triggers_dropped: u64,
    /// Voice starts whose listener-path spatialization inputs were
    /// non-finite (CD-03, dec2 F-08 — the owner-ruled hardening):
    /// the source position, the listener position or basis, the
    /// falloff parameters, or the derived Euclidean distance. Each
    /// is REFUSED to the mixer math's guarded answers (center pan,
    /// no attenuation — `audio_mix`'s entry-point guards), so the
    /// voice still plays, AUDIBLE and finite: never a propagating
    /// NaN gain pair, never the silent hole `to_i16`'s NaN
    /// saturation would leave. One count per refused voice start —
    /// the camera/pose layer that published the snapshot owns the
    /// fix; zero is the healthy shape.
    pub pans_refused: u64,
}

/// One queued command (the finding-9 atomic publication): a trigger
/// AND the listener snapshot it must be spatialized against, paired
/// at publication and kept together through the bounded queue. The
/// pair is plain `Copy` data, so the ring stays allocation-free on
/// both sides; the listener repeats within one batch (the
/// publication's snapshot), which is the documented cost of keeping
/// the association per-slot.
#[derive(Debug, Clone, Copy)]
struct QueuedSound {
    trigger: SoundTrigger,
    listener: Listener,
}

/// The command cell's payload: the bounded queue of
/// (trigger, listener) pairs (fixed slots, head/count indices — no
/// allocation on either side; the slots are overwritten in place).
/// There is deliberately NO separate "current listener" field: the
/// listener reaches the mixer ONLY as part of a publication, so a
/// trigger can never be drained against a listener from a different
/// frame.
struct SharedCommands {
    ring: Box<[QueuedSound; TRIGGER_QUEUE_CAPACITY]>,
    /// The oldest queued command's slot.
    head: usize,
    /// The queued command count (`head + count` is the next write).
    count: usize,
}

/// The audio-thread counters (Relaxed — fail-visible diagnostics,
/// never synchronization).
struct AudioCounters {
    callbacks: AtomicU64,
    write_rejections: AtomicU64,
    worst_callback_ns: AtomicU64,
    voices_active: AtomicU32,
    voices_stolen: AtomicU64,
    triggers_dropped: AtomicU64,
    /// CD-03's counted refusal: listener-path voice starts refused
    /// for non-finite spatialization inputs (see
    /// [`AudioStats::pans_refused`]).
    pans_refused: AtomicU64,
}

/// The ONE shared cell between the main thread (producer: triggers,
/// listener) and the audio thread (consumer: the callback): the
/// command mutex plus the counter block. The SPSC shape is by
/// construction — [`AudioDevice`] is the single producer and SDL's
/// single callback thread is the single consumer.
///
/// `pub(super)` (dec2 W10, dec2audit §8.2's missing standalone
/// audio-callback harness): the measurement-only `audio::bench`
/// submodule constructs this REAL producer/consumer pair directly —
/// the same construction [`AudioDevice::try_new`] performs — so the
/// release harness drives the identical callback body without a
/// device. Compile-time visibility only; `mod device` stays private,
/// so the crate's public API is unchanged and no production path is
/// touched.
pub(super) struct SharedAudio {
    commands: Mutex<SharedCommands>,
    counters: AudioCounters,
    /// CA-21's test-only operation counter: the loop iterations
    /// executed while HOLDING the command lock in `SharedAudio::
    /// submit` — the audit's lock-held-work measurement (the
    /// operation-count precedent: a test-only seam measuring the
    /// identical production code, like the host-allocation counter
    /// beside it). Test builds only; the production critical section
    /// carries no counter of its own.
    #[cfg(test)]
    submit_lock_iterations: AtomicU64,
}

impl SharedAudio {
    /// The fail-visible diagnostics read (§4's gates): the seven
    /// Relaxed loads. Shared by [`AudioDevice::stats`] (the device
    /// wrapper delegates here) and the W10 harness surface (dec2:
    /// one source of truth for the counter read).
    pub(super) fn stats(&self) -> AudioStats {
        let counters = &self.counters;
        AudioStats {
            callbacks: counters.callbacks.load(Ordering::Relaxed),
            write_rejections: counters.write_rejections.load(Ordering::Relaxed),
            worst_callback_ns: counters.worst_callback_ns.load(Ordering::Relaxed),
            voices_active: counters.voices_active.load(Ordering::Relaxed),
            voices_stolen: counters.voices_stolen.load(Ordering::Relaxed),
            triggers_dropped: counters.triggers_dropped.load(Ordering::Relaxed),
            pans_refused: counters.pans_refused.load(Ordering::Relaxed),
        }
    }

    /// Constructs the empty cell (the harness surface's entry: the
    /// same construction [`AudioDevice::try_new`] performs, exposed
    /// `pub(super)` so the W10 measurement module can pair it with
    /// [`MixerCore::new`] — see the struct's visibility note).
    pub(super) fn new() -> SharedAudio {
        // The ring's placeholder slot: an unmapped class (0), so even
        // a never-written slot drained by a bug is silence, not a
        // crash.
        let placeholder = QueuedSound {
            trigger: SoundTrigger {
                class: 0,
                emitter: SoundEmitter::World(0),
                position: [0.0; 3],
                tier: LodLevel::Full,
            },
            listener: Listener::default(),
        };
        SharedAudio {
            commands: Mutex::new(SharedCommands {
                ring: Box::new([placeholder; TRIGGER_QUEUE_CAPACITY]),
                head: 0,
                count: 0,
            }),
            counters: AudioCounters {
                callbacks: AtomicU64::new(0),
                write_rejections: AtomicU64::new(0),
                worst_callback_ns: AtomicU64::new(0),
                voices_active: AtomicU32::new(0),
                voices_stolen: AtomicU64::new(0),
                triggers_dropped: AtomicU64::new(0),
                pans_refused: AtomicU64::new(0),
            },
            #[cfg(test)]
            submit_lock_iterations: AtomicU64::new(0),
        }
    }

    /// The producer side (main thread): THE ATOMIC PUBLICATION — the
    /// trigger batch and the listener snapshot enter the cell in ONE
    /// lock acquisition and are queued as (trigger, listener) pairs,
    /// so the association survives any interleaving of producer and
    /// callback drain. Bounded, counting refusals fail-visibly.
    ///
    /// CA-21 (the A25 producer-side mirror): the lock-held work is
    /// bounded by the RING'S FREE SPACE, never the caller's batch
    /// length. Only the admitted prefix is traversed and copied
    /// under the lock; the rejected tail is accounted with ONE
    /// addition AFTER the guard drops (no atomic RMW under the lock
    /// at all). The pre-fix shape walked the ENTIRE input slice
    /// under the lock — a caller batch far past the ring capacity
    /// kept the guard through every rejected item, each paying a
    /// separate atomic increment, extending the audio thread's
    /// `try_lock` deferral by the whole traversal. The admitted set,
    /// its FIFO order, the per-slot listener pairing, and the
    /// refused total are IDENTICAL to that shape: the first
    /// `capacity − count` triggers of the batch, in order, each with
    /// this publication's listener, and `len − admitted` refused.
    /// Mutex poisoning is recovered by taking the cell's payload
    /// anyway — the slots are plain Copy data, structurally valid
    /// through any panic (and the callback cannot panic: every path
    /// is a bounds-checked walk over fixed buffers, no unwrap, no
    /// division).
    /// `pub(super)` for the W10 harness surface (the measurement
    /// module's producer arm drives this REAL publication path —
    /// the same call [`AudioDevice::submit_triggers`] forwards to).
    pub(super) fn submit(&self, triggers: &[SoundTrigger], listener: Listener) {
        let refused = {
            let mut commands = self
                .commands
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let admitted = triggers.len().min(TRIGGER_QUEUE_CAPACITY - commands.count);
            for &trigger in &triggers[..admitted] {
                #[cfg(test)]
                self.submit_lock_iterations.fetch_add(1, Ordering::Relaxed);
                let slot = (commands.head + commands.count) % TRIGGER_QUEUE_CAPACITY;
                commands.ring[slot] = QueuedSound { trigger, listener };
                commands.count += 1;
            }
            triggers.len() - admitted
        };
        // The rejected tail: ONE unheld addition — the same total the
        // pre-fix per-item increments produced, in a single account.
        if refused > 0 {
            self.counters
                .triggers_dropped
                .fetch_add(refused as u64, Ordering::Relaxed);
        }
    }
}

/// One pooled voice: a resident source, a play cursor, and the
/// precomputed per-channel gains (pan × attenuation, derived AT THE
/// MIXER from the listener snapshot — the trigger core's
/// "derive LATER" contract).
#[derive(Debug, Clone, Copy)]
struct Voice {
    source: SourceSlot,
    cursor: usize,
    gain: (f32, f32),
    looping: bool,
    active: bool,
}

impl Voice {
    const IDLE: Voice = Voice {
        source: SourceSlot::Footstep,
        cursor: 0,
        gain: (0.0, 0.0),
        looping: false,
        active: false,
    };
}

/// The Euclidean distance (the attenuation input). `f32::sqrt` is
/// IEEE-754 correctly-rounded — bit-identical on every platform, so
/// unlike the pan law's cos/sin (not bit-portable, hence audio_mix's
/// offline-sampled table) it needs no sampling; and the mixer pays it
/// once per voice START (at most the pool bound per callback), never
/// per sample.
fn euclidean(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// CD-03 (dec2 F-08, the owner-ruled hardening 2026-12-04): the
/// listener path's non-finite refusal predicate — the telemetry
/// mirror of `audio_mix`'s entry-point guards, naming the SAME
/// input set they refuse (the source position and listener
/// snapshot the voice-start math consumes, plus the derived
/// Euclidean distance `attenuation` consumes — finite positions
/// past ~1.9e19 units square past f32::MAX). The mixer's
/// [`AudioStats::pans_refused`] counts one refusal per voice
/// start this predicate flags; the guarded entry points then keep
/// the gains finite and audible on their own (the belt-and-braces
/// layering: the pure functions stay total for ANY caller, the
/// counter makes the refusal visible at the layer that owns
/// state). Both sites must name the same input set — the test
/// battery pins the agreement.
fn listener_path_refused(trigger: &SoundTrigger, listener: &Listener, distance: f32) -> bool {
    let inputs_finite = trigger
        .position
        .iter()
        .chain(listener.position.iter())
        .chain(listener.forward.iter())
        .chain(listener.right.iter())
        .all(|v| v.is_finite())
        && listener.ref_distance.is_finite()
        && listener.rolloff.is_finite()
        && distance.is_finite();
    !inputs_finite
}

/// The asset-time i16→f32 conversion (the synth's PCM into the
/// mixer's f32 domain): `sample / 32767` — the exact inverse scale of
/// `to_i16`'s symmetric [−32767, +32767] range, so a round trip
/// i16 → f32 → i16 is the identity to rounding. Asset time only,
/// never the audio thread.
fn to_f32(samples: &[i16]) -> Vec<f32> {
    samples
        .iter()
        .map(|&sample| f32::from(sample) / 32767.0)
        .collect()
}

/// The owned mixer (§2.3): the voice pool, the resident sources, the
/// mix scratch — ALL pre-allocated at construction. This struct is
/// moved into SDL's callback box; every method that runs on the audio
/// thread (the drain, the voice start, the render, the callback
/// itself) allocates nothing and waits on nothing.
///
/// `pub(super)` (dec2 W10, dec2audit §8.2's missing standalone
/// audio-callback harness): the measurement-only `audio::bench`
/// submodule constructs and drives the REAL mixer through the
/// documented boolean-sink seam (the identical `run_callback` body
/// SDL's audio thread runs — the same seam the in-file device tests
/// drive). Compile-time visibility only; the struct never leaves the
/// crate (`mod device` is private) and no production path changes.
pub(super) struct MixerCore {
    voices: [Voice; VOICE_COUNT],
    /// Round-robin search/steal cursor (the fair steal: the next
    /// voice after the last one handed out).
    voice_hint: usize,
    /// The resident sources, indexed by [`SourceSlot::index`] —
    /// synthesized ONCE at construction and converted to f32 there
    /// (asset time; the vertical slice ships zero audio assets — the
    /// procedural floor).
    sources: [Vec<f32>; 2],
    /// Stereo interleaved f32 mix scratch ([`MIX_CHUNK_FRAMES`]
    /// frames).
    mix: Box<[f32]>,
    /// Stereo interleaved i16 output scratch (the device boundary).
    out: Box<[i16]>,
    /// The shared command cell + counters (Arc-shared with the
    /// device wrapper).
    shared: Arc<SharedAudio>,
}

impl MixerCore {
    /// Builds the core and synthesizes the resident sources (the
    /// allocation-legal asset pass — never on the audio thread). The
    /// synth's i16 PCM is converted to f32 HERE, once: the mixer is
    /// f32 end-to-end (`audio_mix`'s law — the i16 boundary is the
    /// single final `to_i16`), so the audio thread never converts.
    ///
    /// `pub(super)` for the W10 harness surface (paired with
    /// [`SharedAudio::new`] — the same construction path the device
    /// open performs, minus the SDL stream).
    pub(super) fn new(shared: Arc<SharedAudio>) -> MixerCore {
        let sources = [
            to_f32(&synthesize_footstep(
                FOOTSTEP_SEED,
                DEVICE_SAMPLE_RATE as u32,
            )),
            to_f32(&synthesize_ambience_bed(
                BED_SEED,
                DEVICE_SAMPLE_RATE as u32,
                BED_SECONDS,
            )),
        ];
        MixerCore {
            voices: [Voice::IDLE; VOICE_COUNT],
            voice_hint: 0,
            sources,
            mix: vec![0.0; MIX_CHUNK_FRAMES * 2].into_boxed_slice(),
            out: vec![0; MIX_CHUNK_FRAMES * 2].into_boxed_slice(),
            shared,
        }
    }

    /// The audio state's resident bytes (§4.4's counted, constant
    /// bound: sources + pool + scratch — fixed after construction).
    /// `pub(super)` for the W10 harness surface (the residency arm
    /// reads the REAL counted bound).
    pub(super) fn resident_bytes(&self) -> u64 {
        let sources: usize = self.sources.iter().map(|s| s.len() * 4).sum();
        (sources
            + VOICE_COUNT * size_of::<Voice>()
            + self.mix.len() * size_of::<f32>()
            + self.out.len() * size_of::<i16>()) as u64
    }

    /// THE DRAIN (the callback's first act, once per invocation —
    /// never per trigger): takes the command cell with `try_lock`. A
    /// failed attempt (the producer mid-submit, or the poison the
    /// callback cannot cause) DEFERS the drain by one device period —
    /// the audio thread never waits on a lock (§1.2's "no locks on
    /// contended paths" read as no BLOCKING; the producer's critical
    /// section is a bounded copy of Copy slots, microseconds). Each
    /// drained command carries its OWN listener snapshot (the
    /// finding-9 atomic publication): a drain that empties two
    /// batched frames spatializes each against the listener that
    /// frame was published with, never a single latest one.
    fn drain_commands(&mut self) {
        // A25 (the engineering-excellence corrective): the queued
        // commands are copied out under the try-lock (a bounded copy
        // of Copy slots — microseconds), the guard is RELEASED, and
        // only then does the voice-start work run (the class→source
        // table, the listener-relative pan/attenuation gains, and the
        // pool's free-slot-or-steal search) — unheld. The pre-fix
        // shape called start_voice INSIDE the lock: a producer
        // publishing triggers on the sim/presentation thread could
        // contend the whole voice-start batch. Each drained command
        // still carries its OWN listener snapshot (the finding-9
        // atomic publication): a drain that empties two batched
        // frames spatializes each against the listener that frame
        // was published with, never a single latest one — the copy
        // preserves the pairing exactly (queue order, per-slot
        // listener).
        let shared = Arc::clone(&self.shared);
        let mut drained = [None; TRIGGER_QUEUE_CAPACITY];
        let mut drained_count = 0usize;
        {
            let Ok(mut commands) = shared.commands.try_lock() else {
                return;
            };
            while commands.count > 0 {
                drained[drained_count] = Some(commands.ring[commands.head]);
                commands.head = (commands.head + 1) % TRIGGER_QUEUE_CAPACITY;
                commands.count -= 1;
                drained_count += 1;
            }
        }
        for slot in &drained[..drained_count] {
            let command = slot.expect("set by the drain loop above");
            self.start_voice(command.trigger, command.listener);
        }
    }

    /// Maps one drained trigger to a pooled voice: the class→source
    /// table (policy), the listener-relative gains (the mixer math,
    /// AT the mixer — §2.4's "derive LATER" contract), and the pool's
    /// free-slot-or-steal handout. Unmapped classes are silence (the
    /// policy table is authoritative — the trigger core's own law).
    ///
    /// CD-03: a non-finite listener path is REFUSED fail-visibly —
    /// counted in [`AudioStats::pans_refused`] — while the entry
    /// points' guarded answers (center pan, no attenuation) keep
    /// the voice audible and finite: never a propagating NaN gain
    /// pair (which the i16 boundary would silently saturate to
    /// silence).
    fn start_voice(&mut self, trigger: SoundTrigger, listener: Listener) {
        let Some(slot) = source_for_class(trigger.class) else {
            return;
        };
        let looping = slot == SourceSlot::AmbienceBed;
        // The bed is IDEMPOTENT and resident: one bed voice, ever —
        // an ambience trigger on an already-playing bed is the
        // policy's no-op (the bed loops until the device drops).
        if looping
            && self
                .voices
                .iter()
                .any(|voice| voice.active && voice.looping)
        {
            return;
        }
        let gain = if looping {
            // The ambient bed: equal-power center, NO distance falloff
            // (a district bed is everywhere, not at a point).
            pan_gains(0.0)
        } else {
            // CD-03: the counted refusal — one per refused voice
            // start, before the guarded math runs (the Relaxed
            // atomic is this layer's fail-visible pattern:
            // diagnostics, never synchronization).
            let distance = euclidean(trigger.position, listener.position);
            if listener_path_refused(&trigger, &listener, distance) {
                self.shared
                    .counters
                    .pans_refused
                    .fetch_add(1, Ordering::Relaxed);
            }
            let pan = pan_from_listener(
                trigger.position,
                listener.position,
                listener.forward,
                listener.right,
            );
            let reach = attenuation(distance, listener.ref_distance, listener.rolloff);
            let (left, right) = pan_gains(pan);
            (left * reach, right * reach)
        };
        // The handout: the first idle voice from the hint (round
        // robin), else a stealable ONE-SHOT is stolen — bounded
        // work, counted fail-visibly, never a silent drop.
        // E6 (the project review's combined domain): the pool
        // accepts the looping bed and one-shots together, and the
        // round-robin wrap lands back on the hint slot — with the
        // bed resident and the pool full, that slot can be the BED,
        // and the overwrite silently ended the "loops until the
        // device drops" promise. The victim search therefore skips
        // every LOOPING voice: pressure steals the first active
        // one-shot from the same round-robin order. With no bed
        // resident the search degenerates to the hint slot exactly
        // (full one-shot capacity preserved, victim order and steal
        // counter unchanged — the no-bed tests pin those halves);
        // the bed is idempotent (at most one looping voice ever
        // exists) and the pool bound is far above one, so a full
        // pool always holds a one-shot to steal.
        let mut index = self.voice_hint;
        for _ in 0..VOICE_COUNT {
            if !self.voices[index].active {
                break;
            }
            index = (index + 1) % VOICE_COUNT;
        }
        if self.voices[index].active {
            let mut victim = index;
            for _ in 0..VOICE_COUNT {
                if self.voices[victim].active && !self.voices[victim].looping {
                    break;
                }
                victim = (victim + 1) % VOICE_COUNT;
            }
            index = victim;
            self.shared
                .counters
                .voices_stolen
                .fetch_add(1, Ordering::Relaxed);
        }
        self.voice_hint = (index + 1) % VOICE_COUNT;
        self.voices[index] = Voice {
            source: slot,
            cursor: 0,
            gain,
            looping,
            active: true,
        };
    }

    /// Mixes `frames` stereo frames into the i16 scratch (clamped to
    /// the scratch capacity — the panic-free guarantee): the f32
    /// accumulation pass (the bed and the one-shots through
    /// `mix_into`, the looping bed wrapping at its loop-clean
    /// boundary), then the single clamp/convert boundary (`to_i16`).
    /// Fixed order: pool order, then each voice's own sample order.
    /// Allocation-free and panic-free (the shorter-length-wins kernel
    /// bounds every slice).
    fn render_chunk(&mut self, frames: usize) {
        let frames = frames.min(MIX_CHUNK_FRAMES);
        let samples = frames * 2;
        self.mix[..samples].fill(0.0);
        for voice in &mut self.voices {
            if !voice.active {
                continue;
            }
            let source = &self.sources[voice.source.index()];
            if source.is_empty() {
                voice.active = false;
                continue;
            }
            let mut written = 0;
            while written < frames {
                let left = source.len() - voice.cursor;
                if left == 0 {
                    if voice.looping {
                        voice.cursor = 0;
                        continue;
                    }
                    voice.active = false;
                    break;
                }
                let segment = left.min(frames - written);
                mix_into(
                    &mut self.mix[written * 2..][..segment * 2],
                    &source[voice.cursor..][..segment],
                    voice.gain,
                );
                voice.cursor += segment;
                written += segment;
            }
        }
        for (out, &mix) in self.out[..samples]
            .iter_mut()
            .zip(self.mix[..samples].iter())
        {
            *out = to_i16(mix);
        }
    }
}

impl MixerCore {
    /// THE CALLBACK BODY (finding 11's test seam): the identical
    /// code SDL's audio thread runs, with the device boundary
    /// abstracted to a boolean sink — `put(chunk)` stands in for
    /// `AudioStream::put_data_i16` and answers whether the device
    /// stream took the bytes. The in-file device tests drive THIS
    /// body (never a copy) with recording and refusing sinks, under
    /// contention and across multi-chunk requests, which is how the
    /// allocation law and the rejected-write behavior are measured
    /// without SDL.
    ///
    /// The rejected-write behavior, made explicit: the refused
    /// chunk's already-mixed frames are DROPPED (the device plays
    /// silence for them; they are never re-submitted — the voices'
    /// cursors advanced when the chunk was rendered), the loop
    /// stops submitting for THIS invocation, the refusal is counted
    /// in [`AudioStats::write_rejections`], and the next invocation
    /// drains and mixes afresh. Counted, never silent.
    ///
    /// `pub(super)` for the W10 harness surface (dec2, dec2audit
    /// §8.2's standalone release timing harness): the harness drives
    /// THIS body — never a copy — through the boolean sink, the same
    /// seam the device tests drive, device-free and profile-true.
    pub(super) fn run_callback(&mut self, requested: i32, put: &mut dyn FnMut(&[i16]) -> bool) {
        let started = Instant::now();
        self.drain_commands();
        let mut rejections: u64 = 0;
        let mut remaining = requested.max(0) as usize;
        while remaining >= 2 {
            let frames = (remaining / 2).min(MIX_CHUNK_FRAMES);
            let samples = frames * 2;
            self.render_chunk(frames);
            if !put(&self.out[..samples]) {
                rejections += 1;
                break;
            }
            remaining -= samples;
        }
        let counters = &self.shared.counters;
        counters.callbacks.fetch_add(1, Ordering::Relaxed);
        counters
            .write_rejections
            .fetch_add(rejections, Ordering::Relaxed);
        counters
            .worst_callback_ns
            .fetch_max(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
        let active = self.voices.iter().filter(|voice| voice.active).count() as u32;
        counters.voices_active.store(active, Ordering::Relaxed);
    }
}

impl AudioCallback<i16> for MixerCore {
    /// THE AUDIO THREAD (§1.2's strictest discipline): the whole body
    /// lives in [`MixerCore::run_callback`] (drain with `try_lock`,
    /// bounded multi-chunk mixing through the pre-allocated
    /// scratch, counters). No allocation on the Rust side, no
    /// blocking, no unbounded walk (chunk ≤ [`MIX_CHUNK_FRAMES`];
    /// drain ≤ the fixed ring). SDL requests whole stereo frames —
    /// an odd trailing sample count (never observed) is ignored
    /// rather than mixed into a half frame.
    ///
    /// THE SDL BOUNDARY, STATED HONESTLY (finding 11a): this sink is
    /// the ONE place the pinned sdl3 crate's wrapper touches the
    /// device, and its safe API offers no put that cannot fail —
    /// `put_data_i16` returns `Result`, and on a REJECTED write the
    /// wrapper constructs an owned error string BEFORE this closure
    /// sees the failure. That is one Rust allocation on the audio
    /// thread, on the failure path only: the success path (every
    /// ordinary callback) allocates nothing on the Rust side —
    /// measured through the identical body with a test sink by the
    /// device tests below. A rejection can occur when SDL refuses
    /// the put (per SDL's `SDL_PutAudioStreamData` contract: an
    /// error return, in practice a stream that is no longer
    /// functional); SDL copies the submitted bytes internally into
    /// its own locked queue (SDL's memory, not Rust's allocator).
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        self.run_callback(requested, &mut |samples| {
            stream.put_data_i16(samples).is_ok()
        });
    }
}

/// The SDL3 audio device wrapper (package B part 2's surface): the
/// default playback device opened through the sdl3 crate's SAFE
/// stream-callback API at 48 kHz stereo S16, carrying the owned mixer
/// on SDL's audio thread. LAZY by design: the application constructs
/// this on first audio use — nothing here runs at startup.
///
/// TEARDOWN ORDER (the dec2 W10 finding, surfaced by the harness's
/// dummy-driver arm): the pinned sdl3 0.20.0's
/// `AudioStreamWithCallback` frees its callback box INSIDE its `Drop`
/// body and destroys the stream only when the `base_stream` FIELD
/// drops after that body — Rust runs a `Drop` body before the field
/// drops — so the box (the `MixerCore` SDL's trampoline
/// dereferences) is freed BEFORE `SDL_DestroyAudioStream` stops the
/// driver thread. In that window the device thread can enter the
/// trampoline and run the mixer over freed memory: heap corruption
/// at teardown, observed on ~4% of dummy-device runs (`corrupted
/// double-linked list` at the next free; 3/80 isolated). The
/// push-model cue streams never hit it (no callback box to free),
/// and the deviceless pod's Real arm never opens — so nothing before
/// the W10 harness exercised this path in-repo; `corner_demo` on
/// real hardware IS exposed to it. This type's `Drop` closes the
/// window before any field drop can begin: it pauses the logical
/// device first, and SDL 3.4.18 synchronizes that pause with
/// callback dispatch through the physical device's lock
/// (`SetLogicalAudioDevicePauseState` sets `logdev->paused` under
/// `device->lock`; the driver thread checks that flag inside its one
/// locked buffer iteration, from which the get-callback is invoked,
/// additionally under `stream->lock`) — so a returned pause means no
/// callback is in flight and none will start, and the wrapper's
/// free-then-destroy order then touches memory no SDL thread is
/// running on.
pub struct AudioDevice {
    /// The callback-carrying stream (see the struct docs for the
    /// teardown order). Holding it keeps the device open and the
    /// mixer's callback running; this type's `Drop` reads it for the
    /// pre-teardown pause, and its own field drop is the stream
    /// destroy.
    stream: AudioStreamWithCallback<MixerCore>,
    /// The producer/diagnostics side of the shared cell.
    shared: Arc<SharedAudio>,
    /// SDL's audio driver name (the run summary prints it).
    driver: String,
    /// The opened device's name.
    device_name: String,
    /// The audio state's counted residency (constant after
    /// construction — §4.4).
    resident_bytes: u64,
}

impl AudioDevice {
    /// Opens the DEFAULT playback device at 48 kHz stereo S16 and
    /// starts the mixer on SDL's audio thread (the stream get-
    /// callback model — see the module header's part-2 section for
    /// why the callback shape was chosen over the push shape). The
    /// typed refusals: [`AudioError::NoDevice`] when the machine has
    /// no playback device (the deviceless pod's path: typed silence,
    /// the frame unaffected), [`AudioError::StreamOpen`] when the
    /// audio subsystem refuses to initialize (SDL's reason carried,
    /// SHELL-24) or a device exists but the callback stream refuses
    /// to open or start. Never blocks, never crashes — the
    /// degradation gate.
    pub fn try_new(platform: &Platform) -> Result<AudioDevice, AudioError> {
        let subsystem = platform
            .sdl()
            .audio()
            .map_err(|error| AudioError::StreamOpen(error.to_string()))?;
        // The deviceless refusal: zero enumerated playback devices —
        // checked BEFORE the open, so absence (the pod) is NoDevice,
        // distinct from a stream failure on a present device (the
        // rig's configuration problem). An enumeration refusal is
        // read the same way: no devices to see.
        let has_device = subsystem
            .audio_playback_device_ids()
            .map(|ids| !ids.is_empty())
            .unwrap_or(false);
        if !has_device {
            return Err(AudioError::NoDevice);
        }
        let shared = Arc::new(SharedAudio::new());
        let core = MixerCore::new(Arc::clone(&shared));
        let resident_bytes =
            core.resident_bytes() + (TRIGGER_QUEUE_CAPACITY * size_of::<QueuedSound>()) as u64;
        let spec = AudioSpec {
            freq: Some(DEVICE_SAMPLE_RATE),
            channels: Some(DEVICE_CHANNELS),
            format: Some(AudioFormat::s16_sys()),
        };
        let stream = subsystem
            .open_playback_stream(&spec, core)
            .map_err(|error| AudioError::StreamOpen(error.to_string()))?;
        stream
            .resume()
            .map_err(|error| AudioError::StreamOpen(error.to_string()))?;
        let device_name = stream
            .device_name()
            .unwrap_or_else(|| "unknown".to_string());
        Ok(AudioDevice {
            stream,
            shared,
            driver: subsystem.current_audio_driver().to_string(),
            device_name,
            resident_bytes,
        })
    }

    /// The producer side (the main thread, once per tick): THE ATOMIC
    /// PUBLICATION — the projection's bounded trigger batch and the
    /// listener snapshot enter the command cell in ONE lock
    /// acquisition, queued as pairs the callback drains together
    /// (emission-time spatialization: each drained trigger is panned
    /// and attenuated against the listener it was published with —
    /// the camera/pose layer's data, gains derived AT the callback,
    /// never in the trigger core). Bounded and fail-visible —
    /// THE PRODUCER STALL BOUND (NEW-SHELL-6): the audio thread's
    /// drain holds this lock only for the bounded ring copy (the
    /// A25 corrective — the voice-start work runs unheld after
    /// it), so this blocking acquisition waits at most one
    /// bounded copy of ≤ `TRIGGER_QUEUE_CAPACITY` `Copy` slots
    /// (microseconds), never a voice-start batch. Since CA-21 the
    /// producer's own critical section is bounded the same way:
    /// it traverses only the admitted prefix (the ring's free
    /// space, never the caller's batch length) and accounts the
    /// rejected tail with one unheld addition.
    /// refusals land in [`AudioStats::triggers_dropped`].
    pub fn submit_triggers(&mut self, triggers: &[SoundTrigger], listener: Listener) {
        self.shared.submit(triggers, listener);
    }

    /// The fail-visible diagnostics (§4's gates): the callback count,
    /// write rejections, the worst callback cost, the live voice
    /// count, and the two refusals (steals, drops). Relaxed reads —
    /// diagnostics, never synchronization. See [`AudioStats`] for
    /// what each counter means precisely. Delegates to the cell's
    /// own read (the W10 harness surface shares it — one source of
    /// truth).
    pub fn stats(&self) -> AudioStats {
        self.shared.stats()
    }

    /// The audio state's counted residency in bytes (sources + voice
    /// pool + scratch + ring): constant after construction — §4.4's
    /// gate reads it across warmed frames and expects no movement.
    pub fn residency_bytes(&self) -> u64 {
        self.resident_bytes
    }

    /// The SDL audio driver behind the device (the run summary).
    pub fn driver(&self) -> &str {
        &self.driver
    }

    /// The opened device's name (the run summary).
    pub fn device_name(&self) -> &str {
        &self.device_name
    }
}

impl Drop for AudioDevice {
    /// Closes the callback window before the field drops begin (the
    /// struct docs' teardown order): pause the logical device —
    /// synchronized with callback dispatch through SDL's physical
    /// device lock — so the pinned wrapper's free-the-box-then-
    /// destroy-the-stream order cannot run SDL's trampoline over
    /// freed memory. Fail-visible even here: a pause refusal on a
    /// live owned stream is extraordinary (it would leave the window
    /// open), so it is carried to stderr rather than swallowed.
    fn drop(&mut self) {
        if let Err(reason) = self.stream.pause() {
            eprintln!(
                "AudioDevice::drop: the pre-teardown pause refused ({reason}) — the SDL teardown window stays open"
            );
        }
    }
}

#[cfg(test)]
#[path = "../../tests/common/host_alloc.rs"]
mod host_alloc_seam;

#[cfg(test)]
mod device_tests {
    //! THE TEST SEAM (the documented choice for findings 9 and 11):
    //! the tests drive [`MixerCore`] DIRECTLY — the real
    //! [`SharedAudio`] publications, the real `drain_commands`, the
    //! real `render_chunk`, and (since finding 11) the real
    //! [`MixerCore::run_callback`] callback body with a boolean sink
    //! standing in for SDL's `put_data_i16`. This is the identical
    //! code SDL's audio thread runs, minus SDL itself — no device,
    //! no audio thread, no window — so the per-batch pan
    //! association, the nonblocking drain, the allocation law, and
    //! the rejected-write behavior are all decidable headlessly.
    //! What the seam deliberately does NOT cover is SDL's side of
    //! the sink (its internal copy and its error-string
    //! construction on a rejected write) — that boundary is stated
    //! in the `callback` implementation's documentation.
    use super::host_alloc_seam::HostAllocScope;
    use super::*;
    use engine_core::npc_behavior::NpcId;
    use std::sync::atomic::AtomicBool;
    use std::thread;

    fn core() -> (MixerCore, Arc<SharedAudio>) {
        let shared = Arc::new(SharedAudio::new());
        (MixerCore::new(Arc::clone(&shared)), shared)
    }

    fn footstep_at(position: [f32; 3]) -> SoundTrigger {
        SoundTrigger {
            class: SOUND_CLASS_FOOTSTEP,
            emitter: SoundEmitter::Npc(NpcId(7)),
            position,
            tier: LodLevel::Full,
        }
    }

    fn ambience() -> SoundTrigger {
        SoundTrigger {
            class: SOUND_CLASS_AMBIENCE,
            emitter: SoundEmitter::World(0),
            position: [0.0; 3],
            tier: LodLevel::Full,
        }
    }

    /// Renders `frames` frames through the chunked path and collects
    /// the interleaved i16 output (tests may allocate — the audio
    /// thread never does).
    fn render_collect(mixer: &mut MixerCore, frames: usize) -> Vec<i16> {
        let mut out = Vec::with_capacity(frames * 2);
        let mut left = frames;
        while left > 0 {
            let chunk = left.min(MIX_CHUNK_FRAMES);
            mixer.render_chunk(chunk);
            out.extend_from_slice(&mixer.out[..chunk * 2]);
            left -= chunk;
        }
        out
    }

    /// Silence before any trigger: the mixer's resting output is
    /// digital silence (i16 zero).
    #[test]
    fn idle_output_is_silence() {
        let (mut mixer, _shared) = core();
        mixer.drain_commands();
        let out = render_collect(&mut mixer, 256);
        assert!(out.iter().all(|&sample| sample == 0));
    }

    /// THE SEAM'S REALLOC SELF-TEST (the sign-off review's finding
    /// 22 corrective): an existing allocation grown under
    /// measurement MUST move the counter — the pre-corrective seam
    /// forwarded `realloc` to System uncounted, so a warmed buffer
    /// could grow inside the callback body while the gate read
    /// zero. A fresh alloc then a growth both count.
    #[test]
    fn the_seam_counts_realloc_growth() {
        let scope = HostAllocScope::new();
        let before = scope.totals().0;
        let mut grown: Vec<u8> = Vec::with_capacity(8);
        grown.push(0);
        let after_alloc = scope.totals().0;
        // Grow far past the capacity: at least one realloc fires.
        for i in 0..4096 {
            grown.push(i as u8);
        }
        let after_grow = scope.totals().0;
        assert!(
            after_grow > after_alloc,
            "the growth's reallocations are counted (alloc {after_alloc}, grown {after_grow})"
        );
        assert!(
            after_alloc >= before,
            "the fresh alloc itself counted (before {before}, after {after_alloc})"
        );
        drop(grown);
    }

    /// The footstep path end to end (no device needed): publish →
    /// drain → render produces real energy, and a HARD-RIGHT source
    /// is silent in the LEFT channel (the pan law's known answer —
    /// pan +1 is the (0, 1) gain pair).
    #[test]
    fn footstep_renders_panned_energy() {
        let (mut mixer, shared) = core();
        shared.submit(&[footstep_at([5.0, 0.0, 0.0])], Listener::default());
        mixer.drain_commands();
        let out = render_collect(&mut mixer, 256);
        let left: i64 = (0..256).map(|frame| out[frame * 2].abs() as i64).sum();
        let right: i64 = (0..256).map(|frame| out[frame * 2 + 1].abs() as i64).sum();
        assert_eq!(left, 0, "hard right is left-silent");
        assert!(right > 1000, "the burst is audible (energy {right})");
    }

    /// The listener snapshot publishes WITH the batch (finding 9's
    /// atomic publication): a moved listener pans the same world
    /// source the other way (the `pan_from_listener` offset known
    /// answer, through the paired device path).
    #[test]
    fn the_listener_snapshot_repanns() {
        let (mut mixer, shared) = core();
        shared.submit(
            &[footstep_at([0.0, 0.0, 0.0])],
            Listener {
                position: [10.0, 0.0, 0.0],
                ..Listener::default()
            },
        );
        mixer.drain_commands();
        let out = render_collect(&mut mixer, 256);
        // The source at the origin is hard LEFT of the moved listener.
        let left: i64 = (0..256).map(|frame| out[frame * 2].abs() as i64).sum();
        let right: i64 = (0..256).map(|frame| out[frame * 2 + 1].abs() as i64).sum();
        assert_eq!(right, 0, "hard left is right-silent");
        assert!(left > 1000, "the burst is audible (energy {left})");
    }

    /// The distance attenuation's exact half: the SAME seed's burst
    /// at double the reference distance (dead ahead, so pan 0 on both)
    /// plays at EXACTLY half the samples of the burst at the
    /// reference — the gain pair 0.7071 vs 0.35355 is a power-of-two
    /// ratio, exact in f32 and preserved through the i16 boundary to
    /// rounding.
    #[test]
    fn double_reference_distance_is_exactly_half_as_loud() {
        let (mut near, near_shared) = core();
        let (mut far, far_shared) = core();
        near_shared.submit(&[footstep_at([0.0, 0.0, 4.0])], Listener::default()); // at the reference
        far_shared.submit(&[footstep_at([0.0, 0.0, 8.0])], Listener::default()); // double, dead ahead
        near.drain_commands();
        far.drain_commands();
        let near_out = render_collect(&mut near, 3840); // the whole burst
        let far_out = render_collect(&mut far, 3840);
        for i in 0..near_out.len() {
            let doubled = i32::from(far_out[i]) * 2;
            let reference = i32::from(near_out[i]);
            assert!(
                (doubled - reference).abs() <= 2,
                "sample {i}: far {doubled}/2 vs near {reference}"
            );
        }
    }

    /// The resident bed: one ambience trigger starts ONE looping
    /// voice (a second trigger is the policy's idempotent no-op); the
    /// bed is channel-symmetric (equal-power center) and wraps
    /// seamlessly — rendered across TWICE the bed's length, every
    /// window carries real energy (the loop-clean crossfade's
    /// boundary, audible through the device path).
    #[test]
    fn the_bed_is_resident_idempotent_and_loop_clean() {
        let (mut mixer, shared) = core();
        shared.submit(&[ambience(), ambience()], Listener::default());
        mixer.drain_commands();
        let beds = mixer
            .voices
            .iter()
            .filter(|voice| voice.active && voice.looping)
            .count();
        assert_eq!(beds, 1, "the bed is idempotent");
        let bed_len = mixer.sources[SourceSlot::AmbienceBed.index()].len();
        let out = render_collect(&mut mixer, bed_len * 2);
        assert_eq!(out.len(), bed_len * 4);
        for frame in 0..out.len() / 2 {
            assert_eq!(
                out[frame * 2],
                out[frame * 2 + 1],
                "equal-power center: both channels identical (frame {frame})"
            );
        }
        for window in out.chunks(MIX_CHUNK_FRAMES * 2) {
            let peak = window.iter().map(|s| s.abs()).max().unwrap_or(0);
            assert!(
                peak > 50,
                "the bed never falls silent across the wrap (window peak {peak})"
            );
        }
        // The looping voice never retires.
        assert!(
            mixer
                .voices
                .iter()
                .any(|voice| voice.active && voice.looping)
        );
    }

    /// The pool bound: more one-shot triggers than voices steal the
    /// round-robin victim, counted fail-visibly — exactly the overflow
    /// count — and the active count never exceeds the pool.
    #[test]
    fn the_voice_pool_is_bounded_and_steals_are_counted() {
        let (mut mixer, shared) = core();
        let triggers: Vec<SoundTrigger> = (0..VOICE_COUNT + 6)
            .map(|i| footstep_at([i as f32, 0.0, 0.0]))
            .collect();
        shared.submit(&triggers, Listener::default());
        mixer.drain_commands();
        let active = mixer.voices.iter().filter(|voice| voice.active).count();
        assert_eq!(active, VOICE_COUNT, "the pool is the bound");
        assert_eq!(
            shared.counters.voices_stolen.load(Ordering::Relaxed),
            6,
            "the six above the bound stole, fail-visible"
        );
        assert_eq!(
            shared.counters.triggers_dropped.load(Ordering::Relaxed),
            0,
            "the ring held them all"
        );
    }

    /// E6 (the project review's COMBINED domain): the bed's residency
    /// promise holds under one-shot PRESSURE. The pool accepts both
    /// kinds of voice, and the round-robin handout's victim when full
    /// is the hint slot — with a bed resident and the pool full, the
    /// wrap lands ON the bed and overwrites it (the audit's witness:
    /// a bed started in an empty pool, then one pool's worth of
    /// one-shots enqueued before any retire). The halves are covered
    /// separately above and below (bed looping; one-shot stealing
    /// with no bed); THIS test is the combination the public device
    /// path exposes: pressure must steal a TRANSIENT, never the bed,
    /// keep the pool bound and the steal counter exact — and the bed
    /// must still be audible after the last transient retires.
    #[test]
    fn the_bed_survives_one_shot_pressure() {
        let (mut mixer, shared) = core();
        // The bed starts in an EMPTY pool: voice 0, the hint now at 1.
        shared.submit(&[ambience()], Listener::default());
        mixer.drain_commands();
        assert!(
            mixer.voices[0].active && mixer.voices[0].looping,
            "the bed took the first slot in the empty pool"
        );
        // One pool's worth of one-shots before any retire: the first
        // VOICE_COUNT - 1 fill the remaining slots, and the LAST one
        // finds the pool full — the wrap that lands on the bed today.
        let triggers: Vec<SoundTrigger> = (0..VOICE_COUNT)
            .map(|i| footstep_at([i as f32, 0.0, 0.0]))
            .collect();
        shared.submit(&triggers, Listener::default());
        mixer.drain_commands();

        let active = mixer.voices.iter().filter(|voice| voice.active).count();
        assert_eq!(
            active, VOICE_COUNT,
            "the pool bound is pinned under pressure"
        );
        let beds = mixer
            .voices
            .iter()
            .filter(|voice| voice.active && voice.looping)
            .count();
        assert_eq!(
            beds, 1,
            "the bed is still resident — pressure stole a transient, never the bed"
        );
        assert!(
            mixer.voices[0].active && mixer.voices[0].looping,
            "the bed keeps its slot; the steal retargeted to a one-shot"
        );
        assert_eq!(
            shared.counters.voices_stolen.load(Ordering::Relaxed),
            1,
            "exactly the one start above the bound stole, fail-visible"
        );

        // The bed is still AUDIBLE after the last transient finishes:
        // every one-shot started at cursor 0, so one footstep-length
        // of rendering retires them all; the looping bed then carries
        // the output alone — equal-power center, never silent (the
        // witness's user-visible half: the district's ambience does
        // not fall silent when a fight finishes).
        let footstep_len = mixer.sources[SourceSlot::Footstep.index()].len();
        let _ = render_collect(&mut mixer, footstep_len);
        assert!(
            mixer
                .voices
                .iter()
                .any(|voice| voice.active && voice.looping),
            "the bed never retires"
        );
        let tail = render_collect(&mut mixer, MIX_CHUNK_FRAMES * 4);
        for frame in 0..tail.len() / 2 {
            assert_eq!(
                tail[frame * 2],
                tail[frame * 2 + 1],
                "the tail is the bed alone: equal-power center (frame {frame})"
            );
        }
        for window in tail.chunks(MIX_CHUNK_FRAMES * 2) {
            let peak = window.iter().map(|s| s.abs()).max().unwrap_or(0);
            assert!(
                peak > 50,
                "the bed is still audible after the last transient (window peak {peak})"
            );
        }
    }

    /// The pressure corollary (E6): a bed ARRIVING at a full pool of
    /// one-shots is placed by stealing a transient — the bed is the
    /// resident, protected voice, so it wins the last slot; full
    /// one-shot capacity is preserved only when there is no bed to
    /// protect (the no-bed case is the pool-bound test above). Pins
    /// the victim rule in the other direction so a fix can neither
    /// steal the bed NOR refuse to place one under pressure.
    #[test]
    fn a_bed_arriving_at_a_full_pool_steals_a_transient() {
        let (mut mixer, shared) = core();
        let triggers: Vec<SoundTrigger> = (0..VOICE_COUNT)
            .map(|i| footstep_at([i as f32, 0.0, 0.0]))
            .collect();
        shared.submit(&triggers, Listener::default());
        mixer.drain_commands();
        assert_eq!(
            mixer.voices.iter().filter(|voice| voice.active).count(),
            VOICE_COUNT,
            "the pool is full of one-shots, no bed"
        );
        shared.submit(&[ambience()], Listener::default());
        mixer.drain_commands();
        let beds = mixer
            .voices
            .iter()
            .filter(|voice| voice.active && voice.looping)
            .count();
        assert_eq!(beds, 1, "the arriving bed is placed");
        assert_eq!(
            mixer.voices.iter().filter(|voice| voice.active).count(),
            VOICE_COUNT,
            "the pool bound still holds"
        );
        assert_eq!(
            shared.counters.voices_stolen.load(Ordering::Relaxed),
            1,
            "placing the bed under pressure stole exactly one transient"
        );
    }

    /// The ring bound: triggers beyond four pool bounds (an audio
    /// thread that stopped draining — the only way it fills) are
    /// refused fail-visibly, never silently, never fatally; the
    /// subsequent drain processes exactly the ring's capacity.
    #[test]
    fn ring_overflow_is_counted() {
        let (mut mixer, shared) = core();
        let triggers: Vec<SoundTrigger> = (0..TRIGGER_QUEUE_CAPACITY + 44)
            .map(|i| footstep_at([i as f32, 0.0, 0.0]))
            .collect();
        shared.submit(&triggers, Listener::default());
        assert_eq!(
            shared.counters.triggers_dropped.load(Ordering::Relaxed),
            44,
            "the 44 above the ring are counted, never silently dropped"
        );
        mixer.drain_commands();
        let active = mixer.voices.iter().filter(|voice| voice.active).count();
        assert_eq!(active, VOICE_COUNT);
        assert_eq!(
            shared.counters.voices_stolen.load(Ordering::Relaxed),
            (TRIGGER_QUEUE_CAPACITY - VOICE_COUNT) as u64
        );
    }

    /// CA-21 — the producer's LOCK-HELD WORK is bounded by the ring's
    /// free space, never the caller's batch length: as the submitted
    /// batch grows past the ring capacity, the loop executed under
    /// the command lock stays at exactly the admitted count (the
    /// ring's capacity, once full) while the refused tail grows
    /// linearly. Measured through the `submit_lock_iterations`
    /// operation counter — the operation-count seam (the same
    /// discipline as the host-allocation counter: a test-only hook
    /// measuring the IDENTICAL production `submit`). The pre-fix
    /// shape walked the ENTIRE input slice under the lock with a
    /// separate atomic increment per rejected item, so this counter
    /// would have read the full batch length (e.g. 1024 at the last
    /// row below) — the assertion has teeth against exactly that
    /// regression.
    #[test]
    fn producer_lock_work_stays_bounded_as_batches_grow_past_capacity() {
        for batch in [
            TRIGGER_QUEUE_CAPACITY,
            TRIGGER_QUEUE_CAPACITY + 44,
            TRIGGER_QUEUE_CAPACITY * 4,
            TRIGGER_QUEUE_CAPACITY * 16,
        ] {
            let (mut mixer, shared) = core();
            let triggers: Vec<SoundTrigger> = (0..batch)
                .map(|i| footstep_at([i as f32, 0.0, 0.0]))
                .collect();
            shared.submit(&triggers, Listener::default());
            assert_eq!(
                shared.submit_lock_iterations.load(Ordering::Relaxed),
                TRIGGER_QUEUE_CAPACITY as u64,
                "batch {batch}: the lock-held loop is the admitted prefix, not the batch"
            );
            assert_eq!(
                shared.counters.triggers_dropped.load(Ordering::Relaxed),
                (batch - TRIGGER_QUEUE_CAPACITY) as u64,
                "batch {batch}: the refused tail is accounted exactly (one addition)"
            );
            // The ring holds exactly the admitted prefix, and the
            // drain empties it into the bounded pool as before.
            mixer.drain_commands();
            assert!(
                shared
                    .commands
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .count
                    == 0,
                "batch {batch}: the drain empties the ring"
            );
            let active = mixer.voices.iter().filter(|voice| voice.active).count();
            assert_eq!(active, VOICE_COUNT, "batch {batch}: the pool is the bound");
        }
    }

    /// CD-03 (dec2 F-08, the owner-ruled hardening 2026-12-04): the
    /// listener path's non-finite spatialization inputs are REFUSED
    /// fail-visibly at the mixer — counted in
    /// [`AudioStats::pans_refused`], one count per refused voice
    /// start — while `audio_mix`'s entry-point guarded answers
    /// (center pan, no attenuation) keep the voice AUDIBLE and
    /// finite: never a propagating NaN gain pair, never the silent
    /// hole `to_i16`'s NaN saturation would have left. The healthy
    /// control first (a finite listener never counts), then the
    /// three refusal classes: a NaN listener position (the whole
    /// path refuses), an infinite basis vector (the pan refuses,
    /// the distance stays real), and finite positions whose
    /// DERIVED distance overflows to inf (the falloff refuses, the
    /// pan stays real — the geometry is never distorted).
    #[test]
    fn listener_path_non_finite_refusals_are_counted_and_guarded() {
        // The healthy control: the ordinary finite path — hard
        // right at 5 units, the finding-9 shape — counts NOTHING.
        {
            let (mut mixer, shared) = core();
            shared.submit(&[footstep_at([5.0, 0.0, 0.0])], Listener::default());
            mixer.drain_commands();
            let out = render_collect(&mut mixer, 256);
            let left: i64 = (0..256).map(|frame| out[frame * 2].abs() as i64).sum();
            let right: i64 = (0..256).map(|frame| out[frame * 2 + 1].abs() as i64).sum();
            assert_eq!(left, 0, "the finite path is unchanged: hard right");
            assert!(right > 1000, "the finite path is audible (energy {right})");
            assert_eq!(
                shared.counters.pans_refused.load(Ordering::Relaxed),
                0,
                "a finite listener path never refuses"
            );
        }
        // A NaN listener position: the whole path refuses —
        // counted once — and the guarded answers (center pan, no
        // attenuation) keep the burst audible on BOTH channels.
        {
            let (mut mixer, shared) = core();
            let listener = Listener {
                position: [f32::NAN, 0.0, 0.0],
                ..Listener::default()
            };
            shared.submit(&[footstep_at([5.0, 0.0, 0.0])], listener);
            mixer.drain_commands();
            assert_eq!(
                shared.counters.pans_refused.load(Ordering::Relaxed),
                1,
                "the NaN listener position is counted, never silent"
            );
            let voice = mixer
                .voices
                .iter()
                .find(|voice| voice.active)
                .expect("the refused voice still plays — fail-safe audible");
            assert_eq!(
                voice.gain,
                pan_gains(0.0),
                "the guarded answer is the equal-power center at full reach"
            );
            let out = render_collect(&mut mixer, 256);
            let left: i64 = (0..256).map(|frame| out[frame * 2].abs() as i64).sum();
            let right: i64 = (0..256).map(|frame| out[frame * 2 + 1].abs() as i64).sum();
            assert!(
                left > 1000,
                "the refused burst is audible left (energy {left})"
            );
            assert!(
                right > 1000,
                "the refused burst is audible right (energy {right})"
            );
        }
        // An infinite basis vector (the audit's inf/inf pathway):
        // the PAN refuses to center while the distance stays real —
        // the falloff still applies (exactly 4/5 at 5 units past a
        // 4-unit reference), so the guarded gains are the
        // equal-power center scaled by the true reach.
        {
            let (mut mixer, shared) = core();
            let listener = Listener {
                right: [f32::INFINITY, 0.0, 0.0],
                ..Listener::default()
            };
            shared.submit(&[footstep_at([5.0, 0.0, 0.0])], listener);
            mixer.drain_commands();
            assert_eq!(
                shared.counters.pans_refused.load(Ordering::Relaxed),
                1,
                "the infinite basis vector is counted"
            );
            let voice = mixer
                .voices
                .iter()
                .find(|voice| voice.active)
                .expect("the refused voice still plays");
            let (center, _) = pan_gains(0.0);
            let reach = 4.0f32 / 5.0f32; // the real falloff at 5 units (exact f32 division)
            assert_eq!(
                voice.gain,
                (center * reach, center * reach),
                "center pan, real distance: the falloff is not distorted by the pan's refusal"
            );
            let out = render_collect(&mut mixer, 256);
            let left: i64 = (0..256).map(|frame| out[frame * 2].abs() as i64).sum();
            let right: i64 = (0..256).map(|frame| out[frame * 2 + 1].abs() as i64).sum();
            assert!(left > 1000, "audible left (energy {left})");
            assert!(right > 1000, "audible right (energy {right})");
        }
        // Finite positions, overflowing distance: a source past
        // ~1.9e19 units squares past f32::MAX, so the DERIVED
        // Euclidean distance is inf — the falloff refuses to
        // no-attenuation and the refusal is counted, while the PAN
        // stays REAL (hard right — every pan input was finite).
        {
            let (mut mixer, shared) = core();
            shared.submit(&[footstep_at([1.0e20, 0.0, 0.0])], Listener::default());
            mixer.drain_commands();
            assert_eq!(
                shared.counters.pans_refused.load(Ordering::Relaxed),
                1,
                "the overflowing derived distance is counted"
            );
            let voice = mixer
                .voices
                .iter()
                .find(|voice| voice.active)
                .expect("the refused voice still plays");
            assert_eq!(
                voice.gain,
                pan_gains(1.0),
                "the pan is real (hard right); only the falloff refused"
            );
            let out = render_collect(&mut mixer, 256);
            let left: i64 = (0..256).map(|frame| out[frame * 2].abs() as i64).sum();
            let right: i64 = (0..256).map(|frame| out[frame * 2 + 1].abs() as i64).sum();
            assert_eq!(left, 0, "hard right is left-silent");
            assert!(right > 1000, "audible right at full reach (energy {right})");
        }
    }

    /// CA-21 — the overflow submit preserves the FIFO order and the
    /// per-batch listener pairing EXACTLY (the finding-9 atomic
    /// publication contract), with the refused tail accounted
    /// identically: batch 1 (8 triggers, the north listener) fills
    /// the ring partially; batch 2 (the ring's remaining free space
    /// plus 28 more, the south listener) admits only that free space
    /// and refuses the rest. The queued ring must read: batch 1's 8
    /// commands in order carrying the north listener, then batch 2's
    /// admitted prefix in order carrying the south listener — and
    /// `triggers_dropped` == 28 exactly. The pre-fix and post-fix
    /// shapes admit the SAME set (the first `capacity − count`
    /// triggers of each batch, in order); this pins that the
    /// restructured copy preserves it.
    #[test]
    fn overflow_submit_preserves_fifo_pairing_and_the_identical_refused_count() {
        let (mut mixer, shared) = core();
        let north = Listener {
            position: [-3.0, 0.0, 0.0],
            ..Listener::default()
        };
        let south = Listener {
            position: [3.0, 0.0, 0.0],
            forward: [0.0, 0.0, -1.0],
            right: [-1.0, 0.0, 0.0],
            ..Listener::default()
        };
        let first: Vec<SoundTrigger> = (0..8).map(|i| footstep_at([i as f32, 0.0, 0.0])).collect();
        // The ring's remaining free space (capacity − 8) plus 28 more:
        // exactly 28 refused.
        let second_len = (TRIGGER_QUEUE_CAPACITY - 8) + 28;
        let second: Vec<SoundTrigger> = (0..second_len)
            .map(|i| footstep_at([100.0 + i as f32, 0.0, 0.0]))
            .collect();
        shared.submit(&first, north);
        shared.submit(&second, south);
        assert_eq!(
            shared.counters.triggers_dropped.load(Ordering::Relaxed),
            28,
            "the refused tail of the oversized second batch, exactly"
        );
        {
            let commands = shared
                .commands
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            assert_eq!(commands.count, TRIGGER_QUEUE_CAPACITY, "the ring is full");
            assert_eq!(commands.head, 0, "nothing drained yet");
            for slot in 0..TRIGGER_QUEUE_CAPACITY {
                let queued = commands.ring[slot];
                if slot < 8 {
                    assert_eq!(
                        queued.trigger.position[0], slot as f32,
                        "batch 1's triggers sit in FIFO order"
                    );
                    assert_eq!(queued.listener, north, "batch 1's listener is paired");
                } else {
                    assert_eq!(
                        queued.trigger.position[0],
                        100.0 + (slot - 8) as f32,
                        "batch 2's ADMITTED PREFIX sits in FIFO order after batch 1"
                    );
                    assert_eq!(queued.listener, south, "batch 2's listener is paired");
                }
            }
        }
        // And the drain consumes the full ring faithfully into the
        // bounded pool: 256 starts against 64 voices steal 192 (the
        // last 64 handouts win the pool — all batch-2 prefix
        // triggers), each spatialized against ITS OWN south listener
        // (hard left, left gain > 0, right gain exactly 0). This
        // discriminates the stale-listener failure mode: a drain
        // using the cell's INITIAL default listener would pan the
        // +X batch-2 sources hard RIGHT instead.
        mixer.drain_commands();
        let mut hard_right = 0;
        let mut hard_left = 0;
        for voice in &mixer.voices {
            if !voice.active || voice.looping {
                continue;
            }
            if voice.gain.0 == 0.0 && voice.gain.1 > 0.0 {
                hard_right += 1;
            }
            if voice.gain.1 == 0.0 && voice.gain.0 > 0.0 {
                hard_left += 1;
            }
        }
        assert_eq!(
            shared
                .commands
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .count,
            0,
            "the drain empties the full ring"
        );
        assert_eq!(
            hard_left, VOICE_COUNT,
            "the pool's voices all carry batch 2's south-listener gains"
        );
        assert_eq!(hard_right, 0, "no stale default-listener panning leaked in");
        assert_eq!(
            shared.counters.voices_stolen.load(Ordering::Relaxed),
            (8 + (TRIGGER_QUEUE_CAPACITY - 8) - VOICE_COUNT) as u64,
            "the pool bound steals the rest, fail-visible"
        );
    }

    /// Residency is constant across warmed renders (§4.4): the
    /// counted bytes do not move while voices come and go.
    #[test]
    fn residency_is_constant_across_renders() {
        let (mut mixer, shared) = core();
        let before = mixer.resident_bytes();
        assert!(before > 0);
        shared.submit(
            &[footstep_at([1.0, 0.0, 1.0]), ambience()],
            Listener::default(),
        );
        mixer.drain_commands();
        render_collect(&mut mixer, 8192);
        assert_eq!(mixer.resident_bytes(), before);
    }

    /// Unmapped classes are silence (the policy table is
    /// authoritative), not an error and not a voice.
    #[test]
    fn unmapped_classes_are_silence() {
        let (mut mixer, shared) = core();
        shared.submit(
            &[SoundTrigger {
                class: 999,
                ..footstep_at([1.0, 0.0, 0.0])
            }],
            Listener::default(),
        );
        mixer.drain_commands();
        assert!(mixer.voices.iter().all(|voice| !voice.active));
        let out = render_collect(&mut mixer, 64);
        assert!(out.iter().all(|&sample| sample == 0));
    }

    /// FINDING 9's DECIDING TEST — the delayed drain. Two batches
    /// publish with two OPPOSITE listener headings (the same
    /// listener position, the basis turned 180°: north is the
    /// default forward +Z / right +X; south is forward −Z /
    /// right −X), with NO drain between the publications — the
    /// drain is delayed across both, the batched-callback regime.
    /// The same world source at [5, 0, 0] is hard RIGHT of the north
    /// listener (pan +1, gains exactly (0, 0.8)) and hard LEFT of
    /// the south one (pan −1, gains exactly (0.8, 0)) — the pan
    /// endpoints are bit-exact table nodes. Each batch's transient
    /// must pan according to ITS OWN listener: a drain that used the
    /// LATEST listener for both would leave one voice pair entirely
    /// on one side; a drain that used a stale older snapshot (here,
    /// the cell's initial default) would miss the south batch's
    /// side. Both failure modes are caught twice — at the voice
    /// gains (per-batch attribution) and in the mixed PCM energy.
    #[test]
    fn a_delayed_drain_spatializes_each_batch_against_its_own_listener() {
        let (mut mixer, shared) = core();
        let north = Listener {
            position: [-3.0, 0.0, 0.0],
            ..Listener::default()
        };
        let south = Listener {
            position: [3.0, 0.0, 0.0],
            forward: [0.0, 0.0, -1.0],
            right: [-1.0, 0.0, 0.0],
            ..Listener::default()
        };
        // Two publications, no drain between (the delay).
        shared.submit(&[footstep_at([5.0, 0.0, 0.0])], north);
        shared.submit(&[footstep_at([5.0, 0.0, 0.0])], south);
        // ONE drain after both.
        mixer.drain_commands();
        // Per-batch attribution at the voice gains: exactly one
        // hard-right voice (left gain exactly 0 — the north batch)
        // and exactly one hard-left voice (right gain exactly 0 —
        // the south batch).
        let mut hard_right = 0;
        let mut hard_left = 0;
        for voice in &mixer.voices {
            if !voice.active || voice.looping {
                continue;
            }
            if voice.gain.0 == 0.0 {
                hard_right += 1;
            }
            if voice.gain.1 == 0.0 {
                hard_left += 1;
            }
        }
        assert_eq!(
            hard_right, 1,
            "the north-listener batch is hard right (left gain exactly 0)"
        );
        assert_eq!(
            hard_left, 1,
            "the south-listener batch is hard left (right gain exactly 0)"
        );
        // And in the mixed PCM: BOTH channels carry real energy —
        // the left channel is exactly the south batch's burst, the
        // right exactly the north batch's (a single-listener drain
        // would leave one channel exactly silent).
        let out = render_collect(&mut mixer, 256);
        let left: i64 = (0..256).map(|frame| out[frame * 2].abs() as i64).sum();
        let right: i64 = (0..256).map(|frame| out[frame * 2 + 1].abs() as i64).sum();
        assert!(
            left > 1000,
            "the south batch's transient is audible left (energy {left})"
        );
        assert!(
            right > 1000,
            "the north batch's transient is audible right (energy {right})"
        );
    }

    /// FINDING 9, the interleaved regime: a drain runs BETWEEN the
    /// two publications (the ordinary per-period cadence). The first
    /// batch's gains are FIXED at its voice start (emission-time
    /// spatialization), so the second publication cannot re-pan it,
    /// and the second batch pans against its own snapshot.
    #[test]
    fn an_interleaved_drain_keeps_each_batch_with_its_own_listener() {
        let (mut mixer, shared) = core();
        let north = Listener::default();
        let south = Listener {
            forward: [0.0, 0.0, -1.0],
            right: [-1.0, 0.0, 0.0],
            ..Listener::default()
        };
        shared.submit(&[footstep_at([5.0, 0.0, 0.0])], north);
        mixer.drain_commands();
        let first = render_collect(&mut mixer, 256);
        let left: i64 = (0..256).map(|frame| first[frame * 2].abs() as i64).sum();
        let right: i64 = (0..256)
            .map(|frame| first[frame * 2 + 1].abs() as i64)
            .sum();
        assert_eq!(left, 0, "the north batch is right-only");
        assert!(right > 1000, "the north batch is audible (energy {right})");
        // The turn: the same source published against the south
        // listener, drained on a later period. The FIRST voice keeps
        // the gains fixed at its start (emission-time
        // spatialization — the later publication cannot re-pan it);
        // the new voice is hard left.
        shared.submit(&[footstep_at([5.0, 0.0, 0.0])], south);
        mixer.drain_commands();
        let mut fixed_right = 0;
        let mut hard_left = 0;
        for voice in &mixer.voices {
            if !voice.active || voice.looping {
                continue;
            }
            if voice.gain.0 == 0.0 && voice.gain.1 > 0.0 {
                fixed_right += 1;
            }
            if voice.gain.1 == 0.0 && voice.gain.0 > 0.0 {
                hard_left += 1;
            }
        }
        assert_eq!(
            fixed_right, 1,
            "the north batch's gains stay fixed at their voice start"
        );
        assert_eq!(hard_left, 1, "the south batch is hard left");
    }

    /// The nonblocking drain law, preserved by the atomic
    /// publication: while the producer holds the command cell
    /// (mid-publication), the drain takes nothing and RETURNS — a
    /// blocking lock would deadlock this very test (its timeout is
    /// the non-blocking proof). The queued pair stays for the next
    /// period, and that later drain spatializes it against ITS OWN
    /// listener, not whatever the producer is publishing now.
    #[test]
    fn a_busy_command_cell_defers_the_drain_without_blocking() {
        let (mut mixer, shared) = core();
        shared.submit(&[footstep_at([1.0, 0.0, 0.0])], Listener::default());
        let guard = shared
            .commands
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        mixer.drain_commands();
        assert!(
            mixer.voices.iter().all(|voice| !voice.active),
            "the drain deferred one period (nothing started)"
        );
        assert_eq!(guard.count, 1, "the publication is still queued");
        drop(guard);
        mixer.drain_commands();
        assert!(
            mixer.voices.iter().any(|voice| voice.active),
            "the deferred publication drains on the next period"
        );
    }

    /// FINDING 11a — the allocation law MEASURED (not inferred from
    /// residency): the IDENTICAL callback body
    /// ([`MixerCore::run_callback`]) runs under the host-allocation
    /// counting seam, under PRODUCER CONTENTION (a thread hammering
    /// the command cell's lock, so some drains take the cell and
    /// some defer — both paths measured), across MULTI-CHUNK
    /// requests (five-plus chunks plus an odd trailing sample, the
    /// ignored-half-frame path), on both the success path and the
    /// rejected-write path. Zero Rust allocations, exactly, on both.
    /// What this deliberately cannot see is SDL's side of the real
    /// sink (its internal copy, and its error-string construction on
    /// a rejected write) — that boundary is documented at the
    /// `callback` implementation.
    #[test]
    fn the_callback_body_allocates_nothing_under_contention() {
        let (mut mixer, shared) = core();
        shared.submit(
            &[footstep_at([3.0, 0.0, -2.0]), ambience()],
            Listener::default(),
        );
        // The contender: allocation-free lock hammering on the
        // command cell (spawned BEFORE the measured scopes — thread
        // spawn itself allocates, outside the measurement).
        let stop = Arc::new(AtomicBool::new(false));
        let contender_shared = Arc::clone(&shared);
        let contender_stop = Arc::clone(&stop);
        let contender = thread::spawn(move || {
            while !contender_stop.load(Ordering::Relaxed) {
                if let Ok(guard) = contender_shared.commands.try_lock() {
                    drop(guard);
                }
            }
        });
        // Seam self-check: the counter must actually COUNT (a
        // deliberate allocation inside a scope reads back ≥ 1 —
        // without this, a dead seam would pass the zero assertions
        // below vacuously).
        let scope = HostAllocScope::new();
        let probe: Vec<u8> = Vec::with_capacity(1024);
        let probe_count = scope.totals().0;
        drop(probe);
        assert!(
            probe_count >= 1,
            "the counting seam counts a known allocation (read {probe_count})"
        );
        // The success path: 64 invocations, multi-chunk requests
        // with an odd trailing sample count.
        let scope = HostAllocScope::new();
        let mut accepting = |_: &[i16]| true;
        for _ in 0..64 {
            mixer.run_callback((MIX_CHUNK_FRAMES as i32) * 5 + 7, &mut accepting);
        }
        let success_allocations = scope.totals().0;
        // The rejected-write path: our side of the failure boundary.
        let scope = HostAllocScope::new();
        mixer.run_callback((MIX_CHUNK_FRAMES as i32) * 3, &mut |_: &[i16]| false);
        let rejection_allocations = scope.totals().0;
        stop.store(true, Ordering::Relaxed);
        contender.join().expect("the contender finishes");
        assert_eq!(
            success_allocations, 0,
            "the callback body's success path allocates nothing (contented, multi-chunk)"
        );
        assert_eq!(
            rejection_allocations, 0,
            "our side of the rejected-write path allocates nothing"
        );
        // The measured runs really were the callback body: the
        // counters moved (contention made drains defer — the deferral
        // law is the drain retrying on a LATER invocation, so WHICH
        // invocation wins the cell is scheduler luck, never the law
        // under test).
        assert!(
            shared.counters.callbacks.load(Ordering::Relaxed) >= 65,
            "the measured invocations counted themselves"
        );
        assert!(
            shared.counters.write_rejections.load(Ordering::Relaxed) >= 1,
            "the rejecting sink's refusal is counted"
        );
        // The drain+start event, OBSERVED rather than windowed: a
        // loaded runner can let the contender win every measured
        // try_lock race (all drains legitimately defer), so the bed's
        // residency is captured as an event through the same real
        // callback body — a bounded catch-up drive right after the
        // measured phase, once the contender has joined and the
        // command cell is uncontended so the next invocation drains.
        // The bed is idempotent, resident, and steal-skipped: a start
        // that landed inside the measured runs is observed
        // identically here, so the assertion checks the drain law,
        // not where the race landed.
        let mut bed_started = false;
        for _ in 0..8 {
            mixer.run_callback(MIX_CHUNK_FRAMES as i32, &mut accepting);
            bed_started = mixer
                .voices
                .iter()
                .any(|voice| voice.active && voice.looping);
            if bed_started {
                break;
            }
        }
        assert!(
            bed_started,
            "the callback body drains the queued commands and starts the bed voice looping"
        );
    }

    /// FINDING 11c — the rejected write, tested separately: the
    /// refusal is COUNTED (never silent), the already-mixed chunk is
    /// DROPPED (the device plays silence for it; the frames are
    /// never re-submitted — the voices' cursors advanced when the
    /// chunk was rendered), the drain still ran BEFORE the put (the
    /// queued publication became a voice — the refusal is on the
    /// output side only), and the NEXT invocation continues
    /// normally without another refusal.
    #[test]
    fn a_rejected_write_is_counted_dropped_and_the_next_callback_continues() {
        let (mut mixer, shared) = core();
        shared.submit(&[ambience()], Listener::default());
        mixer.run_callback(512, &mut |_: &[i16]| false);
        assert_eq!(
            shared.counters.write_rejections.load(Ordering::Relaxed),
            1,
            "the refusal is counted, never silent"
        );
        assert_eq!(shared.counters.callbacks.load(Ordering::Relaxed), 1);
        assert!(
            mixer
                .voices
                .iter()
                .any(|voice| voice.active && voice.looping),
            "the drain ran before the put: the trigger became a voice"
        );
        // The recovery: the next invocation with a healthy sink
        // continues — no retry of the dropped frames (they are gone;
        // the bed loops, so the continuation is audible), and no
        // second refusal is invented.
        mixer.run_callback(MIX_CHUNK_FRAMES as i32 * 2, &mut |_: &[i16]| true);
        assert_eq!(
            shared.counters.write_rejections.load(Ordering::Relaxed),
            1,
            "exactly one refusal, counted once"
        );
        assert_eq!(shared.counters.callbacks.load(Ordering::Relaxed), 2);
        let out = render_collect(&mut mixer, 256);
        assert!(
            out.iter().any(|&sample| sample != 0),
            "audio flows again after the recovery"
        );
    }
}
