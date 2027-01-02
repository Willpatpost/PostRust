//! E11 CLI compatibility corpus: the typed command line's observable
//! contract, spawned against the REAL binary (the same shape as
//! `cli_fps_rejection.rs` — the refusals below all happen during the
//! single up-front parse pass, before any SDL/Vulkan/window, store,
//! or campaign initialization, so every check is GPU-free and
//! deterministic on every platform).
//!
//! Two halves, both executable:
//!
//! * RED WITNESSES (fail on the pre-E11 cascade, green after the
//!   typed parser): the audit's defects — `--sim --ticks invalid`
//!   exited 0 after the 600-tick default; `--fingerprint-selftest
//!   --sim --ticks 1` succeeded printing only the selftest (the
//!   ambiguous-mode acceptance); several modes silently retained
//!   defaults on malformed values (`--fps banana`, `--soak abc`,
//!   `--player-headless --script spin`, `--demo-persist … --ticks
//!   abc`); unknown options were silently ignored outside
//!   `--corner`/`--scene`; the resolved workload was not printed;
//!   and (nov29audit SHELL-01, the E11 D-1 residual) the five soak
//!   flags took the next token verbatim as a value —
//!   `--evidence-dir --no-overlay` created a directory literally
//!   named `--no-overlay` and reported `overlay=true` — and the
//!   same class's `--app` twin (na4's recorded residual, closed by
//!   the 2026-12-01 §2d dispatch) took the project root the same
//!   way: `--app new --no-overlay` created a project literally
//!   named `--no-overlay`. The 2026-12-02 front-door ruling adds
//!   its own RED witnesses (the owner's walkthrough finding #1):
//!   `--stdin` opens the workbench prompt behind its explicit flag,
//!   and the help text states the no-mode → project-hub contract.
//! * COMPATIBILITY (green before AND after): the valid historical
//!   invocations CI pins — the selftest outputs, the `--sim` digest
//!   report, the presence scenarios, help precedence, the
//!   unknown-cell exit code, the integrated-soak guard, corner's
//!   pre-existing strictness, and one bounded `--demo-persist
//!   --headless` campaign run.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod common;

#[cfg(all(
    feature = "sqlite",
    feature = "presentation",
    feature = "crash-test-seams"
))]
#[path = "cli_corpus/pusher_recovery.rs"]
mod pusher_recovery;

fn run_binary(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(args)
        .output()
        .expect("spawn the engine-slice binary")
}

/// SHELL-01 (nov29audit): the flag-shaped-value witnesses spawn
/// with their OWN working directory, because the pre-fix parser's
/// silent misconfiguration was observable exactly there — it
/// created the evidence directory from a RELATIVE flag-shaped
/// token (a directory literally named like the eaten flag).
fn run_binary_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("spawn the engine-slice binary")
}

/// The refusal shape every malformed measurement command must take:
/// nonzero exit plus a stderr that names the flag and the problem
/// (never a silent default, never a silent clamp).
fn assert_refusal(output: &Output, needle: &str) {
    assert!(
        !output.status.success(),
        "the binary must exit nonzero (stderr: {})",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(needle),
        "stderr must contain {needle:?}:\n{stderr}"
    );
}

fn fresh_dir(label: &str) -> PathBuf {
    common::temp_root(&format!("e11-cli-corpus-{label}"))
}

// ------------------------------------------------------------------
// RED WITNESSES — the audit's defect shapes, asserted in their
// demanded (post-E11) form. Each of these exits 0 or prints a
// different error on the pre-E11 cascade.
// ------------------------------------------------------------------

#[test]
fn sim_refuses_a_malformed_tick_count_instead_of_running_the_default() {
    // The audit's headline defect: `--sim --ticks invalid` exited 0
    // after silently running the 600-tick default.
    let output = run_binary(&["--sim", "--ticks", "invalid"]);
    assert_refusal(&output, "--ticks");
}

#[test]
fn sim_refuses_unknown_option_typos_instead_of_silently_ignoring_them() {
    // `--tick` (the typo) was silently ignored and the 600-tick
    // default workload ran — "a typo can silently benchmark a
    // different workload".
    let output = run_binary(&["--sim", "--tick", "5"]);
    assert_refusal(&output, "unrecognized");
    let output = run_binary(&["--sim", "--seed", "not-a-number"]);
    assert_refusal(&output, "--seed");
}

#[test]
fn sim_refuses_a_missing_tick_value() {
    let output = run_binary(&["--sim", "--ticks"]);
    assert_refusal(&output, "--ticks requires a value");
}

#[test]
fn fingerprint_selftest_refuses_the_ambiguous_mode_combination() {
    // The audit's second named defect: `--fingerprint-selftest --sim
    // --ticks 1` succeeded, printing only the selftest — the --sim
    // workload was silently dropped. Automation modes must reject
    // ambiguous selection loudly.
    let output = run_binary(&["--fingerprint-selftest", "--sim", "--ticks", "1"]);
    assert_refusal(&output, "ambiguous");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains("engine="),
        "the refused combination must not run the selftest:\n{stdout}"
    );
}

#[test]
fn ambiguous_mode_pairs_are_refused_before_any_workload_runs() {
    // The cascade's precedence silently picked one mode and dropped
    // the other (--sim outranked --render; a mid-argv
    // --benchmark-perf-sweep was ignored entirely).
    let output = run_binary(&["--sim", "--render"]);
    assert_refusal(&output, "ambiguous");
    let output = run_binary(&["--sim", "--benchmark-perf-sweep", "floor-4"]);
    assert_refusal(&output, "ambiguous");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains("headless simulation"),
        "the refused combination must not run the sim:\n{stdout}"
    );
}

