//! D2-R4-debug — the TRANSFERABLE BUG REPORT / REPLAY VERIFIER
//! contract, as the second operator sees it (plan §5's D2-R4-debug
//! row; the charter ~/.local/state/opencode/r4debug-charter.md).
//!
//! The scripted replay fixture (`replay_fixture.rs`) proves the
//! determinism pillar INSIDE one process: the same script, replayed
//! twice, produces byte-identical tick fingerprints. This battery
//! proves the PRODUCT half the pillar exists for: the report a
//! FIRST operator records is a PACKAGE a SECOND operator can pick
//! up alone — replay it OFFLINE in a FRESH PROCESS from a clean
//! directory — and either confirm it or learn the FIRST divergent
//! tick and the divergence's domain.
//!
//! ## What the package is (the transferable bug report)
//!
//! One directory, two halves, both deterministic text/bytes (no
//! clocks, no paths, no hash-order iteration anywhere in the
//! record):
//!
//! ```text
//! <package>/report.txt                     the bound record
//! <package>/inputs/reference-room/layout.json   the copied
//!                                            authorized asset
//! ```
//!
//! `report.txt` is a versioned, line-oriented, fixed-order record
//! binding everything the replay stands on: the engine build
//! identity (crate version + the digest-algorithm tags), the
//! project revision (the built-from commit + tree status + the
//! provenance-source disclosure), the authorized assets by SHA-256
//! (engine-core's hand-rolled digest), the starting snapshot (the
//! authored crate translation, as f32 bit patterns), the ordered
//! input script (the segment table: ticks held, forward, strafe,
//! jump, sprint, the look deltas as bit patterns), and the per-tick
//! expected fingerprints (the player-trace digest and the
//! crate-dynamics digest at every executed tick — the granularity
//! a FIRST-DIVERGENT-TICK report needs, the bisection property the
//! fixture pins at checkpoint boundaries extended to every tick).
//!
//! ## What the verifier does (the fresh-process replay)
//!
//! `engine-slice --replay-record <dir>` writes the canonical
//! package (the fixture's own record: the reference room, the crate
//! at its layout default, the canonical nine-gesture script).
//! `engine-slice --replay-verify <dir>` reads the package ALONE —
//! offline (no network, no git, no clock; the build identity comes
//! from the binary's own compile-time stamps), in a fresh process —
//! and reports exactly one verdict:
//!
//! * `match` (exit 0): every per-tick digest reproduced.
//! * `schema` (exit 3): the report's format version is not one the
//!   verifier understands, or a line is malformed — a typed
//!   refusal, never a guess across versions.
//! * `build` (exit 4): the report's build identity or revision
//!   does not match the replaying binary — the digests are
//!   meaningless across builds, so the verifier refuses before
//!   replay, naming the mismatched field and both values.
//! * `asset` (exit 5): a copied asset's digest differs from the
//!   recorded one (first divergent tick 0 — the package's
//!   authorized inputs differ before anything executes).
//! * `execution` (exit 6): the admission checks passed and the
//!   replay diverged — the FIRST divergent tick and the state
//!   domains that differ there (player-trace, crate-dynamics).
//!
//! ## The witness map (RED-first at base)
//!
//! Every witness here is BLACK-BOX: it spawns the real binary and
//! inspects files, stdout, and exit codes — no library surface, so
//! the file compiles at the base revision and every witness runs
//! RED there (the base binary refuses the modes as unrecognized
//! arguments). The arms the plan §5 row demands:
//!
//! * the TRANSFER TEST — record, copy ONLY the package to a clean
//!   directory, verify from there with that directory as the
//!   process's own cwd: verdict `match`, and the verdict bytes are
//!   IDENTICAL to the same package verified at its original
//!   location (the package alone determines the verdict); two
//!   independent recordings produce byte-identical packages (the
//!   fixture's double-run identity, at the artifact level).
//! * a DELIBERATELY CHANGED INPUT — one gesture of the script
//!   edited in the copied report: first divergent tick reported
//!   (the edited segment's first tick), the diverged state domains
//!   named, every earlier tick matching (the admission checks all
//!   passed — the divergence is exactly the execution's).
//! * a WRONG ASSET — one byte of the copied layout.json edited:
//!   domain `asset`, first divergent tick 0, the recorded and
//!   actual SHA-256 both printed.
//! * an INCOMPATIBLE SCHEMA — the report's format version bumped
//!   past the verifier's: typed refusal naming both versions.
//! * a MISMATCHED BUILD — the report's engine version edited, and
//!   separately its revision edited: typed refusal naming the
//!   field and both values.
//! * the fail-closed edges: a MISSING copied asset, an UNSAFE
//!   asset name in the report (the path-escape guard), and a
//!   MALFORMED tick line — each refused typed, never guessed.
//! * R02 door 1 — a NONFINITE SNAPSHOT WORD (NaN, +inf, or −inf,
//!   in each of the three axes) refuses typed at the parse, before
//!   any session state exists (never the panic the unguarded
//!   `PlaySession::start` carried past the verdict contract).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod common;

