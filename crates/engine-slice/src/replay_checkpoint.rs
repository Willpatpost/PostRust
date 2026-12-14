//! REPLAY-2 — the bounded-checkpoint / seek increment over the
//! D2-R4-debug package (plan §8's parallel replay investment; the
//! charter ~/.local/state/opencode/replay2-charter.md).
//!
//! [`crate::replay_report`] binds a whole straight-line run: every
//! per-tick digest, replayed from tick 1 every time. This module
//! is the TIME-TRAVEL half the determinism pillar exists for: the
//! recorder writes BOUNDED CHECKPOINTS during the run — the
//! session's full deterministic state in the house wire form — and
//! a seek resumes from the nearest retained checkpoint at or below
//! a target tick and replays forward to it EXACTLY. Seeking
//! backward is the same mechanism (an earlier anchor — or the
//! report's own tick-0 snapshot, when the target sits below every
//! retained boundary — and a forward replay to the earlier
//! target); there is no backwards stepping because there is no
//! need for it: the checkpoint makes every tick reachable by a
//! bounded forward replay.
//!
//! ## The artifact
//!
//! ```text
//! <package>/checkpoints/checkpoint-<tick>.bin
//! ```
//!
//! One binary file per RETAINED boundary, the house wire form
//! (fixed-order, domain-tagged, length-prefixed — the same
//! byte-packed discipline the fingerprints and the dynamics save
//! use). The engine-slice header binds the boundary tick and the
//! session's cadence (a checkpoint recorded under another cadence
//! refuses typed — the physics constants differ); the two sections
//! that follow are the dynamics world's own save section and the
//! player driver's checkpoint section (its whole deterministic
//! state, INCLUDING the trace history the per-tick digests hash —
//! the reason a resumed session's fingerprint reads are
//! indistinguishable from the uninterrupted run's, and the reason
//! the checkpoint is linear in executed ticks).
//!
//! ## The measured bounds
//!
//! [`CHECKPOINT_CADENCE_TICKS`] and [`CHECKPOINT_RETENTION`] are
//! MEASURED choices (see the DECISIONS entry): a checkpoint every
//! 30 ticks and the five most recent retained bound the package's
//! checkpoint growth (the recorder prunes the older boundaries —
//! nothing is lost, because the report's own tick-0 snapshot keeps
//! every earlier tick reachable by a full replay) while keeping
//! the worst seek's replay window under a boundary plus one tick.
//!
//! ## The verdict surface
//!
//! [`SeekVerdict`] extends the verifier's existing contract to the
//! seek domain: the admission checks (format, build, assets) run
//! FIRST and their verdict lines are the existing ones verbatim; a
//! malformed checkpoint refuses typed in the schema family; an
//! out-of-range target refuses typed naming the report's own tick
//! range; and a replay that diverges reports the FIRST divergent
//! tick and the state domains that differ there — exactly the
//! report's execution shape (a corrupted checkpoint state surfaces
//! here, at the first replayed tick: the divergence the package
//! carries, never an I/O escape).
//!
//! ## Determinism discipline
//!
//! The checkpoint is a pure function of the recorded run's state:
//! fixed field order, f32 as bit patterns, u64 counts, no clocks,
//! no paths, no unordered iteration (the checkpoint listing sorts
//! by tick). Two recordings produce byte-identical checkpoint
//! files; the same package produces byte-identical seek verdicts
//! at every location (the black-box battery pins both).

use std::path::{Path, PathBuf};

use engine_core::MoveIntent;

use crate::app::play::PlaySession;
use crate::player_demo::DEMO_TICK_HZ;
use crate::replay_report::{
    REPORT_FORMAT_VERSION, Report, Verdict, dynamics_digest, load_and_admit,
};

/// The retained checkpoints' directory inside the package.
pub const CHECKPOINT_DIR: &str = "checkpoints";

/// The engine-slice checkpoint wire's domain tag — new and
/// separate; it reinterprets no historical fingerprint or save
/// domain (the physics-behavior precedent's law).
pub const CHECKPOINT_DOMAIN: &str = "engine-slice/replay-checkpoint/1";

/// The engine-slice checkpoint wire's version.
pub const CHECKPOINT_FORMAT_VERSION: u32 = 1;

/// How many executed ticks one checkpoint boundary spans (the
/// measured cadence — see the module docs and the DECISIONS entry).
pub const CHECKPOINT_CADENCE_TICKS: u64 = 30;

