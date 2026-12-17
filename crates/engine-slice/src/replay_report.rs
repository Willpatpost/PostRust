//! D2-R4-debug — the TRANSFERABLE BUG REPORT / REPLAY VERIFIER (plan
//! §5; the charter ~/.local/state/opencode/r4debug-charter.md).
//!
//! The replay fixture (`tests/replay_fixture.rs`) proves the
//! determinism pillar inside one process: the same scripted input,
//! replayed twice, produces byte-identical tick fingerprints. This
//! module is the PRODUCT half of that pillar: the record a FIRST
//! operator captures becomes a PACKAGE a SECOND operator can pick
//! up alone and replay OFFLINE in a FRESH PROCESS — either
//! confirming every fingerprint or learning the FIRST divergent
//! tick and the divergence's domain. Replay is the product feature
//! the house law names (time-travel debugging, deterministic bug
//! reports); this is its transferable form.
//!
//! ## The package
//!
//! One directory, two halves, both deterministic (no clocks, no
//! paths, no hash-order iteration anywhere in the record):
//!
//! ```text
//! <package>/report.txt                          the bound record
//! <package>/inputs/<asset name>                 the copied
//!                                               authorized assets
//! ```
//!
//! `report.txt` is a versioned, line-oriented, fixed-order TEXT
//! record — deliberately operator-readable (a bug report a human
//! can open) and operator-editable, which is exactly why the
//! verifier re-derives everything it trusts from the record's own
//! bindings. It binds, in order:
//!
//! * the FORMAT version (a wrong version refuses typed — never a
//!   guess across formats);
//! * the BUILD identity: the engine crate's version and the two
//!   digest-algorithm tags the tick digests were computed under;
//! * the REVISION: the built-from commit, tree status, and
//!   provenance source, from the binary's own compile-time stamps
//!   (`env!` — offline by construction: no git invocation, no
//!   clock, no environment read at verify time);
//! * the CADENCE metadata (the scripted drive is cadence-independent
//!   — recorded for the report reader, not consulted by replay);
//! * the ASSET manifest: every authorized asset's name and SHA-256
//!   (engine-core's hand-rolled digest — the dependency-free law);
//! * the SNAPSHOT: the authored crate translation the session
//!   derives from, as f32 bit patterns (no float formatting
//!   drift — bits in, bits out);
//! * the ordered INPUT script: the segment table (ticks held per
//!   gesture, forward, strafe, jump, sprint, the look deltas as
//!   bit patterns);
//! * the per-tick EXPECTED FINGERPRINTS: the player-trace digest
//!   and the crate-dynamics digest at EVERY executed tick — the
//!   granularity a first-divergent-tick report needs (the fixture's
//!   bisection property, extended from segment boundaries to every
//!   tick).
//!
//! ## The verdicts (each one exit code, fixed-order lines)
//!
//! [`Verdict`] is the verifier's whole output contract. The
//! admission checks run in fail-closed order — format, build,
//! assets — and only a package that passes all three reaches
//! execution:
//!
//! * [`Verdict::Match`] — every per-tick digest reproduced.
//! * [`Verdict::Schema`] — the format version is unsupported, a
//!   line is malformed, an asset name is unsafe (the path-escape
//!   guard), or a float word the report carries toward the
//!   simulation (the snapshot's crate translation, a segment's look
//!   pair) is not a finite f32 (R02, the owner's 2026-12-19
//!   handoff: a nonfinite snapshot word is not a form this verifier
//!   can replay — the session it would create cannot exist, and at
//!   the pre-fix tree the refusal was a PANIC past the verdict
//!   contract). Typed refusal, never a guess.
//! * [`Verdict::Build`] — the build identity or revision does not
//!   match the replaying binary. The digests are meaningless
//!   across builds, so the verifier refuses BEFORE replay, naming
//!   the field and both values. Strict by design: a dirty-built
//!   binary refuses against a clean-built record (uncommitted
//!   changes can change behavior — the refusal names everything).
//! * [`Verdict::Asset`] — a copied asset's digest differs from the
//!   recorded one, or the manifest names an asset the package does
//!   not carry. First divergent tick 0: the authorized inputs
//!   differ before anything executes. This is a PACKAGE-INTEGRITY
//!   binding — it proves the carried bytes are the recorded bytes,
//!   not that the engine's compiled room came from them (that
//!   tie is the play tables' own layout-oracle battery).
//! * [`Verdict::Execution`] — the admission checks passed and the
//!   replay diverged: the FIRST divergent tick and, at that tick,
//!   which state domains differ (the player trace, the crate
//!   dynamics — a trace-only divergence is a different bug class
//!   than a dynamics divergence, and the report says which).
//!
//! ## Determinism discipline
//!
//! The record is a pure function of the inputs: fixed field order,
//! fixed line formats, lowercase hex, f32 as bit patterns, no
//! timestamps, no paths, no iteration over unordered collections
//! (the asset manifest and segment table are Vecs in file order).
//! Two recordings of the same canonical record produce
//! byte-identical packages; the same package produces
//! byte-identical verdicts at every location (the transfer battery
//! pins both). The verify path reads no clock, no environment, and
//! no file outside the package.

use std::path::Path;

use engine_core::sha256;
use engine_core::{Fingerprinter, MoveIntent};

use crate::app::play::PlaySession;

// ------------------------------------------------------------------
// The format identity
// ------------------------------------------------------------------

/// The report's first line — the format's own name (a report that
/// does not start with it is not this format).
pub const REPORT_HEADER: &str = "postrust-replay-report";