/// The engine-slice binary (the fresh process the replay runs in —
/// the same spawn surface the cli_corpus battery drives).
fn run_binary(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(args)
        .output()
        .expect("spawn the engine-slice binary")
}

/// The second operator's spawn: the binary runs with the CLEAN
/// directory as its own working directory and receives the package
/// by a path RELATIVE to that directory — nothing but the package
/// and the engine build is reachable, exactly the transfer shape.
fn run_binary_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("spawn the engine-slice binary")
}

/// The mount-attempt gesture as the report writes it (the third
/// segment: 20 ticks, forward, the jump press — the gesture the
/// changed-input arm edits; its first tick is executed tick 51,
/// after the 10-tick settle and the 40-tick walk).
const MOUNT_SEGMENT_LINE: &str = "segment: ticks=20 forward=1 strafe=0 jump=1 sprint=0 \
                                  look-yaw=00000000 look-pitch=00000000";

/// The same gesture deliberately changed — strafe left instead of
/// walking forward (the fixture's own bite-control mutation class).
const CHANGED_SEGMENT_LINE: &str = "segment: ticks=20 forward=0 strafe=-1 jump=1 sprint=0 \
                                    look-yaw=00000000 look-pitch=00000000";

/// One scratch root per witness (the s6_soak convention).
fn fresh_dir(label: &str) -> PathBuf {
    common::temp_root(&format!("r4-debug-replay-{label}"))
}

/// Records the canonical package into a fresh directory and returns
/// it. RED at base: the binary refuses `--replay-record` as an
/// unrecognized argument (nonzero exit, no package) — every arm
/// below fails through this door first.
fn record_canonical(label: &str) -> PathBuf {
    let package = fresh_dir(label);
    let output = run_binary(&["--replay-record", package.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the canonical recording must succeed (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: recorded"),
        "the recording reports its shape:\n{stdout}"
    );
    package
}

/// Copies ONLY the package (the report and the copied inputs —
/// nothing else) into a fresh clean directory, as the second
/// operator receives it.
fn transfer_package(source: &Path, label: &str) -> PathBuf {
    let clean = fresh_dir(label);
    let copied = clean.join("pkg");
    copy_tree(source, &copied);
    copied
}

/// A deterministic recursive copy (file order fixed by the walk's
/// own sort; the package is two files deep).
fn copy_tree(source: &Path, destination: &Path) {
    std::fs::create_dir_all(destination).unwrap();
    let mut entries: Vec<_> = std::fs::read_dir(source)
        .unwrap()
        .map(|entry| entry.unwrap())
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let to = destination.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), &to).unwrap();
        }
    }
}

/// Reads the package's report verbatim.
fn read_report(package: &Path) -> String {
    std::fs::read_to_string(package.join("report.txt"))
        .unwrap_or_else(|error| panic!("read the package's report: {error}"))
}

/// Rewrites the package's report with one substring replaced
/// (the deliberate tamper — exactly the edit a second operator or
/// an accident makes to a plain-text report).
fn tamper_report(package: &Path, from: &str, to: &str) {
    let report = read_report(package);
    assert!(
        report.contains(from),
        "the tamper's target line must exist in the report:\n{report}"
    );
    std::fs::write(package.join("report.txt"), report.replacen(from, to, 1)).unwrap();
}

