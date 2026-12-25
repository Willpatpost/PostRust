//! REPLAY-2 — the bounded-checkpoint / seek increment over the
//! D2-R4-debug package (plan §8's parallel replay investment; the
//! charter ~/.local/state/opencode/replay2-charter.md).
//!
//! The transferable bug report (`replay_transfer.rs`) binds a whole
//! straight-line run: every per-tick digest, verified from tick 1
//! every time. This battery proves the TIME-TRAVEL half the pillar
//! exists for: the recorder also writes BOUNDED CHECKPOINTS during
//! the run — the session's full deterministic state, byte-packed in
//! the house wire discipline — and a second operator can SEEK to
//! any tick: resume from the nearest retained checkpoint at or below
//! the target and replay forward to it exactly, verifying every
//! per-tick digest along the way. Seeking BACKWARD is the same
//! mechanism (an earlier anchor, a forward replay to the earlier
//! target); the report's own tick-0 snapshot anchors seeks below
//! every retained boundary.
//!
//! ## What the checkpoint surface is
//!
//! ```text
//! <package>/checkpoints/checkpoint-<tick>.bin   the retained
//!                                                resume states
//! ```
//!
//! One binary file per retained boundary, the house wire form
//! (fixed-order, domain-tagged, length-prefixed — the same
//! byte-packed discipline the fingerprints and the dynamics save
//! use): the boundary tick, the session's cadence, the player
//! driver's whole deterministic state (player state, presentation
//! pair, tick counters, the trace history the per-tick digests
//! hash), and the dynamics world's own save section. The cadence
//! and the retention bound are MEASURED constants
//! (`CHECKPOINT_CADENCE_TICKS` / `CHECKPOINT_RETENTION`): the
//! canonical 210-tick record writes a checkpoint every 30 ticks
//! (seven boundaries) and retains the most recent FIVE —
//! {90, 120, 150, 180, 210} — pruning {30, 60} so the package's
//! checkpoint growth is bounded in run length (the report's own
//! tick-0 snapshot keeps every earlier tick reachable by full
//! replay, never lost).
//!
//! ## What the seek mode does
//!
//! `engine-slice --replay-seek <package-dir> <tick>` runs the SAME
//! admission checks as `--replay-verify` (format, build, assets —
//! the existing divergence surface, verbatim), then seeks: the
//! nearest retained checkpoint at or below the target restores into
//! a fresh session, the replay drives forward to the target one
//! tick at a time comparing every per-tick digest, and the verdict
//! is exactly the verifier's contract extended to the seek domain:
//!
//! * `match` (exit 0): every replayed row reproduced — the sought
//!   tick, the checkpoint resumed from, and the tick count replayed
//!   are echoed.
//! * `target` (exit 3): the requested tick is outside the report's
//!   own `1..=<total>` — a typed refusal, never a guess.
//! * the admission verdicts (exit 3/4/5): byte-identical to
//!   `--replay-verify`'s (the shared fail-closed order).
//! * `schema` via a malformed checkpoint (exit 3): a retained
//!   checkpoint that fails the strict wire decode refuses typed,
//!   naming the file.
//! * `execution` (exit 6): the replay from the checkpoint diverged
//!   — the FIRST divergent tick and the state domains that differ
//!   there, exactly the existing report shape (a corrupted
//!   checkpoint state surfaces here, at the first replayed tick —
//!   the divergence the package carries, never an I/O escape).
//!
//! ## The witness map (RED-first at base)
//!
//! Every witness here is BLACK-BOX: it spawns the real binary and
//! inspects files, stdout, and exit codes — no library surface, so
//! the file compiles at the base revision and every witness runs
//! RED there (the base binary refuses `--replay-seek` as an
//! unrecognized argument, and the base recorder writes no
//! checkpoints — the two absence-of-mechanism doors). The arms:
//!
//! * the RECORDING ARM — the recorder writes checkpoints at the
//!   measured cadence, prunes to the retention bound, and two
//!   recordings produce byte-identical checkpoint files (the
//!   artifact is a deterministic function of the inputs).
//! * THE SEEK TEST — a mid-tick seek (105) resumes from checkpoint
//!   90, replays 15 ticks, and matches; the verdict bytes are a
//!   function of the package alone (location independence, the
//!   transfer shape).
//! * the BIDIRECTIONAL ARM — seeks backward (below every retained
//!   boundary: the report's own snapshot anchors the replay) and
//!   forward (the last boundary, the last tick, and a tick one past
//!   a boundary) all match.
//! * an OUT-OF-RANGE target — a typed refusal naming the report's
//!   own tick range.
//! * a TAMPERED REPORT ROW — the seek-domain first-divergent-tick
//!   report: the edited row's tick, the diverged domain named, the
//!   recorded and replayed digests printed.
//! * a CORRUPTED CHECKPOINT STATE — one byte of a retained
//!   checkpoint's trace history flipped: the replay from it
//!   diverges at the FIRST replayed tick in the player-trace domain
//!   alone (the domain separation the contract reports).
//! * a TRUNCATED CHECKPOINT — the strict wire decode refuses typed,
//!   naming the file.
//! * the ADMISSION EXTENSION — a build-mismatched package refuses
//!   with byte-identical verdict lines under both `--replay-verify`
//!   and `--replay-seek` (the existing divergence surface, shared).
//! * R02 door 2 — a NONFINITE SNAPSHOT WORD refuses typed at the
//!   admission both doors share (never the panic the unguarded
//!   tick-0 anchor carried), byte-identical to the full verifier's
//!   refusal.
//! * R02's POLICY BYTE — a checkpoint whose trace-recording policy
//!   byte alone is corrupted reports the divergence AT the anchor's
//!   own boundary in the driver-look domain (never the silent
//!   exact-boundary match).
//!
//! The IN-TREE half of the acceptance battery (the differential
//! oracle: every boundary and mid-tick resume byte-equal to an
//! uninterrupted twin run, backward and forward) lives in
//! `src/replay_checkpoint.rs`'s own module battery — it drives the
//! library surface directly, so it necessarily compiles only where
//! the mechanism exists.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod common;

/// The engine-slice binary (the fresh process the seek runs in —
/// the same spawn surface the transfer battery drives).
fn run_binary(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(args)
        .output()
        .expect("spawn the engine-slice binary")
}

/// The second operator's spawn: the binary runs with the CLEAN
/// directory as its own working directory and receives the package
/// by a path RELATIVE to that directory (the transfer shape).
fn run_binary_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("spawn the engine-slice binary")
}

/// One scratch root per witness (the s6_soak convention).
fn fresh_dir(label: &str) -> PathBuf {
    common::temp_root(&format!("replay2-seek-{label}"))
}

/// Records the canonical package into a fresh directory and returns
/// it. RED at base through this door: the base recorder writes no
/// `checkpoints/` directory (the recording arm below fails first),
/// and the base binary refuses `--replay-seek` (every seek arm).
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

/// Copies ONLY the package (the report, the copied inputs, and the
/// retained checkpoints — nothing else) into a fresh clean
/// directory, as the second operator receives it.
fn transfer_package(source: &Path, label: &str) -> PathBuf {
    let clean = fresh_dir(label);
    let copied = clean.join("pkg");
    copy_tree(source, &copied);
    copied
}

/// A deterministic recursive copy (file order fixed by the walk's
/// own sort). Duplicated from the transfer battery rather than
/// extracted into `common/`: the #267-reviewed file stays untouched
/// (the compatibility law this landing carries); the extraction
/// trade is recorded in DECISIONS.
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

/// The retained checkpoint boundaries the canonical 210-tick record
/// carries: a checkpoint every 30 ticks (seven boundaries written),
/// the most recent five retained — {30, 60} pruned by the retention
/// bound (the measured cadence and bound; the recording arm pins
/// the exact set).
const RETAINED_BOUNDARIES: [u64; 5] = [90, 120, 150, 180, 210];

/// The package's retained-checkpoint directory.
fn checkpoints_dir(package: &Path) -> PathBuf {
    package.join("checkpoints")
}

/// One checkpoint's path.
fn checkpoint_path(package: &Path, tick: u64) -> PathBuf {
    checkpoints_dir(package).join(format!("checkpoint-{tick}.bin"))
}