/// The format version this module writes and understands. A report
/// carrying any other version refuses typed ([`Verdict::Schema`]) —
/// never a guess across formats.
pub const REPORT_FORMAT_VERSION: u32 = 1;

/// The player-trace digest's algorithm identity — the engine's own
/// fingerprint domain tag (the same tag `trace_fingerprint_hex`
/// hashes under). A report recorded under a different tag cannot be
/// compared against this build's digests.
pub const TRACE_ALGO: &str = "engine-core/player-trace/1";

/// The crate-dynamics digest's algorithm identity — this module's
/// own FNV domain (new and separate; it reinterprets no historical
/// fingerprint domain, the physics-behavior precedent's law).
pub const DYNAMICS_ALGO: &str = "engine-slice/replay-report-dynamics/1";

/// The bound record's file name inside the package.
pub const REPORT_FILE: &str = "report.txt";

/// The copied authorized assets' directory inside the package.
pub const INPUTS_DIR: &str = "inputs";

// ------------------------------------------------------------------
// The canonical record (the fixture's own script, single-sourced)
// ------------------------------------------------------------------

/// The authored scene the canonical record plays: the reference
/// room with the crate at its LAYOUT default translation
/// `[0, 0, 0]` — the room exactly as
/// `assets/reference-room/layout.json` authors it. The crate sits
/// directly in the spawn's walking path, so the canonical script
/// walks into its face, attempts the mount, and reaches the back
/// wall; since R4-1c the crate is DYNAMIC, so the recorded trace
/// exercises the collision core AND the rigid-prism interaction.
pub const CANONICAL_CRATE_TRANSLATION: [f32; 3] = [0.0, 0.0, 0.0];

/// The reference room's player spawn (§1a): feet on the walking
/// surface at the room's front half, facing −Z into the room.
pub const CANONICAL_SPAWN_FEET: [f32; 3] = [0.0, 0.0, 2.5];

/// One segment of the canonical script: a number of ticks, the
/// intent held through them, and the gesture's name (the bug
/// report's INPUTS table — a report reader can read the run).
pub type Segment = (u64, MoveIntent, &'static str);

/// The intent constructor for the canonical script: every field
/// explicit, the look delta exactly zero — the engine's libm-free
/// scripted-workload discipline (engine-core's own doc: bit-stable
/// traces are claimed only for runs whose yaw and pitch stay
/// exactly zero), so the recorded digests are platform-uniform.
pub const fn intent(forward: i8, strafe: i8, jump_pressed: bool, sprint: bool) -> MoveIntent {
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
pub const CANONICAL_SCRIPT: [Segment; 9] = [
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

/// The canonical script's total tick count.
pub const TOTAL_TICKS: u64 = 210;

/// The canonical script as the drive surface takes it: the intent
/// for an ABSOLUTE logical tick index (the segment table IS the
/// function — a tick belongs to the first segment whose accumulated
/// extent covers it; `run_scripted` hands the closure the driver's
/// global headless tick index, so segments compose without boundary
/// arithmetic at the call sites).
pub fn canonical_intent_at(tick: u64) -> MoveIntent {
    let mut covered = 0u64;
    for &(ticks, held, _) in CANONICAL_SCRIPT.iter() {
        covered += ticks;
        if tick < covered {
            return held;
        }
    }
    panic!("the canonical script covers exactly {TOTAL_TICKS} ticks (asked for {tick})");
}

/// The authorized asset the canonical package carries: the
/// reference room's authored layout — the source the play tables
/// mirror (their own layout-oracle battery pins the mirror).
pub const CANONICAL_ASSET_NAME: &str = "reference-room/layout.json";

/// The canonical asset's bytes, embedded at compile time (the
/// recording engine's own authored input — offline and
/// location-independent by construction).
const CANONICAL_ASSET_BYTES: &[u8] = include_bytes!("../assets/reference-room/layout.json");

// ------------------------------------------------------------------
// The report model
// ------------------------------------------------------------------

/// One manifest asset: its package-relative name and the SHA-256 of
/// the bytes the recording stood on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRecord {
    pub name: String,
    pub sha256_hex: String,
}

/// One scripted input segment, as the report carries it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentRecord {
    pub ticks: u64,
    pub intent: MoveIntent,
}

/// One per-tick expected fingerprint pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickDigest {
    /// The executed-tick count this row follows (1-based, ascending
    /// to the total — the same tick `PlayReadout::tick` reports).
    pub tick: u64,
    pub trace: String,
    pub dynamics: String,
}

/// The bound record, parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub format: u32,
    /// The engine crate version the recording build carried.
    pub build_version: String,
    /// The trace digest's algorithm tag.
    pub trace_algo: String,
    /// The dynamics digest's algorithm tag.
    pub dynamics_algo: String,
    /// The built-from commit.
    pub commit: String,
    /// The built-from tree status (`clean`/`dirty`/`unknown`).
    pub tree: String,
    /// The provenance-source disclosure.
    pub provenance: String,
    /// The recorded cadence metadata (informational; the scripted
    /// drive is cadence-independent).
    pub tick_hz: u32,
    pub total_ticks: u64,
    pub assets: Vec<AssetRecord>,
    pub snapshot: [f32; 3],
    pub segments: Vec<SegmentRecord>,
    pub ticks: Vec<TickDigest>,
}

/// A malformed report line (the fail-closed parse): the line number
/// and a short reason. Never a lenient skip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MalformedLine {
    pub line_number: usize,
    pub reason: String,
}

// ------------------------------------------------------------------
// The verdicts
// ------------------------------------------------------------------