/// THE TRANSFER TEST (the plan §5 row's second-operator clause):
/// the package alone — copied to a clean directory, verified by a
/// fresh process running FROM that directory with a relative
/// package path — reproduces the record, and the verdict bytes are
/// identical to the same package verified at its original location
/// (no path, clock, or environment leaks into the verdict). Two
/// independent recordings produce byte-identical packages: the
/// artifact itself is a deterministic function of the inputs.
#[test]
fn the_package_alone_replays_offline_in_a_fresh_process_from_a_clean_directory() {
    let package_a = record_canonical("transfer-a");
    let package_b = record_canonical("transfer-b");

    // The double-record identity: the artifact is deterministic
    // (the fixture's double-run witness, at the package level).
    assert_eq!(
        read_report(&package_a),
        read_report(&package_b),
        "two recordings of the same canonical record are byte-identical"
    );
    assert_eq!(
        std::fs::read(package_a.join("inputs/reference-room/layout.json")).unwrap(),
        std::fs::read(package_b.join("inputs/reference-room/layout.json")).unwrap(),
        "the copied authorized asset is byte-identical across recordings"
    );

    // The transfer: ONLY the package travels.
    let copied = transfer_package(&package_a, "transfer-clean");
    let clean_cwd = copied.parent().unwrap();
    let verify_transferred = run_binary_in(clean_cwd, &["--replay-verify", "pkg"]);
    let stdout_transferred = String::from_utf8_lossy(&verify_transferred.stdout);
    let stderr = String::from_utf8_lossy(&verify_transferred.stderr);
    assert!(
        verify_transferred.status.success(),
        "the second operator's replay matches (stdout:\n{stdout_transferred}\nstderr:\n{stderr})"
    );
    // The match verdict is exactly six fixed-order lines: the
    // admitted format, build, revision, asset and tick counts, and
    // the verdict itself — no paths, no clocks (the revision line
    // mirrors the report's own recorded stamps, so its values are
    // checked against the package below, not hardcoded here).
    let lines: Vec<&str> = stdout_transferred.lines().collect();
    assert_eq!(
        lines.len(),
        6,
        "the match verdict is six lines:\n{stdout_transferred}"
    );
    assert_eq!(lines[0], "replay-verify: report format 1");
    assert_eq!(
        lines[1],
        format!(
            "replay-verify: build engine-slice/{}",
            env!("CARGO_PKG_VERSION")
        )
    );
    assert!(
        lines[2].starts_with("replay-verify: revision: commit=")
            && lines[2].contains(" tree=")
            && lines[2].contains(" provenance="),
        "the revision line echoes the report's recorded stamps:\n{stdout_transferred}"
    );
    assert_eq!(lines[3], "replay-verify: assets 1");
    assert_eq!(lines[4], "replay-verify: ticks 210");
    assert_eq!(lines[5], "replay-verify: verdict match");
    // The echoed revision is the package's own recorded revision
    // (the build identity the replay stood on — the same line the
    // report carries, in the verifier's echo form).
    let transferred_report = read_report(&copied);
    let recorded_revision = transferred_report
        .lines()
        .find(|line| line.starts_with("revision: "))
        .expect("the report carries its revision binding");
    assert_eq!(
        lines[2],
        format!("replay-verify: {}", recorded_revision),
        "the echo restates the report's revision line verbatim"
    );

    // Location independence: the same package at its original
    // recording location produces the IDENTICAL verdict bytes.
    let verify_original = run_binary(&["--replay-verify", package_a.to_str().unwrap()]);
    assert_eq!(
        String::from_utf8_lossy(&verify_original.stdout),
        stdout_transferred,
        "the verdict is a function of the package alone"
    );
}