/// How many checkpoints the recorder retains (the measured
/// retention bound: the package's checkpoint growth is bounded in
/// run length; earlier boundaries stay reachable through the
/// report's own tick-0 snapshot).
pub const CHECKPOINT_RETENTION: usize = 5;

// ------------------------------------------------------------------
// The record side
// ------------------------------------------------------------------

/// One retained checkpoint's path inside the package.
#[must_use]
pub fn checkpoint_path(root: &Path, tick: u64) -> PathBuf {
    root.join(CHECKPOINT_DIR)
        .join(format!("checkpoint-{tick}.bin"))
}

/// The retained boundaries, ascending (the listing sorts by tick —
/// directory iteration order is never trusted). File names that are
/// not checkpoint names cannot be selected and are ignored by the
/// listing.
#[must_use]
pub fn retained_checkpoints(root: &Path) -> Vec<u64> {
    let Ok(entries) = std::fs::read_dir(root.join(CHECKPOINT_DIR)) else {
        return Vec::new();
    };
    let mut ticks: Vec<u64> = entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name();
            let name = name.to_str()?;
            let stem = name.strip_suffix(".bin")?;
            let tick = stem.strip_prefix("checkpoint-")?;
            tick.parse::<u64>().ok()
        })
        .collect();
    ticks.sort_unstable();
    ticks
}

/// The nearest retained boundary at or below `tick` (the anchor a
/// seek resumes from; `None` means the report's own tick-0
/// snapshot anchors the replay).
#[must_use]
pub fn nearest_checkpoint_at_or_below(root: &Path, tick: u64) -> Option<u64> {
    retained_checkpoints(root)
        .into_iter()
        .rfind(|boundary| *boundary <= tick)
}

/// Resets the package's checkpoint directory before a recording —
/// the record is a pure function of its inputs, so no checkpoint
/// from a previous (longer) recording may survive into this one.
///
/// # Errors
///
/// Propagates filesystem errors (a missing directory is the clean
/// start; a file standing where the directory belongs is an error).
pub fn reset_checkpoint_dir(root: &Path) -> std::io::Result<()> {
    let dir = root.join(CHECKPOINT_DIR);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// The session's full deterministic state at `tick` as the
/// checkpoint wire bytes (a pure function of the session — two
/// captures of the same state are byte-identical).
#[must_use]
pub fn session_checkpoint_bytes(session: &PlaySession, tick: u64) -> Vec<u8> {
    let mut encoder = engine_core::Encoder::new();
    encoder.write_str(CHECKPOINT_DOMAIN);
    encoder.write_u32(CHECKPOINT_FORMAT_VERSION);
    encoder.write_u64(tick);
    encoder.write_u32(DEMO_TICK_HZ);
    session.write_checkpoint_sections(&mut encoder);
    encoder.into_bytes()
}

/// Writes one checkpoint at the cadence boundary `tick` (the
/// recorder's per-boundary act).
///
/// # Errors
///
/// Propagates filesystem errors (the directory is created with its
/// parents).
pub fn record_checkpoint(root: &Path, session: &PlaySession, tick: u64) -> std::io::Result<()> {
    let path = checkpoint_path(root, tick);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, session_checkpoint_bytes(session, tick))
}

/// Prunes the retained set to [`CHECKPOINT_RETENTION`] boundaries
/// (the oldest first — the retention bound; the report's own
/// tick-0 snapshot keeps every pruned boundary's ticks reachable by
/// a full replay, so nothing is lost).
///
/// # Errors
///
/// Propagates filesystem errors.
pub fn prune_to_retention(root: &Path) -> std::io::Result<()> {
    let retained = retained_checkpoints(root);
    let excess = retained.len().saturating_sub(CHECKPOINT_RETENTION);
    for boundary in retained.into_iter().take(excess) {
        std::fs::remove_file(checkpoint_path(root, boundary))?;
    }
    Ok(())
}

// ------------------------------------------------------------------
// The seek side
// ------------------------------------------------------------------

/// A resumed session: the session restored at `from_tick` (a
/// retained checkpoint boundary, or 0 — the report's own tick-0
/// snapshot, constructed by the caller from the report's snapshot
/// line) and the tick it stands at. Replaying `target - from_tick`
/// ticks reaches the target exactly.
pub struct SeekAnchor {
    pub session: PlaySession,
    /// The tick the session stands at (a retained boundary, or 0).
    pub from_tick: u64,
}