/// How a package's copied asset actually read at admission: the
/// digest when the bytes read, or the typed refusal word when they
/// could not (missing / unreadable — the fail-closed law: an I/O
/// error is never allowed to escape the verdict contract).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetActual {
    /// The digest of the bytes that read (divergent or not).
    Digest(String),
    /// The package does not carry the manifest's asset.
    Missing,
    /// The bytes could not be read (a directory standing where the
    /// file belongs, a permission denial — the same class).
    Unreadable,
}

impl AssetActual {
    /// The refusal word the verdict line carries after `actual`.
    fn as_str(&self) -> &str {
        match self {
            AssetActual::Digest(hex) => hex,
            AssetActual::Missing => "missing",
            AssetActual::Unreadable => "unreadable",
        }
    }
}

/// The verifier's whole output contract: one verdict per package,
/// fixed-order output lines, one exit code (the CLI's contract; the
/// battery pins every class).
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Every per-tick digest reproduced.
    Match {
        /// The report's own build version (echoed in the output).
        build_version: String,
        /// The report's own revision line, verbatim.
        revision_line: String,
        /// The admitted asset count.
        assets: usize,
        /// The verified tick count.
        ticks: u64,
    },
    /// The report's format is not one this verifier understands, or
    /// a line is malformed, or an asset name is unsafe. Typed
    /// refusal — never a guess across formats.
    Schema { detail: SchemaRefusal },
    /// The report's build identity or revision does not match the
    /// replaying binary. The digests are meaningless across builds;
    /// the verifier refuses before replay, naming the field.
    Build {
        field: &'static str,
        reported: String,
        actual: String,
    },
    /// A copied asset's digest differs from the recorded one, or
    /// the manifest names an asset the package does not carry.
    /// First divergent tick 0 — the authorized inputs differ before
    /// anything executes.
    Asset {
        name: String,
        expected: String,
        /// How the package's copy actually read: the digest when it
        /// did, or the typed refusal word when it could not (every
        /// read failure is a VERDICT — a divergence the package
        /// carries, never an I/O error escaping the contract;
        /// review round 1, M2).
        actual: AssetActual,
    },
    /// The replay diverged: the FIRST divergent tick, and at that
    /// tick which state domains differ (either side alone, or both).
    Execution {
        first_tick: u64,
        /// (expected, actual) when the player trace diverged.
        trace: Option<(String, String)>,
        /// (expected, actual) when the crate dynamics diverged.
        dynamics: Option<(String, String)>,
    },
}

/// The schema domain's refusal shapes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaRefusal {
    /// The report's format version is not the supported one.
    UnsupportedFormat { reported: u32, supported: u32 },
    /// A line failed the strict parse.
    Malformed { line: MalformedLine },
    /// An asset name that is not a safe package-relative path.
    UnsafeAssetName { name: String },
}

impl Verdict {
    /// The verdict's exit code (the CLI contract; the transfer
    /// battery pins every value).
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            Verdict::Match { .. } => 0,
            Verdict::Schema { .. } => 3,
            Verdict::Build { .. } => 4,
            Verdict::Asset { .. } => 5,
            Verdict::Execution { .. } => 6,
        }
    }

    /// The verdict's output lines — fixed order, no paths, no
    /// clocks: the same package produces these exact bytes at every
    /// location (the transfer battery's location-independence
    /// witness).
    #[must_use]
    pub fn output_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        match self {
            Verdict::Match {
                build_version,
                revision_line,
                assets,
                ticks,
            } => {
                lines.push(format!("report format {REPORT_FORMAT_VERSION}"));
                lines.push(format!("build engine-slice/{build_version}"));
                lines.push(revision_line.clone());
                lines.push(format!("assets {assets}"));
                lines.push(format!("ticks {ticks}"));
                lines.push("verdict match".to_owned());
            }
            Verdict::Schema { detail } => {
                lines.push("verdict schema".to_owned());
                match detail {
                    SchemaRefusal::UnsupportedFormat {
                        reported,
                        supported,
                    } => {
                        lines.push(format!(
                            "divergence format reported {reported} supported {supported}"
                        ));
                    }
                    SchemaRefusal::Malformed { line } => {
                        lines.push(format!(
                            "divergence malformed line {} {}",
                            line.line_number, line.reason
                        ));
                    }
                    SchemaRefusal::UnsafeAssetName { name } => {
                        lines.push(format!("divergence unsafe-asset-name {name}"));
                    }
                }
            }
            Verdict::Build {
                field,
                reported,
                actual,
            } => {
                lines.push("verdict build".to_owned());
                lines.push(format!(
                    "divergence field {field} reported {reported} actual {actual}"
                ));
            }
            Verdict::Asset {
                name,
                expected,
                actual,
            } => {
                lines.push("verdict asset".to_owned());
                lines.push("first-divergent-tick 0".to_owned());
                lines.push(format!(
                    "divergence asset {name} expected {expected} actual {}",
                    actual.as_str()
                ));
            }
            Verdict::Execution {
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
// Digest helpers
// ------------------------------------------------------------------

/// The crate-dynamics digest at the session's current state: FNV-1a
/// under this module's own domain tag over the dynamics world's
/// own fingerprint surface.
#[must_use]
pub fn dynamics_digest(session: &PlaySession) -> String {
    let mut fp = Fingerprinter::new();
    fp.write_str(DYNAMICS_ALGO);
    session.dynamics().write_fingerprint(&mut fp);
    fp.finish_hex()
}

/// Lowercase hex of engine-core's hand-rolled SHA-256.
fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push(HEX[(byte >> 4) as usize] as char);
        hex.push(HEX[(byte & 0x0f) as usize] as char);
    }
    hex
}