/// THE RECORDING ARM: the recorder writes a checkpoint at every
/// cadence boundary and prunes to the retention bound — the
/// canonical record carries EXACTLY the five most recent boundaries
/// (the two oldest written were pruned; a boundary below every
/// retained one is still reachable through the report's own tick-0
/// snapshot, never lost). Two independent recordings produce
/// byte-identical checkpoint files: the checkpoint artifact is a
/// deterministic function of the inputs (no clocks, no paths, no
/// hash-order iteration — the same discipline the report carries).
#[test]
fn recording_writes_bounded_checkpoints_at_the_measured_cadence() {
    let package_a = record_canonical("record-a");
    let package_b = record_canonical("record-b");

    for tick in RETAINED_BOUNDARIES {
        let path = checkpoint_path(&package_a, tick);
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|error| panic!("the retained checkpoint {tick} exists: {error}"));
        assert!(!bytes.is_empty(), "the checkpoint {tick} carries its state");
    }
    // The pruned boundaries are gone — the retention bound held.
    for tick in [30u64, 60] {
        assert!(
            !checkpoint_path(&package_a, tick).exists(),
            "the boundary {tick} was pruned by the retention bound"
        );
    }
    // The directory carries EXACTLY the retained set (no strays).
    let mut listed: Vec<String> = std::fs::read_dir(checkpoints_dir(&package_a))
        .expect("the package carries its checkpoints directory")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    listed.sort();
    let mut expected: Vec<String> = RETAINED_BOUNDARIES
        .iter()
        .map(|tick| format!("checkpoint-{tick}.bin"))
        .collect();
    expected.sort();
    assert_eq!(
        listed, expected,
        "the retained checkpoint set is exactly the five most recent boundaries"
    );

    // The double-record identity at the checkpoint level: the same
    // canonical inputs produce byte-identical checkpoint files.
    for tick in RETAINED_BOUNDARIES {
        assert_eq!(
            std::fs::read(checkpoint_path(&package_a, tick)).unwrap(),
            std::fs::read(checkpoint_path(&package_b, tick)).unwrap(),
            "two recordings' checkpoint {tick} files are byte-identical"
        );
    }
}

/// THE SEEK TEST: a mid-tick seek (105 — inside the fifth gesture,
/// thirty-five ticks past the prior boundary) resumes from
/// checkpoint 90, replays exactly the 15 ticks to the target, and
/// matches — and the verdict bytes are a function of the package
/// alone (the same package, copied to a clean directory and sought
/// from there by a relative path, produces the identical bytes).
#[test]
fn a_mid_tick_seek_resumes_from_the_nearest_checkpoint_and_matches() {
    let package = record_canonical("seek-mid");
    let output = run_binary(&["--replay-seek", package.to_str().unwrap(), "105"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the mid-tick seek matches (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    // The match verdict is exactly eight fixed-order lines: the
    // admitted format, build, revision, assets, the sought tick,
    // the checkpoint resumed from, the ticks replayed, and the
    // verdict itself.
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.len(),
        8,
        "the seek match verdict is eight lines:\n{stdout}"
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
        "the revision line echoes the report's recorded stamps:\n{stdout}"
    );
    assert_eq!(lines[3], "replay-verify: assets 1");
    assert_eq!(lines[4], "replay-verify: sought-tick 105");
    assert_eq!(
        lines[5], "replay-verify: from-checkpoint 90",
        "the seek resumes from the nearest retained boundary at or below 105:\n{stdout}"
    );
    assert_eq!(lines[6], "replay-verify: replayed-ticks 15");
    assert_eq!(lines[7], "replay-verify: verdict match");

    // The transfer: ONLY the package travels; the verdict is a
    // function of the package alone.
    let copied = transfer_package(&package, "seek-mid-clean");
    let clean_cwd = copied.parent().unwrap();
    let seek_transferred = run_binary_in(clean_cwd, &["--replay-seek", "pkg", "105"]);
    assert_eq!(
        String::from_utf8_lossy(&seek_transferred.stdout),
        stdout,
        "the seek verdict is a function of the package alone"
    );
}

/// THE BIDIRECTIONAL ARM: from the mid-tick seek point, seeks in
/// BOTH directions match — backward to the prior retained boundary
/// (90: a pure restore, zero ticks replayed), backward BELOW every
/// retained boundary (45 and 1: the report's own tick-0 snapshot
/// anchors the replay — nothing below the retained window is
/// unreachable), and forward (209: the last retained boundary's
/// full window; 210: the final boundary itself).
#[test]
fn seeks_backward_and_forward_from_the_mid_tick_both_match() {
    let package = record_canonical("seek-both-ways");
    let seek = |tick: u64, from: u64, replayed: u64| {
        let output = run_binary(&[
            "--replay-seek",
            package.to_str().unwrap(),
            &tick.to_string(),
        ]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "the seek to {tick} matches (stdout:\n{stdout}\nstderr:\n{stderr})"
        );
        assert!(
            stdout.contains(&format!("replay-verify: sought-tick {tick}\n")),
            "the verdict names the sought tick:\n{stdout}"
        );
        assert!(
            stdout.contains(&format!("replay-verify: from-checkpoint {from}\n")),
            "the seek to {tick} resumes from {from}:\n{stdout}"
        );
        assert!(
            stdout.contains(&format!("replay-verify: replayed-ticks {replayed}\n")),
            "the seek to {tick} replays {replayed} ticks:\n{stdout}"
        );
        assert!(
            stdout.contains("replay-verify: verdict match"),
            "the seek to {tick} matches:\n{stdout}"
        );
    };
    // Backward from 105: the prior retained boundary is a pure
    // restore; below the retained window the report's own snapshot
    // anchors the replay (from-checkpoint 0).
    seek(90, 90, 0);
    seek(45, 0, 45);
    seek(1, 0, 1);
    // Forward from 105: the full window past boundary 180, and the
    // final boundary itself.
    seek(209, 180, 29);
    seek(210, 210, 0);
}

/// AN OUT-OF-RANGE target: a tick past the report's own total (and
/// the zeroth tick, before anything executed) refuses typed — the
/// verdict names the report's own tick range, never a guess.
#[test]
fn an_out_of_range_target_refuses_typed() {
    let package = record_canonical("seek-range");
    for target in ["211", "0"] {
        let output = run_binary(&["--replay-seek", package.to_str().unwrap(), target]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(3),
            "an out-of-range target refuses typed (target {target}; stdout:\n{stdout}\n\
             stderr:\n{stderr})"
        );
        assert!(
            stdout.contains("replay-verify: verdict target"),
            "the verdict names the target domain:\n{stdout}"
        );
        assert!(
            stdout.contains(&format!(
                "replay-verify: divergence seek-target {target} outside the report's ticks \
                 1..=210\n"
            )),
            "the refusal names the target and the report's own range:\n{stdout}"
        );
    }
}

/// A TAMPERED REPORT ROW: the tick-100 trace digest edited in the
/// copied report — the seek (resuming from checkpoint 90) replays
/// rows 91..=105 and reports the FIRST divergent tick (100) with
/// the diverged domain named and both digests printed. The replayed
/// digest is the TRUE one — the untampered row's value in the
/// original recording (the divergence is exactly the package's
/// edited expectation, not the replay's).
#[test]
fn a_tampered_report_row_reports_the_first_divergent_tick_in_the_seek_domain() {
    let package = record_canonical("seek-row-tamper");
    let copied = transfer_package(&package, "seek-row-tamper-clean");
    let report = read_report(&copied);
    let row = report
        .lines()
        .find(|line| line.starts_with("tick: 100 trace="))
        .expect("the report carries the tick 100 row");
    let original_trace = original_digest_at(&package, 100, "trace");
    let tampered_row = row.replacen(
        &format!("trace={original_trace}"),
        "trace=0123456789abcdef",
        1,
    );
    assert_ne!(row, tampered_row, "the tamper changes the row");
    std::fs::write(
        copied.join("report.txt"),
        report.replacen(row, &tampered_row, 1),
    )
    .unwrap();

    let output = run_binary(&["--replay-seek", copied.to_str().unwrap(), "105"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(6),
        "a seek-domain execution divergence exits 6 (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: verdict execution"),
        "the verdict names the execution domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: first-divergent-tick 100\n"),
        "the first divergent tick is the edited row's:\n{stdout}"
    );
    // Only the trace domain diverged (the edited expectation); the
    // dynamics row still matches its replay.
    assert!(
        stdout.contains("replay-verify: divergence-domains player-trace\n"),
        "the diverged domain is named (the trace alone):\n{stdout}"
    );
    // The divergence lines carry the recorded (tampered) and
    // replayed (true) digests — the true one is the ORIGINAL
    // recording's tick-100 trace digest.
    let trace_line = stdout
        .lines()
        .find(|line| line.starts_with("replay-verify: divergence trace "))
        .expect("the trace divergence line is printed");
    let expected = format!(
        "replay-verify: divergence trace expected 0123456789abcdef actual {}",
        original_digest_at(&package, 100, "trace")
    );
    assert_eq!(
        trace_line, expected,
        "the trace divergence carries the tampered and true digests"
    );
    assert!(
        !stdout.contains("divergence dynamics"),
        "the dynamics row still matches its replay:\n{stdout}"
    );
    // The rows before the edited one all matched: the seek replayed
    // from checkpoint 90 through 99 clean (the first divergent tick
    // IS 100, not 91).
    assert!(
        stdout.contains("replay-verify: first-divergent-tick 100\n"),
        "the checkpoint-resumed replay matched rows 91..=99 first:\n{stdout}"
    );
}

/// The ORIGINAL recording's digest for a tick row (the `trace=` or
/// `dynamics=` field of the untampered package's own tick line).
fn original_digest_at(package: &Path, tick: u64, field: &str) -> String {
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

/// A CORRUPTED CHECKPOINT STATE: one byte of a retained
/// checkpoint's PLAYER TRACE HISTORY flipped — the trace entry the
/// per-tick digests hash (the driver section's final 26 bytes are
/// the boundary tick's own trace entry: position, velocity,
/// on-ground, camera mode). The ANCHOR VALIDATION catches it at the
/// boundary's own row (the review round's finding B: the restored
/// checkpoint is checked against the report's tick-90 digests
/// BEFORE any replay), so the divergence surfaces at the FIRST
/// replayed row's anchor tick (90) in the player-trace domain ALONE
/// — the restored current state and the dynamics world are intact,
/// so only the trace digest diverges: the domain separation the
/// contract reports, demonstrated on the checkpoint's own state.
#[test]
fn a_corrupted_checkpoint_state_reports_first_divergence_at_the_first_replayed_tick() {
    let package = record_canonical("seek-ckpt-corrupt");
    let copied = transfer_package(&package, "seek-ckpt-corrupt-clean");
    let path = checkpoint_path(&copied, 90);
    let mut bytes = std::fs::read(&path).unwrap();
    // The final 52 bytes are the trace's last TWO entries; the
    // byte at len-52 is the PREVIOUS tick's entry (tick 89's
    // position X low byte) — a history doctor that leaves the
    // driver's internal consistency intact (the state still equals
    // the untouched last entry), so the ANCHOR VALIDATION against
    // the report's own row catches it: the trace digest over the
    // doctored history diverges from row 90's at the boundary.
    let at = bytes.len() - 52;
    bytes[at] ^= 0x01;
    std::fs::write(&path, bytes).unwrap();

    let output = run_binary(&["--replay-seek", copied.to_str().unwrap(), "105"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(6),
        "a corrupted checkpoint state diverges in the execution domain \
         (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict execution"),
        "the verdict names the execution domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: first-divergent-tick 90\n"),
        "the divergence surfaces at the anchor boundary's own row \
         (the anchor validation checks the restored state BEFORE the replay):\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence-domains player-trace\n"),
        "only the trace domain diverged (the state and dynamics are intact):\n{stdout}"
    );
    assert!(
        !stdout.contains("divergence dynamics"),
        "the dynamics replay still matches its rows:\n{stdout}"
    );
}

