//! M4 — the replay fixture: the FIRST SHAREABLE DETERMINISTIC BUG
//! REPORT (the owner's M4M5 chain directive §2, verbatim: "Replay
//! the same supported scripted input twice and compare fingerprints
//! — THIS IS THE FIRST SHAREABLE DETERMINISTIC BUG-REPORT fixture;
//! record it as the canonical example (project revision + inputs +
//! tick fingerprints)"), and §1b's earning clause: this fixture is
//! the SECOND CONSUMER that earns m4a's scripting hooks
//! (`PlaySession::run_scripted` + `PlaySession::fingerprint_hex` —
//! AGENTS.md priority 8, a second real consumer earns the
//! abstraction).
//!
//! ## The canonical example (the recipe later bug reports copy)
//!
//! A PostRust deterministic bug report attaches exactly three
//! things, and every one of them is reproducible from this file:
//!
//! 1. **PROJECT REVISION** — the git commit the run stood on.
//!    Record it first (the report is meaningless without it):
//!
//!    ```text
//!    git rev-parse HEAD
//!    ```
//!
//! 2. **INPUTS** — the supported scripted input sequence: the
//!    authored scene (the reference room, the crate at its layout
//!    default translation — `CANONICAL_CRATE_TRANSLATION`) plus the
//!    intent script (`CANONICAL_SCRIPT`: nine named gestures, 210
//!    ticks, every intent's look delta exactly zero — the engine's
//!    documented libm-free scripted-workload class, so the trace
//!    arithmetic is IEEE-exact and the digests platform-uniform).
//!
//! 3. **TICK FINGERPRINTS** — the player-trace digest at every
//!    segment boundary (`PINNED_CHECKPOINTS`; run the battery with
//!    `--nocapture` and it prints the live table).
//!
//! ## Reproduce and compare
//!
//! From a checkout of the recorded revision:
//!
//! ```text
//! cargo test -p engine-slice --test replay_fixture -- --nocapture
//! ```
//!
//! The headless composition (no graphics toolchain — the E10
//! configuration the play core is always-compiled for):
//!
//! ```text
//! cargo test -p engine-slice --no-default-features --features sqlite \
//!     --test replay_fixture
//! ```
//!
//! The battery IS the comparison: it drives the same script twice
//! through `PlaySession::run_scripted` and compares every
//! checkpoint's `fingerprint_hex` — byte-identical, and equal to
//! the pinned record (a second developer's run either matches the
//! report's digests, or the mismatch IS the bug report). The two
//! bite controls prove the comparison is not vacuous: a
//! deliberately diverging input sequence, and a mid-run state
//! mutation through the supported camera toggle, each yield a
//! differing fingerprint from the first affected checkpoint onward
//! — while every checkpoint before the divergence stays
//! byte-identical (the digest is a faithful function of the tick
//! prefix: the bisection property time-travel debugging rides).
//!
//! The restart leg composes from landed surfaces alone: a project
//! created, gracefully closed, and reopened round-trips the
//! authored scene, and the replay driven from the REOPENED
//! project's crate reproduces the pinned fingerprints exactly (the
//! fourth witness; the hub's interactive routing to these project
//! calls is the m2c/m3e hub batteries' own pin).
//!
//! D2-R4-debug (2026-12-13): the canonical record now lives in the
//! library (`engine_slice::replay_report`) and is TRANSFERABLE —
//! `engine-slice --replay-record <dir>` writes it as a package
//! (the bound report plus the copied authorized asset) a second
//! operator replays offline in a fresh process
//! (`--replay-verify <dir>`, the `replay_transfer` battery's
//! contract); the boundary-tie witness below pins the package's own
//! rows to this file's pinned digests.

use engine_core::{CameraMode, MoveIntent};
use engine_slice::app::play::{PlayPhase, PlayReadout, PlaySession};
// D2-R4-debug: the canonical record now lives in the library — the
// transferable bug report (`replay_report`) records THE SAME script
// this fixture pins, from one source (the boundary-tie witness
// below pins the package's own rows to this file's pinned digests,
// so neither can drift).
use engine_slice::replay_report::{
    CANONICAL_CRATE_TRANSLATION, CANONICAL_SCRIPT, CANONICAL_SPAWN_FEET, TOTAL_TICKS,
    canonical_intent_at, intent,
};

mod common;