/// f32 bit patterns as 8 lowercase hex characters (bits in, bits
/// out — no float formatting anywhere in the record).
fn f32_bits_hex(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

// ------------------------------------------------------------------
// Recording
// ------------------------------------------------------------------

/// What one recording produced (the CLI's report shape).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSummary {
    pub format: u32,
    pub build_version: String,
    pub revision_line: String,
    pub ticks: u64,
    pub segments: usize,
    pub assets: usize,
    /// The retained checkpoints the recording leaves in the package
    /// (the REPLAY-2 seek surface; the count is the retention
    /// bound's, not the written boundaries').
    pub checkpoints: usize,
}

impl RecordSummary {
    /// The recording's output lines (fixed order, no paths).
    #[must_use]
    pub fn output_lines(&self) -> Vec<String> {
        vec![
            format!("recorded format {}", self.format),
            format!("build engine-slice/{}", self.build_version),
            self.revision_line.clone(),
            format!("ticks {}", self.ticks),
            format!("segments {}", self.segments),
            format!("assets {}", self.assets),
            format!("checkpoints {}", self.checkpoints),
        ]
    }
}

/// This build's revision line, as the record and the summary carry
/// it (compile-time stamps — offline by construction).
fn revision_line() -> String {
    format!(
        "revision: commit={} tree={} provenance={}",
        env!("S7_GIT_COMMIT"),
        env!("S7_GIT_DIRTY"),
        env!("S7_GIT_PROVENANCE")
    )
}

/// Records the canonical package (the fixture's own record: the
/// reference room, the crate at its layout default, the canonical
/// nine-gesture script) into `root` — `report.txt` plus the copied
/// authorized asset under `inputs/`, plus the retained BOUNDED
/// CHECKPOINTS under `checkpoints/` (the REPLAY-2 seek surface: one
/// checkpoint every [`crate::replay_checkpoint::CHECKPOINT_CADENCE_TICKS`]
/// executed ticks, the most recent
/// [`crate::replay_checkpoint::CHECKPOINT_RETENTION`] retained — the
/// report's own bytes are unchanged by any of this; the checkpoints
/// are a NEW artifact riding the package). The record is a pure
/// function of the canonical inputs and this build's stamps: two
/// recordings are byte-identical (the transfer battery's
/// double-record witness, at the report, the asset, AND every
/// checkpoint file).
///
/// # Errors
///
/// Propagates filesystem errors (the package directory is created
/// with its parents; existing files are overwritten; a previous
/// recording's checkpoints are removed first so none survive into
/// this one).
pub fn record_canonical_package(root: &Path) -> std::io::Result<RecordSummary> {
    std::fs::create_dir_all(root)?;
    let asset_hex = sha256_hex(CANONICAL_ASSET_BYTES);
    let asset_path = root.join(INPUTS_DIR).join(CANONICAL_ASSET_NAME);
    if let Some(parent) = asset_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&asset_path, CANONICAL_ASSET_BYTES)?;
    crate::replay_checkpoint::reset_checkpoint_dir(root)?;

    let mut report = String::new();
    report.push_str(REPORT_HEADER);
    report.push('\n');
    report.push_str(&format!("format: {REPORT_FORMAT_VERSION}\n"));
    report.push_str(&format!(
        "build: engine-slice/{}\n",
        env!("CARGO_PKG_VERSION")
    ));
    report.push_str(&revision_line());
    report.push('\n');
    report.push_str(&format!(
        "cadence: scripted hz={}\n",
        crate::player_demo::DEMO_TICK_HZ
    ));
    report.push_str(&format!("trace-algo: {TRACE_ALGO}\n"));
    report.push_str(&format!("dynamics-algo: {DYNAMICS_ALGO}\n"));
    report.push_str(&format!("total-ticks: {TOTAL_TICKS}\n"));
    report.push_str(&format!(
        "asset: {CANONICAL_ASSET_NAME} sha256={asset_hex}\n"
    ));
    report.push_str(&format!(
        "snapshot: crate-translation {} {} {}\n",
        f32_bits_hex(CANONICAL_CRATE_TRANSLATION[0]),
        f32_bits_hex(CANONICAL_CRATE_TRANSLATION[1]),
        f32_bits_hex(CANONICAL_CRATE_TRANSLATION[2]),
    ));
    for &(ticks, held, _) in CANONICAL_SCRIPT.iter() {
        report.push_str(&segment_line(ticks, held));
    }

    // The per-tick expected fingerprints: the same one-tick-at-a-
    // time drive the verifier replays with (the scripted drive is
    // cadence-independent; the fixture's pinned checkpoints are
    // these rows at the segment boundaries — the boundary-tie
    // witness pins that equality). The bounded checkpoints ride the
    // same drive: at every cadence boundary the session's full
    // deterministic state is captured (the state the seek surface
    // resumes from), pruned to the retention bound.
    let mut session = PlaySession::start(CANONICAL_CRATE_TRANSLATION);
    for tick in 1..=TOTAL_TICKS {
        session.run_scripted(1, canonical_intent_at);
        let trace = session.fingerprint_hex();
        let dynamics = dynamics_digest(&session);
        report.push_str(&format!("tick: {tick} trace={trace} dynamics={dynamics}\n"));
        if tick % crate::replay_checkpoint::CHECKPOINT_CADENCE_TICKS == 0 {
            crate::replay_checkpoint::record_checkpoint(root, &session, tick)?;
            crate::replay_checkpoint::prune_to_retention(root)?;
        }
    }
    std::fs::write(root.join(REPORT_FILE), report)?;

    Ok(RecordSummary {
        format: REPORT_FORMAT_VERSION,
        build_version: env!("CARGO_PKG_VERSION").to_owned(),
        revision_line: revision_line(),
        ticks: TOTAL_TICKS,
        segments: CANONICAL_SCRIPT.len(),
        assets: 1,
        checkpoints: crate::replay_checkpoint::retained_checkpoints(root).len(),
    })
}