/// A TRUNCATED CHECKPOINT: a retained checkpoint cut short fails
/// the strict wire decode — a typed schema refusal naming the file,
/// never a lenient skip to replay (and never an I/O error escaping
/// the verdict contract).
#[test]
fn a_truncated_checkpoint_refuses_typed() {
    let package = record_canonical("seek-ckpt-truncated");
    let copied = transfer_package(&package, "seek-ckpt-truncated-clean");
    let path = checkpoint_path(&copied, 90);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();

    let output = run_binary(&["--replay-seek", copied.to_str().unwrap(), "105"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(3),
        "a truncated checkpoint refuses typed (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict schema"),
        "the verdict names the schema domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence checkpoint-malformed checkpoint-90.bin"),
        "the refusal names the malformed checkpoint file:\n{stdout}"
    );
}

/// AN EXACT-BOUNDARY SEEK VALIDATES THE RESTORED CHECKPOINT (the
/// review round's finding B): a checkpoint whose driver STATE was
/// doctored — one byte of the position bit pattern, a wire that
/// still decodes — sought to EXACTLY its own boundary must refuse
/// typed. At the pre-fix tree the empty row range `[from..from]`
/// skipped every comparison and the verdict was `match` (the false
/// green: the doctored state was never checked against anything).
/// The doctored byte is the driver state's position-X low byte —
/// computed from the wire's own fixed order (the header, the
/// length-prefixed dynamics blob, then the driver section's domain
/// tag, version, and state).
#[test]
fn an_exact_boundary_seek_validates_the_restored_checkpoint_state() {
    let package = record_canonical("seek-exact-boundary");
    let copied = transfer_package(&package, "seek-exact-boundary-clean");
    let path = checkpoint_path(&copied, 90);
    let mut bytes = std::fs::read(&path).unwrap();
    // The dynamics blob's length prefix sits at offset 56; the
    // driver section follows the blob; its state's position-X low
    // byte sits past the domain tag (8 + 31), the version (4), and
    // nothing else.
    let blob_len = u64::from_le_bytes(bytes[56..64].try_into().unwrap()) as usize;
    let at = 64 + blob_len + 8 + "engine-core/player-checkpoint/1".len() + 4;
    bytes[at] ^= 0x01;
    std::fs::write(&path, bytes).unwrap();

    // The exact-boundary seek: the doctored state must refuse typed
    // (the checkpoint is internally inconsistent — the state is not
    // the trace's last entry), never a silent match.
    let output = run_binary(&["--replay-seek", copied.to_str().unwrap(), "90"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(3),
        "the doctored state at the exact boundary refuses typed \
         (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict schema"),
        "the verdict names the schema domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence checkpoint-malformed checkpoint-90.bin"),
        "the refusal names the inconsistent checkpoint:\n{stdout}"
    );
    assert!(
        !stdout.contains("verdict match"),
        "the false green is dead:\n{stdout}"
    );

    // The control: the UNTOUCHED package still matches at the same
    // boundary (the anchor validation passes a faithful checkpoint).
    let control = run_binary(&["--replay-seek", package.to_str().unwrap(), "90"]);
    assert!(
        control.status.success(),
        "the faithful exact-boundary seek still matches (stdout:\n{})",
        String::from_utf8_lossy(&control.stdout)
    );
}

/// THE ADMISSION EXTENSION: a build-mismatched package refuses with
/// BYTE-IDENTICAL verdict lines under both `--replay-verify` and
/// `--replay-seek` — the seek mode runs the verifier's existing
/// fail-closed admission order (format, build, assets) verbatim,
/// before any checkpoint is touched.
#[test]
fn the_admission_refusals_extend_to_the_seek_domain() {
    let package = record_canonical("seek-admission");
    let copied = transfer_package(&package, "seek-admission-clean");
    let report = read_report(&copied);
    let build_line = report
        .lines()
        .find(|line| line.starts_with("build: "))
        .expect("the report carries its build identity");
    let wrong_build_line = build_line.replace(
        &format!("engine-slice/{}", env!("CARGO_PKG_VERSION")),
        "engine-slice/9.9.9",
    );
    std::fs::write(
        copied.join("report.txt"),
        report.replacen(build_line, &wrong_build_line, 1),
    )
    .unwrap();

    let verify = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    let seek = run_binary(&["--replay-seek", copied.to_str().unwrap(), "105"]);
    assert_eq!(
        verify.status.code(),
        Some(4),
        "the verify refusal exits 4 (stdout:\n{})",
        String::from_utf8_lossy(&verify.stdout)
    );
    assert_eq!(
        seek.status.code(),
        Some(4),
        "the seek refusal exits 4 (stdout:\n{})",
        String::from_utf8_lossy(&seek.stdout)
    );
    assert_eq!(
        String::from_utf8_lossy(&seek.stdout),
        String::from_utf8_lossy(&verify.stdout),
        "the admission verdict lines are byte-identical across the two modes"
    );
    assert!(
        String::from_utf8_lossy(&seek.stdout).contains("replay-verify: verdict build"),
        "the refusal names the build domain"
    );
}