/// THE CHANGED-INPUT ARM: one gesture of the script deliberately
/// changed in the copied report — the verifier replays the changed
/// script against the recorded digests and reports the FIRST
/// divergent tick (the edited segment's first executed tick: 51,
/// after the 10-tick settle and the 40-tick walk) with the state
/// domains that differ there. The admission checks all passed —
/// the divergence the verifier reports is exactly the execution's.
#[test]
fn a_deliberately_changed_input_reports_the_first_divergent_tick_and_domain() {
    let package = record_canonical("input-arm");
    let copied = transfer_package(&package, "input-arm-clean");
    tamper_report(&copied, MOUNT_SEGMENT_LINE, CHANGED_SEGMENT_LINE);

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(6),
        "an execution divergence exits 6 (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: verdict execution"),
        "the verdict names the execution domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: first-divergent-tick 51\n"),
        "the first divergent tick is the edited segment's first tick:\n{stdout}"
    );
    // L3 (review round 1): the whole divergence report is pinned —
    // BOTH state domains (the mount gesture drives the player into
    // the crate's face, so the pusher's changed intent moves the
    // crate too) and both expected/actual digest lines (16 hex
    // characters each, the trace pair then the dynamics pair).
    assert!(
        stdout.contains("replay-verify: divergence-domains player-trace crate-dynamics\n"),
        "both state domains diverge at the first divergent tick:\n{stdout}"
    );
    let trace_line = stdout
        .lines()
        .find(|line| line.starts_with("replay-verify: divergence trace "))
        .expect("the trace divergence line is printed");
    assert_eq!(
        trace_line,
        format!(
            "replay-verify: divergence trace expected {} actual {}",
            expected_digest_at(&copied, 51, "trace"),
            actual_digest_of(trace_line)
        ),
        "the trace divergence line carries the recorded and replayed digests"
    );
    let dynamics_line = stdout
        .lines()
        .find(|line| line.starts_with("replay-verify: divergence dynamics "))
        .expect("the dynamics divergence line is printed");
    assert_eq!(
        dynamics_line,
        format!(
            "replay-verify: divergence dynamics expected {} actual {}",
            expected_digest_at(&copied, 51, "dynamics"),
            actual_digest_of(dynamics_line)
        ),
        "the dynamics divergence line carries the recorded and replayed digests"
    );
    for line in [trace_line, dynamics_line] {
        let actual = actual_digest_of(line);
        assert_eq!(
            actual.len(),
            16,
            "the replayed digest is the FNV-1a 64-bit hex form:\n{stdout}"
        );
    }
}

/// The report's recorded digest for the tick row `tick` (the
/// `trace=` or `dynamics=` field of the package's own tick line).
fn expected_digest_at(package: &Path, tick: u64, field: &str) -> String {
    let prefix = format!("tick: {tick} ");
    let report = read_report(package);
    let row = report
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("the report carries the tick {tick} row"));
    let field_prefix = format!("{field}=");
    row.split_whitespace()
        .find(|word| word.starts_with(&field_prefix))
        .and_then(|word| word.strip_prefix(&field_prefix))
        .unwrap_or_else(|| panic!("the tick {tick} row carries its {field} digest"))
        .to_owned()
}

/// The actual (replayed) digest of a divergence line — the last
/// whitespace-separated word.
fn actual_digest_of(line: &str) -> &str {
    line.split_whitespace()
        .next_back()
        .unwrap_or_else(|| panic!("the divergence line carries its actual digest: {line}"))
}

/// THE WRONG-ASSET ARM: one byte of the copied authorized asset
/// edited — the package's asset no longer hashes to the recorded
/// digest, and the verifier reports the asset domain at first
/// divergent tick 0 (the authorized inputs differ before anything
/// executes), printing both digests.
#[test]
fn a_wrong_asset_reports_the_asset_domain_at_tick_zero() {
    let package = record_canonical("asset-arm");
    let copied = transfer_package(&package, "asset-arm-clean");
    let asset_path = copied.join("inputs/reference-room/layout.json");
    let original = std::fs::read_to_string(&asset_path).unwrap();
    assert!(
        original.contains("\"units\": \"metres\""),
        "the tamper's target exists in the copied asset"
    );
    std::fs::write(
        &asset_path,
        original.replacen("\"units\": \"metres\"", "\"units\": \"meter\"", 1),
    )
    .unwrap();

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(5),
        "an asset divergence exits 5 (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: verdict asset"),
        "the verdict names the asset domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: first-divergent-tick 0\n"),
        "the authorized inputs diverge before any execution:\n{stdout}"
    );
    // The recorded digest is the report's own asset line; the
    // verdict prints expected and actual beside each other — the
    // expected IS the recorded digest and the actual differs.
    let recorded = read_report(&copied);
    let asset_line = recorded
        .lines()
        .find(|line| line.starts_with("asset: "))
        .expect("the report carries its asset manifest");
    let recorded_digest = asset_line.rsplit("sha256=").next().unwrap();
    assert_eq!(recorded_digest.len(), 64, "the recorded digest is SHA-256");
    let divergence_line = stdout
        .lines()
        .find(|line| line.starts_with("replay-verify: divergence asset "))
        .expect("the verdict prints the asset divergence line");
    let actual_digest = divergence_line.rsplit("actual ").next().unwrap();
    assert_eq!(
        actual_digest.len(),
        64,
        "the actual digest is printed in full:\n{stdout}"
    );
    assert_ne!(
        actual_digest, recorded_digest,
        "the actual digest differs from the recorded one:\n{stdout}"
    );
    assert!(
        divergence_line.contains(recorded_digest),
        "the expected digest is the report's recorded one:\n{stdout}"
    );
}