/// One segment line (the report's INPUTS table row).
fn segment_line(ticks: u64, held: MoveIntent) -> String {
    format!(
        "segment: ticks={ticks} forward={} strafe={} jump={} sprint={} \
         look-yaw={} look-pitch={}\n",
        held.forward,
        held.strafe,
        u8::from(held.jump_pressed),
        u8::from(held.sprint),
        f32_bits_hex(held.look.0),
        f32_bits_hex(held.look.1),
    )
}

// ------------------------------------------------------------------
// Parsing (strict, fail-closed)
// ------------------------------------------------------------------

/// Parses the report text. Every line must match its exact shape,
/// in the fixed order, with the tick rows ascending contiguously to
/// the stated total; anything else is [`MalformedLine`] — never a
/// lenient skip. Every f32 word the report carries toward the
/// simulation — the snapshot's three crate-translation axes and
/// each segment's look pair — must additionally be FINITE (R02,
/// the owner's 2026-12-19 handoff): a NaN or ±inf word decodes as
/// eight hex characters but is not a form this verifier can replay
/// (the session it would create cannot exist), so the parse
/// refuses it typed at the admission BOTH the full verify and the
/// seek drive share — before any session state exists.
fn parse_report(text: &str) -> Result<Report, MalformedLine> {
    let malformed = |line_number: usize, reason: &str| MalformedLine {
        line_number,
        reason: reason.to_owned(),
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Err(malformed(0, "the report is empty"));
    }
    let mut index = 1usize;
    let expect = |index: &mut usize, prefix: &str| -> Result<String, MalformedLine> {
        let line_number = *index + 1;
        let Some(line) = lines.get(*index) else {
            return Err(malformed(
                line_number,
                &format!("expected \"{prefix}...\" — the report ended"),
            ));
        };
        *index += 1;
        line.strip_prefix(prefix).map(str::to_owned).ok_or_else(|| {
            malformed(
                line_number,
                &format!("expected \"{prefix}...\" — got \"{line}\""),
            )
        })
    };

    if lines[0] != REPORT_HEADER {
        return Err(malformed(
            1,
            "the report does not start with the format header",
        ));
    }

    let format_text = expect(&mut index, "format: ")?;
    let format = format_text
        .parse::<u32>()
        .map_err(|_| malformed(index, "the format version is not a number"))?;

    let build = expect(&mut index, "build: ")?;
    let build_version = build
        .strip_prefix("engine-slice/")
        .ok_or_else(|| malformed(index, "the build line does not name engine-slice"))
        .map(str::to_owned)?;

    let revision = expect(&mut index, "revision: ")?;
    let commit = revision
        .strip_prefix("commit=")
        .and_then(|rest| rest.split_whitespace().next())
        .ok_or_else(|| malformed(index, "the revision line does not name the commit"))
        .map(str::to_owned)?;
    let tree = revision
        .split_once("tree=")
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .ok_or_else(|| malformed(index, "the revision line does not name the tree status"))
        .map(str::to_owned)?;
    let provenance = revision
        .split_once("provenance=")
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .ok_or_else(|| malformed(index, "the revision line does not name the provenance"))
        .map(str::to_owned)?;

    let cadence = expect(&mut index, "cadence: ")?;
    let tick_hz = cadence
        .strip_prefix("scripted hz=")
        .and_then(|rest| rest.parse::<u32>().ok())
        .ok_or_else(|| malformed(index, "the cadence line does not state the tick rate"))?;

    let trace_algo = expect(&mut index, "trace-algo: ")?;
    let dynamics_algo = expect(&mut index, "dynamics-algo: ")?;

    let total_ticks = expect(&mut index, "total-ticks: ")?
        .parse::<u64>()
        .map_err(|_| malformed(index, "the total tick count is not a number"))?;
    // The claimed total is bounded by the report's OWN remaining
    // lines BEFORE any preallocation reads it (the tick table is the
    // final section, one row per tick — a claim larger than the
    // lines that remain cannot be covered and refuses typed; an
    // absurd claim never reaches `Vec::with_capacity` — review
    // round 1, M1).
    if total_ticks > (lines.len() - index) as u64 {
        return Err(malformed(
            index,
            "the total tick count exceeds the report's remaining lines",
        ));
    }

    // The asset manifest: every line until the snapshot line.
    let mut assets = Vec::new();
    while lines
        .get(index)
        .is_some_and(|line| line.starts_with("asset: "))
    {
        let line_number = index + 1;
        let line = lines[index];
        index += 1;
        let entry = line
            .strip_prefix("asset: ")
            .expect("the prefix was checked");
        let Some((name, digest)) = entry.split_once(" sha256=") else {
            return Err(malformed(
                line_number,
                "the asset line does not carry its sha256",
            ));
        };
        if digest.len() != 64 || !digest.bytes().all(is_lower_hex) {
            return Err(malformed(
                line_number,
                "the asset digest is not 64 lowercase hex characters",
            ));
        }
        assets.push(AssetRecord {
            name: name.to_owned(),
            sha256_hex: digest.to_owned(),
        });
    }
    if assets.is_empty() {
        return Err(malformed(index + 1, "the report carries no asset manifest"));
    }

    let snapshot = expect(&mut index, "snapshot: crate-translation ")?;
    let mut snapshot_bits = [0u32; 3];
    for (axis, word) in snapshot.split_whitespace().enumerate() {
        if axis >= 3 {
            return Err(malformed(
                index,
                "the snapshot carries more than three axes",
            ));
        }
        snapshot_bits[axis] = parse_hex_word(word)
            .ok_or_else(|| malformed(index, "the snapshot axis is not 8 hex characters"))?;
        // R02 (the owner's 2026-12-19 handoff, item 1): a nonfinite
        // word is not a form this verifier can replay — the session
        // it would create cannot exist (the authored crate's spawn
        // form refuses the non-finite center at body admission), so
        // the refusal lands HERE, at the parse both doors share,
        // before any session state exists — never the panic the
        // unguarded `PlaySession::start` carried past the verdict
        // contract.
        if !f32::from_bits(snapshot_bits[axis]).is_finite() {
            return Err(malformed(
                index,
                &format!("the snapshot axis {axis} word {word} is not a finite f32"),
            ));
        }
    }
    if snapshot.split_whitespace().count() != 3 {
        return Err(malformed(index, "the snapshot carries exactly three axes"));
    }

    // The ordered input script.
    let mut segments = Vec::new();
    let mut covered = 0u64;
    while lines
        .get(index)
        .is_some_and(|line| line.starts_with("segment: "))
    {
        let line_number = index + 1;
        let line = lines[index];
        index += 1;
        let fields = parse_segment_fields(line)
            .ok_or_else(|| malformed(line_number, "the segment line is malformed"))?;
        // R02: the script's look words get the same finiteness
        // admission — every f32 word the report carries toward the
        // simulation refuses typed at the parse (NaN and ±inf
        // alike). The engine's own CORE-04 sanitation
        // (`finite_or_zero` at every application seam) stays for
        // the LIVE input path; a package is a recorded artifact,
        // and its script's words are either a faithful record or a
        // typed refusal — never a laundered replay.
        if !fields.intent.look.0.is_finite() {
            return Err(malformed(
                line_number,
                &format!(
                    "the segment's look-yaw word {:08x} is not a finite f32",
                    fields.intent.look.0.to_bits()
                ),
            ));
        }
        if !fields.intent.look.1.is_finite() {
            return Err(malformed(
                line_number,
                &format!(
                    "the segment's look-pitch word {:08x} is not a finite f32",
                    fields.intent.look.1.to_bits()
                ),
            ));
        }
        // Checked accumulation: a hostile tick count in one segment
        // refuses typed (the table exceeds the stated total), never
        // an arithmetic overflow panic (review round 1, M1's class).
        covered = covered
            .checked_add(fields.ticks)
            .ok_or_else(|| malformed(line_number, "the segment table's tick count overflows"))?;
        if covered > total_ticks {
            return Err(malformed(
                line_number,
                "the segment table exceeds the stated total ticks",
            ));
        }
        segments.push(fields);
    }
    if segments.is_empty() {
        return Err(malformed(index + 1, "the report carries no input script"));
    }
    if covered != total_ticks {
        return Err(malformed(
            index,
            "the segment table does not cover the stated total ticks",
        ));
    }

    // The per-tick digests: ascending, contiguous, complete.
    let mut ticks = Vec::with_capacity(total_ticks as usize);
    for wanted in 1..=total_ticks {
        let line_number = index + 1;
        let Some(line) = lines.get(index) else {
            return Err(malformed(
                line_number,
                &format!("the tick table ends before tick {wanted}"),
            ));
        };
        index += 1;
        let Some(rest) = line.strip_prefix("tick: ") else {
            return Err(malformed(
                line_number,
                &format!("expected the tick {wanted} row — got \"{line}\""),
            ));
        };
        let Some((tick_text, digests)) = rest.split_once(" trace=") else {
            return Err(malformed(
                line_number,
                "the tick row does not carry its trace digest",
            ));
        };
        let tick = tick_text
            .parse::<u64>()
            .map_err(|_| malformed(line_number, "the tick row's number is not a number"))?;
        if tick != wanted {
            return Err(malformed(
                line_number,
                &format!("the tick rows must ascend contiguously — expected {wanted}"),
            ));
        }
        let Some((trace, dynamics)) = digests.split_once(" dynamics=") else {
            return Err(malformed(
                line_number,
                "the tick row does not carry its dynamics digest",
            ));
        };
        for digest in [trace, dynamics] {
            if digest.len() != 16 || !digest.bytes().all(is_lower_hex) {
                return Err(malformed(
                    line_number,
                    "the tick row's digest is not 16 lowercase hex characters",
                ));
            }
        }
        ticks.push(TickDigest {
            tick,
            trace: trace.to_owned(),
            dynamics: dynamics.to_owned(),
        });
    }
    if lines.get(index).is_some() {
        return Err(malformed(
            index + 1,
            "the report carries lines past the tick table",
        ));
    }

    Ok(Report {
        format,
        build_version,
        trace_algo,
        dynamics_algo,
        commit,
        tree,
        provenance,
        tick_hz,
        total_ticks,
        assets,
        snapshot: [
            f32::from_bits(snapshot_bits[0]),
            f32::from_bits(snapshot_bits[1]),
            f32::from_bits(snapshot_bits[2]),
        ],
        segments,
        ticks,
    })
}

