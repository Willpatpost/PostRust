//! E7 (the project-review audit, §E7) — the trace-retention session
//! policy across a gameplay reset. All headless: no SDL, no GPU, no
//! process spawns — the witnesses drive the same `CombatDemo`
//! progression routes the interactive and scripted paths use.
//!
//! The defect these tests were written against (fail-first):
//! `run_combat_demo` disables per-tick trace recording at startup
//! (the cadence-dependent live input is not a determinism surface),
//! but pressing R reconstructs the driver through `PlayerDriver::new`
//! — whose recording default is ON — so every reset silently turned
//! unbounded per-tick recording back on. The audit's native probe
//! measured zero retained entries after 100 ms before the reset and
//! SIX after the same interval following it (28 B/entry; at the 60
//! ticks/s rate ≈ 6 MB of entries per hour of recording, before
//! spare vector capacity). The fix makes the policy a SESSION
//! policy: `CombatDemo::reset` inherits the previous driver's
//! recording setting into the rebuilt driver, and the scripted
//! replay path (which never disables recording) is untouched.

use std::time::Duration;

use engine_core::MoveIntent;
use engine_slice::combat_demo::CombatDemo;

fn idle() -> MoveIntent {
    MoveIntent::default()
}

/// The audit's probe interval: 100 ms at the demo's 60 Hz tick rate
/// is exactly six fixed ticks (the audit's measured retention after
/// the reset).
const PROBE: Duration = Duration::from_millis(100);
/// The executed-tick count one probe interval grants.
const PROBE_TICKS: u64 = 6;

/// INTERACTIVE MODE (recording off, `run_combat_demo`'s exact startup
/// call): retention stays EMPTY across repeated rounds — the reset
/// must inherit the session's trace policy, never silently re-enable
/// per-tick recording (the defect retained six entries per probe
/// after the first reset, and would keep growing every round).
#[test]
fn interactive_trace_retention_stays_flat_across_repeated_rounds() {
    let mut demo = CombatDemo::new();
    demo.driver.set_trace_recording(false);

    let step = demo.advance_frame(PROBE, idle(), false);
    assert_eq!(u64::from(step.executed_ticks), PROBE_TICKS);
    assert!(
        demo.driver.trace().is_empty(),
        "recording off: nothing retained before any reset"
    );

    for round in 1..=4u64 {
        demo.reset();
        let step = demo.advance_frame(PROBE, idle(), false);
        assert_eq!(
            u64::from(step.executed_ticks),
            PROBE_TICKS,
            "round {round}: the fresh round runs its ticks"
        );
        assert!(
            demo.driver.trace().is_empty(),
            "round {round}: the defect rebuilt the driver with recording ON \
             — the trace policy is a session policy and must survive the \
             reset (the audit measured six retained entries per 100 ms, \
             28 B/entry, ≈ 6 MB/h at the 60 ticks/s rate)"
        );
    }
    assert_eq!(demo.encounter.rounds, 4, "the rounds actually reset");
}

/// SCRIPTED MODE (recording on — the headless replay default):
/// full traces SURVIVE the reset — the fix must not swing the other
/// way and disable recording for the deterministic replay path, and
/// the post-reset round reproduces the first round's trace
/// bit-for-bit (the headless fingerprint stability the audit pins).
#[test]
fn scripted_trace_recording_survives_reset_in_full_mode() {
    let mut demo = CombatDemo::new();

    let run_probe = |demo: &mut CombatDemo| {
        for _ in 0..PROBE_TICKS {
            demo.tick(idle(), false);
        }
        demo.driver.trace_fingerprint_hex()
    };
    let first = run_probe(&mut demo);
    assert_eq!(
        demo.driver.trace().len() as u64,
        PROBE_TICKS,
        "full recording: one entry per executed tick"
    );

    demo.reset();
    let second = run_probe(&mut demo);
    assert_eq!(
        demo.driver.trace().len() as u64,
        PROBE_TICKS,
        "the reset must not disable recording — the scripted replay path \
         keeps its full traces"
    );
    assert_eq!(
        first, second,
        "the reset reproduces the round's trace bit-for-bit (the headless \
         fingerprint is stable across resets)"
    );
}