/// THE INCOMPATIBLE-SCHEMA ARM: the report's format version bumped
/// past the verifier's supported version — a typed refusal naming
/// both versions, never a guess across formats.
#[test]
fn an_incompatible_schema_refuses_typed_naming_both_versions() {
    let package = record_canonical("schema-arm");
    let copied = transfer_package(&package, "schema-arm-clean");
    tamper_report(&copied, "format: 1", "format: 2");

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(3),
        "a schema refusal exits 3 (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: verdict schema"),
        "the verdict names the schema domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence format reported 2 supported 1"),
        "the refusal names both format versions:\n{stdout}"
    );
}

/// THE MISMATCHED-BUILD ARM: the report's engine version edited —
/// the verifier refuses before replay, naming the field and both
/// values (the digests are meaningless across builds).
#[test]
fn a_mismatched_build_refuses_typed_naming_the_field_and_both_values() {
    let package = record_canonical("build-arm");
    let copied = transfer_package(&package, "build-arm-clean");
    let recorded = read_report(&copied);
    let build_line = recorded
        .lines()
        .find(|line| line.starts_with("build: "))
        .expect("the report carries its build identity");
    let wrong_build_line = build_line.replace(
        &format!("engine-slice/{}", env!("CARGO_PKG_VERSION")),
        "engine-slice/9.9.9",
    );
    tamper_report(&copied, build_line, &wrong_build_line);

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(4),
        "a build refusal exits 4 (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: verdict build"),
        "the verdict names the build domain:\n{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "replay-verify: divergence field version reported 9.9.9 actual {}\n",
            env!("CARGO_PKG_VERSION")
        )),
        "the refusal names the field and both values:\n{stdout}"
    );
}

/// THE MISMATCHED-REVISION WITNESS (the report's other binding):
/// the built-from commit edited — the same typed build refusal,
/// naming the revision field and both values.
#[test]
fn a_mismatched_revision_refuses_typed_naming_the_field_and_both_values() {
    let package = record_canonical("revision-arm");
    let copied = transfer_package(&package, "revision-arm-clean");
    let recorded = read_report(&copied);
    let revision_line = recorded
        .lines()
        .find(|line| line.starts_with("revision: "))
        .expect("the report carries its revision binding");
    let commit = revision_line
        .strip_prefix("revision: commit=")
        .expect("the revision line names the commit")
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned();
    let wrong = revision_line.replacen(&commit, "not-the-recorded-commit", 1);
    tamper_report(&copied, revision_line, &wrong);

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(4),
        "a revision refusal exits 4 (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains(&format!(
            "replay-verify: divergence field revision reported not-the-recorded-commit \
             actual {commit}"
        )),
        "the refusal names the revision field and both values:\n{stdout}"
    );
}

/// A MISSING copied asset: the manifest names an asset the package
/// does not carry — the asset domain's fail-closed refusal (never
/// a silent skip to replay without it).
#[test]
fn a_missing_copied_asset_refuses_typed_in_the_asset_domain() {
    let package = record_canonical("missing-asset");
    let copied = transfer_package(&package, "missing-asset-clean");
    std::fs::remove_file(copied.join("inputs/reference-room/layout.json")).unwrap();

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(5),
        "a missing asset refuses in the asset domain (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: verdict asset"),
        "the verdict names the asset domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence asset reference-room/layout.json"),
        "the refusal names the missing asset:\n{stdout}"
    );
}