/// R02's look-word arm, DOOR 2 (the review round's MEDIUM fold —
/// the byte-identity twin, both words): a report whose SCRIPT
/// carries a nonfinite look word refuses typed on the seek path
/// too, with the refusal's verdict lines BYTE-IDENTICAL to
/// `--replay-verify`'s (the admission-extension law) — the same
/// shared parse gate, before any session state exists, before any
/// checkpoint is touched.
#[test]
fn a_nonfinite_script_look_word_refuses_typed_on_the_seek_path() {
    let package = record_canonical("nan-look-seek");
    let copied = transfer_package(&package, "nan-look-seek-clean");
    let report = read_report(&copied);
    let segment_line_number = report
        .lines()
        .enumerate()
        .find(|(_, line)| line.starts_with("segment: "))
        .map(|(index, _)| index + 1)
        .expect("the report carries the script's first segment");

    for field in ["look-yaw", "look-pitch"] {
        let from = format!("{field}=00000000");
        let to = format!("{field}=7fc00000");
        std::fs::write(copied.join("report.txt"), report.replacen(&from, &to, 1)).unwrap();

        // Below the retained window: the tick-0 snapshot anchors the
        // seek — the admission refusal must precede it.
        let seek = run_binary(&["--replay-seek", copied.to_str().unwrap(), "45"]);
        let stdout = String::from_utf8_lossy(&seek.stdout);
        let stderr = String::from_utf8_lossy(&seek.stderr);
        assert_eq!(
            seek.status.code(),
            Some(3),
            "the nonfinite {field} word refuses typed at the seek door, never \
             a laundered match (stdout:\n{stdout}\nstderr:\n{stderr})"
        );
        assert!(
            stdout.contains("replay-verify: verdict schema"),
            "the verdict names the schema domain:\n{stdout}"
        );
        assert!(
            stdout.contains(&format!(
                "replay-verify: divergence malformed line {segment_line_number} \
                 the segment's {field} word 7fc00000 is not a finite f32"
            )),
            "the refusal names the field and the word:\n{stdout}"
        );

        // The admission-extension law: byte-identical to the full
        // verifier's refusal on the same package.
        let verify = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
        assert_eq!(
            String::from_utf8_lossy(&seek.stdout),
            String::from_utf8_lossy(&verify.stdout),
            "the {field} refusal is the shared admission surface, byte-identical"
        );

        // The honest script restored between arms.
        std::fs::write(copied.join("report.txt"), &report).unwrap();
    }

    // The honest control: the untouched package still seeks green.
    let control = run_binary(&["--replay-seek", copied.to_str().unwrap(), "45"]);
    assert!(
        control.status.success(),
        "the honest script still anchors the seek (stdout:\n{})",
        String::from_utf8_lossy(&control.stdout)
    );
}

/// R02 (the owner's 2026-12-19 handoff, item 1 — DOOR 2, the seek
/// path's unguarded anchor): a report whose SNAPSHOT carries a
/// nonfinite f32 word is not a form this verifier can replay — the
/// session it would create cannot exist (the authored crate's
/// spawn form refuses the non-finite center at body admission; at
/// the pre-fix tree the seek below the retained window anchored at
/// the report's own tick-0 snapshot through the SAME unguarded
/// `PlaySession::start` the full verify drives, and the refusal
/// was a PANIC past the verdict contract, exit 101). The typed
/// refusal lands at the ADMISSION both doors share — before any
/// session state exists, before any checkpoint is touched — and
/// its verdict lines are byte-identical to `--replay-verify`'s
/// (the admission-extension law this battery pins above).
#[test]
fn a_nonfinite_snapshot_word_refuses_typed_on_the_seek_path() {
    let package = record_canonical("nan-seek");
    let copied = transfer_package(&package, "nan-seek-clean");
    let report = read_report(&copied);
    let snapshot_line_number = report
        .lines()
        .enumerate()
        .find(|(_, line)| line.starts_with("snapshot: crate-translation "))
        .map(|(index, _)| index + 1)
        .expect("the report carries the snapshot line");
    let doctored = doctor_snapshot_word(&report, 1, "7fc00000");
    std::fs::write(copied.join("report.txt"), &doctored).unwrap();

    // Below the retained window: the tick-0 snapshot anchors the
    // seek — the unguarded `PlaySession::start` door itself.
    let seek = run_binary(&["--replay-seek", copied.to_str().unwrap(), "45"]);
    let stdout = String::from_utf8_lossy(&seek.stdout);
    let stderr = String::from_utf8_lossy(&seek.stderr);
    assert_eq!(
        seek.status.code(),
        Some(3),
        "the nonfinite snapshot refuses typed at the seek door, never a panic \
         (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict schema"),
        "the verdict names the schema domain:\n{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "replay-verify: divergence malformed line {snapshot_line_number} \
             the snapshot axis 1 word 7fc00000 is not a finite f32"
        )),
        "the refusal names the axis and the word:\n{stdout}"
    );

    // The admission precedes the checkpoints: a checkpoint-anchored
    // seek (105 resumes from checkpoint 90) refuses identically —
    // the snapshot word is refused before any checkpoint is read.
    let anchored = run_binary(&["--replay-seek", copied.to_str().unwrap(), "105"]);
    assert_eq!(
        anchored.status.code(),
        Some(3),
        "the admission precedes the checkpoints (stdout:\n{})",
        String::from_utf8_lossy(&anchored.stdout)
    );
    assert_eq!(
        String::from_utf8_lossy(&anchored.stdout),
        stdout,
        "both seeks carry the identical admission refusal"
    );

    // The admission-extension law: the seek refusal's lines are
    // byte-identical to the full verifier's on the same package.
    let verify = run_binary(&["--replay-verify", copied.to_str().unwrap()]);
    assert_eq!(
        String::from_utf8_lossy(&seek.stdout),
        String::from_utf8_lossy(&verify.stdout),
        "the refusal is the shared admission surface, byte-identical"
    );

    // The honest control: the untouched report still seeks green.
    std::fs::write(copied.join("report.txt"), &report).unwrap();
    let control = run_binary(&["--replay-seek", copied.to_str().unwrap(), "45"]);
    assert!(
        control.status.success(),
        "the honest snapshot still anchors the seek (stdout:\n{})",
        String::from_utf8_lossy(&control.stdout)
    );
}

/// R02 (the owner's 2026-12-19 handoff, item 2 — the CLI shape): a
/// retained checkpoint whose TRACE-RECORDING POLICY byte alone is
/// corrupted — the single byte at checkpoint-90's offset 333 (the
/// driver block + 145) flipped from the recorder's 1 to 0. The
/// policy is continuation-affecting state (a resumed recorder that
/// stops appending trace entries diverges from the report's
/// per-tick digests on the FIRST replayed tick), so an incompatible
/// recording policy must fail AT the anchor: at the pre-fix tree
/// the exact-boundary seek reported `match` exit 0 (the boundary's
/// own digests still matched; the policy touched nothing the
/// comparison read) and the first divergence surfaced only at 91.
#[test]
fn a_doctored_trace_policy_byte_reports_the_anchor_at_the_boundary() {
    let package = record_canonical("policy-byte");
    let copied = transfer_package(&package, "policy-byte-clean");
    let path = checkpoint_path(&copied, 90);
    let good = std::fs::read(&path).unwrap();
    // The policy byte's site: the wire's own framing (the dynamics
    // blob's length prefix at offset 56, then the driver block's
    // fixed order) — the charter's computed offset 333.
    let blob_len = u64::from_le_bytes(good[56..64].try_into().unwrap()) as usize;
    let at = 64 + blob_len + 145;
    assert_eq!(
        at, 333,
        "the policy byte sits at the charter's computed site"
    );
    assert_eq!(good[at], 1, "the recorder's policy is trace-on");
    let mut doctored = good.clone();
    doctored[at] = 0;
    std::fs::write(&path, doctored).unwrap();

    // The exact-boundary seek: the doctored policy diverges AT the
    // anchor — exit 6, first-divergent-tick 90, the driver-look
    // domain alone (never the pre-fix tree's silent match).
    let output = run_binary(&["--replay-seek", copied.to_str().unwrap(), "90"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(6),
        "the doctored policy diverges at the anchor (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert!(
        stdout.contains("replay-verify: verdict execution"),
        "the verdict names the execution domain:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: first-divergent-tick 90\n"),
        "the divergence is AT the anchor's boundary:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence-domains driver-look\n"),
        "the look domain carries the policy divergence alone:\n{stdout}"
    );
    assert!(
        !stdout.contains("divergence trace"),
        "the trace digest still matches:\n{stdout}"
    );
    assert!(
        !stdout.contains("divergence dynamics"),
        "the dynamics digest still matches:\n{stdout}"
    );

    // The forward seek: the anchor validation runs before any
    // replay, so the divergence is reported AT 90 — never the
    // pre-fix tree's first replayed tick 91.
    let output = run_binary(&["--replay-seek", copied.to_str().unwrap(), "91"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(6),
        "the forward seek diverges too (stdout:\n{stdout})"
    );
    assert!(
        stdout.contains("replay-verify: first-divergent-tick 90\n"),
        "the anchor check precedes the replay — the boundary tick is named:\n{stdout}"
    );

    // The honest control: the faithful policy still matches.
    std::fs::write(&path, &good).unwrap();
    let control = run_binary(&["--replay-seek", copied.to_str().unwrap(), "90"]);
    assert!(
        control.status.success(),
        "the honest policy still verifies (stdout:\n{})",
        String::from_utf8_lossy(&control.stdout)
    );
}