/// One full replay: a FRESH session derived from the authored scene
/// (the same derivation every play start takes — the isolation
/// contract: the translation moves by value, no authored state is
/// held), the given intent script driven segment by segment, the
/// trace fingerprint recorded at every segment boundary. Returns
/// the checkpoint record and the final readout.
fn scripted_run(
    crate_translation: [f32; 3],
    intent_at: impl Fn(u64) -> MoveIntent,
) -> (Vec<(u64, String)>, PlayReadout) {
    let mut session = PlaySession::start(crate_translation);
    let mut checkpoints = Vec::with_capacity(CANONICAL_SCRIPT.len());
    for &(ticks, _, _) in CANONICAL_SCRIPT.iter() {
        session.run_scripted(ticks, &intent_at);
        let readout = session.readout();
        checkpoints.push((readout.tick, session.fingerprint_hex()));
    }
    (checkpoints, session.readout())
}

/// THE TICK FINGERPRINTS: the canonical record's pinned digest at
/// every segment boundary — originally MEASURED at the m4c lane tree
/// over base 3bc8858 (the post-#131 main, m4a's play core landed;
/// the campaign report reports/m4c-<tip>.md carries the tree SHA,
/// the raw logs, and the double-run evidence), and RE-PINNED at
/// R4-1c: the authored crate is now one dynamic rigid prism, so the
/// walking player pushes it and the player's own trace changes from
/// the tick-50 boundary onward (tick 10's open-floor spawn prefix
/// is unchanged; the bite controls below prove the comparison still
/// bites on the dynamic course). These pins are the bug report's
/// expected result: a second developer on this revision reproduces
/// exactly these bytes (16 hex characters — the FNV-1a 64-bit
/// digest, zero-padded).
const PINNED_CHECKPOINTS: [(u64, &str); 9] = [
    (10, "4e416715870b5b23"),
    (50, "754c8884d6bdf66e"),
    (70, "602b8de8801b5178"),
    (100, "17862e9550b2f236"),
    (125, "ab991c13ee93add9"),
    (140, "83b71a698c9f7272"),
    (180, "840dab59d9c04555"),
    (200, "f1e39450bc96c0e1"),
    (210, "14204f34a72530c7"),
];

/// THE REPLAY FIXTURE — the M4 exit demonstration's replay leg: the
/// SAME supported scripted input, driven TWICE from the SAME
/// authored scene on the SAME project revision, produces
/// byte-identical tick fingerprints at EVERY segment boundary and
/// identical final readouts. Identical inputs produce identical
/// execution — the determinism house pillar, held here as a PRODUCT
/// feature (the shareable bug report), never a gate. The pinned
/// digests are the canonical record; under `--nocapture` this
/// witness prints the record's table (the shareable form).
#[test]
fn the_same_scripted_input_replays_byte_identically_at_every_checkpoint() {
    assert_eq!(
        CANONICAL_SCRIPT
            .iter()
            .map(|&(ticks, _, _)| ticks)
            .sum::<u64>(),
        TOTAL_TICKS,
        "the script table and the stated total cannot drift"
    );
    assert_eq!(
        CANONICAL_SCRIPT.len(),
        PINNED_CHECKPOINTS.len(),
        "every segment boundary carries a pinned digest"
    );

    // The record's scene half, pinned where the replay derives from
    // it: the §1a spawn, nothing executed yet.
    let spawn = PlaySession::start(CANONICAL_CRATE_TRANSLATION).readout();
    assert_eq!(
        spawn.player.position, CANONICAL_SPAWN_FEET,
        "the session derives the §1a spawn from the authored scene"
    );
    assert_eq!(spawn.tick, 0, "a fresh session has executed nothing");

    let (checkpoints_a, readout_a) = scripted_run(CANONICAL_CRATE_TRANSLATION, canonical_intent_at);
    let (checkpoints_b, readout_b) = scripted_run(CANONICAL_CRATE_TRANSLATION, canonical_intent_at);

    assert_eq!(
        readout_a.tick, TOTAL_TICKS,
        "every scripted tick executed (no discard, no skip)"
    );
    assert_eq!(
        readout_a.phase,
        PlayPhase::Running,
        "the scripted drive bypasses the live phase (the fixture owns its cadence)"
    );
    assert_eq!(
        checkpoints_b, checkpoints_a,
        "the two runs' checkpoint records are byte-identical"
    );
    assert_eq!(
        readout_b, readout_a,
        "the two runs' final readouts are identical"
    );
    assert_ne!(
        readout_a.player.position, CANONICAL_SPAWN_FEET,
        "the script walked the player through the room"
    );
    assert!(
        readout_a.player.on_ground,
        "the closing gesture settles the player back onto a surface"
    );

    // The canonical record: every segment boundary's executed tick
    // and trace digest, exactly the pinned bytes.
    for ((tick, digest), (want_tick, want_digest)) in
        checkpoints_a.iter().zip(PINNED_CHECKPOINTS.iter())
    {
        assert_eq!(
            (*tick, digest.as_str()),
            (*want_tick, *want_digest),
            "the pinned record's checkpoint at tick {tick}"
        );
        assert_eq!(
            digest.len(),
            16,
            "the FNV-1a 64-bit digest is 16 zero-padded hex characters"
        );
    }
    for (tick, digest) in &checkpoints_a {
        println!("replay fixture: tick {tick} fingerprint {digest}");
    }
}