/// An UNSAFE asset name in the report (the path-escape guard): the
/// manifest's relative name may not climb out of the package — a
/// malformed-report refusal, never a read outside the package.
#[test]
fn an_unsafe_asset_name_in_the_report_refuses_typed() {
    let package = record_canonical("unsafe-name");
    let copied = transfer_package(&package, "unsafe-name-clean");
    tamper_report(
        &copied,
        "asset: reference-room/layout.json",
        "asset: ../outside-the-package.json",
    );

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(3),
        "an unsafe asset name is a malformed report (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: divergence unsafe-asset-name ../outside-the-package.json"),
        "the refusal names the unsafe name:\n{stdout}"
    );
}

/// THE M1 FAIL-CLOSED WITNESS (review round 1): an absurd total
/// tick count must refuse TYPED (the schema domain's malformed
/// class) — never a capacity preallocation panic. The hostile
/// report is the review's PoC verbatim: the claimed total and the
/// single segment's held ticks BOTH `u64::MAX` (the segment table
/// covers the claim, so the parse reaches the preallocation) with
/// no tick rows — at the pre-fix tree `Vec::with_capacity` panics
/// "capacity overflow" (exit 101, no verdict at all).
#[test]
fn an_absurd_total_tick_count_refuses_typed_never_a_prealloc_panic() {
    let package = record_canonical("absurd-total");
    let copied = transfer_package(&package, "absurd-total-clean");
    // The hostile report: everything up to the segment table, the
    // total claim replaced, and ONE segment that covers it.
    let report = read_report(&copied);
    let cut = report
        .find("segment: ")
        .expect("the canonical report carries its segment table");
    let mut hostile = report[..cut].to_owned();
    hostile = hostile.replacen("total-ticks: 210", "total-ticks: 18446744073709551615", 1);
    hostile.push_str(
        "segment: ticks=18446744073709551615 forward=0 strafe=0 jump=0 sprint=0 \
         look-yaw=00000000 look-pitch=00000000\n",
    );
    std::fs::write(copied.join("report.txt"), hostile).unwrap();

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(3),
        "an absurd total refuses typed in the schema domain (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict schema"),
        "the verdict names the schema domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence malformed"),
        "the refusal names the malformed line:\n{stdout}"
    );
}

/// THE M2 FAIL-CLOSED WITNESS (review round 1): an asset that
/// CANNOT BE READ (here: a directory standing where the asset file
/// belongs — the cross-platform unreadable shape; a permission
/// denial is the same class) is a divergence the package carries,
/// so it must surface as the TYPED asset verdict — never an I/O
/// error escaping the verdict contract (exit 1 + stderr at the
/// pre-fix tree).
#[test]
fn an_unreadable_asset_refuses_typed_in_the_asset_domain() {
    let package = record_canonical("unreadable-asset");
    let copied = transfer_package(&package, "unreadable-asset-clean");
    let asset_path = copied.join("inputs/reference-room/layout.json");
    std::fs::remove_file(&asset_path).unwrap();
    std::fs::create_dir(&asset_path).unwrap();

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(5),
        "an unreadable asset is the asset domain's typed refusal (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict asset"),
        "the verdict names the asset domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence asset reference-room/layout.json"),
        "the refusal names the asset:\n{stdout}"
    );
    assert!(
        stdout.contains("actual unreadable"),
        "the refusal says the asset could not be read:\n{stdout}"
    );
}