/// Rewrites the report's snapshot line with one axis word replaced
/// (the nonfinite doctor — the exact edit an accident or a hostile
/// package makes to the plain-text snapshot; the replacement word
/// is itself 8 lowercase hex characters, so the lexicon admits it
/// and only the finiteness admission can refuse).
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

/// THE BATCH DOOR (the D5 ruling): several targets on ONE package
/// open, the generation identity printed exactly once. Fresh-process
/// form — the same spawn surface the battery's other arms drive.
#[test]
fn the_batch_door_verifies_several_targets_on_one_open() {
    let package = record_canonical("batch-honest");
    let output = run_binary(&[
        "--replay-batch",
        package.to_str().unwrap(),
        "90",
        "119",
        "210",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the honest batch exits 0 (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert_eq!(
        stdout.matches("replay-batch: generation ").count(),
        1,
        "the identity prints once (one admission per open):\n{stdout}"
    );
    assert_eq!(
        stdout.matches("replay-batch: target ").count(),
        3,
        "one banner per target:\n{stdout}"
    );
    assert_eq!(
        stdout.matches("verdict match").count(),
        3,
        "every target matches:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-batch: targets 3"),
        "the target count is echoed:\n{stdout}"
    );

    // The identity is deterministic across processes: same package,
    // same identity (the cross-process determinism witness).
    let again = run_binary(&["--replay-batch", package.to_str().unwrap(), "90"]);
    let again_stdout = String::from_utf8_lossy(&again.stdout);
    let first_gen = stdout
        .lines()
        .find_map(|line| line.strip_prefix("replay-batch: generation "))
        .expect("the generation identity prints");
    let second_gen = again_stdout
        .lines()
        .find_map(|line| line.strip_prefix("replay-batch: generation "))
        .expect("the generation identity prints");
    assert_eq!(
        first_gen, second_gen,
        "the generation identity is deterministic across processes"
    );
    assert_eq!(first_gen.len(), 64, "the identity is 64 lowercase hex");
}

/// THE BATCH DOOR's exit law: the FIRST non-zero verdict among the
/// targets (0 when every target matched — the targets after a refusal
/// still run; the law is the first non-zero, not the first failure).
#[test]
fn the_batch_door_exit_code_is_the_first_non_zero_verdict() {
    let package = record_canonical("batch-refusal");
    let output = run_binary(&[
        "--replay-batch",
        package.to_str().unwrap(),
        "90",
        "211",
        "210",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(3),
        "the out-of-range target's refusal is the first non-zero exit:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-batch: target 90"),
        "the targets before the refusal run:\n{stdout}"
    );
    assert!(
        stdout.contains("divergence seek-target 211 outside"),
        "the refusal text is precise:\n{stdout}"
    );
    assert!(
        stdout.contains("replay-batch: target 210"),
        "the targets after the refusal also run:\n{stdout}"
    );
}

/// THE BATCH DOOR at OPEN time: an admission refusal ends the batch
/// before the target list (the open IS the one admission — the targets
/// never run; the verdict's own exit code stands).
#[test]
fn the_batch_door_stops_when_the_open_refuses() {
    let package = record_canonical("batch-admission");
    // The swap: the copied asset's bytes change — the admission's
    // digest check refuses at OPEN.
    let asset = package
        .join("inputs")
        .join("reference-room")
        .join("layout.json");
    std::fs::write(&asset, b"swapped bytes, different content\n").unwrap();
    let output = run_binary(&["--replay-batch", package.to_str().unwrap(), "90", "210"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(5),
        "the asset admission refusal is exit 5:\n{stdout}"
    );
    assert!(
        stdout.contains("verdict asset"),
        "the admission verdict prints:\n{stdout}"
    );
    assert!(
        !stdout.contains("replay-batch: target "),
        "the target list never runs after the open refuses:\n{stdout}"
    );
}

/// One package entry captured without following symlinks.
#[derive(Debug, PartialEq, Eq)]
enum PackageEntry {
    File(Vec<u8>),
    Directory,
    Symlink(PathBuf),
    Other,
}

/// A complete package snapshot: relative paths, entry kinds, regular-file
/// bytes, and symlink targets. `symlink_metadata` decides the kind before
/// any read, so a dangling link is recorded rather than followed.
fn package_snapshot(root: &Path) -> Vec<(PathBuf, PackageEntry)> {
    fn walk(root: &Path, directory: &Path, entries: &mut Vec<(PathBuf, PackageEntry)>) {
        let mut children: Vec<_> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        children.sort_by_key(|entry| entry.file_name());
        for child in children {
            let path = child.path();
            let relative = path.strip_prefix(root).unwrap().to_path_buf();
            let metadata = std::fs::symlink_metadata(&path).unwrap();
            let file_type = metadata.file_type();
            if file_type.is_symlink() {
                entries.push((
                    relative,
                    PackageEntry::Symlink(std::fs::read_link(&path).unwrap()),
                ));
            } else if file_type.is_dir() {
                entries.push((relative, PackageEntry::Directory));
                walk(root, &path, entries);
            } else if file_type.is_file() {
                entries.push((relative, PackageEntry::File(std::fs::read(&path).unwrap())));
            } else {
                entries.push((relative, PackageEntry::Other));
            }
        }
    }

    let mut entries = Vec::new();
    walk(root, root, &mut entries);
    entries
}

fn run_batch(package: &Path, targets: &[u64]) -> Output {
    let target_strings: Vec<String> = targets.iter().map(u64::to_string).collect();
    let mut args = vec!["--replay-batch", package.to_str().unwrap()];
    args.extend(target_strings.iter().map(String::as_str));
    run_binary(&args)
}

/// Assert one batch's complete target order, valid matches, exit, and
/// failure-class diagnostics. The returned generation is kept distinct
/// from the package snapshot and from baseline/candidate compatibility.
fn assert_batch(
    output: &Output,
    targets: &[u64],
    valid: &[u64],
    expected_exit: i32,
    failure: Option<&str>,
) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(expected_exit),
        "unexpected batch exit (stdout:\n{stdout}\nstderr:\n{stderr})"
    );
    assert_eq!(
        stdout.matches("replay-batch: generation ").count(),
        1,
        "one generation prints per open:\n{stdout}"
    );

    let actual_banners: Vec<String> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("replay-batch: target "))
        .map(str::to_owned)
        .collect();
    let expected_banners: Vec<String> = targets.iter().map(u64::to_string).collect();
    assert_eq!(
        actual_banners, expected_banners,
        "every target banner appears in caller order, including duplicates:\n{stdout}"
    );

    let mut current = None;
    let mut actual_matches = Vec::new();
    for line in stdout.lines() {
        if let Some(target) = line.strip_prefix("replay-batch: target ") {
            current = Some(target);
        } else if line == "replay-verify: verdict match" {
            actual_matches.push(
                current
                    .expect("a match follows its target banner")
                    .to_owned(),
            );
        }
    }
    let expected_matches: Vec<String> = valid.iter().map(u64::to_string).collect();
    assert_eq!(
        actual_matches, expected_matches,
        "exactly the honest targets match, in order:\n{stdout}"
    );

    match failure {
        Some("unreadable") => {
            assert_eq!(
                stderr
                    .matches("error: reading the package failed for target 90:")
                    .count(),
                2,
                "both I/O failures name their target without pinning the OS suffix:\n{stderr}"
            );
            assert_eq!(
                stderr.matches("checkpoint-90.bin").count(),
                2,
                "each I/O failure names the checkpoint exactly once:\n{stderr}"
            );
        }
        Some("typed") => {
            assert_eq!(
                stdout
                    .matches("divergence checkpoint-malformed checkpoint-90.bin")
                    .count(),
                2,
                "both typed failures keep their exact existing diagnostic:\n{stdout}"
            );
            assert!(
                stderr.is_empty(),
                "typed refusals stay on stdout:\n{stderr}"
            );
        }
        None => assert!(
            stderr.is_empty(),
            "an honest batch has no stderr:\n{stderr}"
        ),
        Some(other) => panic!("unknown failure class {other}"),
    }

    stdout
        .lines()
        .find_map(|line| line.strip_prefix("replay-batch: generation "))
        .expect("the generation line was counted above")
        .to_owned()
}

