//! The Rust-native behavior seam (R4-1a, scripting ladder step 1).
//!
//! A behavior is deterministic gameplay code over an explicit input
//! record. The seam deliberately stays small: one step function, one
//! state fingerprint, and a replay verifier. The first consumer is
//! the gatehouse replay fixture in `engine-slice`; this module owns
//! no game rules and knows nothing about worlds, entities, or a
//! future scripting host.
//!
//! Determinism contract: every input that can change a behavior's
//! future must be in [`Behavior::Input`] or in the behavior's
//! construction state. [`verify_replay`] builds the behavior twice,
//! applies the same flat input sequence to both, and compares the
//! initial state and every post-step state fingerprint. A mismatch is
//! a typed [`ReplayDivergence`] carrying the first divergent tick
//! (0 is the initial state), never a silently accepted replay.
//!
//! Fingerprints use the engine's stable FNV-1a oracle under the
//! dedicated [`BEHAVIOR_REPLAY_DOMAIN`]. The domain is new: it does
//! not reinterpret the existing `engine-core/player-trace/1` records
//! or any save/replay wire format.

use std::error::Error;
use std::fmt;

use crate::Fingerprinter;

/// The per-tick behavior-replay fingerprint domain. Deliberately
/// separate from `engine-core/player-trace/1` and every wire format:
/// a tick number plus the behavior's own state encoding.
pub const BEHAVIOR_REPLAY_DOMAIN: &str = "engine-core/behavior-replay/1";

/// One deterministic unit of gameplay logic.
///
/// `step` receives exactly one captured input. `fingerprint` must
/// encode every piece of behavior-local state that can influence a
/// future step, using stable fixed-width writes (float bit patterns,
/// explicit tags for enums/options). Implementations must not read
/// clocks, ambient process state, or unordered iteration.
pub trait Behavior {
    /// The flat per-tick input record this behavior consumes.
    type Input;

    /// Advances the behavior by exactly one logical tick.
    fn step(&mut self, input: &Self::Input);

    /// Writes the complete replay-relevant behavior state.
    fn fingerprint(&self, fp: &mut Fingerprinter);
}

/// The state fingerprint after one logical tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickFingerprint {
    /// 1-based tick number; 0 is reserved for the initial state.
    pub tick: u64,
    /// FNV-1a over domain, tick number, and behavior state.
    pub fingerprint: u64,
}

/// The result of replaying one flat input sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    initial: u64,
    ticks: Vec<TickFingerprint>,
}

impl Replay {
    /// The tick-0 fingerprint (before any input is applied).
    pub fn initial_fingerprint(&self) -> u64 {
        self.initial
    }

    /// One entry per applied input, numbered from 1.
    pub fn ticks(&self) -> &[TickFingerprint] {
        &self.ticks
    }
}

/// The first observed replay mismatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayDivergence {
    /// 0 for initial state; otherwise the 1-based input tick.
    pub tick: u64,
    /// Fingerprint from the first fresh replay.
    pub expected: u64,
    /// Fingerprint from the second fresh replay.
    pub actual: u64,
}

impl fmt::Display for ReplayDivergence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "behavior replay diverged at tick {}: expected {:016x}, actual {:016x}",
            self.tick, self.expected, self.actual
        )
    }
}

impl Error for ReplayDivergence {}

fn fingerprint_at<B: Behavior + ?Sized>(behavior: &B, tick: u64) -> u64 {
    let mut fp = Fingerprinter::new();
    fp.write_str(BEHAVIOR_REPLAY_DOMAIN);
    fp.write_u64(tick);
    behavior.fingerprint(&mut fp);
    fp.finish()
}

/// Replays `inputs` through one behavior instance, returning the
/// initial fingerprint and one fingerprint per input tick.
pub fn replay<B: Behavior>(behavior: &mut B, inputs: &[B::Input]) -> Replay {
    let initial = fingerprint_at(behavior, 0);
    let mut ticks = Vec::with_capacity(inputs.len());
    for (index, input) in inputs.iter().enumerate() {
        behavior.step(input);
        let tick = index as u64 + 1;
        ticks.push(TickFingerprint {
            tick,
            fingerprint: fingerprint_at(behavior, tick),
        });
    }
    Replay { initial, ticks }
}

/// Builds the behavior twice, replays the same captured inputs, and
/// returns the first run's record only if the two runs agree at the
/// initial state and every tick.
pub fn verify_replay<B, F>(inputs: &[B::Input], mut build: F) -> Result<Replay, ReplayDivergence>
where
    B: Behavior,
    F: FnMut() -> B,
{
    let mut first_behavior = build();
    let first = replay(&mut first_behavior, inputs);
    let mut second_behavior = build();
    let second = replay(&mut second_behavior, inputs);

    if first.initial != second.initial {
        return Err(ReplayDivergence {
            tick: 0,
            expected: first.initial,
            actual: second.initial,
        });
    }
    for (expected, actual) in first.ticks.iter().zip(&second.ticks) {
        if expected.fingerprint != actual.fingerprint {
            return Err(ReplayDivergence {
                tick: expected.tick,
                expected: expected.fingerprint,
                actual: actual.fingerprint,
            });
        }
    }
    Ok(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct Counter(u64);

    impl Behavior for Counter {
        type Input = u64;

        fn step(&mut self, input: &u64) {
            self.0 = self.0.wrapping_add(*input);
        }

        fn fingerprint(&self, fp: &mut Fingerprinter) {
            fp.write_u64(self.0);
        }
    }

    #[test]
    fn replay_numbers_inputs_from_one_and_verifies_two_fresh_runs() {
        let inputs = [3, 1, 4, 1, 5];
        let mut behavior = Counter(7);
        let direct = replay(&mut behavior, &inputs);
        assert_eq!(direct.ticks().len(), inputs.len());
        assert_eq!(direct.ticks()[0].tick, 1);
        assert_eq!(direct.ticks()[4].tick, 5);
        assert_ne!(direct.initial_fingerprint(), direct.ticks()[0].fingerprint);

        let verified = verify_replay(&inputs, || Counter(7)).expect("a pure behavior verifies");
        assert_eq!(verified, direct, "the verifier returns the first run");
        assert_eq!(behavior.0, 21, "the input stream was actually applied");
    }

    #[test]
    fn verification_reports_initial_and_step_divergence() {
        let initial = verify_replay(&[1], || Counter(9)).map(|_| ());
        assert!(initial.is_ok(), "identical construction verifies");

        let mut builds = 0;
        let divergence = verify_replay(&[1], || {
            builds += 1;
            Counter(builds)
        })
        .expect_err("different initial states must fail");
        assert_eq!(divergence.tick, 0);
        assert_ne!(divergence.expected, divergence.actual);
        assert!(divergence.to_string().contains("tick 0"));

        // State outside the captured input can change between two
        // otherwise identical runs: it must surface at the exact tick
        // whose post-state first observes it.
        use std::sync::atomic::{AtomicU64, Ordering};
        static AMBIENT: AtomicU64 = AtomicU64::new(0);

        struct Leaky(u64);
        impl Behavior for Leaky {
            type Input = ();

            fn step(&mut self, _input: &()) {
                self.0 = AMBIENT.fetch_add(1, Ordering::Relaxed) + 1;
            }

            fn fingerprint(&self, fp: &mut Fingerprinter) {
                fp.write_u64(self.0);
            }
        }

        let divergence = verify_replay(&[(), (), ()], || Leaky(0))
            .expect_err("ambient state must fail the replay");
        assert_eq!(divergence.tick, 1);
        assert_ne!(divergence.expected, divergence.actual);
    }
}