/// THE L1 SYMLINK WITNESS (review round 1, Unix only — the symlink
/// primitive's home): the lexical name guard is not enough — a
/// package whose asset path passes THROUGH a symlink must refuse
/// typed, never follow the link outside the package (the "reads
/// nothing outside the package" contract).
#[cfg(unix)]
#[test]
fn a_symlinked_asset_path_refuses_typed_never_followed() {
    let package = record_canonical("symlinked-asset");
    let copied = transfer_package(&package, "symlinked-asset-clean");
    let asset_path = copied.join("inputs/reference-room/layout.json");
    let target = copied.join("the-real-asset.json");
    std::fs::rename(&asset_path, &target).unwrap();
    std::os::unix::fs::symlink(&target, &asset_path).unwrap();

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(3),
        "a symlinked asset path is a malformed package (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict schema"),
        "the verdict names the schema domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence unsafe-asset-name"),
        "the refusal names the unsafe path:\n{stdout}"
    );

    // The confirmation round's foldable LOW, folded with its
    // witness: the INPUTS DIRECTORY ITSELF may not be a symlink
    // either — the guard starts at the door (a symlinked `inputs`
    // relocated every asset read outside the package at the
    // pre-fold tree; the reviewer's PoC).
    let package = record_canonical("symlinked-inputs");
    let copied = transfer_package(&package, "symlinked-inputs-clean");
    let inputs = copied.join("inputs");
    let relocated = copied.join("the-real-inputs");
    std::fs::rename(&inputs, &relocated).unwrap();
    std::os::unix::fs::symlink(&relocated, &inputs).unwrap();
    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(3),
        "a symlinked inputs directory is a malformed package (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict schema"),
        "the verdict names the schema domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence unsafe-asset-name"),
        "the refusal names the unsafe path:\n{stdout}"
    );
}

/// A MALFORMED tick line: a digest field that is not hex — the
/// parser's fail-closed refusal (the schema domain's malformed
/// class; never a lenient skip past the line).
#[test]
fn a_malformed_tick_line_refuses_typed() {
    let package = record_canonical("malformed-line");
    let copied = transfer_package(&package, "malformed-line-clean");
    tamper_report(&copied, "tick: 1 trace=", "tick: 1 trace=not-hex-");

    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(3),
        "a malformed line refuses typed (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: verdict schema"),
        "the verdict names the schema domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence malformed"),
        "the refusal names the malformed line:\n{stdout}"
    );
}

/// R02 (the owner's 2026-12-19 handoff, item 1 — DOOR 1, the full
/// verify): a report whose SNAPSHOT line carries a NONFINITE f32
/// word — NaN, +inf, or −inf, in ANY of the three crate-translation
/// axes — is not a form this verifier can replay: the word decodes
/// (8 lowercase hex characters) but the session it would create
/// cannot exist (the authored crate's spawn form refuses the
/// non-finite center at body admission). At the pre-fix tree the
/// refusal was a PANIC past the verdict contract — the debug
/// assert at play start, and in release the absent crate body's
/// `expect` at the first composed tick — exit 101, no verdict. The
/// typed refusal lands at the parse BOTH doors share, before any
/// session state exists, as the schema family's malformed line
/// naming the axis and the observed word.
#[test]
fn a_nonfinite_snapshot_word_refuses_typed_before_any_replay() {
    let package = record_canonical("nan-snapshot");
    let copied = transfer_package(&package, "nan-snapshot-clean");
    let report = read_report(&copied);
    let snapshot_line_number = report
        .lines()
        .enumerate()
        .find(|(_, line)| line.starts_with("snapshot: crate-translation "))
        .map(|(index, _)| index + 1)
        .expect("the report carries the snapshot line");

    // Every nonfinite class in every axis — the words are
    // themselves 8 lowercase hex characters, so the hex-word parse
    // admits them and only the finiteness admission refuses (the
    // gate under test, not the lexicon).
    for (class, word) in [
        ("NaN", "7fc00000"),
        ("positive infinity", "7f800000"),
        ("negative infinity", "ff800000"),
    ] {
        for axis in 0..3 {
            let doctored = doctor_snapshot_word(&report, axis, word);
            std::fs::write(copied.join("report.txt"), &doctored).unwrap();
            let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                output.status.code(),
                Some(3),
                "{class} in axis {axis} refuses typed at admission, never a panic \
                 (stdout:\n{stdout}\nstderr:\n{stderr})"
            );
            assert!(
                stdout.contains("replay-verify: verdict schema"),
                "{class} in axis {axis}: the verdict names the schema domain:\n{stdout}"
            );
            assert!(
                stdout.contains(&format!(
                    "replay-verify: divergence malformed line {snapshot_line_number} \
                     the snapshot axis {axis} word {word} is not a finite f32"
                )),
                "{class} in axis {axis}: the refusal names the axis and the word:\n{stdout}"
            );
            assert!(
                !stdout.contains("verdict match"),
                "{class} in axis {axis}: the false green is dead:\n{stdout}"
            );
        }
    }

    // The honest control: the untouched report still verifies.
    std::fs::write(copied.join("report.txt"), &report).unwrap();
    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "the honest snapshot still verifies (stdout:\n{})",
        String::from_utf8_lossy(&output.stdout)
    );
}