/// Run a batch twice over one package. Generation and the complete
/// symlink-aware snapshot are independent oracles. Stdout is compared on
/// every arm; stderr is compared except for the OS-supplied I/O suffix.
fn assert_repeatable_batch(
    package: &Path,
    targets: &[u64],
    valid: &[u64],
    expected_exit: i32,
    failure: Option<&str>,
) {
    let before = package_snapshot(package);
    let first = run_batch(package, targets);
    let first_generation = assert_batch(&first, targets, valid, expected_exit, failure);
    assert_eq!(
        before,
        package_snapshot(package),
        "the first batch leaves every package entry unchanged"
    );

    let second = run_batch(package, targets);
    let second_generation = assert_batch(&second, targets, valid, expected_exit, failure);
    assert_eq!(
        first_generation, second_generation,
        "repeated opens of identical candidate bytes share generation"
    );
    assert_eq!(first.stdout, second.stdout, "repeated stdout is identical");
    if failure != Some("unreadable") {
        assert_eq!(first.stderr, second.stderr, "repeated stderr is identical");
    }
    assert_eq!(
        first.status.code(),
        second.status.code(),
        "repeated exits are identical"
    );
    assert_eq!(
        before,
        package_snapshot(package),
        "the second batch also leaves every package entry unchanged"
    );
}

#[cfg(unix)]
#[test]
fn the_batch_preserves_first_nonzero_and_continues_after_held_io_failures() {
    let cases: &[(&str, &[u64], &[u64], i32)] = &[
        (
            "batch-verdict-first",
            &[211, 120, 90, 45, 120, 90, 210],
            &[120, 45, 120, 210],
            3,
        ),
        ("batch-io-first", &[90, 211, 120, 90, 45], &[120, 45], 1),
    ];
    for &(label, targets, valid, expected_exit) in cases {
        let package = record_canonical(label);
        let checkpoint = checkpoint_path(&package, 90);
        std::fs::remove_file(&checkpoint).unwrap();
        std::os::unix::fs::symlink("missing-checkpoint-target", &checkpoint).unwrap();
        assert_repeatable_batch(&package, targets, valid, expected_exit, Some("unreadable"));
    }
}

#[test]
fn the_batch_typed_refusal_preserves_continuation_generation_and_package_bytes() {
    let package = record_canonical("batch-typed-mixed");
    let checkpoint = checkpoint_path(&package, 90);
    let bytes = std::fs::read(&checkpoint).unwrap();
    std::fs::write(&checkpoint, &bytes[..bytes.len() / 2]).unwrap();
    assert_repeatable_batch(
        &package,
        &[211, 120, 90, 45, 120, 90, 210],
        &[120, 45, 120, 210],
        3,
        Some("typed"),
    );
}

#[test]
fn the_batch_honest_out_of_order_duplicates_preserve_output_generation_and_package_bytes() {
    let package = record_canonical("batch-honest-mixed");
    assert_repeatable_batch(
        &package,
        &[120, 90, 45, 120, 90, 210],
        &[120, 90, 45, 120, 90, 210],
        0,
        None,
    );
}

/// The timeline door's spawn: the binary reads its key script from
/// stdin (the D5 ruling's B6 — the keyboard timeline on the one
/// verdict path, capture-shaped).
fn run_binary_with_stdin(args: &[&str], script: &str) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn the engine-slice binary");
    let mut script_pipe = child.stdin.take().expect("the piped stdin");
    match script_pipe.write_all(script.as_bytes()) {
        Ok(()) => {
            drop(script_pipe);
            child.wait_with_output().expect("wait for the binary")
        }
        Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe => {
            // The EPIPE of a fast-exiting child: a door that refuses
            // at the open (the over-bound alias flood asserts a typed
            // refusal) dies without reading its stdin, and on a
            // loaded runner that exit can beat this write. EPIPE
            // means the pipe's read end is CLOSED — the child already
            // exited — so the unlanded script changes nothing about
            // the run: reap the child and hand its real status and
            // captured output to the test's own asserts, which are
            // the verdict either way.
            drop(script_pipe);
            child
                .wait_with_output()
                .expect("reap the fast-exited child")
        }
        Err(err) => panic!("write the key script: {err}"),
    }
}

/// THE TIMELINE DOOR (the D5 ruling's B6): the keyboard script drives
/// the controller over the shared session (the ONE verdict path); the
/// opened line carries the generation identity, total, and markers;
/// every press answers with the machine-checkable state + the
/// fixed-width strip; refusals carry precise text; the run is
/// deterministic (two runs, byte-identical output).
#[test]
fn the_timeline_door_drives_the_keyboard_script_on_one_verdict_path() {
    let package = record_canonical("timeline-honest");
    let script = "home\nfwd\nfwd\nfwd\nfwd\nmarker\ngoto 119\ngoto 180\nesc\nend\nback\ngoto 211\ngoto 18446744073709551615\nbogus-key\n";
    let output = run_binary_with_stdin(&["--replay-timeline", package.to_str().unwrap()], script);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the timeline door exits 0 (stdout:\n{stdout}\nstderr:\n{stderr})"
    );

    // The opened line: the identity, the report-derived length, the
    // readable markers.
    let opened = stdout
        .lines()
        .find(|line| line.starts_with("replay-timeline: opened "))
        .expect("the opened line prints");
    let generation = opened
        .split("generation ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the generation identity");
    assert_eq!(generation.len(), 64, "the identity is 64 lowercase hex");
    assert!(opened.contains("total 210"), "the length from the report");
    assert!(
        opened.contains("markers 90,120,150,180,210"),
        "the readable markers: {opened}"
    );

    // The machine-checkable state sequence (post-run state per key):
    // home 1/1, the step walk 2-5, the marker hop 90, the scrub 119,
    // the 180 seek, the esc after it a no-op, End 210, the StepBack:
    // displayed 209 vs the verified PREFIX 5 vs the window 180-209 —
    // the state distinction made visible (a checkpoint jump vouches
    // its WINDOW, never the prefix; the snapshot seeks 1..=5 are the
    // only evidence the prefix stands on); the refusals carry precise
    // text and leave the position standing.
    let states: Vec<&str> = stdout
        .lines()
        .filter(|line| line.contains("replay-timeline: requested="))
        .map(|line| line.split("replay-timeline: requested=").nth(1).unwrap())
        .collect();
    assert_eq!(states.len(), 13, "one state line per key: {stdout}");
    // The state law per key: the displayed/verified/window triple
    // (extracted ahead of the divergence/verdict/refusal fields the
    // line carries).
    let triples: Vec<String> = states
        .iter()
        .map(|state| {
            let (_, rest) = state.split_once("displayed=").unwrap();
            let (displayed, rest) = rest.split_once(' ').unwrap();
            let (_, rest) = rest.split_once("verified=").unwrap();
            let (verified, rest) = rest.split_once(' ').unwrap();
            let window = rest.split(' ').next().unwrap();
            format!("displayed={displayed} verified={verified} {window}")
        })
        .collect();
    let want_triples = [
        "displayed=1 verified=1 window=1-1", // home (snapshot replay — evidence)
        "displayed=2 verified=2 window=1-2", // fwd x4 (snapshot replays)
        "displayed=3 verified=3 window=1-3",
        "displayed=4 verified=4 window=1-4",
        "displayed=5 verified=5 window=1-5",
        "displayed=90 verified=5 window=90-90", // marker hop: a point vouch
        "displayed=119 verified=5 window=90-119", // the scrub: a window, not a prefix
        "displayed=180 verified=5 window=180-180", // the 180 seek (synchronous)
        "displayed=180 verified=5 window=180-180", // esc after a Match: no-op
        "displayed=210 verified=5 window=210-210", // End: the final point vouch
        "displayed=209 verified=5 window=180-209", // StepBack: position vs evidence
        "displayed=209 verified=5 window=180-209", // the 211 refusal: position stands
        "displayed=209 verified=5 window=180-209", // the u64::MAX refusal: position stands
    ];
    assert_eq!(
        triples, want_triples,
        "the state law holds per key: {stdout}"
    );
    // The refusals carry precise text.
    assert!(states[11].contains("refusal=goto 211 is outside the report's ticks 1..=210"));
    assert!(states[12].contains("refusal=goto 18446744073709551615 is outside"));

    // The fixed-size strips: every strip line is exactly the width.
    let strips: Vec<&str> = stdout
        .lines()
        .filter(|line| line.starts_with("replay-timeline: strip |"))
        .map(|line| {
            let body = line.trim_start_matches("replay-timeline: strip ");
            // Strip EXACTLY one leading and one trailing pipe (the
            // frame) — trim_matches would eat the marker `|` at the
            // last cell too (tick 210 lands there).
            body.strip_prefix('|').unwrap().strip_suffix('|').unwrap()
        })
        .collect();
    assert_eq!(strips.len(), 13, "one strip per key: {stdout}");
    for strip in &strips {
        assert_eq!(strip.chars().count(), 71, "the strip is fixed-width");
    }

    // The unknown key refuses precisely (the door's line; the script
    // continues).
    assert!(
        stdout.contains("replay-timeline: refusal: unknown key \"bogus-key\""),
        "the unknown key refuses precisely: {stdout}"
    );

    // Determinism: the same script, byte-identical output.
    let again = run_binary_with_stdin(&["--replay-timeline", package.to_str().unwrap()], script);
    assert_eq!(
        stdout,
        String::from_utf8_lossy(&again.stdout),
        "the timeline run is deterministic"
    );
}