/// The segment line's fields (the strict shape the recorder writes).
fn parse_segment_fields(line: &str) -> Option<SegmentRecord> {
    let rest = line.strip_prefix("segment: ")?;
    let mut ticks = None;
    let mut forward = None;
    let mut strafe = None;
    let mut jump = None;
    let mut sprint = None;
    let mut look_yaw = None;
    let mut look_pitch = None;
    for field in rest.split_whitespace() {
        let (key, value) = field.split_once('=')?;
        match key {
            "ticks" => ticks = value.parse::<u64>().ok(),
            "forward" => forward = parse_axis(value),
            "strafe" => strafe = parse_axis(value),
            "jump" => jump = parse_flag(value),
            "sprint" => sprint = parse_flag(value),
            "look-yaw" => look_yaw = parse_hex_word(value),
            "look-pitch" => look_pitch = parse_hex_word(value),
            // An unknown field is a malformed line (fail-closed).
            _ => return None,
        }
    }
    let ticks = ticks.filter(|ticks| *ticks >= 1)?;
    Some(SegmentRecord {
        ticks,
        intent: MoveIntent {
            forward: forward?,
            strafe: strafe?,
            jump_pressed: jump? == 1,
            sprint: sprint? == 1,
            look: (f32::from_bits(look_yaw?), f32::from_bits(look_pitch?)),
        },
    })
}