#[test]
fn demo_persist_refuses_a_malformed_fps_before_the_campaign_runs() {
    // `--fps banana` was lenient-ignored (the 60 default) — a
    // supposedly uncapped measurement paced at 60. The refusal must
    // happen before any campaign directory is created.
    let root = fresh_dir("fps-malformed");
    let campaign = root.join("never-created");
    let output = run_binary(&[
        "--demo-persist",
        campaign.to_str().unwrap(),
        "--headless",
        "--ticks",
        "30",
        "--fps",
        "banana",
    ]);
    assert_refusal(&output, "--fps requires 1-1000 or uncapped");
    assert!(
        !campaign.exists(),
        "the refusal must precede any store initialization ({campaign:?})"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn demo_persist_refuses_a_malformed_automation_tick_before_creating_a_store() {
    // `--action-at soon` was silently dropped (None) — the same
    // retain-the-default defect on an automation flag.
    let root = fresh_dir("action-malformed");
    let campaign = root.join("never-created");
    let output = run_binary(&[
        "--demo-persist",
        campaign.to_str().unwrap(),
        "--headless",
        "--ticks",
        "30",
        "--action-at",
        "soon",
    ]);
    assert_refusal(&output, "--action-at");
    assert!(
        !campaign.exists(),
        "the refusal must precede any store initialization ({campaign:?})"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn demo_persist_refuses_flag_shaped_soak_values_instead_of_eating_them() {
    // SHELL-01 (nov29audit, the E11 D-1 residual): the five soak
    // flags took the next token VERBATIM as a value. Both corpus
    // witnesses below parsed clean at the pre-fix tree and exited
    // 0: `--evidence-dir --no-overlay` created a directory
    // literally named `--no-overlay` in the process's working
    // directory while silently dropping the overlay-off request —
    // the resolved line reported `overlay=true` — and
    // `--evidence-dir --headless` ate the headless request the
    // same way (in the soak shape it silently converted a
    // requested headless run into the graphical one). The refusal
    // must precede every store and evidence write: nonzero exit,
    // the flag and the eaten token named, no directory created.
    for eaten in ["--no-overlay", "--headless"] {
        let root = fresh_dir("soak-flag-shaped");
        let campaign = root.join("campaign");
        let output = run_binary_in(
            &root,
            &[
                "--demo-persist",
                campaign.to_str().unwrap(),
                "--headless",
                "--scenario",
                "stage6-v1-short",
                "--evidence-dir",
                eaten,
            ],
        );
        assert_refusal(&output, "--evidence-dir requires a value");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!("(got flag {eaten})")),
            "the refusal names the eaten token:\n{stderr}"
        );
        assert!(
            !root.join(eaten).exists(),
            "no directory named {eaten} may exist — the refusal precedes all \
             filesystem work"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// The `--app` arm of SHELL-01 (na4's recorded residual, closed by
/// the 2026-12-01 §2d dispatch): `parse_app` took the root
/// directory BLINDLY — the pattern-match arity check alone, no
/// value check — so `--app new --no-overlay` created a project
/// literally named `--no-overlay` in the process's working
/// directory, and the open and move arms resolved the same
/// flag-shaped token as their project path (the open twin's
/// refusal named a missing directory `--headless`, the move twin
/// SAVED a project named `--no-overlay` — the flag-shaped token
/// reached the filesystem layer in every arm). The refusal now
/// routes through the ONE shared value-take
/// (`soak_scenario::value_after`, the same refusal the five soak
/// flags and the demo-persist skip use): nonzero exit, the command
/// and the eaten token named, no directory created — the refusal
/// precedes all filesystem work.
#[cfg(feature = "sqlite")]
#[test]
fn app_refuses_flag_shaped_roots_instead_of_naming_projects_after_them() {
    for (action, eaten) in [("new", "--no-overlay"), ("open", "--headless")] {
        let root = fresh_dir("app-flag-shaped");
        let output = run_binary_in(&root, &["--app", action, eaten]);
        assert_refusal(&output, &format!("--app {action} requires a value"));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!("(got flag {eaten})")),
            "the refusal names the eaten token:\n{stderr}"
        );
        assert!(
            !root.join(eaten).exists(),
            "no directory named {eaten} may exist — the refusal precedes all \
             filesystem work"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // The move arm takes a root too: the same refusal, ahead of the
    // id and coordinate parsing (the root is the first value take).
    let root = fresh_dir("app-flag-shaped-move");
    let misplaced = run_binary_in(&root, &["junk", "add-box", "room", "--app", "0", "0", "0"]);
    assert_refusal(&misplaced, "--app must precede");
    let output = run_binary_in(
        &root,
        &["--app", "move", "--no-overlay", "1", "0", "0", "0"],
    );
    assert_refusal(&output, "--app move requires a value");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("(got flag --no-overlay)"),
        "the refusal names the eaten token:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&root);

    // The bind-sign arm takes a root too: the same shared value-take,
    // ahead of the id and identity parsing (the SHELL-01 law holds of
    // every `--app` arm, including this lane's addition).
    let root = fresh_dir("app-flag-shaped-bind");
    let output = run_binary_in(
        &root,
        &["--app", "bind-sign", "--no-overlay", "1", &"ab".repeat(32)],
    );
    assert_refusal(&output, "--app bind-sign requires a value");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("(got flag --no-overlay)"),
        "the refusal names the eaten token:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(feature = "presentation")]
#[test]
// (E10: this witness exercises the --render parser's value
// refusal — a presentation mode; the headless build refuses
// the MODE at parse time instead, which headless_surface.rs
// covers in that configuration. The default configuration
// — where the X5 contract is pinned — runs this unchanged.)
fn render_refuses_a_malformed_fps_before_any_window_initialization() {
    // The lenient `Ok(None)` path silently kept the 60 default; the
    // process then proceeded to SDL/Vulkan initialization. The
    // refusal must name the flag instead.
    let output = run_binary(&["--render", "--fps", "banana", "--frames", "2"]);
    assert_refusal(&output, "--fps requires 1-1000 or uncapped");
}

#[test]
fn soak_refuses_a_malformed_duration_instead_of_defaulting_to_sixty() {
    // `--soak abc` silently unwrapped to the 60-second default.
    let output = run_binary(&["--soak", "abc"]);
    assert_refusal(&output, "--soak");
}

#[test]
fn player_headless_refuses_unknown_script_names() {
    // `--script spin` silently kept the WalkJump default.
    let output = run_binary(&["--player-headless", "--script", "spin"]);
    assert_refusal(&output, "--script");
}

#[test]
fn sim_prints_the_resolved_workload_settings() {
    // E11's observability half: the selected workload (target ticks,
    // cadence, presence) prints before the report.
    let output = run_binary(&["--sim", "--ticks", "5"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("sim: ticks=5 cadence=60 Hz presence=none"),
        "the resolved settings line must lead the output:\n{stdout}"
    );
}

// Local-only builds must print the same options and refuse to
// silently substitute a different provider for campaign.db.
fn assert_campaign_result(output: &Output) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    if cfg!(feature = "sqlite") {
        assert!(output.status.success(), "bounded campaign failed: {stderr}");
    } else {
        assert_eq!(output.status.code(), Some(1));
        assert!(
            stderr.contains("SQLite provider is required but not built"),
            "{stderr}"
        );
    }
}

#[test]
fn demo_persist_prints_the_resolved_workload_settings() {
    let root = fresh_dir("settings-line");
    let campaign = root.join("campaign");
    let output = run_binary(&[
        "--demo-persist",
        campaign.to_str().unwrap(),
        "--headless",
        "--ticks",
        "3",
    ]);
    assert_campaign_result(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("demo-persist: dir=") && stdout.contains("ticks=3"),
        "the resolved settings line must lead the output:\n{stdout}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn demo_persist_prints_the_resolved_present_word_for_an_explicit_fifo() {
    // SHELL-10 (nov29audit): an explicit `--present fifo` must print
    // its RESOLVED word, not the coerced variant's Debug ("Auto") —
    // the resolved-settings line rides `as_str` (Auto and Fifo both
    // present FIFO, the renderer's own resolution), the same resolved
    // word the run banners print.
    let root = fresh_dir("present-word");
    let campaign = root.join("campaign");
    let output = run_binary(&[
        "--demo-persist",
        campaign.to_str().unwrap(),
        "--headless",
        "--ticks",
        "1",
        "--present",
        "fifo",
    ]);
    assert_campaign_result(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("present=fifo"),
        "the resolved present word must match the explicit choice:\n{stdout}"
    );
    assert!(
        !stdout.contains("present=Auto"),
        "the coerced variant's Debug word must not stand in for the choice:\n{stdout}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// ------------------------------------------------------------------
// The 2026-12-02 front-door ruling (the owner's walkthrough finding
// #1, OWNER-RATIFIED): zero arguments opens the project hub; the
// workbench stdin prompt moves behind its explicit --stdin flag; a
// headless build refuses a no-mode launch typed. These witnesses pin
// the NEW contract from measured actuals — a deliberate,
// owner-authorized CLI contract change, never a silent repin (the
// historical no-args → prompt contract is gone; main.rs's own
// parse-level witnesses pin the hub selection and the headless
// refusal's exact message).
// ------------------------------------------------------------------

#[test]
fn stdin_flag_opens_the_workbench_prompt_and_exits_cleanly_on_eof() {
    // The prompt is reachable ONLY through the explicit flag now.
    // Spawned with closed stdin (Command::output), the prompt prints
    // the banner and shuts down cleanly on EOF — the same
    // window-free shape the historical no-args launch had, behind
    // the flag. The banner is a user-facing product surface: it
    // names the product (PostRust), never the workbench identity
    // (Sektor7) the walkthrough found stale.
    let output = run_binary(&["--stdin"]);
    assert!(
        output.status.success(),
        "--stdin must exit cleanly on EOF:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("PostRust — interactive workbench prompt"),
        "the banner must name the product and the surface:\n{stdout}"
    );
    assert!(
        stdout.contains("clean shutdown"),
        "EOF must remain the clean shutdown:\n{stdout}"
    );
    assert!(
        !stdout.contains("Sektor7"),
        "the user-facing banner carries no workbench identity:\n{stdout}"
    );
}

#[test]
fn help_states_the_no_mode_front_door_contract() {
    // The help text is the other user-facing product surface: the
    // usage block and the closing line must state the NEW contract
    // (no mode → the project hub; --stdin → the prompt), and the
    // pre-front-door closing line must be gone.
    let output = run_binary(&["--help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("--stdin"),
        "the prompt's explicit flag must be listed:\n{stdout}"
    );
    assert!(
        stdout.contains("no mode: the project hub"),
        "the usage line must state the front door:\n{stdout}"
    );
    assert!(
        !stdout.contains("Run without a mode for the interactive stdin prompt"),
        "the pre-front-door closing line is gone:\n{stdout}"
    );
}

// ------------------------------------------------------------------
// COMPATIBILITY — the valid historical invocations, green before and
// after the typed parser (CI pins and corpus greps from
// .github/workflows/engine-ci.yml, README.md and docs/PLAYER-INPUT.md).
// ------------------------------------------------------------------

#[test]
fn fingerprint_selftest_output_stays_the_pinned_two_lines() {
    let output = run_binary(&["--fingerprint-selftest"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout, "engine=6504123a47cab66f\nstate=937bd3b6f56f07e0\n",
        "the selftest output stays exactly the CI-pinned two lines"
    );
}

#[test]
fn save_selftest_output_stays_the_pinned_two_lines() {
    let output = run_binary(&["--save-selftest"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout, "save-len=1209\nsave-fnv=c6c1b46c7d21843b\n",
        "the selftest output stays exactly the CI-pinned two lines"
    );
}

#[test]
fn sim_historical_smoke_keeps_the_pinned_digest_report() {
    // The CI Stage 3 smoke: `--sim --ticks 300 --cadence 60`.
    let output = run_binary(&["--sim", "--ticks", "300", "--cadence", "60"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("executed 45717"), "{stdout}");
    assert!(stdout.contains("engine-lanes=5591d3eb05643e78"), "{stdout}");
    assert!(stdout.contains("state-lanes=9d90cb3bbd45b032"), "{stdout}");
}

#[test]
fn sim_presence_scenarios_keep_their_stage4_reports() {
    // The CI Stage 4 loop: `--sim --presence <scenario>`.
    for scenario in ["stationary", "walk", "tour"] {
        let output = run_binary(&["--sim", "--presence", scenario]);
        assert!(output.status.success(), "scenario {scenario}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("stage4="),
            "scenario {scenario} must keep its region report:\n{stdout}"
        );
    }
}

#[test]
fn help_wins_from_any_position_and_lists_the_modes() {
    for args in [&["--help"][..], &["-h"][..], &["--sim", "--help"][..]] {
        let output = run_binary(args);
        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("PostRust engine demos and benchmarks"));
        assert!(stdout.contains("--hud-scale"));
        assert!(!stdout.contains("Type 'help'"));
        // SHELL-12 (nov29audit): no dangling-pipe row in the mode
        // tables — the former stray `\| --benchmark-ripple-
        // visibility` line rendered a broken row; the joined row is
        // pinned so a re-split cannot regress silently.
        assert!(stdout.contains(
            "--benchmark-locomotion | --benchmark-behavior | --benchmark-ripple-visibility"
        ));
        assert!(!stdout.contains("\n| --"));
    }
}

#[test]
fn unknown_perf_sweep_cell_keeps_its_exit_two_refusal() {
    // The pre-existing strict refusal (cycle4-E) is preserved
    // verbatim, including its distinct exit code.
    let output = run_binary(&["--benchmark-perf-sweep", "bogus"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown perf-sweep cell 'bogus'"),
        "{stderr}"
    );
}

#[test]
fn integrated_soak_flags_still_require_demo_persist() {
    // The C3-F5B guard fires before mode dispatch (a soak flag with
    // no --demo-persist is refused even when a mode like --sim is
    // present).
    let output = run_binary(&["--sim", "--scenario", "stage6-v1"]);
    assert_refusal(&output, "require --demo-persist");
}

#[cfg(feature = "presentation")]
#[test]
// (E10: corner is a presentation mode; the headless build refuses
// the mode itself — covered by headless_surface.rs there. The
// default configuration runs this unchanged.)
fn corner_mode_keeps_its_pre_e11_strict_refusals() {
    // Corner was already the strict precedent (E11 generalizes it,
    // never weakens it) — including the check ORDER: the relational
    // rules fire before the weather value check.
    let output = run_binary(&["--corner", "--weather", "sunshine"]);
    assert_refusal(&output, "--weather rain requires --populated");
    let output = run_binary(&["--corner", "--populated", "--weather", "sunshine"]);
    assert_refusal(&output, "--weather sunshine is not supported");
    let output = run_binary(&["--corner", "--bogus"]);
    assert_refusal(&output, "unrecognized corner option");
}

#[cfg(feature = "sqlite")]
#[test]
fn app_creates_and_reopens_a_project_in_separate_processes() {
    let root = fresh_dir("editor-project");
    let project = root.join("Test Project");
    let path = project.to_str().unwrap();

    let refused = run_binary(&["--app", "open", path]);
    assert_refusal(&refused, "open project directory");
    assert!(!project.exists());

    for (action, expected) in [("new", "created"), ("open", "opened")] {
        let output = run_binary(&["--app", action, path]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.starts_with(&format!("{expected} project \"Test Project\"")));
        assert!(stdout.contains("(tick 0)"));
        assert!(stdout.contains("object 1 \"Crate\" at [0.0, 0.0, 0.0]"));
    }

    // A route is an inspection of the saved physics world. Across
    // processes it must avoid the born crate and produce identical JSON.
    let route = || run_binary(&["--app", "route", path, "0", "-2.5"]);
    let detour = route();
    assert!(
        detour.status.success(),
        "{}",
        String::from_utf8_lossy(&detour.stderr)
    );
    assert_eq!(detour.stdout, route().stdout);
    let json = String::from_utf8(detour.stdout).unwrap();
    assert!(json.contains(r#""reachable":true"#));
    assert!(json.contains("[0,2.5]") && json.contains("[0,-2.5]"));
    let blocked = run_binary(&["--app", "route", path, "0", "0"]);
    assert!(blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stdout).contains(r#""reason":"goal_blocked""#));
    for value in ["nan", "0.11", "-4.25", "1e25"] {
        let invalid = run_binary(&["--app", "route", path, value, "0"]);
        assert_refusal(&invalid, "quarter-metre");
    }

    // A durable edit changes the answer and reopening restores it.
    // Failed Play admission must not produce a route or retain the writer.
    let outside = run_binary(&["--app", "move", path, "1", "8", "0", "0"]);
    assert!(outside.status.success());
    let refused = route();
    assert_refusal(&refused, "object 1 lies outside the Play room bounds");
    assert!(refused.stdout.is_empty());
    for (x, reachable) in [("2", true), ("0", false)] {
        let moved = run_binary(&["--app", "move", path, "1", x, "0", "0"]);
        assert!(moved.status.success());
        let answer = run_binary(&["--app", "route", path, "0", "0"]);
        assert!(answer.status.success());
        assert_eq!(
            String::from_utf8_lossy(&answer.stdout).contains(r#""reachable":true"#),
            reachable
        );
    }
    assert_eq!(String::from_utf8(route().stdout).unwrap(), json);

    let duplicate = run_binary(&["--app", "new", path]);
    assert_refusal(&duplicate, "create project directory");

    let active = engine_slice::app::ProjectService::open(&project).unwrap();
    let competing = run_binary(&["--app", "open", path]);
    assert_refusal(&competing, "recover project");

    // A writer for the first project must not lock out an independent
    // project. Create and reopen it in separate child processes.
    let second = root.join("Second Café Project");
    let second_path = second.to_str().unwrap();
    for (action, expected) in [("new", "created"), ("open", "opened")] {
        let output = run_binary(&["--app", action, second_path]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.starts_with(&format!("{expected} project \"Second Café Project\"")));
        assert!(stdout.contains("object 1 \"Crate\" at [0.0, 0.0, 0.0]"));
    }
    active.close().unwrap();

    let invalid = run_binary(&["--app", "move", path, "1", "NaN", "0", "0"]);
    assert_refusal(&invalid, "finite translation coordinate");
    let unknown = run_binary(&["--app", "move", path, "2", "3", "4", "5"]);
    assert_refusal(&unknown, "no object with ID 2");

    // Return to an older payload, then reuse previously saved content again.
    for (x, y, z) in [("3.5", "4", "-5"), ("0", "0", "0"), ("3.5", "4", "-5")] {
        let edit = run_binary(&["--app", "move", path, "1", x, y, z]);
        assert!(
            edit.status.success(),
            "{}",
            String::from_utf8_lossy(&edit.stderr)
        );
    }
    // (FA-24 through the CLI) An unchanged move is the honest no-op:
    // exit 0, no revision appended — the reopened value is the same.
    let unchanged = run_binary(&["--app", "move", path, "1", "3.5", "4", "-5"]);
    assert!(
        unchanged.status.success(),
        "the unchanged move exits cleanly: {}",
        String::from_utf8_lossy(&unchanged.stderr)
    );

    // (TRS-EXP item 3) THE CLI EXPOSURE: opening a document that
    // carries a zero scale axis (a legacy state) appends the
    // warning line naming the repair path; a clean document
    // appends nothing.
    {
        let legacy = root.join("Legacy Zero CLI");
        let legacy_path = legacy.to_str().unwrap();
        let mut service = engine_slice::app::ProjectService::create(&legacy).unwrap();
        let id = service.object().id;
        let zero = {
            let mut object = service.object_with(id).unwrap().clone();
            object.scale = [0.0, 1.0, 1.0];
            object
        };
        let edited = service.document().with_object(zero).unwrap();
        service.save_document(&edited).unwrap();
        service.close().unwrap();
        let opened = run_binary(&["--app", "open", legacy_path]);
        assert!(opened.status.success());
        let invalid = run_binary(&["--app", "route", legacy_path, "0", "-2.5"]);
        assert_refusal(&invalid, "unsupported scale");
        assert!(invalid.stdout.is_empty());
        let stdout = String::from_utf8_lossy(&opened.stdout);
        assert!(
            stdout.contains("warning: 1 object(s) carry a zero scale axis"),
            "the CLI exposes the legacy condition: {stdout}"
        );
        let clean = run_binary(&["--app", "open", path]);
        let clean_stdout = String::from_utf8_lossy(&clean.stdout);
        assert!(
            !clean_stdout.contains("zero scale axis"),
            "a clean document appends no warning"
        );
        let _ = std::fs::remove_dir_all(&legacy);
    }

    // (P0-EDITOR-2 stage 2, E03) THE MOVE SUCCESS LINE REPORTS THE
    // CHANGED OBJECT: after `--app move` names a NON-FIRST object,
    // the line names that object's stable ID, name and committed
    // pose — never the document's first object (the base tree
    // printed `object 1 "Crate" at [0.0, 0.0, 0.0]` after moving
    // object 2, a false postcondition output); the reopened state
    // agrees, the untouched first object stays byte-identical, and
    // the REFUSAL arms (an unknown id, a non-finite coordinate)
    // emit NO success line.
    {
        let two = root.join("Two Object CLI");
        let two_path = two.to_str().unwrap();
        let mut service = engine_slice::app::ProjectService::create(&two).unwrap();
        let second = service
            .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
            .unwrap();
        service.close().unwrap();
        let moved = run_binary(&[
            "--app",
            "move",
            two_path,
            &second.to_string(),
            "1.5",
            "0",
            "0",
        ]);
        assert!(
            moved.status.success(),
            "{}",
            String::from_utf8_lossy(&moved.stderr)
        );
        let stdout = String::from_utf8_lossy(&moved.stdout);
        let line = stdout
            .lines()
            .find(|line| line.starts_with("object "))
            .expect("the move prints its object line");
        assert!(
            line.starts_with(&format!("object {second} ")),
            "the line reports the CHANGED stable ID: {line}"
        );
        assert!(
            line.contains("\"Pallet\"") && line.contains("[1.5, 0.0, 0.0]"),
            "the line reports the changed name and committed pose: {line}"
        );
        // The reopened state agrees; the first object untouched.
        let reopened = run_binary(&["--app", "open", two_path]);
        let reopened_stdout = String::from_utf8_lossy(&reopened.stdout);
        assert!(reopened_stdout.contains("object 1 \"Crate\" at [0.0, 0.0, 0.0]"));
        let verify = engine_slice::app::ProjectService::open(&two).unwrap();
        assert_eq!(
            verify.object_with(second).unwrap().translation,
            [1.5, 0.0, 0.0],
            "the reopened document carries the moved pose"
        );
        verify.close().unwrap();
        // The refusal arms emit NO success line.
        let unknown = run_binary(&["--app", "move", two_path, "9", "1", "0", "0"]);
        assert_refusal(&unknown, "no object with ID 9");
        let nonfinite = run_binary(&["--app", "move", two_path, "1", "NaN", "0", "0"]);
        assert_refusal(&nonfinite, "finite translation coordinate");

        let list = || run_binary(&["--app", "objects", two_path]);
        let before = list();
        assert!(before.status.success());
        for (name, x, reason) in [
            ("  ", "0", "scene edit is invalid"),
            ("--unknown", "0", "requires a value"),
            ("Invalid", "inf", "finite translation coordinate"),
        ] {
            let rejected = run_binary(&["--app", "add-box", two_path, name, x, "0", "0"]);
            assert_refusal(&rejected, reason);
            assert!(rejected.stdout.is_empty());
        }
        for (id, reason) in [("no", "whole number"), ("3", "no object with ID 3")] {
            let invalid = run_binary(&["--app", "route", two_path, "0", "0", id]);
            assert_refusal(&invalid, reason);
            assert!(invalid.stdout.is_empty());
        }
        assert_eq!(list().stdout, before.stdout);
        let added = run_binary(&["--app", "add-box", two_path, "Entrance", "0", "0", "2.5"]);
        assert!(added.status.success());
        let record = String::from_utf8(added.stdout).unwrap();
        assert!(record.starts_with(r#"{"id":3,"name":"Entrance","#));
        let listing = String::from_utf8(list().stdout).unwrap();
        assert!(listing.ends_with(&format!("{}]\n", record.trim())));
        // As an independent obstacle this blocks spawn. As the moving
        // body it takes the existing first-step depenetration path.
        let refused = run_binary(&["--app", "route", two_path, "0", "-2.5"]);
        assert_refusal(&refused, "spawn is blocked by object 3");
        let selected = run_binary(&["--app", "route", two_path, "0", "-2.5", "3"]);
        assert!(selected.status.success());
        assert_eq!(
            String::from_utf8(selected.stdout).unwrap().trim(),
            r#"{"reachable":false,"reason":"start_blocked"}"#
        );
        assert_eq!(list().stdout, listing.as_bytes());
        let mut service = engine_slice::app::ProjectService::open(&two).unwrap();
        for id in [1, second, 3] {
            service.remove_object(id).unwrap();
        }
        service.close().unwrap();
        let empty = run_binary(&["--app", "open", two_path]);
        assert!(empty.status.success());
        let summary = String::from_utf8(empty.stdout).unwrap();
        assert!(summary.ends_with("empty scene\n") && !summary.contains("object 1"));
        assert_eq!(list().stdout, b"[]\n");
        let restored = run_binary(&["--app", "add-box", two_path, "New", "0", "0", "0"]);
        assert!(restored.status.success());
        assert!(
            String::from_utf8(restored.stdout)
                .unwrap()
                .starts_with(r#"{"id":4,"#)
        );
        let _ = std::fs::remove_dir_all(&two);
    }
    let reopened = run_binary(&["--app", "open", path]);
    let stdout = String::from_utf8_lossy(&reopened.stdout);
    assert!(reopened.status.success() && stdout.contains("(tick 0)"));
    assert!(stdout.contains("object 1 \"Crate\" at [3.5, 4.0, -5.0]"));

    // (Wave-1b) THE JOINT SHAPE'S SEED HALF: the project carries
    // art — two references to shared content and another distinct
    // payload (the joint-acceptance corpus's exact fixture shape) —
    // so the backup leg below crosses the document/art boundary the
    // separate batteries exercise apart.
    use engine_slice::app::AssetKind;
    let admitted = |domain: &str, payload: &[u8]| {
        let mut encoder = engine_core::Encoder::new();
        encoder.write_str(domain);
        encoder.write_bytes(payload);
        encoder.into_bytes()
    };
    let shared_bytes = admitted("postrust/joint-shared/1", b"joint-acceptance-shared");
    let distinct_bytes = admitted("postrust/joint-distinct/1", b"joint-acceptance-distinct");
    let mut service = engine_slice::app::ProjectService::open(&project).unwrap();
    let shared = service
        .register_asset(AssetKind::StaticMesh, shared_bytes.clone())
        .unwrap()
        .reference;
    let distinct = service
        .register_asset(AssetKind::StaticMesh, distinct_bytes.clone())
        .unwrap()
        .reference;
    service.attach_asset(service.object().id, shared).unwrap();
    let pallet = service
        .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
        .unwrap();
    let mut object = service.object_with(pallet).unwrap().clone();
    object.assets = vec![shared, distinct];
    object.assets.sort_by_key(|reference| reference.hash);
    let edited = service.document().with_object(object).unwrap();
    service.save_document(&edited).unwrap();
    service.close().unwrap();

    // Authored edits travel through the same backup as the runtime snapshot.
    use engine_slice::backup::{backup_campaign, restore_backup};
    let project = project.canonicalize().unwrap();
    let backup = root.join("backup");
    backup_campaign(
        &project.join("store.db"),
        &project.join("journal.t1"),
        &backup,
    )
    .unwrap();
    std::fs::rename(&project, root.join("original")).unwrap();
    std::fs::create_dir(&project).unwrap();
    restore_backup(
        &backup,
        &project.join("store.db"),
        &project.join("journal.t1"),
    )
    .unwrap();
    let restored = engine_slice::app::ProjectService::open(&project).unwrap();
    assert_eq!(restored.object().id, 1);
    assert_eq!(restored.object().translation, [3.5, 4.0, -5.0]);
    restored.close().unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

/// (The wave-1a integration exit) Kill a disposable writer around
/// the save's acknowledgment boundary and account every outcome:
/// each child process performs one real `--app move`; the kill
/// lands at swept delays around the append's acknowledgment
/// (before it, during it, after it, after a clean exit). Whatever
/// the outcome, the reopened project holds ONE of the two legal
/// values — the old translation or the new one, never a third,
/// never an unreadable state — and a further edit after any
/// outcome succeeds (the journal's own recovery reconciles; the
/// fail-closed decode refuses anything else).
#[cfg(feature = "sqlite")]
#[test]
fn a_killed_writer_around_the_acknowledgment_leaves_a_reconcilable_project() {
    use std::process::{Child, Command, Stdio};

    let root = fresh_dir("kill-ack");
    let project = root.join("Kill Project");
    let path = project.to_str().unwrap();
    let created = run_binary(&["--app", "new", path]);
    assert!(created.status.success());

    let spawn_writer = |target: (&str, &str, &str)| {
        Command::new(env!("CARGO_BIN_EXE_engine-slice"))
            .args(["--app", "move", path, "1", target.0, target.1, target.2])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn the disposable writer")
    };
    let reopen_value = || {
        let output = run_binary(&["--app", "open", path]);
        assert!(
            output.status.success(),
            "the project must reopen after the kill: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.contains("object 1 \"Crate\" at [0.0, 0.0, 0.0]") {
            [0.0f32, 0.0, 0.0]
        } else if stdout.contains("object 1 \"Crate\" at [7.0, 8.0, 9.0]") {
            [7.0f32, 8.0, 9.0]
        } else {
            panic!("neither legal value after the kill:\n{stdout}");
        }
    };

    // Alternate the target so every iteration is a REAL change (an
    // unchanged move is the honest no-op and appends nothing — the
    // kill window needs the append).
    let mut accounted = std::collections::BTreeSet::new();
    for (step, delay_ms) in [0u64, 1, 2, 3, 5, 8, 13, 21, 34, 55, 89, 144]
        .into_iter()
        .enumerate()
    {
        let target = if step % 2 == 0 {
            ("7", "8", "9")
        } else {
            ("0", "0", "0")
        };
        let mut writer: Child = spawn_writer(target);
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        let _ = writer.kill();
        let _ = writer.wait();
        // The outcome is accounted: one of the two legal values,
        // never a third.
        let observed = reopen_value();
        accounted.insert(format!("{observed:?}"));
        assert!(
            observed == [0.0, 0.0, 0.0] || observed == [7.0, 8.0, 9.0],
            "the reopened value is one of the two legal states"
        );
    }
    assert!(
        !accounted.is_empty(),
        "every killed writer's outcome was accounted: {accounted:?}"
    );
    // A further edit after any outcome succeeds — the project is
    // usable, whatever the kill interrupted.
    let edit = run_binary(&["--app", "move", path, "1", "3", "3", "3"]);
    assert!(
        edit.status.success(),
        "the post-kill edit succeeds: {}",
        String::from_utf8_lossy(&edit.stderr)
    );
    let output = run_binary(&["--app", "open", path]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success());
    assert!(
        stdout.contains("object 1 \"Crate\" at [3.0, 3.0, 3.0]"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn demo_persist_headless_historical_smoke_stays_green() {
    // The CI recovery-smoke shape: a bounded headless campaign run
    // through the typed parser, still founding and closing clean.
    let root = fresh_dir("historical-smoke");
    let campaign = root.join("campaign");
    let output = run_binary(&[
        "--demo-persist",
        campaign.to_str().unwrap(),
        "--headless",
        "--ticks",
        "30",
    ]);
    assert_campaign_result(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout.contains("campaign: founded"),
        cfg!(feature = "sqlite"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// ------------------------------------------------ (Wave-1b joint
// acceptance — plan §2) the closed project, its art, and the
// original root, recovered end to end

/// The joint-acceptance fixture archive (Wave-1a's ORACLE): the
/// pinned asset identities and payload byte lengths the corpus
/// generator produced, against which the recovered project's art is
/// byte-compared (root-independent — the identities are
/// content-derived).
#[cfg(feature = "sqlite")]
const JOINT_SHARED_HEX: &str = "7617e84e25da2dbb76f1ada53b1fbe549209ccd7afbcc46a985a0e5868849f3e";
#[cfg(feature = "sqlite")]
const JOINT_DISTINCT_HEX: &str = "71da5783217c8714207c5495729dfb703caccaa7066d4319e48c653134ad0fca";

#[test]
#[cfg(feature = "sqlite")]
fn the_joint_acceptance_oracle_recovers_the_closed_project_and_its_art() {
    #[cfg(all(
        feature = "sqlite",
        feature = "presentation",
        feature = "crash-test-seams"
    ))]
    if pusher_recovery::child() {
        return;
    }
    // THE JOINT ACCEPTANCE (plan §2): keep a source oracle, capture
    // and verify a CLOSED disposable project with two references to
    // shared content and another distinct payload, move the original
    // out of reach, restore to its authorized location in a NEW
    // process, resolve each asset, byte-compare, replay and undo a
    // retained edit, then make a new edit — and repeat the refusal
    // legs: an interrupted publication, stale/corrupt input, and a
    // deliberately different destination. The seed shape is the
    // corpus generator's (the archive's structural oracle: five
    // walked revisions, two objects, next id 3).
    const CHILD: &str = "POSTRUST_WAVE1B_JOINT_CHILD";
    if std::env::var_os(CHILD).is_some() {
        // THE NEW PROCESS: the restore, the recovery, the art, and
        // the continuation all run here — no writer alive from the
        // capturing process, no in-process state.
        // The child's working directory IS the corpus root (the
        // parent spawns it there); the ABSOLUTE form keeps the
        // bound-root descriptor identical to the captured one (the
        // binding's location is the campaign's absolute path).
        let root = std::env::current_dir().unwrap();
        let project = root.join("project");
        let backup = root.join("backup");
        // The emptied authorized location: the disaster removed the
        // campaign; the operator recreates the project directory
        // itself (the set rebuilds everything inside it).
        std::fs::create_dir(&project).unwrap();
        engine_slice::backup::restore_backup(
            &backup,
            &project.join("store.db"),
            &project.join("journal.t1"),
        )
        .expect("the set restores to its authorized location in the new process");
        let shared = engine_persist::Hash::from_hex(JOINT_SHARED_HEX).unwrap();
        let distinct = engine_persist::Hash::from_hex(JOINT_DISTINCT_HEX).unwrap();
        let mut service = engine_slice::app::ProjectService::open(&project).unwrap();
        // RESOLVE EACH ASSET and byte-compare against the oracle.
        let shared_bytes = std::fs::read(root.join("oracle-shared")).unwrap();
        let distinct_bytes = std::fs::read(root.join("oracle-distinct")).unwrap();
        assert_eq!(
            service
                .read_asset(&engine_slice::app::AssetRef {
                    kind: engine_slice::app::AssetKind::StaticMesh,
                    hash: shared,
                })
                .unwrap(),
            shared_bytes,
            "the recovered project resolves the shared art to the oracle bytes"
        );
        assert_eq!(
            service
                .read_asset(&engine_slice::app::AssetRef {
                    kind: engine_slice::app::AssetKind::StaticMesh,
                    hash: distinct,
                })
                .unwrap(),
            distinct_bytes,
            "the recovered project resolves the distinct art to the oracle bytes"
        );
        // THE AUTHORED DOCUMENT: both objects, their translations,
        // and their references stand (captured by value — the undo
        // and edit legs below take the service mutably; the pallet's
        // id is the presentation composition's undo leg's alone).
        #[cfg_attr(not(feature = "presentation"), allow(unused_variables))]
        let (pallet_id, pallet_translation) = service
            .document()
            .objects()
            .iter()
            .find(|object| object.name == "Pallet")
            .map(|object| (object.id, (object.translation, object.assets.len())))
            .expect("the recovered document carries the second object");
        assert_eq!(pallet_translation, ([3.0, 4.0, -5.0], 2));
        let (crate_id, crate_translation) = service
            .document()
            .objects()
            .iter()
            .find(|object| object.name == "Crate")
            .map(|object| (object.id, object.translation))
            .expect("the recovered document carries the first object");
        assert_eq!(crate_translation, [1.25, 0.0, -1.5]);
        // REPLAY AND UNDO THE RETAINED HISTORY (the presentation
        // shape's journaled undo — the headless shape's recovery
        // carries the same history; the undo step itself is the
        // interactive surface). P0-EDITOR-2 (the whole-document
        // walk): the recovered history serves EVERY object's
        // transitions in revision order — the newest here is the
        // PALLET's create (its undo removes the pallet), and the
        // crate's retained move below it follows (reachable across
        // the structural boundary, never skipped — the base tree's
        // first-object projection offered the move across a create
        // it could not see, dropping the pallet's own history).
        #[cfg(feature = "presentation")]
        {
            let outcome = service.undo().unwrap();
            assert!(
                outcome.applied,
                "a retained edit is undoable after the cross-process recovery"
            );
            assert_eq!(
                outcome.object,
                Some(pallet_id),
                "the newest recovered step is the pallet's create"
            );
            assert!(
                service.object_with(pallet_id).is_none(),
                "the create's undo removed the pallet"
            );
            let before = service.object_with(crate_id).unwrap().translation;
            let outcome = service.undo().unwrap();
            assert!(outcome.applied);
            assert_eq!(
                outcome.object,
                Some(crate_id),
                "the crate's retained move follows in revision order"
            );
            let undone = service.object_with(crate_id).unwrap().translation;
            assert_ne!(before, undone, "the undo changed the translation");
            service.redo().unwrap();
            assert_eq!(
                service.object_with(crate_id).unwrap().translation,
                before,
                "the redo restored the retained value"
            );
            service.redo().unwrap();
            assert!(
                service.object_with(pallet_id).is_some(),
                "the redo re-applied the create"
            );
        }
        // A NEW EDIT on the recovered project.
        service
            .apply_edit(engine_slice::app::EditOp::MoveObject {
                id: crate_id,
                translation: [9.5, 8.0, -7.5],
            })
            .unwrap();
        assert_eq!(
            service.object_with(crate_id).unwrap().translation,
            [9.5, 8.0, -7.5]
        );
        service.close().unwrap();
        return;
    }

    // THE DISPOSABLE PROJECT — the corpus generator's exact shape.
    let root = fresh_dir("joint-acceptance");
    let project = root.join("project");
    let mut service = engine_slice::app::ProjectService::create(&project).unwrap();
    let admitted = |domain: &str, payload: &[u8]| {
        let mut encoder = engine_core::Encoder::new();
        encoder.write_str(domain);
        encoder.write_bytes(payload);
        encoder.into_bytes()
    };
    let shared_bytes = admitted("postrust/joint-shared/1", b"joint-acceptance-shared");
    let distinct_bytes = admitted("postrust/joint-distinct/1", b"joint-acceptance-distinct");
    // THE ORACLE: the pinned identities (content-derived,
    // root-independent — the archive's measured actuals).
    let shared = engine_persist::hash::hash_object(&shared_bytes);
    let distinct = engine_persist::hash::hash_object(&distinct_bytes);
    assert_eq!(shared.hex(), JOINT_SHARED_HEX);
    assert_eq!(distinct.hex(), JOINT_DISTINCT_HEX);
    assert_eq!(shared_bytes.len(), 62);
    assert_eq!(distinct_bytes.len(), 66);
    let shared_ref = service
        .register_asset(
            engine_slice::app::AssetKind::StaticMesh,
            shared_bytes.clone(),
        )
        .unwrap()
        .reference;
    let distinct_ref = service
        .register_asset(
            engine_slice::app::AssetKind::StaticMesh,
            distinct_bytes.clone(),
        )
        .unwrap()
        .reference;
    service
        .attach_asset(service.object().id, shared_ref)
        .unwrap();
    service
        .apply_edit(engine_slice::app::EditOp::MoveObject {
            id: 1,
            translation: [1.25, 0.0, -1.5],
        })
        .unwrap();
    let second = service
        .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
        .unwrap();
    assert_eq!(
        second, 2,
        "the archive's next_id oracle: 3 objects' watermark"
    );
    let mut object = service.object_with(second).unwrap().clone();
    object.assets = vec![shared_ref, distinct_ref];
    object.assets.sort_by_key(|reference| reference.hash);
    let edited = service.document().with_object(object).unwrap();
    assert!(service.save_document(&edited).unwrap().changed);
    service.close().unwrap();

    // CAPTURE AND VERIFY THE CLOSED PROJECT — and ASSERT the
    // report's oracle (the plan §2 joint-acceptance oracle: the
    // source fingerprint and the acknowledged state the caller
    // recorded before the capture; the head itself is
    // root-dependent for a bound campaign — the binding's location
    // descriptor feeds the record identities — so the pinned
    // constants are the content-derived surfaces: the asset
    // identities, the structural values, and the self-consistent
    // fingerprint).
    let pre_capture_journal_sha =
        engine_persist::hash::hash_object(&std::fs::read(project.join("journal.t1")).unwrap());
    let backup = root.join("backup");
    let report = engine_slice::backup::backup_campaign(
        &project.join("store.db"),
        &project.join("journal.t1"),
        &backup,
    )
    .expect("the closed project with its art captures and verifies");
    // The campaign identity is the project DIRECTORY'S NAME (the
    // service mints it from the root's file name).
    assert_eq!(report.summary.campaign_id, "project");
    assert_ne!(
        report.summary.head,
        engine_persist::Hash::ZERO,
        "the acknowledged head is a founded, nonzero identity"
    );
    assert!(
        report.summary.records >= 3,
        "the campaign carries its founding, snapshots, and the authored revision"
    );
    assert_eq!(
        report.journal_sha256, pre_capture_journal_sha,
        "the source fingerprint: the manifest's journal hash is the PRE-CAPTURE bytes' \
         digest (the acknowledged state the caller recorded)"
    );
    let inventory = engine_slice::backup::read_asset_inventory(&backup)
        .unwrap()
        .expect("the asset-bearing set carries its inventory");
    assert_eq!(
        inventory.references,
        vec![
            (distinct, distinct_bytes.len() as u64),
            (shared, shared_bytes.len() as u64),
        ],
        "the deduplicated union in canonical order (the archive's inventory oracle)"
    );
    assert!(
        matches!(
            inventory.scope,
            engine_slice::app::AssetInventoryScope::HeadAndRetainedUndo {
                revisions_walked: 5
            }
        ),
        "the archive's structural oracle: five walked revisions, got {:?}",
        inventory.scope
    );
    engine_slice::backup::verify_backup(&backup).unwrap();

    // THE REFUSAL LEGS — each actionable, each leaving the set and
    // the standing project untouched.
    // (a) INTERRUPTED PUBLICATION: a capture that never wrote its
    // manifest (the crash shape) is an incomplete set.
    {
        let interrupted = root.join("interrupted");
        std::fs::create_dir(&interrupted).unwrap();
        std::fs::copy(backup.join("store.db"), interrupted.join("store.db")).unwrap();
        std::fs::copy(backup.join("journal.t1"), interrupted.join("journal.t1")).unwrap();
        let _ = std::fs::create_dir(interrupted.join("assets"));
        for (identity, bytes) in [(shared, &shared_bytes), (distinct, &distinct_bytes)] {
            std::fs::write(interrupted.join("assets").join(identity.hex()), bytes).unwrap();
        }
        assert!(matches!(
            engine_slice::backup::verify_backup(&interrupted),
            Err(engine_slice::backup::BackupError::Incomplete { .. })
        ));
    }
    // (b) STALE/CORRUPT INPUT: a substituted payload refuses typed.
    {
        let corrupt = root.join("corrupt");
        std::fs::create_dir(&corrupt).unwrap();
        for name in ["store.db", "journal.t1", "MANIFEST"] {
            std::fs::copy(backup.join(name), corrupt.join(name)).unwrap();
        }
        let _ = std::fs::create_dir(corrupt.join("assets"));
        for identity in [shared, distinct] {
            std::fs::copy(
                backup.join("assets").join(identity.hex()),
                corrupt.join("assets").join(identity.hex()),
            )
            .unwrap();
        }
        let payload = corrupt.join("assets").join(shared.hex());
        let mut bytes = std::fs::read(&payload).unwrap();
        bytes[0] ^= 0xff;
        std::fs::write(&payload, bytes).unwrap();
        assert!(matches!(
            engine_slice::backup::verify_backup(&corrupt),
            Err(engine_slice::backup::BackupError::Asset(
                engine_slice::app::AssetError::Corrupt { .. }
            ))
        ));
    }
    // (c) A DELIBERATELY DIFFERENT DESTINATION: the bound set
    // restores only to its logical bound root — the relocation is
    // the unsupported rebind, refused typed before any output.
    {
        let elsewhere = root.join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        let refusal = engine_slice::backup::restore_backup(
            &backup,
            &elsewhere.join("store.db"),
            &elsewhere.join("journal.t1"),
        )
        .unwrap_err();
        assert!(matches!(
            refusal,
            engine_slice::backup::BackupError::Unsupported { .. }
        ));
        assert!(
            elsewhere.read_dir().unwrap().next().is_none(),
            "the refused relocation created no output"
        );
    }

    // MOVE THE ORIGINAL OUT OF REACH, keep the oracle payloads for
    // the child's byte-comparison, and RESTORE IN A NEW PROCESS.
    std::fs::write(root.join("oracle-shared"), &shared_bytes).unwrap();
    std::fs::write(root.join("oracle-distinct"), &distinct_bytes).unwrap();
    std::fs::rename(&project, root.join("out-of-reach")).unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "the_joint_acceptance_oracle_recovers_the_closed_project_and_its_art",
        ])
        .env(CHILD, "1")
        // The child spawns at the CANONICAL root (the service's own
        // canonicalize stored the resolved spelling in the binding —
        // macOS's /var symlink and Windows' 8.3 short form both
        // differ from it; the child's current_dir then derives the
        // matching descriptor).
        .current_dir(root.canonicalize().unwrap())
        .output()
        .expect("spawn the new-process joint recovery");
    assert!(
        child.status.success(),
        "the new-process joint recovery failed:\n{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    // THE FRONT DOOR: the recovered project also opens through the
    // real CLI binary (a genuinely independent process, the
    // operator's path).
    let output = run_binary_in(&project, &["--app", "open", project.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "the CLI opens the recovered project: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    // The CLI lists the SELECTED object (the front door's contract:
    // one current object per listing) — the child's new edit is the
    // recovered project's live truth.
    assert!(
        stdout.contains("object 1 \"Crate\" at [9.5, 8.0, -7.5]"),
        "the CLI listing shows the recovered-and-continued project: {stdout}"
    );
    let _ = &report;
    std::fs::remove_dir_all(root).unwrap();
    #[cfg(all(
        feature = "sqlite",
        feature = "presentation",
        feature = "crash-test-seams"
    ))]
    pusher_recovery::exercise();
}

/// THE SCRIPTED BIND SURFACE (the experience-connect lane):
/// `--app bind-sign <directory> <id> <sign-hex>` is the scripted
/// client's half of the ONE shared sign command (the hub's human
/// bind form drives the same `ProjectService::bind_sign`). This leg
/// authors a disposable project carrying one generated sign identity,
/// closes it, and spawns the REAL binary to bind that EXISTING sign
/// to a named object from a fresh process; the reopened project alone
/// names the binding active (the assignment-door recovery — object →
/// instantiated definition → its single kind-2 reference, not also on
/// the attach set). Refusals: a malformed hex identity, an unknown
/// object id, and a well-formed-but-unregistered sign all exit
/// nonzero naming the typed refusal. The human-vs-scripted IDENTITY
/// (both surfaces produce the same active assignment) is witnessed by
/// the street product battery; this leg proves the scripted door
/// itself opens.
#[cfg(all(feature = "sqlite", feature = "presentation"))]
#[test]
fn app_bind_sign_binds_an_existing_sign_and_a_reopen_names_it_active() {
    use engine_slice::app::{AssetDurability, ProjectService};

    let root = fresh_dir("app-bind-sign");
    let project = root.join("Bind Market");
    let path = project.to_str().unwrap();

    // AUTHOR: one named object carrying one EXISTING generated sign
    // identity registered through the A1 door (the sign the scripted
    // client will later bind). The project is then CLOSED — the CLI
    // bind runs from a genuinely fresh process, never this authoring
    // session.
    let (sign_hex, object) = {
        let mut service = ProjectService::create(&project).unwrap();
        let object = service
            .create_object("Lot 2".to_owned(), [16.0, 0.0, 0.0])
            .expect("the object is authored");
        let mut bytes = vec![0_u8; (17 * 9 * 4) as usize];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = ((i * 7 + 3) % 251) as u8;
        }
        bytes.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        let source = engine_renderer::TextureAsset {
            bytes,
            extent: engine_renderer::TextureExtent {
                width: 17,
                height: 9,
                bytes_per_texel: 4,
            },
            role: engine_renderer::textures::TextureRole::WorldMaterial,
            cooked: None,
        };
        let cooked = engine_renderer::cook::cook_asset(
            &source,
            &engine_renderer::cook::SourceIdentity {
                name: "the scripted sign".to_owned(),
                license: "generated — no acquired content".to_owned(),
                source_sha256: engine_core::sha256::digest(&source.bytes),
            },
        )
        .expect("the sign cooks");
        let registered = service
            .register_cooked_texture(&cooked)
            .expect("the sign registers");
        assert!(matches!(
            registered.durability,
            AssetDurability::Published { .. }
        ));
        service.close().expect("the authored project closes");
        (registered.reference.hash.hex(), object)
    };

    // THE SCRIPTED BIND: a fresh process binds the EXISTING sign.
    let bound = run_binary(&["--app", "bind-sign", path, &object.to_string(), &sign_hex]);
    assert!(
        bound.status.success(),
        "the scripted bind succeeded: {}",
        String::from_utf8_lossy(&bound.stderr)
    );
    let stdout = String::from_utf8_lossy(&bound.stdout);
    assert!(
        stdout.contains(&format!("object {object} \"Lot 2\" bound sign {sign_hex}")),
        "the success line names the bound object and sign identity: {stdout}"
    );

    // THE REOPEN WITNESS: the reopened project ALONE names the binding
    // active (object → instantiated definition → single kind-2
    // reference, not on the attach set) — no supplied reference.
    let reopened = ProjectService::open(&project).unwrap();
    let held = reopened
        .document()
        .objects()
        .iter()
        .find(|held| held.id == object)
        .expect("the bound object stands");
    let definition = reopened
        .definition_with(held.definition.expect("the object instantiates its sign"))
        .expect("the definition stands");
    let recorded: Vec<String> = definition.assets.iter().map(|r| r.hash.hex()).collect();
    assert_eq!(
        recorded.as_slice(),
        [sign_hex.as_str()],
        "the instantiated definition holds EXACTLY the bound sign identity"
    );
    assert!(
        !held.assets.iter().any(|a| a.hash.hex() == sign_hex),
        "the bound sign rides the definition alone, never also the attach set"
    );
    reopened.close().unwrap();

    // THE REFUSALS — typed, nonzero, commit-nothing.
    let malformed = run_binary(&["--app", "bind-sign", path, &object.to_string(), "deadbeef"]);
    assert_refusal(&malformed, "expected a 64-hex-digit sign identity");

    let unknown_object = run_binary(&["--app", "bind-sign", path, "999", &sign_hex]);
    assert_refusal(&unknown_object, "no object with ID 999");

    let unregistered = run_binary(&[
        "--app",
        "bind-sign",
        path,
        &object.to_string(),
        &"00".repeat(32),
    ]);
    assert_refusal(&unregistered, "recoverable missing-asset");

    let _ = std::fs::remove_dir_all(root);
}