/// R02's look-word arm (the review round's MEDIUM fold — the gate's
/// teeth pinned): the SNAPSHOT sweep above covers the report's
/// spawn words; the SCRIPT's look pair gets its own doctor sweep —
/// every nonfinite class in BOTH words. On the canonical script a
/// nonfinite look word is behaviorally identical to the honest zero
/// delta (CORE-04 `finite_or_zero` launders it — the reason the
/// gate exists at all), so at a tree without the gate this doctor
/// verifies `match` exit 0 over a doctored report — exactly the
/// silent deletion the witness must catch.
#[test]
fn a_nonfinite_script_look_word_refuses_typed() {
    let package = record_canonical("nan-look");
    let copied = transfer_package(&package, "nan-look-clean");
    let report = read_report(&copied);
    let segment_line_number = report
        .lines()
        .enumerate()
        .find(|(_, line)| line.starts_with("segment: "))
        .map(|(index, _)| index + 1)
        .expect("the report carries the script's first segment");

    // Every nonfinite class in BOTH look words — the doctor edits
    // the FIRST segment line's own field (the words are 8 lowercase
    // hex characters, so the lexicon admits them and only the
    // finiteness admission refuses).
    for (field, class, word) in [
        ("look-yaw", "NaN", "7fc00000"),
        ("look-yaw", "positive infinity", "7f800000"),
        ("look-yaw", "negative infinity", "ff800000"),
        ("look-pitch", "NaN", "7fc00000"),
        ("look-pitch", "positive infinity", "7f800000"),
        ("look-pitch", "negative infinity", "ff800000"),
    ] {
        let from = format!("{field}=00000000");
        let to = format!("{field}={word}");
        std::fs::write(copied.join("report.txt"), report.replacen(&from, &to, 1)).unwrap();
        let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(3),
            "{class} in the {field} word refuses typed at admission, never a \
             laundered match (stdout:\n{stdout}\nstderr:\n{stderr})"
        );
        assert!(
            stdout.contains("replay-verify: verdict schema"),
            "{class} in {field}: the verdict names the schema domain:\n{stdout}"
        );
        assert!(
            stdout.contains(&format!(
                "replay-verify: divergence malformed line {segment_line_number} \
                 the segment's {field} word {word} is not a finite f32"
            )),
            "{class} in {field}: the refusal names the field and the word:\n{stdout}"
        );
        assert!(
            !stdout.contains("verdict match"),
            "{class} in {field}: the laundered green is dead:\n{stdout}"
        );
    }

    // The honest control: the untouched script still verifies.
    std::fs::write(copied.join("report.txt"), &report).unwrap();
    let output = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "the honest script still verifies (stdout:\n{})",
        String::from_utf8_lossy(&output.stdout)
    );
}

/// Rewrites the report's snapshot line with one axis word replaced
/// (the nonfinite doctor — the exact edit an accident or a hostile
/// package makes to the plain-text snapshot; the replacement word
/// is itself 8 lowercase hex characters, so the lexicon admits it
/// and only the finiteness admission can refuse). Duplicated from
/// the seek battery rather than extracted into `common/` (the
/// copy-tree precedent: each #267-reviewed file owns its own
/// helpers).
fn doctor_snapshot_word(report: &str, axis: usize, word: &str) -> String {
    let mut doctored = String::with_capacity(report.len());
    let mut replaced = false;
    for line in report.lines() {
        if !replaced && let Some(rest) = line.strip_prefix("snapshot: crate-translation ") {
            let mut words: Vec<&str> = rest.split_whitespace().collect();
            assert_eq!(words.len(), 3, "the snapshot line carries three axes");
            words[axis] = word;
            doctored.push_str("snapshot: crate-translation ");
            doctored.push_str(&words.join(" "));
            replaced = true;
        } else {
            doctored.push_str(line);
        }
        doctored.push('\n');
    }
    assert!(replaced, "the snapshot line was found");
    doctored
}