/// The intent axes' domain: −1, 0 or +1 (the shell's cancel-at-
/// source contract; anything else is not a scripted intent).
fn parse_axis(value: &str) -> Option<i8> {
    match value {
        "-1" => Some(-1),
        "0" => Some(0),
        "1" => Some(1),
        _ => None,
    }
}

/// A boolean field: 0 or 1.
fn parse_flag(value: &str) -> Option<u8> {
    match value {
        "0" => Some(0),
        "1" => Some(1),
        _ => None,
    }
}

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

/// An exactly-8-character lowercase hex word.
fn parse_hex_word(word: &str) -> Option<u32> {
    if word.len() != 8 || !word.bytes().all(is_lower_hex) {
        return None;
    }
    u32::from_str_radix(word, 16).ok()
}

/// An asset name must be a SAFE package-relative path: relative,
/// no `..` component, no empty component, no backslash (the
/// Windows-separator confusion), no rooted or drive form. The
/// verifier never reads outside the package.
fn asset_name_is_safe(name: &str) -> bool {
    if name.is_empty() || name.contains('\\') || Path::new(name).is_absolute() {
        return false;
    }
    let mut components = Path::new(name).components();
    // A Windows drive prefix parses as a Prefix component — reject
    // by allowing Normal and the current-dir component only.
    components.all(|component| {
        matches!(
            component,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    }) && !name.split('/').any(|part| part == "..")
        && !name.split('/').any(str::is_empty)
        && Path::new(name)
            .components()
            .any(|component| matches!(component, std::path::Component::Normal(_)))
}

/// The STRUCTURAL half of the asset-name guard: no component of
/// the path inside the package may be a symlink — `std::fs::read`
/// follows links, so the lexical guard alone does not hold the
/// "reads nothing outside the package" contract (review round 1,
/// L1). A component whose metadata cannot be read (the path does
/// not exist yet) is not a symlink — the later read reports the
/// missing asset typed.
fn asset_path_has_no_symlinks(root: &Path, name: &str) -> bool {
    // The inputs DIRECTORY itself is the first checked component
    // (the confirmation round's foldable LOW: a symlinked `inputs`
    // relocated every asset read outside the package — the guard
    // must start at the door, not inside the room).
    let mut path = root.join(INPUTS_DIR);
    let inputs_is_symlink = std::fs::symlink_metadata(&path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    if inputs_is_symlink {
        return false;
    }
    for component in name.split('/') {
        path = path.join(component);
        let is_symlink = std::fs::symlink_metadata(&path)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false);
        if is_symlink {
            return false;
        }
    }
    true
}

// ------------------------------------------------------------------
// Verification
// ------------------------------------------------------------------

/// Verifies a package: the fail-closed admission checks (format,
/// build, assets) then the fresh-process replay contract — drive
/// the report's own script from its own snapshot, one tick at a
/// time, comparing every per-tick digest; the first mismatch is
/// the first divergent tick, with the state domains that differ
/// there.
///
/// Reads NOTHING outside the package (offline: no network, no git,
/// no clock, no environment — the build identity comes from the
/// binary's own compile-time stamps).
///
/// # Errors
///
/// Only filesystem errors reaching the report itself (a package
/// without `report.txt` is not a report); every divergence the
/// package CAN carry is a [`Verdict`], never an error.
pub fn verify_package(root: &Path) -> std::io::Result<Verdict> {
    let report = match load_and_admit(root)? {
        Ok(report) => report,
        Err(verdict) => return Ok(verdict),
    };

    // The replay: the report's own script, from its own snapshot,
    // one tick at a time (the same drive the recorder used). The
    // intent for an executed tick t is the segment function at the
    // LOGICAL index t−1 — the fixture's own table-as-function.
    let intent_at = |logical_tick: u64| -> Option<MoveIntent> {
        let mut covered = 0u64;
        for segment in &report.segments {
            covered += segment.ticks;
            if logical_tick < covered {
                return Some(segment.intent);
            }
        }
        None
    };
    let mut session = PlaySession::start(report.snapshot);
    for row in &report.ticks {
        let Some(intent) = intent_at(row.tick - 1) else {
            // The parse pinned the segment table to the total, so
            // this is unreachable for a parsed report; fail closed
            // regardless rather than guess an intent.
            return Ok(Verdict::Schema {
                detail: SchemaRefusal::Malformed {
                    line: MalformedLine {
                        line_number: 0,
                        reason: "the segment table does not cover every tick".to_owned(),
                    },
                },
            });
        };
        session.run_scripted(1, |_| intent);
        let trace = session.fingerprint_hex();
        let dynamics = dynamics_digest(&session);
        let trace_diverged = trace != row.trace;
        let dynamics_diverged = dynamics != row.dynamics;
        if trace_diverged || dynamics_diverged {
            return Ok(Verdict::Execution {
                first_tick: row.tick,
                trace: trace_diverged.then(|| (row.trace.clone(), trace)),
                dynamics: dynamics_diverged.then(|| (row.dynamics.clone(), dynamics)),
            });
        }
    }

    Ok(Verdict::Match {
        build_version: report.build_version,
        revision_line: format!(
            "revision: commit={} tree={} provenance={}",
            report.commit, report.tree, report.provenance
        ),
        assets: report.assets.len(),
        ticks: report.total_ticks,
    })
}

/// Reads and ADMITS a package: the strict parse, then the
/// fail-closed admission checks in their fixed order — the format
/// version, the build identity and revision stamps, the asset name
/// safety (lexical then structural) and digests. This is the
/// verifier's own admission sequence, factored so the REPLAY-2 seek
/// verifier ([`crate::replay_checkpoint::verify_seek`]) runs the
/// IDENTICAL checks before any checkpoint is touched (the existing
/// divergence surface, shared verbatim — a pure code motion out of
/// [`verify_package`], whose verdicts are unchanged byte for byte).
///
/// # Errors
///
/// Only filesystem errors reaching the report itself; every
/// admission divergence the package carries is a [`Verdict`],
/// never an error.
pub(crate) fn load_and_admit(root: &Path) -> std::io::Result<Result<Report, Verdict>> {
    let text = std::fs::read_to_string(root.join(REPORT_FILE))?;
    let report = match parse_report(&text) {
        Ok(report) => report,
        Err(line) => {
            return Ok(Err(Verdict::Schema {
                detail: SchemaRefusal::Malformed { line },
            }));
        }
    };

    // Admission 1 — the format version.
    if report.format != REPORT_FORMAT_VERSION {
        return Ok(Err(Verdict::Schema {
            detail: SchemaRefusal::UnsupportedFormat {
                reported: report.format,
                supported: REPORT_FORMAT_VERSION,
            },
        }));
    }

    // Admission 2 — the build identity (version, digest tags) and
    // the revision stamps, each named on mismatch. The digests are
    // meaningless across builds; the refusal precedes replay.
    let checks: [(&'static str, String, String); 5] = [
        (
            "version",
            report.build_version.clone(),
            env!("CARGO_PKG_VERSION").to_owned(),
        ),
        (
            "trace-algo",
            report.trace_algo.clone(),
            TRACE_ALGO.to_owned(),
        ),
        (
            "dynamics-algo",
            report.dynamics_algo.clone(),
            DYNAMICS_ALGO.to_owned(),
        ),
        (
            "revision",
            report.commit.clone(),
            env!("S7_GIT_COMMIT").to_owned(),
        ),
        (
            "revision-tree",
            report.tree.clone(),
            env!("S7_GIT_DIRTY").to_owned(),
        ),
    ];
    // The provenance disclosure rides the same refusal class but
    // is checked last (a tree-status mismatch explains itself).
    for (field, reported, actual) in checks {
        if reported != actual {
            return Ok(Err(Verdict::Build {
                field,
                reported,
                actual,
            }));
        }
    }
    if report.provenance != env!("S7_GIT_PROVENANCE") {
        return Ok(Err(Verdict::Build {
            field: "revision-provenance",
            reported: report.provenance.clone(),
            actual: env!("S7_GIT_PROVENANCE").to_owned(),
        }));
    }

    // Admission 3 — the copied authorized assets. The name guard is
    // LEXICAL first (the path-escape refusal fires before any
    // filesystem read), then STRUCTURAL: no component of the path
    // inside the package may be a symlink — the verifier never
    // follows a link out of the package (review round 1, L1; the
    // lexical guard alone was not the whole contract).
    for asset in &report.assets {
        if !asset_name_is_safe(&asset.name) {
            return Ok(Err(Verdict::Schema {
                detail: SchemaRefusal::UnsafeAssetName {
                    name: asset.name.clone(),
                },
            }));
        }
        if !asset_path_has_no_symlinks(root, &asset.name) {
            return Ok(Err(Verdict::Schema {
                detail: SchemaRefusal::UnsafeAssetName {
                    name: format!("{} (a symlinked path is never followed)", asset.name),
                },
            }));
        }
    }
    for asset in &report.assets {
        let path = root.join(INPUTS_DIR).join(&asset.name);
        // EVERY read failure is a typed verdict (review round 1,
        // M2): a missing asset and an unreadable one are both
        // divergences the package carries — an I/O error never
        // escapes the verdict contract.
        let actual = match std::fs::read(&path) {
            Ok(bytes) => AssetActual::Digest(sha256_hex(&bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => AssetActual::Missing,
            Err(_) => AssetActual::Unreadable,
        };
        if actual != AssetActual::Digest(asset.sha256_hex.clone()) {
            return Ok(Err(Verdict::Asset {
                name: asset.name.clone(),
                expected: asset.sha256_hex.clone(),
                actual,
            }));
        }
    }

    Ok(Ok(report))
}
