//! E10 — the headless-presentation surface contract, in BOTH
//! configurations (the file compiles everywhere; the cfg arms select
//! what each build can honestly assert).
//!
//! * The HEADLESS build (`--no-default-features --features sqlite`):
//!   the simulation, persistence, replay, and selftest modes run
//!   GREEN through the real binary — the finding's acceptance, "a
//!   fresh headless build can run the normal simulation and
//!   persistence self-tests" — and every presentation mode refuses
//!   with the SAME typed feature message (nonzero exit, the mode and
//!   the missing feature named, never an SDL/Vulkan environment
//!   error). The 2026-12-02 front-door ruling adds its headless
//!   half here: a NO-MODE launch refuses the same way (the project
//!   hub is a presentation surface) instead of silently falling
//!   back to the stdin prompt.
//! * The DEFAULT build (presentation ON): the interactive modes keep
//!   their E11 option contracts byte-identically (the malformed-FPS
//!   refusal fires from the parser, not a feature gate), and the
//!   always-compiled preference mirror is pinned against the
//!   renderer's own enums — same parse acceptance, same `as_str`
//!   resolution, same `Debug` formatting — so the two can never
//!   drift apart.
//!
//! The feature-graph witnesses themselves (the feature exists, is
//! default-on, and owns the renderer/shell dependency edges) live in
//! `tests/presentation_feature.rs`.

use std::path::PathBuf;
use std::process::{Command, Output};

mod common;

fn run_binary(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(args)
        .output()
        .expect("spawn the engine-slice binary")
}

#[cfg(not(feature = "presentation"))]
fn fresh_dir(label: &str) -> PathBuf {
    common::temp_root(&format!("e10-headless-surface-{label}"))
}

/// The refusal shape every presentation mode must take in a headless
/// build: nonzero exit plus a stderr that names the MODE and the
/// missing FEATURE (never a silent fall-through to the stdin prompt,
/// never the environment's SDL/Vulkan error).
#[cfg(not(feature = "presentation"))]
fn assert_feature_refusal(output: &Output, mode: &str) {
    assert!(
        !output.status.success(),
        "the headless build must refuse {mode} nonzero (stderr: {})",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("requires the `presentation` feature"),
        "the {mode} refusal must name the feature:\n{stderr}"
    );
    assert!(
        stderr.contains(mode),
        "the refusal must name the mode {mode}:\n{stderr}"
    );
}

// ------------------------------------------------------------------
// The HEADLESS configuration's contract (the E10 acceptance).
// ------------------------------------------------------------------