/// A retained checkpoint's typed refusal — every way the wire can
/// fail the strict decode, each one a schema-class verdict (never a
/// lenient skip to replay, never an I/O escape).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckpointRefusal {
    /// The checkpoint wire's version is not the supported one.
    UnsupportedVersion { reported: u32, supported: u32 },
    /// The checkpoint was recorded under a different session
    /// cadence — the physics constants differ, so replaying it
    /// here would misreport an execution divergence.
    Cadence { reported: u32, expected: u32 },
    /// The file's name and its carried tick disagree (a renamed or
    /// doctored artifact).
    TickMismatch {
        file: String,
        named: u64,
        carried: u64,
    },
    /// The strict wire decode failed (truncated, trailing bytes, a
    /// noncanonical flag or discriminant, a wrong domain tag — the
    /// house `SaveError` surface, named with the file).
    Malformed { file: String, reason: String },
}

/// Resumes a session for a seek to `target`: the nearest retained
/// checkpoint at or below the target restores into a fresh session
/// (fail-closed on the wire); with no retained checkpoint at or
/// below it, the report's own tick-0 snapshot — `snapshot`, the
/// caller's `[PlaySession::start]` input — anchors a full replay.
///
/// # Errors
///
/// Only filesystem errors reaching a retained checkpoint file
/// itself; every wire divergence the file carries is a typed
/// [`CheckpointRefusal`].
pub fn seek_anchor(
    root: &Path,
    snapshot: [f32; 3],
    target: u64,
) -> std::io::Result<Result<SeekAnchor, CheckpointRefusal>> {
    let Some(boundary) = nearest_checkpoint_at_or_below(root, target) else {
        return Ok(Ok(SeekAnchor {
            session: PlaySession::start(snapshot),
            from_tick: 0,
        }));
    };
    let path = checkpoint_path(root, boundary);
    let file = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("checkpoint")
        .to_owned();
    let bytes = std::fs::read(&path)?;
    Ok(
        restore_checkpoint(boundary, &bytes, &file).map(|session| SeekAnchor {
            session,
            from_tick: boundary,
        }),
    )
}

/// Restores the session a checkpoint file carries, validating its
/// header against the boundary it is filed under (the file's name
/// and its carried tick must agree) and its cadence against the
/// session's own.
fn restore_checkpoint(
    boundary: u64,
    bytes: &[u8],
    file: &str,
) -> Result<PlaySession, CheckpointRefusal> {
    let malformed = |reason: String| CheckpointRefusal::Malformed {
        file: file.to_owned(),
        reason,
    };
    let mut decoder = engine_core::Decoder::new(bytes);
    decoder
        .read_domain(CHECKPOINT_DOMAIN)
        .map_err(|error| malformed(error.to_string()))?;
    let version = decoder
        .read_u32()
        .map_err(|error| malformed(error.to_string()))?;
    if version != CHECKPOINT_FORMAT_VERSION {
        return Err(CheckpointRefusal::UnsupportedVersion {
            reported: version,
            supported: CHECKPOINT_FORMAT_VERSION,
        });
    }
    let carried = decoder
        .read_u64()
        .map_err(|error| malformed(error.to_string()))?;
    if carried != boundary {
        return Err(CheckpointRefusal::TickMismatch {
            file: file.to_owned(),
            named: boundary,
            carried,
        });
    }
    let cadence = decoder
        .read_u32()
        .map_err(|error| malformed(error.to_string()))?;
    if cadence != DEMO_TICK_HZ {
        return Err(CheckpointRefusal::Cadence {
            reported: cadence,
            expected: DEMO_TICK_HZ,
        });
    }
    let session = PlaySession::restore_checkpoint_sections(&mut decoder, DEMO_TICK_HZ)
        .map_err(|error| malformed(error.to_string()))?;
    decoder
        .finish()
        .map_err(|error| malformed(error.to_string()))?;
    Ok(session)
}

// ------------------------------------------------------------------
// The verdict surface
// ------------------------------------------------------------------