/// THE BITE CONTROL (the comparison must BITE — the red-first
/// discipline applied to the comparison itself, never by weakening
/// a pinned case): a deliberately diverging input sequence — ONE
/// tick of the script mutated: tick 63, inside the mount attempt,
/// strafes left instead of moving forward — yields a differing
/// fingerprint from the FIRST checkpoint after the mutated tick
/// onward, while every checkpoint before it stays byte-identical
/// (the digest is a faithful function of the tick prefix — the
/// bisection property a deterministic bug report's time-travel
/// debugging rides).
#[test]
fn a_deliberately_diverging_input_yields_a_differing_fingerprint() {
    const DIVERGENCE_TICK: u64 = 63;
    let (canonical, canonical_readout) =
        scripted_run(CANONICAL_CRATE_TRANSLATION, canonical_intent_at);
    let (divergent, divergent_readout) = scripted_run(CANONICAL_CRATE_TRANSLATION, |tick| {
        if tick == DIVERGENCE_TICK {
            intent(0, -1, false, false)
        } else {
            canonical_intent_at(tick)
        }
    });

    for ((tick, canonical_digest), (divergent_tick, divergent_digest)) in
        canonical.iter().zip(divergent.iter())
    {
        assert_eq!(tick, divergent_tick, "both runs execute the same cadence");
        if *tick <= DIVERGENCE_TICK {
            assert_eq!(
                divergent_digest, canonical_digest,
                "the prefix through tick {tick} is untouched by the tick-{DIVERGENCE_TICK} mutation"
            );
        } else {
            assert_ne!(
                divergent_digest, canonical_digest,
                "the mutation at tick {DIVERGENCE_TICK} must show at checkpoint {tick}"
            );
        }
    }
    assert_ne!(
        divergent_readout.player.position, canonical_readout.player.position,
        "one mutated tick leaves the final pose diverged"
    );
}

/// THE SECOND BITE CONTROL (the directive's mutated intermediate
/// tick): the same script with a supported STATE mutation applied
/// mid-run — the camera toggle (the C key's decision), applied at
/// the tick-70 boundary — yields a differing fingerprint from the
/// first checkpoint after the mutation onward (every subsequent
/// trace entry records the third-person camera mode), while the
/// prefix stays byte-identical. The player never moves differently:
/// only the recorded state changed, and the digest sees it anyway.
#[test]
fn a_mid_run_state_mutation_yields_a_differing_fingerprint() {
    const MUTATION_AFTER_TICK: u64 = 70;
    let (canonical, canonical_readout) =
        scripted_run(CANONICAL_CRATE_TRANSLATION, canonical_intent_at);

    let mut session = PlaySession::start(CANONICAL_CRATE_TRANSLATION);
    let mut mutated = Vec::with_capacity(CANONICAL_SCRIPT.len());
    let mut executed = 0u64;
    for &(ticks, _, _) in CANONICAL_SCRIPT.iter() {
        session.run_scripted(ticks, canonical_intent_at);
        executed += ticks;
        if executed == MUTATION_AFTER_TICK {
            session.toggle_camera();
        }
        let readout = session.readout();
        mutated.push((readout.tick, session.fingerprint_hex()));
    }
    let mutated_readout = session.readout();

    for ((tick, canonical_digest), (mutated_tick, mutated_digest)) in
        canonical.iter().zip(mutated.iter())
    {
        assert_eq!(tick, mutated_tick, "both runs execute the same cadence");
        if *tick <= MUTATION_AFTER_TICK {
            assert_eq!(
                mutated_digest, canonical_digest,
                "the prefix through tick {tick} predates the mutation"
            );
        } else {
            assert_ne!(
                mutated_digest, canonical_digest,
                "the camera toggle at the tick-{MUTATION_AFTER_TICK} boundary must show at \
                 checkpoint {tick}"
            );
        }
    }
    assert_eq!(
        canonical_readout.player.camera_mode,
        CameraMode::FirstPerson,
        "the canonical run stays first person"
    );
    assert_eq!(
        mutated_readout.player.camera_mode,
        CameraMode::ThirdPerson,
        "the mutated run carries the toggle (the mutation actually fired)"
    );
}

