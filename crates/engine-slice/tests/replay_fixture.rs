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

use engine_core::{CameraMode, MoveIntent};
use engine_slice::app::play::{PlayPhase, PlayReadout, PlaySession};

mod common;

/// The authored scene the fixture plays: the reference room with
/// the crate at its LAYOUT default translation `[0, 0, 0]` — the
/// room exactly as `assets/reference-room/layout.json` authors it.
/// The crate sits directly in the spawn's walking path, so the
/// canonical script below walks into its face, attempts the mount,
/// and reaches the back wall. Since R4-1c the crate is DYNAMIC: the
/// walk becomes a push, so the recorded trace exercises the
/// collision core AND the rigid-prism interaction, not just
/// open-floor movement.
const CANONICAL_CRATE_TRANSLATION: [f32; 3] = [0.0, 0.0, 0.0];

/// The reference room's player spawn (§1a): feet on the walking
/// surface at the room's front half, facing −Z into the room.
const CANONICAL_SPAWN_FEET: [f32; 3] = [0.0, 0.0, 2.5];

/// One segment of the canonical script: a number of ticks, the
/// intent held through them, and the gesture's name (the bug
/// report's INPUTS table — a report reader can read the run).
type Segment = (u64, MoveIntent, &'static str);

/// The intent constructor for the canonical script: every field
/// explicit, the look delta exactly zero — the engine's libm-free
/// scripted-workload discipline (engine-core's own doc: bit-stable
/// traces are claimed only for runs whose yaw and pitch stay
/// exactly zero), so the pinned digests are platform-uniform.
const fn intent(forward: i8, strafe: i8, jump_pressed: bool, sprint: bool) -> MoveIntent {
    MoveIntent {
        forward,
        strafe,
        jump_pressed,
        sprint,
        look: (0.0, 0.0),
    }
}

/// THE INPUTS: the canonical script — 210 ticks in nine named
/// gestures over the reference room, from the §1a spawn. The crate
/// at the origin sits in the walking path: the second gesture
/// presses into its face, the third attempts the mount, the fifth
/// reaches the back wall's clamp.
const CANONICAL_SCRIPT: [Segment; 9] = [
    (10, intent(0, 0, false, false), "settle at the spawn"),
    (
        40,
        intent(1, 0, false, false),
        "walk forward into the crate's face",
    ),
    (
        20,
        intent(1, 0, true, false),
        "the mount attempt — jump forward onto the crate",
    ),
    (
        30,
        intent(0, 1, false, false),
        "strafe right along the room",
    ),
    (
        25,
        intent(1, 0, false, true),
        "sprint forward to the back wall",
    ),
    (15, intent(0, 0, true, false), "a free jump at the wall"),
    (
        40,
        intent(-1, 0, false, false),
        "walk back toward the open side",
    ),
    (
        20,
        intent(0, -1, false, false),
        "strafe left past the crate",
    ),
    (10, intent(0, 0, false, false), "settle at the walk's end"),
];

/// The script's total tick count (the first witness pins the table
/// and the stated total together — they cannot drift).
const TOTAL_TICKS: u64 = 210;

/// The script as the drive surface takes it: the intent for an
/// ABSOLUTE logical tick index (the segment table IS the function —
/// a tick belongs to the first segment whose accumulated extent
/// covers it; `run_scripted` hands the closure the driver's global
/// headless tick index, so segments compose without boundary
/// arithmetic at the call sites).
fn canonical_intent_at(tick: u64) -> MoveIntent {
    let mut covered = 0u64;
    for &(ticks, held, _) in CANONICAL_SCRIPT.iter() {
        covered += ticks;
        if tick < covered {
            return held;
        }
    }
    panic!("the canonical script covers exactly {TOTAL_TICKS} ticks (asked for {tick})");
}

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