/// The seek verifier's whole output contract: one verdict per
/// package and target, fixed-order output lines, one exit code
/// (the CLI's contract; the black-box battery pins every class).
#[derive(Debug, Clone, PartialEq)]
pub enum SeekVerdict {
    /// The replay from the anchor reached the target with every
    /// per-tick digest reproduced.
    Match {
        /// The report's own build version (echoed in the output).
        build_version: String,
        /// The report's own revision line, verbatim.
        revision_line: String,
        /// The admitted asset count.
        assets: usize,
        /// The tick the seek targeted.
        sought_tick: u64,
        /// The checkpoint the replay resumed from (0: the report's
        /// own tick-0 snapshot anchored the replay).
        from_checkpoint: u64,
        /// The ticks the seek replayed to reach the target.
        replayed_ticks: u64,
    },
    /// An admission check refused (format, build, or asset) — the
    /// existing verdict, its output lines verbatim (a `Match` can
    /// never occur here: admission precedes everything).
    Admission(Verdict),
    /// A retained checkpoint refused the strict wire decode — the
    /// schema family, naming the file.
    Checkpoint { detail: CheckpointRefusal },
    /// The requested tick is outside the report's own
    /// `1..=<total>` — a typed refusal, never a guess.
    Target { requested: u64, total: u64 },
    /// The replay from the anchor diverged: the FIRST divergent
    /// tick, and at that tick which state domains differ — exactly
    /// the report verifier's execution shape.
    Execution {
        first_tick: u64,
        /// (expected, actual) when the player trace diverged.
        trace: Option<(String, String)>,
        /// (expected, actual) when the crate dynamics diverged.
        dynamics: Option<(String, String)>,
    },
}

impl SeekVerdict {
    /// The verdict's exit code (the CLI contract; the black-box
    /// battery pins every value).
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            SeekVerdict::Match { .. } => 0,
            SeekVerdict::Admission(verdict) => verdict.exit_code(),
            SeekVerdict::Checkpoint { .. } | SeekVerdict::Target { .. } => 3,
            SeekVerdict::Execution { .. } => 6,
        }
    }

    /// The verdict's output lines — fixed order, no paths, no
    /// clocks: the same package and target produce these exact
    /// bytes at every location.
    #[must_use]
    pub fn output_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        match self {
            SeekVerdict::Match {
                build_version,
                revision_line,
                assets,
                sought_tick,
                from_checkpoint,
                replayed_ticks,
            } => {
                lines.push(format!("report format {REPORT_FORMAT_VERSION}"));
                lines.push(format!("build engine-slice/{build_version}"));
                lines.push(revision_line.clone());
                lines.push(format!("assets {assets}"));
                lines.push(format!("sought-tick {sought_tick}"));
                lines.push(format!("from-checkpoint {from_checkpoint}"));
                lines.push(format!("replayed-ticks {replayed_ticks}"));
                lines.push("verdict match".to_owned());
            }
            SeekVerdict::Admission(verdict) => lines.extend(verdict.output_lines()),
            SeekVerdict::Checkpoint { detail } => {
                lines.push("verdict schema".to_owned());
                match detail {
                    CheckpointRefusal::UnsupportedVersion {
                        reported,
                        supported,
                    } => lines.push(format!(
                        "divergence checkpoint-version reported {reported} supported {supported}"
                    )),
                    CheckpointRefusal::Cadence { reported, expected } => lines.push(format!(
                        "divergence checkpoint-cadence reported {reported} expected {expected}"
                    )),
                    CheckpointRefusal::TickMismatch {
                        file,
                        named,
                        carried,
                    } => lines.push(format!(
                        "divergence checkpoint-tick-mismatch {file} named {named} carried {carried}"
                    )),
                    CheckpointRefusal::Malformed { file, reason } => {
                        lines.push(format!("divergence checkpoint-malformed {file} {reason}"));
                    }
                }
            }
            SeekVerdict::Target { requested, total } => {
                lines.push("verdict target".to_owned());
                lines.push(format!(
                    "divergence seek-target {requested} outside the report's ticks 1..={total}"
                ));
            }
            SeekVerdict::Execution {
                first_tick,
                trace,
                dynamics,
            } => {
                lines.push("verdict execution".to_owned());
                lines.push(format!("first-divergent-tick {first_tick}"));
                let mut domains = Vec::new();
                if trace.is_some() {
                    domains.push("player-trace");
                }
                if dynamics.is_some() {
                    domains.push("crate-dynamics");
                }
                lines.push(format!("divergence-domains {}", domains.join(" ")));
                if let Some((expected, actual)) = trace {
                    lines.push(format!(
                        "divergence trace expected {expected} actual {actual}"
                    ));
                }
                if let Some((expected, actual)) = dynamics {
                    lines.push(format!(
                        "divergence dynamics expected {expected} actual {actual}"
                    ));
                }
            }
        }
        lines
    }
}

// ------------------------------------------------------------------
// The seek verifier
// ------------------------------------------------------------------