/// Doctor tick 91's dynamics row (valid shape, wrong value): the
/// shared tamper for the tick-91 witnesses — the row keeps its true
/// trace digest while its dynamics field claims an impossible state.
fn doctor_tick_91_dynamics(package: &Path) {
    let report_path = package.join("report.txt");
    let text = read_report(package);
    let needle = "tick: 91 ";
    let mut doctored = String::with_capacity(text.len());
    let mut found = false;
    for line in text.lines() {
        if !found && line.starts_with(needle) {
            found = true;
            let trace = line
                .split(" trace=")
                .nth(1)
                .and_then(|rest| rest.split(" dynamics=").next())
                .expect("the tick row carries its fields");
            doctored.push_str(&format!(
                "tick: 91 trace={trace} dynamics=0000000000000000\n"
            ));
        } else {
            doctored.push_str(line);
            doctored.push('\n');
        }
    }
    assert!(found, "the tick 91 row was found");
    std::fs::write(&report_path, doctored.as_bytes()).unwrap();
}

/// THE TIMELINE DOOR's divergence laws: the first divergence pins at
/// the known failure, the next position never crosses it, and a
/// matching window after it leaves the capped position standing (the
/// doctoring precedes the run — the session holds the admitted
/// generation, zero disk contact after open).
#[test]
fn the_timeline_door_pins_the_first_divergence_and_the_stop_law() {
    let package = record_canonical("timeline-divergent");
    // Doctor tick 91's dynamics row (valid shape, wrong value).
    doctor_tick_91_dynamics(&package);

    let script = "goto 90\ngoto 91\ngoto 120\n";
    let output = run_binary_with_stdin(&["--replay-timeline", package.to_str().unwrap()], script);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "the door exits 0: {stdout}");

    let states: Vec<String> = stdout
        .lines()
        .filter(|line| line.contains("replay-timeline: requested="))
        .map(|line| line.to_owned())
        .collect();
    assert_eq!(states.len(), 3);
    // The failure at 91: divergence pinned, position capped, verdict 6,
    // no window standing (a divergence vouches nothing).
    assert!(
        states[1].contains("displayed=90")
            && states[1].contains("verified=0")
            && states[1].contains("window=-")
            && states[1].contains("divergence=91")
            && states[1].contains("verdict=6"),
        "the failure at 91 pins + caps: {}",
        states[1]
    );
    // The divergence's domains carry for display (the verdict lines).
    assert!(
        stdout.contains("replay-verify: first-divergent-tick 91"),
        "the divergence verdict rides: {stdout}"
    );
    assert!(
        stdout.contains("replay-verify: divergence-domains crate-dynamics"),
        "the domain is named: {stdout}"
    );
    // The X marker renders.
    assert!(
        stdout
            .lines()
            .filter(|line| line.starts_with("replay-timeline: strip |"))
            .any(|line| line.contains('X')),
        "the strip pins the divergence marker: {stdout}"
    );
    // The honest 120 window matches — but the position stays capped
    // at 90 (the known failure stands), the prefix stands at 0, and
    // the Match's vouch is its point window (Lane-R: a matching
    // checkpoint window is not a verified prefix).
    assert!(
        states[2].contains("displayed=90")
            && states[2].contains("verified=0")
            && states[2].contains("window=120-120")
            && states[2].contains("verdict=0"),
        "the matching window cannot advance past the known failure: {}",
        states[2]
    );
}

/// THE 120-VS-91 WITNESS AT THE DOOR (Lane-R's named review case,
/// 120-FIRST — the owner probe's exact script order): the first query
/// jumps to 120, whose checkpoint window matches while tick 91 (in
/// the skipped gap) is wrong; the state must report the WINDOW, never
/// a 120-tick verified prefix. Pre-fix this printed
/// `displayed=120 verified=120 divergence=-`; the machine-readable
/// `verified` field now reads 0 and the vouch rides the printed
/// `window=120-120`. The follow-up 91 query pins the failure and caps
/// the position; the closing 120 query keeps the window's evidence
/// while position and prefix stand behind the failure.
#[test]
fn the_first_jump_to_120_reports_a_window_not_a_prefix_at_the_door() {
    let package = record_canonical("timeline-120-first");
    doctor_tick_91_dynamics(&package);

    let output = run_binary_with_stdin(
        &["--replay-timeline", package.to_str().unwrap()],
        "goto 120\ngoto 91\ngoto 120\n",
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "the door exits 0: {stdout}");
    let states: Vec<String> = stdout
        .lines()
        .filter(|line| line.contains("replay-timeline: requested="))
        .map(|line| line.to_owned())
        .collect();
    assert_eq!(states.len(), 3, "one state line per query: {stdout}");
    // The FIRST jump: the window matches; the prefix claim is 0 (the
    // misleading pre-fix `verified=120` is gone) and the vouch is the
    // boundary point.
    assert!(
        states[0].contains("displayed=120")
            && states[0].contains("verified=0")
            && states[0].contains("window=120-120")
            && states[0].contains("divergence=-")
            && states[0].contains("verdict=0"),
        "the first jump reports a window, not a prefix: {}",
        states[0]
    );
    // 91 reveals the failure: pinned, position capped behind it.
    assert!(
        states[1].contains("displayed=90")
            && states[1].contains("divergence=91")
            && states[1].contains("verdict=6"),
        "the failure at 91 pins and caps: {}",
        states[1]
    );
    // The closing 120: the window's evidence stands (verdict 0) while
    // position and prefix stay capped.
    assert!(
        states[2].contains("displayed=90")
            && states[2].contains("verified=0")
            && states[2].contains("window=120-120")
            && states[2].contains("verdict=0"),
        "the matching window never crosses the failure: {}",
        states[2]
    );
}