#[cfg(not(feature = "presentation"))]
#[test]
fn headless_build_runs_the_simulation_and_selftests() {
    // The pinned selftest outputs — byte-identical to the default
    // build's (the sim/persist cores are untouched by the feature).
    let output = run_binary(&["--fingerprint-selftest"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "engine=6504123a47cab66f\nstate=937bd3b6f56f07e0\n",
        "the fingerprint selftest stays the CI-pinned two lines"
    );
    let output = run_binary(&["--save-selftest"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "save-len=1209\nsave-fnv=c6c1b46c7d21843b\n",
        "the save selftest stays the CI-pinned two lines"
    );
    // The headless simulation: the resolved-settings line and the
    // report's own config line (the E11 observability contract).
    let output = run_binary(&["--sim", "--ticks", "5"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("sim: ticks=5 cadence=60 Hz presence=none"),
        "the resolved settings line must lead the output:\n{stdout}"
    );
    assert!(stdout.contains("headless simulation"), "{stdout}");
}

#[cfg(not(feature = "presentation"))]
#[test]
fn headless_build_runs_the_persistence_campaign_and_scenario_replay() {
    // A bounded headless campaign: founded, closed clean.
    let root = fresh_dir("campaign");
    let campaign = root.join("campaign");
    let output = run_binary(&[
        "--demo-persist",
        campaign.to_str().unwrap(),
        "--headless",
        "--ticks",
        "3",
    ]);
    assert!(
        output.status.success(),
        "the bounded headless campaign must stay green:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("campaign: founded"),
        "the founded banner must stay:\n{stdout}"
    );
    let _ = std::fs::remove_dir_all(&root);
    // The deterministic headless sibling demos (no GPU, no window).
    for mode in [
        "--player-headless",
        "--playable-headless",
        "--combat-headless",
        "--encounter-headless",
    ] {
        let output = run_binary(&[mode]);
        assert!(
            output.status.success(),
            "{mode} must run in the headless build:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[cfg(not(feature = "presentation"))]
#[test]
fn headless_build_refuses_every_presentation_mode_with_the_feature_message() {
    // The interactive/window modes: refused at parse time, nonzero,
    // the feature named — never an SDL/Vulkan environment error.
    for args in [
        &["--render", "--frames", "2"][..],
        &["--window"][..],
        &["--window", "--dummy"][..],
        &["--corner"][..],
        &["--scene", "garage"][..],
        &["--player"][..],
        &["--playable"][..],
        &["--combat"][..],
        &["--encounter"][..],
        &["--soak", "10"][..],
        &["--benchmark-render"][..],
        &["--benchmark-encounter"][..],
        &["--benchmark-ripple-visibility"][..],
        #[cfg(feature = "sqlite")]
        &["--app"][..],
    ] {
        let output = run_binary(args);
        assert_feature_refusal(&output, args[0]);
    }
    // The graphical campaign form: the resolved settings print, then
    // the typed refusal (the headless twin stays the documented
    // route).
    let root = fresh_dir("graphical-refusal");
    let campaign = root.join("never");
    let output = run_binary(&["--demo-persist", campaign.to_str().unwrap()]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("the graphical campaign requires the `presentation` feature"),
        "{stderr}"
    );
    assert!(
        stderr.contains("--headless"),
        "the refusal must direct to the headless form:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&root);
    // The unrecognized-argument guard still holds ahead of the mode
    // dispatch (a flag-shaped typo never falls through to stdin).
    let output = run_binary(&["--rendr"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unrecognized argument --rendr"), "{stderr}");
}

/// The 2026-12-02 front-door ruling's headless half: zero arguments
/// selects the project hub — a presentation surface — so the
/// headless build refuses typed (the E10 discipline), NEVER
/// silently falling back to the stdin prompt the historical default
/// was. The refusal names the feature, the modes that remain, and
/// --stdin (the prompt is pure CPU and stays headless-reachable
/// through the explicit flag).
#[cfg(not(feature = "presentation"))]
#[test]
fn headless_zero_arguments_refuse_typed_pointing_at_the_headless_modes() {
    let output = run_binary(&[]);
    assert!(
        !output.status.success(),
        "the headless build must refuse a no-mode launch nonzero (stdout: {})",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("no mode selected: the project hub requires the `presentation` feature"),
        "{stderr}"
    );
    assert!(
        stderr.contains("simulation, persistence, replay, and selftest modes remain available"),
        "the refusal must name the headless modes:\n{stderr}"
    );
    assert!(
        stderr.contains("--stdin opens the interactive workbench prompt"),
        "the refusal must point at the prompt's explicit flag:\n{stderr}"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains("workbench prompt"),
        "the refused launch must not open the prompt:\n{stdout}"
    );
}

// ------------------------------------------------------------------
// The DEFAULT configuration's contract (nothing regressed).
// ------------------------------------------------------------------

#[cfg(feature = "presentation")]
#[test]
fn graphical_modes_keep_their_e11_option_refusals_under_the_feature() {
    // The typed CLI's refusals stay byte-identical with the feature
    // ON: the malformed FPS value is refused by the PARSER (the E11
    // contract), exactly as the corpus pins — the feature gate never
    // intercepts a value error.
    let output = run_binary(&["--render", "--fps", "banana", "--frames", "2"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--fps requires 1-1000 or uncapped"),
        "{stderr}"
    );
}

#[cfg(feature = "presentation")]
#[test]
fn preference_mirror_matches_the_renderer_enums_exactly() {
    // The always-compiled mirror is pinned against the renderer's own
    // enums under the feature: the same parse acceptance map, the
    // same as_str resolution, the same Debug formatting (the
    // resolved-settings prints), and the identity conversion — the
    // two families can never drift.
    use engine_slice::presentation_options as mirror;

    for text in ["auto", "fifo", "mailbox", "immediate", "AUTO", " Fifo "] {
        assert_eq!(
            mirror::PresentModePreference::parse(text),
            mirror::PresentModePreference::parse(text),
            "deterministic parse"
        );
        assert_eq!(
            mirror::PresentModePreference::parse(text).is_some(),
            engine_renderer::PresentModePreference::parse(text).is_some(),
            "the acceptance map must match for {text:?}"
        );
    }
    for text in ["auto", "on", "off", "sometimes", "ON"] {
        assert_eq!(
            mirror::ValidationPreference::parse(text).is_some(),
            engine_renderer::ValidationPreference::parse(text).is_some(),
            "the acceptance map must match for {text:?}"
        );
    }
    for preference in [
        mirror::PresentModePreference::Auto,
        mirror::PresentModePreference::Fifo,
        mirror::PresentModePreference::Mailbox,
        mirror::PresentModePreference::Immediate,
    ] {
        let renderer = preference.to_renderer();
        assert_eq!(preference.as_str(), renderer.as_str());
        assert_eq!(
            format!("{preference:?}"),
            format!("{renderer:?}"),
            "the Debug formatting must match (the resolved-settings \
             prints ride as_str — the SHELL-10 correction — whose parity \
             the assert above pins; the Debug parity keeps the two enums' \
             whole observable surface identical)"
        );
    }
    for preference in [
        mirror::ValidationPreference::Auto,
        mirror::ValidationPreference::On,
        mirror::ValidationPreference::Off,
    ] {
        let renderer = preference.to_renderer();
        assert_eq!(
            format!("{preference:?}"),
            format!("{renderer:?}"),
            "the Debug formatting must match"
        );
    }
    // The mirror's documented map: auto and fifo both select the
    // vsync baseline (the renderer's historical spelling pair).
    assert_eq!(
        mirror::PresentModePreference::parse("fifo"),
        Some(mirror::PresentModePreference::Auto)
    );
    assert_eq!(
        mirror::PresentModePreference::parse("mailbox").map(|p| p.as_str()),
        Some("mailbox")
    );
}

#[test]
fn demo_options_preferences_are_feature_independent() {
    // The shared campaign options carry the ALWAYS-COMPILed
    // preference mirror: the same DemoOptions literal constructs in
    // every configuration (the headless replay parses the same
    // command lines the graphical loop does — the fields exist
    // without the renderer dependency).
    let options = engine_slice::persist_demo::DemoOptions {
        campaign_dir: PathBuf::from("/nonexistent-e10-surface"),
        fps: 60,
        present: engine_slice::presentation_options::PresentModePreference::Auto,
        frames: None,
        overlay: true,
        validation: engine_slice::presentation_options::ValidationPreference::Auto,
        headless: true,
        headless_ticks: 0,
        action_at: None,
        poison_at_tick: None,
        abort_at_tick: None,
        park_publication_at_tick: None,
        evidence: None,
        evidence_fail_writes: false,
        scenario: None,
        scenario_seed: None,
        soak_wall_seconds: None,
        stabilization_deadline_secs: None,
    };
    assert_eq!(
        options.present,
        engine_slice::presentation_options::PresentModePreference::Auto
    );
    assert_eq!(
        format!("{:?}", options.present),
        "Auto",
        "the resolved-settings Debug spelling is the renderer's own"
    );
}