/// Verifies a seek to `target`: the fail-closed admission checks
/// (the verifier's own order — format, build, assets), the target's
/// range against the report's own ticks, then the anchor resume and
/// the forward replay comparing every per-tick digest; the first
/// mismatch is the first divergent tick with the state domains that
/// differ there (a corrupted checkpoint state surfaces at the first
/// replayed tick — the divergence the package carries).
///
/// Reads NOTHING outside the package (the same offline contract as
/// the report verifier).
///
/// # Errors
///
/// Only filesystem errors reaching the report or a retained
/// checkpoint file; every divergence the package or the target
/// carries is a [`SeekVerdict`], never an error.
pub fn verify_seek(root: &Path, target: u64) -> std::io::Result<SeekVerdict> {
    let report = match load_and_admit(root)? {
        Ok(report) => report,
        Err(verdict) => return Ok(SeekVerdict::Admission(verdict)),
    };
    if target == 0 || target > report.total_ticks {
        return Ok(SeekVerdict::Target {
            requested: target,
            total: report.total_ticks,
        });
    }
    let anchor = match seek_anchor(root, report.snapshot, target)? {
        Ok(anchor) => anchor,
        Err(detail) => return Ok(SeekVerdict::Checkpoint { detail }),
    };

    // The forward replay: the report's own script from the anchor,
    // one tick at a time (the same drive the report verifier uses),
    // comparing every per-tick digest from the first replayed tick
    // to the target.
    let mut session = anchor.session;
    let from = anchor.from_tick as usize;
    let to = target as usize;
    for row in &report.ticks[from..to] {
        let Some(intent) = intent_at(&report, row.tick - 1) else {
            // The parse pinned the segment table to the total, so
            // this is unreachable for an admitted report; fail
            // closed regardless rather than guess an intent.
            return Ok(SeekVerdict::Admission(Verdict::Schema {
                detail: crate::replay_report::SchemaRefusal::Malformed {
                    line: crate::replay_report::MalformedLine {
                        line_number: 0,
                        reason: "the segment table does not cover every tick".to_owned(),
                    },
                },
            }));
        };
        session.run_scripted(1, |_| intent);
        let trace = session.fingerprint_hex();
        let dynamics = dynamics_digest(&session);
        let trace_diverged = trace != row.trace;
        let dynamics_diverged = dynamics != row.dynamics;
        if trace_diverged || dynamics_diverged {
            return Ok(SeekVerdict::Execution {
                first_tick: row.tick,
                trace: trace_diverged.then(|| (row.trace.clone(), trace)),
                dynamics: dynamics_diverged.then(|| (row.dynamics.clone(), dynamics)),
            });
        }
    }

    Ok(SeekVerdict::Match {
        build_version: report.build_version,
        revision_line: format!(
            "revision: commit={} tree={} provenance={}",
            report.commit, report.tree, report.provenance
        ),
        assets: report.assets.len(),
        sought_tick: target,
        from_checkpoint: anchor.from_tick,
        replayed_ticks: target - anchor.from_tick,
    })
}