/// THE TICK-91 FIRST-FAILURE CAP IS ORDER-INDEPENDENT AT THE DOOR
/// (BOTH traversal orders): the REVERSE script — 91 FIRST, then the
/// honest 120 window, then 91 again — reveals on the first query and
/// CLAMPS (a diverged seek never advances the position: a fresh
/// session stands at 0, and the honest 120 window then lands the
/// display exactly at the cap, 90); the FORWARD script (the named
/// 120-first witness, `goto 120 / goto 91 / goto 120`) reveals later
/// from a display standing at 120, which clamps to the same 90. The
/// legitimate difference between the orders is only WHERE the display
/// stood before the clamp; once the positions stand equal, the
/// machine-readable state lines are BYTE-IDENTICAL across the two
/// packages — the reveal at the standing 90 and the capped-120
/// answer. The cap is the package's fact: the divergence pinned at
/// 91, the position at 90, the prefix at 0, the 120 window vouching
/// exactly its point — never the traversal the door was walked in.
#[test]
fn the_tick_91_first_failure_cap_is_order_independent_at_the_timeline_door() {
    // REVERSE order: the reveal comes first.
    let reversed = record_canonical("timeline-91-first");
    doctor_tick_91_dynamics(&reversed);
    let output = run_binary_with_stdin(
        &["--replay-timeline", reversed.to_str().unwrap()],
        "goto 91\ngoto 120\ngoto 91\n",
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "the door exits 0: {stdout}");
    let states: Vec<String> = stdout
        .lines()
        .filter(|line| line.contains("replay-timeline: requested="))
        .map(|line| line.to_owned())
        .collect();
    assert_eq!(states.len(), 3, "one state line per query: {stdout}");
    // The FIRST query reveals: the divergence pins at 91, the
    // position CLAMPS (a fresh session stands at 0 — a diverged seek
    // vouches nothing and never advances the position to the anchor),
    // no window stands, verdict 6. (`requested` names the IN-FLIGHT
    // request; the synchronous door prints after completion, when the
    // field has already returned to `-` — the completion law.)
    assert_eq!(
        states[0],
        "replay-timeline: requested=- displayed=0 verified=0 window=- divergence=91 verdict=6 refusal=-",
        "91-first reveals and caps on the first query"
    );
    // The later 120: the window's own evidence stands (verdict 0) and
    // the MATCH ARM advances the position only TO the cap — from 0
    // the honest 120 window lands the display exactly at 90, the
    // boundary beneath the known failure.
    assert_eq!(
        states[1],
        "replay-timeline: requested=- displayed=90 verified=0 window=120-120 divergence=91 verdict=0 refusal=-",
        "the matching window cannot cross the known failure"
    );
    // The repeat of 91: the position stands at 90 (clamped, it is
    // already there), the window clears (a divergence vouches
    // nothing), the same pinned verdict answers.
    assert_eq!(
        states[2],
        "replay-timeline: requested=- displayed=90 verified=0 window=- divergence=91 verdict=6 refusal=-",
        "the reveal re-answers at the standing position"
    );
    // The strip carries the X marker in the reverse order too.
    assert!(
        stdout
            .lines()
            .filter(|line| line.starts_with("replay-timeline: strip |"))
            .any(|line| line.contains('X')),
        "the strip pins the divergence marker: {stdout}"
    );
    // FORWARD order (the named 120-first traversal): the same
    // doctoring, the opposite first query.
    let forward = record_canonical("timeline-order-compare");
    doctor_tick_91_dynamics(&forward);
    let output = run_binary_with_stdin(
        &["--replay-timeline", forward.to_str().unwrap()],
        "goto 120\ngoto 91\ngoto 120\n",
    );
    let forward_out = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "the door exits 0: {forward_out}");
    let forward_states: Vec<String> = forward_out
        .lines()
        .filter(|line| line.contains("replay-timeline: requested="))
        .map(|line| line.to_owned())
        .collect();
    assert_eq!(forward_states.len(), 3);
    // Before the reveal the orders differ by design: the forward door
    // displayed 120 with no known failure.
    assert!(
        forward_states[0].contains("displayed=120")
            && forward_states[0].contains("divergence=-")
            && forward_states[0].contains("window=120-120"),
        "the pre-reveal states legitimately differ: {}",
        forward_states[0]
    );
    // After the reveal, at a STANDING position the two traversals
    // answer the SAME bytes: the forward reveal at 120→91 (clamping
    // the display to 90) is the reverse order's repeat of 91 at the
    // standing 90, byte for byte; and the capped 120 answer is the
    // same line in both orders. The cap is the package's fact — the
    // only legitimate difference is where the display stood BEFORE
    // the clamp (0 vs 120), never what the cap is.
    assert_eq!(
        forward_states[1], states[2],
        "the reveal at the standing position is order-independent (forward {:?} vs reverse {:?})",
        forward_states[1], states[2]
    );
    assert_eq!(
        forward_states[2], states[1],
        "the capped 120 answer is order-independent (forward {:?} vs reverse {:?})",
        forward_states[2], states[1]
    );
}

/// THE STALE-BEYOND-RANGE CHECKPOINT AT THE DOOR (the owner probe's
/// control, mounted on the timeline): a stale owned checkpoint named
/// 240 on a package ending at 210 is UNREACHABLE — the session opens
/// (exit 0), never advertises 240 as a marker, and its generation
/// identity does NOT move when only the stale file's contents change.
/// Pre-fix the identity flipped between the two opens (the probe's
/// `Change in unreachable file contents changes held generation:
/// True`); the door now answers the probe's honest answer, False.
#[test]
fn the_stale_beyond_range_checkpoint_never_moves_the_generation_at_the_door() {
    let package = record_canonical("timeline-stale-240");
    let stale = package.join("checkpoints").join("checkpoint-240.bin");
    std::fs::write(
        &stale,
        std::fs::read(checkpoint_path(&package, 210)).unwrap(),
    )
    .unwrap();
    let generation_of = |package: &Path| -> String {
        let output =
            run_binary_with_stdin(&["--replay-timeline", package.to_str().unwrap()], "end\n");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "the door opens: {stdout}");
        let opened = stdout
            .lines()
            .find(|line| line.starts_with("replay-timeline: opened "))
            .expect("the opened line prints");
        assert!(
            opened.contains("markers 90,120,150,180,210"),
            "the stale 240 is never advertised as a marker: {opened}"
        );
        opened
            .split("generation ")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .expect("the generation identity")
            .to_owned()
    };
    let first = generation_of(&package);
    // Only the stale file's contents change (the probe's control).
    std::fs::write(
        &stale,
        std::fs::read(checkpoint_path(&package, 180)).unwrap(),
    )
    .unwrap();
    let second = generation_of(&package);
    assert_eq!(
        first, second,
        "unreachable contents cannot churn the held generation"
    );
    // The in-range checkpoints still refuse NOTHING and still verify:
    // the honest end-of-report seek answers.
    let output = run_binary(&["--replay-seek", package.to_str().unwrap(), "210"]);
    assert!(
        output.status.success(),
        "the reachable seek stands beside the stale name"
    );
    std::fs::remove_file(&stale).unwrap();
}

/// THE ALIAS-CLAIM FLOOD AT THE DOOR (Lane-R's bounded work): 60
/// zero-padded alias spellings (each a distinct tick) push the
/// loose-claim population to 65 — past the bound the doors refuse
/// `AliasFlood` typed (exit 3, the count named); at 59 (64 claims)
/// the package stays walkable (the accepted side of the line is
/// unchanged). The refusal is the SAME verdict surface the owned flood
/// rides (no new exit code); the package bytes are untouched.
#[test]
fn the_alias_claim_flood_refuses_typed_at_the_door() {
    // AT the bound: 5 owned + 59 distinct aliases = 64 claims.
    let package = record_canonical("alias-flood-at-door");
    let dir = checkpoints_dir(&package);
    // The package's five retained boundaries are claims too (the
    // loose grammar parses the writer's spellings), so 59 aliases
    // stand AT [`CHECKPOINT_OWNED_BOUND`] and 60 cross it.
    const AT_BOUND_ALIASES: u64 = 59;
    for tick in 300_000u64..300_000 + AT_BOUND_ALIASES {
        std::fs::write(dir.join(format!("checkpoint-0{tick}.bin")), b"alias").unwrap();
    }
    let output = run_binary_with_stdin(&["--replay-timeline", package.to_str().unwrap()], "end\n");
    assert!(
        output.status.success(),
        "at the bound the directory is walkable: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    for tick in 300_000u64..300_000 + AT_BOUND_ALIASES {
        std::fs::remove_file(dir.join(format!("checkpoint-0{tick}.bin"))).unwrap();
    }
    // OVER the bound: 5 owned + 60 aliases = 65 claims — typed
    // refusal, exit 3, the count and max named on the schema line.
    for tick in 300_000u64..300_001 + AT_BOUND_ALIASES {
        std::fs::write(dir.join(format!("checkpoint-0{tick}.bin")), b"alias").unwrap();
    }
    let output = run_binary_with_stdin(&["--replay-timeline", package.to_str().unwrap()], "end\n");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(3),
        "the alias flood refuses with the schema exit code: {stdout}"
    );
    assert!(
        stdout.contains("verdict schema")
            && stdout.contains("divergence checkpoint-alias-flood 65 max 64"),
        "the refusal names the class and the count: {stdout}"
    );
}