/// THE RESTART LEG (the exit demonstration's replay shape): replay
/// after save/quit/reopen from the same revision — a project
/// created, gracefully closed, and reopened round-trips the
/// authored scene, and the canonical script driven from the
/// REOPENED project's crate reproduces the pinned tick
/// fingerprints exactly (twice: the reopened replay is itself
/// deterministic). Composed entirely from landed surfaces
/// (`ProjectService::create`/`close`/`open`, `PlaySession::start` by
/// value) — no wiring of its own.
#[cfg(feature = "sqlite")]
#[test]
fn replay_after_save_quit_and_reopen_reproduces_the_pinned_fingerprints() {
    use engine_slice::app::ProjectService;

    let scratch = common::temp_root("m4c-replay-restart");
    let project_dir = scratch.join("project");
    let project = ProjectService::create(&project_dir).expect("create the project");
    let authored = project.object().translation;
    project.close().expect("the graceful close (quit)");

    let reopened = ProjectService::open(&project_dir).expect("reopen the project");
    assert_eq!(
        reopened.object().translation,
        authored,
        "the authored scene round-trips through save/quit/reopen"
    );
    assert_eq!(
        authored, CANONICAL_CRATE_TRANSLATION,
        "the project's authored default IS the fixture's canonical scene"
    );

    // Two replays from the reopened project's own authored value:
    // identical to each other AND to the pinned record — the
    // round-trip changes nothing the replay sees.
    let (checkpoints_a, _) = scripted_run(reopened.object().translation, canonical_intent_at);
    let (checkpoints_b, _) = scripted_run(reopened.object().translation, canonical_intent_at);
    reopened
        .close()
        .expect("the reopened project closes cleanly");
    assert_eq!(
        checkpoints_b, checkpoints_a,
        "the two replays from the reopened project are byte-identical"
    );
    for ((tick, digest), (want_tick, want_digest)) in
        checkpoints_a.iter().zip(PINNED_CHECKPOINTS.iter())
    {
        assert_eq!(
            (*tick, digest.as_str()),
            (*want_tick, *want_digest),
            "the reopened replay reproduces the pinned record at tick {tick}"
        );
    }
}

/// THE BOUNDARY-TIE WITNESS (D2-R4-debug): the TRANSFERABLE bug
/// report — the package the `--replay-record` mode writes — carries
/// this fixture's own canonical record (the same script, the same
/// snapshot, single-sourced in `replay_report`), and its per-tick
/// rows at the segment boundaries carry EXACTLY this file's pinned
/// digests (the package's tick table is the same replay the
/// checkpoint comparison above drives, one tick at a time — the
/// scripted drive is cadence-independent). Neither half can drift:
/// a changed script moves the package's segment table, a changed
/// engine moves the tick rows, and this witness fails on both.
#[test]
fn the_transferable_report_rows_carry_the_pinned_checkpoint_digests() {
    use std::process::Command;

    let package = common::temp_root("r4-debug-boundary-tie");
    let output = Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(["--replay-record", package.to_str().unwrap()])
        .output()
        .expect("spawn the engine-slice binary");
    assert!(
        output.status.success(),
        "the canonical package records (stderr: {})",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = std::fs::read_to_string(package.join("report.txt"))
        .expect("the package carries its report");

    // The package's input script IS the canonical script (the
    // report's segment rows, re-derived from the single source).
    for (index, &(ticks, held, _)) in CANONICAL_SCRIPT.iter().enumerate() {
        let expected = format!(
            "segment: ticks={ticks} forward={} strafe={} jump={} sprint={} \
             look-yaw={:08x} look-pitch={:08x}",
            held.forward,
            held.strafe,
            u8::from(held.jump_pressed),
            u8::from(held.sprint),
            held.look.0.to_bits(),
            held.look.1.to_bits(),
        );
        let row = report
            .lines()
            .filter(|line| line.starts_with("segment: "))
            .nth(index)
            .unwrap_or_else(|| panic!("the report's segment row {index}"));
        assert_eq!(
            row, expected,
            "the package's segment row {index} is the canonical script's"
        );
    }

    // The package's tick rows at the segment boundaries carry the
    // pinned digests (the fixture's own record, in the package).
    for &(want_tick, want_digest) in PINNED_CHECKPOINTS.iter() {
        let prefix = format!("tick: {want_tick} trace=");
        let row = report
            .lines()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("the report's tick {want_tick} row"));
        let rest = row
            .strip_prefix(&prefix)
            .expect("the prefix was found above");
        let (trace, dynamics) = rest
            .split_once(" dynamics=")
            .expect("the tick row carries both digests");
        assert_eq!(
            trace, want_digest,
            "the package's tick {want_tick} trace digest is the pinned record's"
        );
        assert_eq!(
            dynamics.len(),
            16,
            "the dynamics digest is the FNV-1a 64-bit hex form"
        );
    }
}