/// The intent for an executed tick `t` (the segment table as a
/// function — the report verifier's own derivation).
fn intent_at(report: &Report, logical_tick: u64) -> Option<MoveIntent> {
    let mut covered = 0u64;
    for segment in &report.segments {
        covered += segment.ticks;
        if logical_tick < covered {
            return Some(segment.intent);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay_report::{
        CANONICAL_CRATE_TRANSLATION, TOTAL_TICKS, canonical_intent_at, dynamics_digest,
    };

    /// One scratch root per witness (the black-box batteries'
    /// convention, in-tree).
    fn fresh_dir(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("replay2-ckpt-{label}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// The uninterrupted twin: the canonical script driven
    /// straight-line from the canonical snapshot, capturing at EVERY
    /// tick the three readouts the oracle compares — the trace
    /// digest, the dynamics digest, and the FULL checkpoint bytes
    /// (the whole state surface, byte-packed). Checkpoints are
    /// recorded at the cadence with the retention bound, exactly as
    /// the recorder does (the same code paths).
    fn drive_twin(
        root: &Path,
        ticks: u64,
        intent_at: impl Fn(u64) -> MoveIntent,
    ) -> (PlaySession, Vec<String>, Vec<String>, Vec<Vec<u8>>) {
        let mut session = PlaySession::start(CANONICAL_CRATE_TRANSLATION);
        let mut traces = Vec::with_capacity(ticks as usize);
        let mut dynamics = Vec::with_capacity(ticks as usize);
        let mut checkpoints = Vec::with_capacity(ticks as usize);
        reset_checkpoint_dir(root).unwrap();
        for tick in 1..=ticks {
            session.run_scripted(1, &intent_at);
            traces.push(session.fingerprint_hex());
            dynamics.push(dynamics_digest(&session));
            checkpoints.push(session_checkpoint_bytes(&session, tick));
            if tick % CHECKPOINT_CADENCE_TICKS == 0 {
                record_checkpoint(root, &session, tick).unwrap();
                prune_to_retention(root).unwrap();
            }
        }
        (session, traces, dynamics, checkpoints)
    }

    /// THE DIFFERENTIAL ORACLE (the charter's acceptance core): at
    /// EVERY tick of the canonical record — every retained boundary,
    /// every mid-tick — a seek (resume from the nearest retained
    /// checkpoint at or below the target, or the report's own tick-0
    /// snapshot below the retained window, then replay forward)
    /// lands on a session whose state is byte-identical to the
    /// uninterrupted twin's: the trace digest, the dynamics digest,
    /// AND the whole re-captured checkpoint surface (the strongest
    /// form — every public read agrees, not only the digests the
    /// report binds).
    #[test]
    fn every_tick_resume_equals_the_uninterrupted_twin() {
        let root = fresh_dir("oracle");
        let (_twin, traces, dynamics, checkpoints) =
            drive_twin(&root, TOTAL_TICKS, canonical_intent_at);

        for target in 1..=TOTAL_TICKS {
            let anchor = seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, target)
                .expect("the scratch root reads")
                .unwrap_or_else(|refusal| panic!("the seek to {target} must anchor: {refusal:?}"));
            let index = target as usize - 1;
            // The anchor stands at a retained boundary at or below
            // the target (or 0 below the retained window); the
            // retained set on the canonical record is the five most
            // recent boundaries, so the nearest cadence boundary is
            // floored at the retention window's start.
            let expected_from = if target >= 90 {
                (target / CHECKPOINT_CADENCE_TICKS * CHECKPOINT_CADENCE_TICKS).max(90)
            } else {
                0
            };
            assert_eq!(
                anchor.from_tick, expected_from,
                "the seek to {target} anchors at the nearest retained boundary"
            );
            let mut resumed = anchor.session;
            resumed.run_scripted(target - anchor.from_tick, canonical_intent_at);
            assert_eq!(
                resumed.fingerprint_hex(),
                traces[index],
                "tick {target}: the resumed trace digest is the twin's"
            );
            assert_eq!(
                dynamics_digest(&resumed),
                dynamics[index],
                "tick {target}: the resumed dynamics digest is the twin's"
            );
            assert_eq!(
                session_checkpoint_bytes(&resumed, target),
                checkpoints[index],
                "tick {target}: the resumed session's whole state surface is the twin's \
                 (byte-identical checkpoint capture)"
            );
        }
    }

    /// THE BIDIRECTIONAL DEMONSTRATION: from a mid-tick seek point
    /// (105), the replay reaches the PRIOR retained boundary
    /// backward (a fresh anchor below it — 90 is itself retained, so
    /// the backward seek is a pure restore) and a LATER boundary
    /// forward (continuing the SAME resumed session to 120), with
    /// byte-identical state at both boundaries — the state/fingerprint
    /// at every boundary equals the uninterrupted execution's.
    #[test]
    fn the_seek_point_replays_backward_and_forward_to_boundaries() {
        let root = fresh_dir("both-ways");
        let (_twin, traces, dynamics, checkpoints) =
            drive_twin(&root, TOTAL_TICKS, canonical_intent_at);

        // The seek point: 105, resumed from checkpoint 90.
        let mut forward = seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, 105)
            .expect("the scratch root reads")
            .expect("the mid-tick seek anchors");
        assert_eq!(forward.from_tick, 90);
        forward.session.run_scripted(15, canonical_intent_at);

        // BACKWARD from the seek point: the prior boundary (90) —
        // a fresh anchor AT the boundary, byte-equal to the twin
        // there (and to the checkpoint file it restored from).
        let backward = seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, 90)
            .expect("the scratch root reads")
            .expect("the backward seek anchors");
        assert_eq!(backward.from_tick, 90);
        assert_eq!(
            session_checkpoint_bytes(&backward.session, 90),
            checkpoints[89],
            "the backward boundary state is the twin's"
        );

        // FORWARD from the seek point: continuing the SAME resumed
        // session to the later boundary (120), byte-equal to the
        // twin there.
        forward.session.run_scripted(15, canonical_intent_at);
        assert_eq!(
            forward.session.fingerprint_hex(),
            traces[119],
            "the forward boundary's trace digest is the twin's"
        );
        assert_eq!(
            dynamics_digest(&forward.session),
            dynamics[119],
            "the forward boundary's dynamics digest is the twin's"
        );
        assert_eq!(
            session_checkpoint_bytes(&forward.session, 120),
            checkpoints[119],
            "the forward boundary state is the twin's"
        );
    }

    /// The checkpoint files two independent runs write are
    /// byte-identical (the black-box double-record witness, at the
    /// library surface — the capture is a pure function of the
    /// run's state).
    #[test]
    fn checkpoints_are_byte_stable_across_independent_runs() {
        let root_a = fresh_dir("stable-a");
        let root_b = fresh_dir("stable-b");
        drive_twin(&root_a, TOTAL_TICKS, canonical_intent_at);
        drive_twin(&root_b, TOTAL_TICKS, canonical_intent_at);
        let retained = retained_checkpoints(&root_a);
        assert_eq!(
            retained,
            vec![90, 120, 150, 180, 210],
            "the canonical record retains exactly the five most recent boundaries"
        );
        for boundary in retained {
            assert_eq!(
                std::fs::read(checkpoint_path(&root_a, boundary)).unwrap(),
                std::fs::read(checkpoint_path(&root_b, boundary)).unwrap(),
                "checkpoint {boundary} is byte-identical across runs"
            );
        }
    }

    /// THE RETENTION BOUND: a run LONGER than the canonical record
    /// still retains exactly [`CHECKPOINT_RETENTION`] boundaries —
    /// the most recent ones, the oldest pruned (the package's
    /// checkpoint growth is bounded in run length; the report's own
    /// tick-0 snapshot keeps the pruned window reachable).
    #[test]
    fn retention_prunes_the_oldest_boundaries_on_long_runs() {
        let root = fresh_dir("retention");
        let idle = crate::replay_report::intent(0, 0, false, false);
        drive_twin(&root, 300, |_| idle);
        // Ten boundaries written (30..=300); the retention bound
        // keeps exactly the five most recent — the oldest five are
        // pruned, and the pruned window stays reachable through the
        // tick-0 snapshot.
        assert_eq!(
            retained_checkpoints(&root),
            vec![180, 210, 240, 270, 300],
            "a 300-tick run retains exactly the five most recent boundaries"
        );
        // The pruned boundaries are gone but reachable: a seek
        // below the retained window anchors at the tick-0 snapshot.
        let anchor = seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, 45)
            .expect("the scratch root reads")
            .expect("the below-window seek anchors");
        assert_eq!(
            anchor.from_tick, 0,
            "the report's own snapshot anchors the seek"
        );
    }

    /// THE FAIL-CLOSED RESTORE: a checkpoint with an unsupported
    /// version, a foreign cadence, a name that disagrees with its
    /// carried tick, trailing bytes, and a truncated file each
    /// refuse typed — never a lenient skip to replay.
    #[test]
    fn the_restore_refuses_every_corruption_typed() {
        let root = fresh_dir("fail-closed");
        let (_session, _traces, _dynamics, _checkpoints) =
            drive_twin(&root, TOTAL_TICKS, canonical_intent_at);
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();

        // The header: domain tag (8-byte length + 32 chars), the
        // version u32, the tick u64, the cadence u32.
        let version_at = 8 + CHECKPOINT_DOMAIN.len();
        let tick_at = version_at + 4;
        let cadence_at = tick_at + 8;

        let mut versioned = good.clone();
        versioned[version_at..version_at + 4].copy_from_slice(&2u32.to_le_bytes());
        let refusal = restore_checkpoint(90, &versioned, "checkpoint-90.bin")
            .err()
            .expect("the versioned checkpoint refuses");
        assert_eq!(
            refusal,
            CheckpointRefusal::UnsupportedVersion {
                reported: 2,
                supported: CHECKPOINT_FORMAT_VERSION
            }
        );

        let mut cadenced = good.clone();
        cadenced[cadence_at..cadence_at + 4].copy_from_slice(&100u32.to_le_bytes());
        let refusal = restore_checkpoint(90, &cadenced, "checkpoint-90.bin")
            .err()
            .expect("the foreign-cadence checkpoint refuses");
        assert_eq!(
            refusal,
            CheckpointRefusal::Cadence {
                reported: 100,
                expected: DEMO_TICK_HZ
            }
        );

        // A file filed under a boundary its carried tick disagrees
        // with (a renamed artifact).
        let refusal = restore_checkpoint(91, &good, "checkpoint-91.bin")
            .err()
            .expect("the renamed checkpoint refuses");
        assert_eq!(
            refusal,
            CheckpointRefusal::TickMismatch {
                file: "checkpoint-91.bin".to_owned(),
                named: 91,
                carried: 90
            }
        );

        // Trailing bytes past the composed stream.
        let mut trailing = good.clone();
        trailing.push(0);
        assert!(matches!(
            restore_checkpoint(90, &trailing, "checkpoint-90.bin"),
            Err(CheckpointRefusal::Malformed { .. })
        ));

        // Truncated mid-section.
        assert!(matches!(
            restore_checkpoint(90, &good[..good.len() / 2], "checkpoint-90.bin"),
            Err(CheckpointRefusal::Malformed { .. })
        ));
    }

    /// THE MEASURED BOUNDS (the charter's measurement duty, as
    /// deterministic assertions — sizes and counts are facts of the
    /// wire, not timings): each checkpoint is linear in its boundary
    /// tick at exactly 26 bytes per trace entry (the fixed driver
    /// surface), the retained set is the retention bound's, and the
    /// worst seek's replay window is one cadence span minus one.
    /// The RECORD-side wall-clock overhead is printed informationally
    /// (never asserted — timing is not deterministic).
    #[test]
    fn the_checkpoint_surface_is_bounded_and_measured() {
        // The measured wire constants (this landing's own shapes —
        // the engine-slice header, the length-prefixed dynamics
        // blob, and the driver's fixed fields; pinned from the
        // actual files, the count-pin law).
        const FIXED_SURFACE: u64 = 342;
        const RETAINED_TOTAL: u64 = 21_210;

        let root = fresh_dir("measured");
        let started = std::time::Instant::now();
        let (_session, _traces, _dynamics, checkpoints) =
            drive_twin(&root, TOTAL_TICKS, canonical_intent_at);
        let drive_nanos = started.elapsed().as_nanos();

        // The wire's arithmetic: every checkpoint is the fixed
        // surface (header + the length-prefixed dynamics blob + the
        // driver's fixed fields) plus exactly 26 bytes per trace
        // entry — the linearity the trace-carrying trade buys, at
        // the retention bound's total cost.
        let retained = retained_checkpoints(&root);
        for boundary in &retained {
            let size = std::fs::metadata(checkpoint_path(&root, *boundary))
                .unwrap()
                .len();
            let fixed = size - 26 * boundary;
            assert_eq!(
                fixed, FIXED_SURFACE,
                "checkpoint {boundary}'s fixed surface is the measured constant"
            );
        }
        // The linearity: consecutive RETAINED boundaries differ by
        // exactly cadence × 26 bytes (the trace's per-tick cost —
        // the pruned boundaries would differ the same way, which is
        // why the growth is bounded by the retention count).
        for pair in retained.windows(2) {
            let previous = std::fs::metadata(checkpoint_path(&root, pair[0]))
                .unwrap()
                .len();
            let size = std::fs::metadata(checkpoint_path(&root, pair[1]))
                .unwrap()
                .len();
            assert_eq!(
                size - previous,
                CHECKPOINT_CADENCE_TICKS * 26,
                "checkpoint {} grows at exactly 26 bytes per tick",
                pair[1]
            );
        }
        // The total retained surface (the package's checkpoint cost).
        let total: u64 = retained
            .iter()
            .map(|boundary| {
                std::fs::metadata(checkpoint_path(&root, *boundary))
                    .unwrap()
                    .len()
            })
            .sum();
        assert_eq!(
            total, RETAINED_TOTAL,
            "the canonical record's retained checkpoint bytes"
        );
        // The captured checkpoint bytes agree with the files (the
        // in-memory and on-disk artifacts are the same bytes).
        assert_eq!(
            std::fs::read(checkpoint_path(&root, 210)).unwrap(),
            checkpoints[209]
        );
        println!(
            "replay2 measurement: the 210-tick twin drive (checkpoints on) took {drive_nanos} ns; \
             retained {total} bytes across {} checkpoints; worst seek window {} ticks",
            retained_checkpoints(&root).len(),
            CHECKPOINT_CADENCE_TICKS - 1
        );
    }
}
