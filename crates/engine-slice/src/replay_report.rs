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
//!   guard), the report file exceeds the ADOPTED 16 MiB ceiling (the
//!   bigzip D4 ruling — the handle's own metadata decides BEFORE any
//!   content is read), or a float word the report carries toward the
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

use std::io::Read as _;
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

/// The ADOPTED report ceiling (the bigzip handoff's D4 ruling,
/// 2026-12-20 — the L5(a) candidate ratified): a report over 16 MiB
/// refuses TYPED at BOTH doors — the writer never composes one past
/// it, the reader refuses on the one handle BEFORE any content is
/// read (the ratified checkpoint item-7 shape). The acceptance change
/// is RECORDED, never silent: a valid 16,790,733-byte
/// whitespace-expanded report passed before this ceiling (the ~250k
/// tick-row scale the inventory measured); the largest session-class
/// artifact in the control plane is 4.26 MB, so the ceiling sits ~2×
/// above the canonical record's own 13,540 B. Every refusal is the
/// additive [`SchemaRefusal::ReportOverCeiling`] class; the
/// existing failure classes (missing/io, malformed lines, the M1
/// count guard, non-UTF-8) are unchanged class-for-class.
pub const REPORT_MAX_BYTES: u64 = 16 * 1024 * 1024;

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
    /// The report file exceeds the ADOPTED ceiling
    /// ([`REPORT_MAX_BYTES`], the bigzip D4 ruling): refused on the
    /// one handle BEFORE any content is read (the file's own
    /// metadata decides — a padded or bloated report is never read
    /// or held). `len` is the refusing observation's length: the
    /// handle's own stat at the fast refusal, or the observed
    /// ceiling-plus-one read length when content outgrew the stat
    /// under the pinned handle. The acceptance change this adds (a
    /// valid over-ceiling report passed before) is recorded in
    /// DECISIONS — never silent.
    ReportOverCeiling { len: u64, max: u64 },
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
                    SchemaRefusal::ReportOverCeiling { len, max } => {
                        lines.push(format!(
                            "divergence report-over-ceiling len {len} max {max}"
                        ));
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
    sha256_hex_of_digest(&sha256::digest(bytes))
}

/// Lowercase hex of a 32-byte digest (the streaming asset door's
/// form — the same fixed-order lowercase encoding; the session's
/// generation identity shares it — one encoding, every door).
pub(crate) fn sha256_hex_of_digest(digest: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push(HEX[(byte >> 4) as usize] as char);
        hex.push(HEX[(byte & 0x0f) as usize] as char);
    }
    hex
}

/// The asset door's STREAMING digest (the D4 ruling's B2 — L6(a)
/// adopted: no cap, no acceptance change): the hand-rolled SHA-256's
/// EXISTING incremental API (`engine_core::sha256::Sha256`) fed in
/// fixed chunks. The digest VALUE is bit-identical to the whole-file
/// form (the same byte stream — the identity battery pins it at every
/// size, chunk boundaries included), so every accepted package's
/// verdict is unchanged byte for byte. The whole-file RESIDENCY is
/// removed: the admission's peak is the chunk + the report's own
/// footprint, flat in asset size (the 80 MiB rung still admits — the
/// ruling defers additional caps; existing admissible sizes stay).
///
/// # Errors
///
/// The file's own io errors — the caller maps them to the typed
/// verdict words EXACTLY as the whole-file form mapped them
/// (NotFound -> `Missing`; every other failure -> `Unreadable`, the
/// directory-standing-where-the-file-belongs class included: the
/// open succeeds on Linux and the first read refuses, mapping to the
/// same word as before).
fn stream_asset_digest(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha256::Sha256::new();
    let mut scratch = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut scratch)?;
        if read == 0 {
            break;
        }
        hasher.update(&scratch[..read]);
    }
    Ok(hasher.finish())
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
    write_report_bounded(root, &report)?;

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

/// The writer door's ceiling guard (the D4 ruling: the ceiling on
/// WRITER AND reader — the writer never composes a report past
/// [`REPORT_MAX_BYTES`], so it can never produce a package its own
/// reader would refuse). Typed io refusal BEFORE the file is opened
/// (the destination is never created on refusal — the ratified
/// publication law's shape).
///
/// # Errors
///
/// `InvalidData` when the composed report exceeds the ceiling; the
/// filesystem's own errors otherwise.
fn write_report_bounded(root: &Path, report: &str) -> std::io::Result<()> {
    let len = report.len() as u64;
    if len > REPORT_MAX_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "the composed report is {len} bytes — over the adopted \
                 {REPORT_MAX_BYTES}-byte ceiling (D4 ruling)"
            ),
        ));
    }
    std::fs::write(root.join(REPORT_FILE), report)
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

/// The report door's one-handle bounded read (the D4-adopted
/// [`REPORT_MAX_BYTES`] ceiling; the ratified checkpoint item-7
/// shape): `handle` is the ONE opened report file — its inode is
/// pinned for the read's whole lifetime, so a replacement of the path
/// cannot swap content under it — and `stat_len` is the length the
/// HANDLE's own metadata reported. THE FAST REFUSAL (the owner's
/// clause): a stat over the ceiling refuses typed WITHOUT reading —
/// the padded or bloated report is never read or held. THE READ'S HARD
/// CAP: the ceiling plus exactly one overflow byte — whose arrival
/// refuses at the OBSERVED read length (the file outgrew the stat
/// under the handle; the read consumed nothing past the cap). The
/// buffer grows only by bytes that actually arrive, never by an
/// unchecked length. The UTF-8 class is preserved: content under the
/// ceiling that is not valid UTF-8 is the read's own `InvalidData` io
/// error (the failure-class floor's class, unchanged).
fn read_report_bounded(
    handle: &mut std::fs::File,
    stat_len: u64,
) -> std::io::Result<Result<String, Verdict>> {
    let over = |len: u64| Verdict::Schema {
        detail: SchemaRefusal::ReportOverCeiling {
            len,
            max: REPORT_MAX_BYTES,
        },
    };
    if stat_len > REPORT_MAX_BYTES {
        return Ok(Err(over(stat_len)));
    }
    // The read's hard cap: the ceiling plus exactly one overflow byte
    // (const arithmetic — representable at 16 MiB + 1 on every
    // supported target; the checked convention the checkpoint door
    // carries, fail-closed if a future target's word cannot hold it).
    let Some(cap) = REPORT_MAX_BYTES
        .checked_add(1)
        .and_then(|cap| usize::try_from(cap).ok())
    else {
        return Ok(Err(over(stat_len)));
    };
    // The stat's pre-bound plus the overflow slot: unreachable past
    // the cap conversion (stat_len ≤ ceiling < cap), checked
    // regardless — fail closed, never an unchecked length.
    let Some(prebound) = stat_len
        .checked_add(1)
        .and_then(|bound| usize::try_from(bound).ok())
    else {
        return Ok(Err(over(stat_len)));
    };
    let mut bytes = Vec::with_capacity(prebound);
    let mut scratch = [0u8; 4096];
    let mut filled = 0usize;
    while filled < cap {
        let wants = (cap - filled).min(scratch.len());
        let read = handle.read(&mut scratch[..wants])?;
        if read == 0 {
            // EOF on the pinned inode: the file shrank under the stat
            // (or matched it exactly) — proceed with the prefix
            // actually present.
            break;
        }
        // Growth only by bytes that arrived, in exact increments: the
        // buffer's capacity never exceeds the cap.
        bytes.reserve_exact(read);
        bytes.extend_from_slice(&scratch[..read]);
        filled += read;
    }
    if filled == cap {
        // THE ONE EXTRA BYTE: content arrived past the ceiling — the
        // file outgrew the stat under the handle (or the stat
        // under-reported a stream). Refused at the observed read
        // length, the ceiling plus the one overflow byte.
        return Ok(Err(over(cap as u64)));
    }
    // The UTF-8 class, preserved: a non-UTF-8 report under the
    // ceiling is the read's own InvalidData (the door's io contract).
    let text = String::from_utf8(bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    Ok(Ok(text))
}

/// Reads and ADMITS a package: the one-handle ceiling read (the
/// D4-adopted [`REPORT_MAX_BYTES`], decided on the handle's own
/// metadata before any content), the strict parse, then the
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
/// admission divergence the package carries (including the adopted
/// ceiling refusal) is a [`Verdict`], never an error.
pub(crate) fn load_and_admit(root: &Path) -> std::io::Result<Result<Report, Verdict>> {
    let mut handle = std::fs::File::open(root.join(REPORT_FILE))?;
    let stat_len = handle.metadata()?.len();
    let text = match read_report_bounded(&mut handle, stat_len)? {
        Ok(text) => text,
        Err(verdict) => return Ok(Err(verdict)),
    };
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
        // escapes the verdict contract. The digest STREAMS (the D4
        // ruling's B2 — the whole file is never held; the error
        // classes map exactly as the whole-file form mapped them).
        let actual = match stream_asset_digest(&path) {
            Ok(digest) => AssetActual::Digest(sha256_hex_of_digest(&digest)),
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

// ------------------------------------------------------------------
// The L5/L6 measured inventory (the C4 charter, the owner's
// 2026-12-19 overnight handoff §4): the admission surfaces the
// ratified restore-limits proposal left as its follow-up duty —
// the report ingestion (`load_and_admit`'s whole-file read plus
// the strict parse) and the asset digest reads (the whole-file
// `fs::read` per manifest row) — measured across report lengths,
// asset sizes, and asset counts varied INDEPENDENTLY, with
// missing, malformed, truncated, and growing inputs witnessed.
// The battery measures and prints (bytes, cold/warm latency, the
// process peak); its ASSERTIONS pin the deterministic structure
// (the closed-form row arithmetic, the typed refusal classes, the
// whole-file coverage) — never a timing, never a pod-observational
// value. NO LIMIT IS IMPOSED here: the observed unbounded shapes
// (the whole-file read before the padded refusal, the uncapped
// asset read, the O(unrelated) listing) are measured as CURRENT
// TRUTH and returned as the proposal at
// `docs/engineering-excellence/L5L6-REPLAY-PACKAGE-LIMITS.md`;
// the RED commit `aa7c1435` holds the same shapes as the FAILING
// candidate-bound assertions (the teeth of the eventual ratified
// limits, re-derivable at that commit).
// ------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Instant;

    /// One scratch package root (removed on drop — nothing
    /// persists; the s6_soak convention).
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "replay-l5l6-{label}-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            ));
            std::fs::create_dir_all(&root).unwrap();
            Scratch(root)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The process's peak resident set (VmHWM where the OS exposes
    /// it — PRINT-ONLY, never asserted: pod-observational, the E2
    /// residency-witness law).
    fn vm_hwm_kib() -> Option<u64> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        status.lines().find_map(|line| {
            line.strip_prefix("VmHWM:").and_then(|rest| {
                rest.trim()
                    .strip_suffix("kB")
                    .and_then(|kib| kib.trim().parse::<u64>().ok())
            })
        })
    }

    /// Deterministic probe bytes for a synthetic asset (a fixed
    /// wrapping pattern — reproducible, no clocks, no RNG).
    fn probe_bytes(seed: u8, len: usize) -> Vec<u8> {
        (0..len)
            .map(|offset| seed.wrapping_add(offset as u8))
            .collect()
    }

    /// Writes `bytes` to `path` fully synced (the cold-measurement
    /// discipline: the file is on disk before the first read).
    fn write_synced(path: &Path, bytes: &[u8]) {
        use std::io::Write;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut file = std::fs::File::create(path).unwrap();
        file.write_all(bytes).unwrap();
        file.sync_all().unwrap();
    }

    /// The median of an odd-length sample set (the warm-latency
    /// statistic; the max rides the printed row as the observed
    /// tail).
    fn median_of(samples: &mut [u128]) -> u128 {
        samples.sort_unstable();
        samples[samples.len() / 2]
    }

    /// The digit count of `n` in decimal (the tick-row closed
    /// form's only variable).
    fn digits_of(mut n: u64) -> u64 {
        let mut digits = 1;
        while n >= 10 {
            n /= 10;
            digits += 1;
        }
        digits
    }

    /// The snapshot row every synthetic package carries (the f32
    /// bit-pattern form: three zero-translation axes — finite by
    /// construction, the R02 admission's floor).
    const SNAPSHOT_ROW: &str = "snapshot: crate-translation 00000000 00000000 00000000\n";

    /// The report's exact byte closed form, derived from the format
    /// spec: the fixed head, `asset: ` + name + ` sha256=` + 64
    /// hex + newline per manifest row, the snapshot row, one
    /// segment row, `56 + digits(t)` per tick row (`tick: ` +
    /// number + ` trace=` + 16 + ` dynamics=` + 16 + newline), and
    /// the pad row when one is streamed. Asserted against the file
    /// on disk — the arithmetic a future limit's compatibility
    /// argument stands on.
    fn expected_report_len(ticks: u64, assets: &[(&str, usize)], pad_len: usize) -> usize {
        let head = format!(
            "postrust-replay-report\nformat: {REPORT_FORMAT_VERSION}\n\
             build: engine-slice/{}\n{}\n\
             cadence: scripted hz={}\ntrace-algo: {TRACE_ALGO}\n\
             dynamics-algo: {DYNAMICS_ALGO}\ntotal-ticks: {ticks}\n",
            env!("CARGO_PKG_VERSION"),
            revision_line(),
            crate::player_demo::DEMO_TICK_HZ
        )
        .len();
        let mut total = head;
        for (name, _) in assets {
            total += "asset: ".len() + name.len() + " sha256=".len() + 64 + 1;
        }
        total += SNAPSHOT_ROW.len();
        total += segment_line(ticks, intent(0, 0, false, false)).len();
        for tick in 1..=ticks {
            total += (56 + digits_of(tick)) as usize;
        }
        if pad_len > 0 {
            total += "pad: ".len() + pad_len + 1;
        }
        total
    }

    /// Synthesizes one ADMISSIBLE package for the inventory: this
    /// build's GENUINE stamps (the recorder's own `revision_line`),
    /// `ticks` shape-valid fake tick rows, `assets` written under
    /// `inputs/` with their true digests in the manifest, and
    /// `pad_len` bytes of trailing junk past the tick table. The
    /// admission ladder passes exactly as the recorder's own
    /// package would (the digests are real, the stamps genuine);
    /// the tick rows are fakes the REPLAY would refuse at tick 1 —
    /// this battery measures the admission surfaces, never the
    /// replay. The pad is STREAMED to the file in fixed chunks —
    /// the synthesis never holds it whole, so the only whole-file
    /// allocation at these sizes is the LOAD's own read (the
    /// measurement's isolation discipline). Returns the report's
    /// byte length.
    fn synth_package(root: &Path, ticks: u64, assets: &[(&str, usize)], pad_len: usize) -> usize {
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
        report.push_str(&format!("total-ticks: {ticks}\n"));
        for (name, size) in assets {
            let bytes = probe_bytes(name.len() as u8, *size);
            write_synced(&root.join(INPUTS_DIR).join(name), &bytes);
            report.push_str(&format!("asset: {name} sha256={}\n", sha256_hex(&bytes)));
        }
        report.push_str(SNAPSHOT_ROW);
        report.push_str(&segment_line(ticks, intent(0, 0, false, false)));
        for tick in 1..=ticks {
            report.push_str(&format!(
                "tick: {tick} trace=0123456789abcdef dynamics=fedcba9876543210\n"
            ));
        }
        if pad_len == 0 {
            write_synced(&root.join(REPORT_FILE), report.as_bytes());
            return report.len();
        }
        // The streamed pad: one giant trailing line (any line past
        // the tick table is the same typed refusal; the streaming
        // keeps the synthesis's own peak at one chunk).
        use std::io::Write;
        let mut file = std::fs::File::create(root.join(REPORT_FILE)).unwrap();
        file.write_all(report.as_bytes()).unwrap();
        file.write_all(b"pad: ").unwrap();
        let chunk = [b'a'; 1 << 20];
        let mut remaining = pad_len;
        while remaining > 0 {
            let take = remaining.min(chunk.len());
            file.write_all(&chunk[..take]).unwrap();
            remaining -= take;
        }
        file.write_all(b"\n").unwrap();
        file.sync_all().unwrap();
        report.len() + "pad: ".len() + pad_len + 1
    }

    /// THE REPORT-INGESTION LADDER: the admission cost of the
    /// report itself, measured across a 100× length range with
    /// every other dimension FIXED (one 64 KiB asset, no pad) —
    /// bytes, cold (first read after the synced write) and warm
    /// (median of seven) latency, and the process peak printed per
    /// rung. The closed-form row arithmetic and the deterministic
    /// re-parse equality are ASSERTED; the growing-input behavior
    /// (the same root rewritten at twice the ticks re-admits) is
    /// witnessed at the ladder's top. Cold means first-touch in
    /// this process on a freshly synced file — the pod cannot force
    /// a page-cache eviction (the disclosed observational limit;
    /// the warm median is the steady-state statistic).
    #[test]
    fn the_report_ingestion_ladder_is_measured() {
        for &ticks in &[210u64, 2_100, 21_000] {
            let root = Scratch::new("ingest");
            let assets = [("probe/asset.bin", 65_536usize)];
            let report_len = synth_package(root.path(), ticks, &assets, 0);
            assert_eq!(
                report_len,
                expected_report_len(ticks, &assets, 0),
                "the report's bytes follow the format's closed form"
            );
            assert_eq!(
                std::fs::metadata(root.path().join(REPORT_FILE))
                    .unwrap()
                    .len() as usize,
                report_len,
                "the file on disk carries exactly the composed bytes"
            );

            let hwm_before = vm_hwm_kib();
            let started = Instant::now();
            let first = load_and_admit(root.path()).unwrap();
            let cold_ns = started.elapsed().as_nanos();
            let hwm_after = vm_hwm_kib();
            let first = first.expect("the synthetic package admits (real digests, genuine stamps)");
            let second = load_and_admit(root.path())
                .unwrap()
                .expect("the second load admits too");
            assert_eq!(
                first, second,
                "two loads of the same report parse byte-equal (the determinism floor)"
            );
            let mut warm = [0u128; 7];
            for sample in &mut warm {
                let started = Instant::now();
                let _ = load_and_admit(root.path()).unwrap();
                *sample = started.elapsed().as_nanos();
            }
            let warm_median = median_of(&mut warm);
            println!(
                "L5 report-ingest ladder: ticks={ticks} bytes={report_len} \
                 cold={cold_ns}ns warm-median={warm_median}ns \
                 warm-per-row={}ns hwm {hwm_before:?} -> {hwm_after:?} KiB",
                warm_median / ticks as u128
            );
        }

        // THE GROWING INPUT: the same root rewritten at twice the
        // ladder's top ticks re-admits — the read takes whatever
        // length is present at call time, whole (the measured
        // current truth; no bound exists).
        let root = Scratch::new("growing");
        let assets = [("probe/asset.bin", 65_536usize)];
        synth_package(root.path(), 21_000, &assets, 0);
        let short_started = Instant::now();
        let short = load_and_admit(root.path()).unwrap();
        let short_ns = short_started.elapsed().as_nanos();
        assert!(short.is_ok(), "the 21,000-tick package admits");
        synth_package(root.path(), 42_000, &assets, 0);
        let long_started = Instant::now();
        let long = load_and_admit(root.path()).unwrap();
        let long_ns = long_started.elapsed().as_nanos();
        assert!(long.is_ok(), "the grown 42,000-tick package admits");
        println!(
            "L5 growing input: 21,000 ticks -> {short_ns}ns, grown to 42,000 \
             -> {long_ns}ns (the read follows the file's present length)"
        );
    }

    /// THE PADDED REPORT (the L5 inventory's shape, kept as the
    /// UNDER-CEILING floor): a valid 210-row report padded to 8 MiB
    /// past the tick table refuses TYPED at the first trailing line —
    /// the pad sits UNDER the adopted 16 MiB ceiling, so the read
    /// happens (measured: the process peak's rise across the load,
    /// printed) and the strict parse fails closed on the pad line
    /// (asserted, with its line number and reason). The class floor
    /// is preserved unchanged by the ceiling door; the OVER-ceiling
    /// shapes (including this file's at 16 MiB + 1) refuse the
    /// ceiling class BEFORE any read — the matrix test carries them.
    #[test]
    fn a_padded_report_refuses_typed_after_a_whole_file_read() {
        let root = Scratch::new("padded");
        let assets = [("probe/asset.bin", 65_536usize)];
        let pad_len = 8 * 1024 * 1024;
        let report_len = synth_package(root.path(), 210, &assets, pad_len);
        assert_eq!(
            report_len,
            expected_report_len(210, &assets, pad_len),
            "the padded report's bytes follow the closed form"
        );
        let lines_before_pad = std::fs::read_to_string(root.path().join(REPORT_FILE))
            .unwrap()
            .lines()
            .count();
        let hwm_before = vm_hwm_kib();
        let started = Instant::now();
        let verdict = load_and_admit(root.path())
            .unwrap()
            .expect_err("the padded report refuses at admission");
        let cold_ns = started.elapsed().as_nanos();
        let hwm_after = vm_hwm_kib();
        match verdict {
            Verdict::Schema {
                detail: SchemaRefusal::Malformed { line },
            } => {
                assert_eq!(
                    line.line_number, lines_before_pad,
                    "the refusal names the first line past the tick table"
                );
                assert!(
                    line.reason.contains("past the tick table"),
                    "the refusal is the trailing-line class: {}",
                    line.reason
                );
            }
            other => panic!("the trailing pad refuses as Schema, not {other:?}"),
        }
        let mut warm = [0u128; 3];
        for sample in &mut warm {
            let started = Instant::now();
            let _ = load_and_admit(root.path()).unwrap();
            *sample = started.elapsed().as_nanos();
        }
        println!(
            "L5 padded report: bytes={report_len} cold={cold_ns}ns \
             warm-median={}ns hwm {hwm_before:?} -> {hwm_after:?} KiB (the \
             whole file is read and held before the typed refusal)",
            median_of(&mut warm)
        );
    }

    /// THE ASSET-DIGEST LADDER: the admission cost of the asset
    /// reads, measured across SIZES (64 KiB → 80 MiB, one asset,
    /// the report's own bytes byte-identical across the size rungs
    /// — the independence proof; the rungs ascend so each leg's
    /// process-peak rise is visible against the monotone VmHWM)
    /// and COUNTS (1 → 256 assets of 4 KiB). NO PER-FILE CAP EXISTS
    /// BY THE RULING (the D4 ruling's B2 defers additional caps;
    /// existing admissible sizes stay) — the 80 MiB rung (past the
    /// PRCOOK02-consistent candidate) streams and ADMITS, measured as
    /// current truth (the original inventory's RED commit `aa7c1435`
    /// held this shape's failing assertion for the deferred cap). The
    /// whole-file coverage is PROVEN deterministically (a flipped
    /// LAST byte refuses the digest — a partial read could not see
    /// it). The measurements print; the coverage and independence
    /// bite.
    #[test]
    fn the_asset_digest_ladder_is_measured_and_covers_every_byte() {
        // The warm-sample policy: seven below a MiB, three through
        // 32 MiB, one past it (the rung's cost class keeps the
        // battery's wall time bounded; the printed row carries the
        // sample count).
        let warm_samples = |size: usize| {
            if size < 1 << 20 {
                7
            } else if size <= 32 << 20 {
                3
            } else {
                1
            }
        };
        let mut first_report_len = None;
        for &size in &[65_536usize, 1 << 20, 8 << 20, 32 << 20, 80 << 20] {
            let root = Scratch::new("asset-size");
            let assets = [("probe/asset.bin", size)];
            let report_len = synth_package(root.path(), 210, &assets, 0);
            if let Some(previous) = first_report_len {
                assert_eq!(
                    report_len, previous,
                    "the report's bytes are identical across asset-size rungs \
                     (the dimensions vary independently)"
                );
            } else {
                first_report_len = Some(report_len);
            }
            let hwm_before = vm_hwm_kib();
            let started = Instant::now();
            let admitted = load_and_admit(root.path()).unwrap();
            let cold_ns = started.elapsed().as_nanos();
            let hwm_after = vm_hwm_kib();
            assert!(admitted.is_ok(), "the true digest admits the asset");
            let samples = warm_samples(size);
            let mut warm = vec![0u128; samples];
            for sample in &mut warm {
                let started = Instant::now();
                let _ = load_and_admit(root.path()).unwrap();
                *sample = started.elapsed().as_nanos();
            }
            let warm_median = median_of(&mut warm);
            println!(
                "L6 asset-size ladder: size={size} B cold={cold_ns}ns \
                 warm-median={warm_median}ns (of {samples}) warm-per-MiB={}ns \
                 hwm {hwm_before:?} -> {hwm_after:?} KiB",
                warm_median * 1_048_576 / size.max(1) as u128
            );
        }

        for &count in &[1usize, 16, 256] {
            let root = Scratch::new("asset-count");
            let names: Vec<String> = (0..count)
                .map(|index| format!("probe/asset-{index:03}.bin"))
                .collect();
            let assets: Vec<(&str, usize)> =
                names.iter().map(|name| (name.as_str(), 4_096)).collect();
            synth_package(root.path(), 210, &assets, 0);
            let started = Instant::now();
            let admitted = load_and_admit(root.path()).unwrap();
            let cold_ns = started.elapsed().as_nanos();
            assert!(admitted.is_ok(), "every true digest admits");
            let mut warm = [0u128; 7];
            for sample in &mut warm {
                let started = Instant::now();
                let _ = load_and_admit(root.path()).unwrap();
                *sample = started.elapsed().as_nanos();
            }
            let warm_median = median_of(&mut warm);
            println!(
                "L6 asset-count ladder: count={count} x 4,096 B cold={cold_ns}ns \
                 warm-median={warm_median}ns warm-per-asset={}ns",
                warm_median / count as u128
            );
        }

        // THE WHOLE-FILE COVERAGE TEETH: flip the LAST byte of an
        // 8 MiB asset — the digest mismatch refuses typed with the
        // flipped bytes' own digest (proof the read covers every
        // byte; a truncated read could not see the last one).
        let root = Scratch::new("asset-flip");
        let assets = [("probe/asset.bin", 8 << 20)];
        synth_package(root.path(), 210, &assets, 0);
        let path = root.path().join(INPUTS_DIR).join("probe/asset.bin");
        let original = std::fs::read(&path).unwrap();
        let mut flipped = original.clone();
        let last = flipped.len() - 1;
        flipped[last] = flipped[last].wrapping_add(1);
        write_synced(&path, &flipped);
        let verdict = load_and_admit(root.path())
            .unwrap()
            .expect_err("the flipped last byte refuses the digest");
        match verdict {
            Verdict::Asset {
                name,
                expected,
                actual,
            } => {
                assert_eq!(name, "probe/asset.bin");
                assert_eq!(
                    expected,
                    sha256_hex(&original),
                    "the manifest carries the original bytes' digest"
                );
                assert_eq!(
                    actual,
                    AssetActual::Digest(sha256_hex(&flipped)),
                    "the refusal carries the flipped bytes' own digest — the \
                     read covered the file's last byte"
                );
            }
            other => panic!("the flipped byte refuses as Asset, not {other:?}"),
        }
    }

    /// THE FAILURE-CLASS FLOOR (the proposal's compatibility
    /// argument): a missing report is the io error the door's own
    /// contract names; a malformed mid-table row and a truncated
    /// tick table refuse typed naming the exact line; a non-UTF-8
    /// report is the read's own InvalidData; a missing, unreadable,
    /// or digest-mismatched asset is the typed Asset verdict with
    /// its actual word. Every class asserted exactly — the ladder
    /// the ratified limits must keep class-for-class.
    #[test]
    fn the_inventory_failure_classes_are_typed_and_preserved() {
        // A missing report: the package is not a report (the door's
        // own contract — an io error, not a verdict).
        let root = Scratch::new("missing-report");
        let error = load_and_admit(root.path()).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);

        // A malformed mid-table row: the strict parse names the
        // line and the field.
        let root = Scratch::new("malformed-row");
        let assets = [("probe/asset.bin", 4_096usize)];
        synth_package(root.path(), 210, &assets, 0);
        let text = std::fs::read_to_string(root.path().join(REPORT_FILE)).unwrap();
        let doctored = text.replacen(" trace=", " trac=", 1);
        assert_ne!(text, doctored, "the doctoring found its target");
        write_synced(&root.path().join(REPORT_FILE), doctored.as_bytes());
        let verdict = load_and_admit(root.path())
            .unwrap()
            .expect_err("the malformed row refuses");
        match verdict {
            Verdict::Schema {
                detail: SchemaRefusal::Malformed { line },
            } => {
                assert_eq!(
                    line.line_number,
                    text.lines()
                        .take_while(|line| !line.starts_with("tick: 1 "))
                        .count()
                        + 1,
                    "the refusal names the doctored row's own line"
                );
                assert!(
                    line.reason.contains("trace"),
                    "the refusal names the missing field: {}",
                    line.reason
                );
            }
            other => panic!("the malformed row refuses as Schema, not {other:?}"),
        }

        // A truncated tick table: cut at a row boundary — the M1
        // count guard refuses the total-ticks CLAIM against the
        // remaining lines BEFORE any row is parsed or the tick
        // vector is reserved (the existing typed refusal, naming
        // the claim's own line).
        let root = Scratch::new("truncated");
        synth_package(root.path(), 210, &assets, 0);
        let text = std::fs::read_to_string(root.path().join(REPORT_FILE)).unwrap();
        let cut = text
            .lines()
            .take_while(|line| !line.starts_with("tick: 106 "))
            .count();
        let truncated: String = text.lines().take(cut).collect::<Vec<_>>().join("\n");
        write_synced(&root.path().join(REPORT_FILE), truncated.as_bytes());
        let verdict = load_and_admit(root.path())
            .unwrap()
            .expect_err("the truncated table refuses");
        match verdict {
            Verdict::Schema {
                detail: SchemaRefusal::Malformed { line },
            } => {
                // The total-ticks line's own 1-based number (the
                // claim the guard refuses).
                assert_eq!(line.line_number, 8);
                assert!(
                    line.reason
                        .contains("the total tick count exceeds the report's remaining lines"),
                    "the refusal names the over-claimed total: {}",
                    line.reason
                );
            }
            other => panic!("the truncation refuses as Schema, not {other:?}"),
        }

        // A non-UTF-8 report: the whole-file read's own InvalidData
        // (the current class — witnessed for the inventory).
        let root = Scratch::new("non-utf8");
        synth_package(root.path(), 210, &assets, 0);
        let mut bytes = std::fs::read(root.path().join(REPORT_FILE)).unwrap();
        bytes[64] = 0xff;
        write_synced(&root.path().join(REPORT_FILE), &bytes);
        let error = load_and_admit(root.path()).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);

        // A missing asset: the typed Missing word.
        let root = Scratch::new("asset-missing");
        synth_package(root.path(), 210, &[("probe/gone.bin", 4_096)], 0);
        std::fs::remove_file(root.path().join(INPUTS_DIR).join("probe/gone.bin")).unwrap();
        let verdict = load_and_admit(root.path())
            .unwrap()
            .expect_err("the missing asset refuses");
        assert_eq!(
            verdict,
            Verdict::Asset {
                name: "probe/gone.bin".to_owned(),
                expected: sha256_hex(&probe_bytes(b"probe/gone.bin".len() as u8, 4_096)),
                actual: AssetActual::Missing,
            }
        );

        // An unreadable asset (a directory standing where the file
        // belongs): the typed Unreadable word.
        let root = Scratch::new("asset-unreadable");
        synth_package(root.path(), 210, &[("probe/blocked.bin", 4_096)], 0);
        let blocked = root.path().join(INPUTS_DIR).join("probe/blocked.bin");
        std::fs::remove_file(&blocked).unwrap();
        std::fs::create_dir(&blocked).unwrap();
        let verdict = load_and_admit(root.path())
            .unwrap()
            .expect_err("the unreadable asset refuses");
        assert!(matches!(
            verdict,
            Verdict::Asset {
                actual: AssetActual::Unreadable,
                ..
            }
        ));
    }

    /// THE SEEK'S REPEATED PACKAGE WORK (the C2 bridge
    /// measurement): every `verify_seek` re-runs the WHOLE
    /// admission this battery measures — the report read, the
    /// strict parse, EVERY asset digest — and re-enumerates the
    /// checkpoint directory, before any anchor is touched. Measured
    /// on the genuine canonical package (a deterministic Match seek
    /// to 200 from the retained boundary 180) across an injected
    /// foreign population, and on a synthetic package whose ONE
    /// asset varies 64 KiB → 32 MiB (the asset re-hash share of
    /// every seek). The verdicts are asserted; the costs print (the
    /// repeated-work inventory the timeline design must not
    /// multiply).
    #[test]
    fn the_seek_repeats_the_whole_admission_per_call() {
        use crate::replay_checkpoint::{CHECKPOINT_DIR, SeekVerdict, verify_seek};

        // The genuine package: the seek to 200 anchors at the
        // retained boundary 180 and replays 20 rows — Match.
        let root = Scratch::new("seek-genuine");
        record_canonical_package(root.path()).expect("the canonical package records");
        let verdict = verify_seek(root.path(), 200).expect("the package reads");
        match &verdict {
            SeekVerdict::Match {
                sought_tick,
                from_checkpoint,
                replayed_ticks,
                ..
            } => {
                assert_eq!(*sought_tick, 200);
                assert_eq!(*from_checkpoint, 180, "the nearest retained boundary");
                assert_eq!(*replayed_ticks, 20);
            }
            other => panic!("the genuine seek matches (got {:?})", other.output_lines()),
        }
        let mut warm = [0u128; 7];
        for sample in &mut warm {
            let started = Instant::now();
            let _ = verify_seek(root.path(), 200).unwrap();
            *sample = started.elapsed().as_nanos();
        }
        let genuine_median = median_of(&mut warm);

        // The same seek with 2,000 unrelated entries injected into
        // the checkpoint directory (the enumeration share of every
        // seek — the listing re-walks the population per call).
        let dir = root.path().join(CHECKPOINT_DIR);
        for index in 0..2_000 {
            std::fs::write(dir.join(format!("foreign-{index}.txt")), b"unrelated").unwrap();
        }
        let verdict = verify_seek(root.path(), 200).expect("the crowded package reads");
        assert_eq!(
            verdict.exit_code(),
            0,
            "the foreign entries never enter the seek"
        );
        let mut warm = [0u128; 7];
        for sample in &mut warm {
            let started = Instant::now();
            let _ = verify_seek(root.path(), 200).unwrap();
            *sample = started.elapsed().as_nanos();
        }
        let crowded_median = median_of(&mut warm);

        // The synthetic package: the admission's asset share, at
        // 64 KiB and 32 MiB (the report is shape-valid fakes; the
        // seek diverges at the first replayed tick — AFTER the
        // whole admission ran, which is the measured surface).
        let mut small_median = 0u128;
        let mut large_median = 0u128;
        for &(size, is_large) in &[(65_536usize, false), (32 << 20, true)] {
            let root = Scratch::new("seek-synth");
            let assets = [("probe/asset.bin", size)];
            synth_package(root.path(), 210, &assets, 0);
            let verdict = verify_seek(root.path(), 100).unwrap();
            match &verdict {
                SeekVerdict::Execution { first_tick, .. } => {
                    assert_eq!(*first_tick, 1, "the fake digests diverge at tick 1");
                }
                other => panic!(
                    "the synthetic seek diverges at the first replayed tick \
                     (got {:?})",
                    other.output_lines()
                ),
            }
            let mut warm = [0u128; 3];
            for sample in &mut warm {
                let started = Instant::now();
                let _ = verify_seek(root.path(), 100).unwrap();
                *sample = started.elapsed().as_nanos();
            }
            if is_large {
                large_median = median_of(&mut warm);
            } else {
                small_median = median_of(&mut warm);
            }
        }
        println!(
            "L5 seek repeated-work: genuine-seek warm-median={genuine_median}ns; \
             +2,000 foreign entries -> {crowded_median}ns; synthetic admission \
             64 KiB asset -> {small_median}ns vs 32 MiB asset -> {large_median}ns \
             (every seek re-reads the report, re-hashes every asset, and \
             re-walks the checkpoint directory)"
        );
    }

    // ------------------------------------------------------------------
    // LANE B (the bigzip handoff's D4+D5 charter) — the ADOPTED-ruling
    // RED candidates: failing-at-this-tree controls landed FIRST (the
    // #321 RED-first precedent), converted to their final current-truth
    // assertions by each item's landing. B1 = the 16 MiB report ceiling
    // (the D4 ruling's acceptance change recorded with them); B2 = the
    // streaming digest (no acceptance change).
    // ------------------------------------------------------------------

    /// Whitespace-expands the synthesized 210-row report to EXACTLY
    /// `target_len` bytes: the tick numbers take leading zeros (a
    /// `u64::from_str`-admitted padding — the rows stay semantically
    /// identical, the parse stays valid end to end), the extra zeros
    /// distributed deterministically across the tick rows. The
    /// desktop's passing-before figure (16,790,733 B = 16 MiB +
    /// 13,517) is synthesized here at the record's own size — the
    /// D4 ruling's acceptance-change witness.
    fn whitespace_expand_report_to(root: &Path, target_len: usize) -> usize {
        let text = std::fs::read_to_string(root.join(REPORT_FILE)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let base = text.len();
        assert!(
            target_len > base,
            "the expansion target must exceed the base report"
        );
        let mut is_tick = vec![false; lines.len()];
        let mut tick_rows = 0usize;
        for (index, line) in lines.iter().enumerate() {
            if line.starts_with("tick: ") {
                is_tick[index] = true;
                tick_rows += 1;
            }
        }
        assert!(tick_rows > 0, "the synthesized report carries tick rows");
        let pad = target_len - base;
        let per = pad / tick_rows;
        let rem = pad % tick_rows;
        let mut out = String::with_capacity(target_len);
        let mut tick_ordinal = 0usize;
        for (index, line) in lines.iter().enumerate() {
            if is_tick[index] {
                let rest = &line["tick: ".len()..];
                let split = rest
                    .find(' ')
                    .expect("the tick row carries its trace field");
                let (number, tail) = (&rest[..split], &rest[split..]);
                out.push_str("tick: ");
                for _ in 0..per + usize::from(tick_ordinal < rem) {
                    out.push('0');
                }
                out.push_str(number);
                out.push_str(tail);
                tick_ordinal += 1;
            } else {
                out.push_str(line);
            }
            out.push('\n');
        }
        std::fs::write(root.join(REPORT_FILE), out.as_bytes()).unwrap();
        assert_eq!(
            out.len(),
            target_len,
            "the expansion lands on the exact byte target"
        );
        out.len()
    }

    /// THE ADOPTED CEILING'S MATRIX (the D4 ruling's five witnesses):
    /// the exact edge (16 MiB admits — the ceiling counts BYTES, so a
    /// report of many SHORT lines at the scale composes fine), one
    /// over (typed [`SchemaRefusal::ReportOverCeiling`] naming its
    /// evidence), the RECORD's own size (the 16,790,733-B
    /// whitespace-expanded report that passed before — the recorded
    /// acceptance change), and the error PRIORITY (the handle's own
    /// stat decides BEFORE any content: an over-ceiling report refuses
    /// the ceiling class even when its content is malformed or
    /// non-UTF-8 — no line information is ever read for it).
    #[test]
    fn the_adopted_ceiling_matrix_covers_edge_one_over_and_priority() {
        // THE EXACT EDGE: 16 MiB exactly admits (a valid report at the
        // ceiling's own boundary).
        let root = Scratch::new("ceiling-edge");
        let assets = [("probe/asset.bin", 65_536usize)];
        synth_package(root.path(), 210, &assets, 0);
        let len = whitespace_expand_report_to(root.path(), REPORT_MAX_BYTES as usize);
        assert_eq!(len, REPORT_MAX_BYTES as usize);
        let admitted = load_and_admit(root.path()).unwrap();
        assert!(
            admitted.is_ok(),
            "the exact-edge report (16 MiB) admits: {admitted:?}"
        );

        // ONE OVER + THE RECORD'S SIZE: typed refusal at the ceiling,
        // the accepting observation naming its evidence.
        for &target in &[
            REPORT_MAX_BYTES + 1,
            16 * 1024 * 1024 + 13_517, // the desktop's passing-before figure
        ] {
            let root = Scratch::new("ceiling-over");
            synth_package(root.path(), 210, &assets, 0);
            whitespace_expand_report_to(root.path(), target as usize);
            let verdict = load_and_admit(root.path())
                .unwrap()
                .expect_err("one byte over the ceiling refuses typed");
            assert_eq!(
                verdict,
                Verdict::Schema {
                    detail: SchemaRefusal::ReportOverCeiling {
                        len: target,
                        max: REPORT_MAX_BYTES,
                    },
                },
                "the refusal is the ceiling class at size {target}, naming len and max"
            );
            assert_eq!(verdict.exit_code(), 3, "the class is the Schema family");
        }

        // MANY SHORT LINES: the ceiling counts bytes, not lines — a
        // report composed of far more SHORT rows than the canonical's
        // 210 (100,000 tick rows ≈ 5.6 MB, well under the ceiling)
        // parses and admits untouched.
        let root = Scratch::new("ceiling-many-short");
        let assets = [("probe/asset.bin", 65_536usize)];
        synth_package(root.path(), 100_000, &assets, 0);
        let admitted = load_and_admit(root.path()).unwrap();
        let report = admitted.expect("the many-short-lines report admits");
        assert_eq!(report.total_ticks, 100_000);

        // ERROR PRIORITY: the stat decides before any content — an
        // over-ceiling report whose content is a malformed trailing
        // line refuses the CEILING class (never the line class), and
        // an over-ceiling NON-UTF-8 report refuses the ceiling class
        // (never the io InvalidData class): the content is never read.
        let root = Scratch::new("ceiling-priority");
        let report_len = synth_package(root.path(), 210, &assets, 0);
        let pad_len = (REPORT_MAX_BYTES + 1) as usize - report_len - 6;
        synth_package(root.path(), 210, &assets, pad_len);
        let verdict = load_and_admit(root.path())
            .unwrap()
            .expect_err("the over-ceiling malformed-pad refuses");
        assert!(
            matches!(
                verdict,
                Verdict::Schema {
                    detail: SchemaRefusal::ReportOverCeiling { .. }
                }
            ),
            "the ceiling class precedes the content class: {verdict:?}"
        );
        let root = Scratch::new("ceiling-priority-nonutf8");
        let report_len = synth_package(root.path(), 210, &assets, 0);
        let target = REPORT_MAX_BYTES + 1;
        let pad_len = target as usize - report_len - 6;
        synth_package(root.path(), 210, &assets, pad_len);
        let mut bytes = std::fs::read(root.path().join(REPORT_FILE)).unwrap();
        bytes[64] = 0xff;
        write_synced(&root.path().join(REPORT_FILE), &bytes);
        let verdict = load_and_admit(root.path())
            .unwrap()
            .expect_err("the over-ceiling non-UTF-8 report refuses");
        assert!(
            matches!(
                verdict,
                Verdict::Schema {
                    detail: SchemaRefusal::ReportOverCeiling { .. }
                }
            ),
            "the ceiling class precedes the io class: {verdict:?}"
        );
    }

    /// THE READ IS BOUNDED AT THE CEILING ON ONE HANDLE (the ratified
    /// checkpoint item-7 shape at the report door — the B1 teeth,
    /// converted from the RED candidate): the fast refusal reads NO
    /// content (the process peak stays flat — measured, not asserted
    /// as a VmHWM value), and the file that outgrew its stat under
    /// the handle is refused at the OBSERVED length (the ceiling plus
    /// the one overflow byte) — the growth arm driven directly on the
    /// door's own reader with an under-reporting stat, deterministically.
    #[test]
    fn the_report_read_is_bounded_at_the_ceiling_on_one_handle() {
        let root = Scratch::new("bounded-read");
        let assets = [("probe/asset.bin", 65_536usize)];
        let report_len = synth_package(root.path(), 210, &assets, 0);
        let target = REPORT_MAX_BYTES + 1;
        let pad_len = target as usize - report_len - 6;
        let total = synth_package(root.path(), 210, &assets, pad_len);
        assert_eq!(total as u64, target, "the file is exactly one byte over");

        let hwm_before = vm_hwm_kib();
        let started = Instant::now();
        let (verdict, peak) =
            crate::test_allocations::measure_peak(|| load_and_admit(root.path()).unwrap());
        let cold_ns = started.elapsed().as_nanos();
        let hwm_after = vm_hwm_kib();
        assert_eq!(
            verdict.expect_err("the one-over file refuses typed"),
            Verdict::Schema {
                detail: SchemaRefusal::ReportOverCeiling {
                    len: target,
                    max: REPORT_MAX_BYTES,
                },
            },
            "the fast refusal names the observed length"
        );
        assert!(
            peak < 2 * 1024 * 1024,
            "the refusal allocates no content — the handle decides \
             before the read (peak {peak} B; VmHWM {hwm_before:?} -> {hwm_after:?} KiB)"
        );
        println!(
            "B1 bounded report read: file={target} B cold={cold_ns}ns peak={peak} B \
             hwm {hwm_before:?} -> {hwm_after:?} KiB (the fast refusal never reads)"
        );

        // THE GROWTH ARM, driven on the door's own reader: a file
        // carrying ceiling + 100 bytes under a stat that reported the
        // ceiling (the exact shape growth-under-the-handle produces —
        // the stat under-reports, the content outgrew it): refused at
        // the OBSERVED length, the ceiling plus the one overflow byte.
        let mut file = std::fs::File::open(root.path().join(REPORT_FILE)).unwrap();
        let growth = read_report_bounded(&mut file, REPORT_MAX_BYTES);
        assert_eq!(
            growth
                .unwrap()
                .expect_err("the outgrown stat refuses at the cap"),
            Verdict::Schema {
                detail: SchemaRefusal::ReportOverCeiling {
                    len: REPORT_MAX_BYTES + 1,
                    max: REPORT_MAX_BYTES,
                },
            },
            "the observed length is the ceiling plus the one overflow byte"
        );

        // THE EXACT FIT: a file of exactly the ceiling reads whole.
        let root = Scratch::new("bounded-exact");
        synth_package(root.path(), 210, &assets, 0);
        let len = whitespace_expand_report_to(root.path(), REPORT_MAX_BYTES as usize);
        let mut file = std::fs::File::open(root.path().join(REPORT_FILE)).unwrap();
        let fit = read_report_bounded(&mut file, len as u64).unwrap();
        assert!(fit.is_ok(), "the exact-fit report reads whole");
        assert_eq!(fit.unwrap().len(), REPORT_MAX_BYTES as usize);
    }

    /// THE WRITER DOOR (the D4 ruling: the ceiling on writer AND
    /// reader): the writer never composes a report past the adopted
    /// ceiling — typed `InvalidData` refusal BEFORE the destination
    /// is opened (the ratified publication law's shape: the file is
    /// never created on refusal).
    #[test]
    fn the_writer_guards_the_adopted_ceiling() {
        let root = Scratch::new("writer-guard");
        std::fs::create_dir_all(root.path()).unwrap();
        // The exact edge writes.
        let at_edge = "x".repeat(REPORT_MAX_BYTES as usize);
        write_report_bounded(root.path(), &at_edge).expect("the exact edge writes");
        assert!(root.path().join(REPORT_FILE).exists());
        // One over refuses typed, and the destination is NOT created.
        std::fs::remove_file(root.path().join(REPORT_FILE)).unwrap();
        let over = "x".repeat(REPORT_MAX_BYTES as usize + 1);
        let error = write_report_bounded(root.path(), &over).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(
            error.to_string().contains("ceiling"),
            "the refusal names the ceiling: {error}"
        );
        assert!(
            !root.path().join(REPORT_FILE).exists(),
            "the destination is never created on refusal"
        );
    }

    /// THE PARSER INDEXING, MEASURED SEPARATELY (the ruling's clause):
    /// the strict linear parse's own cost over a pre-loaded report,
    /// isolated from the file read — the report-ingestion ladder's
    /// rows blend the two; this separates the parse's indexing share.
    /// Print-only (the correctness-class measurement discipline).
    #[test]
    fn the_parser_indexing_is_measured_separately_from_the_read() {
        let root = Scratch::new("parse-index");
        let assets = [("probe/asset.bin", 65_536usize)];
        synth_package(root.path(), 21_000, &assets, 0);
        let text = std::fs::read_to_string(root.path().join(REPORT_FILE)).unwrap();
        let peak = crate::test_allocations::measure_peak(|| {
            parse_report(&text).expect("the shape-valid report parses")
        })
        .1;
        let started = Instant::now();
        let _ = load_and_admit(root.path()).unwrap();
        let full_ns = started.elapsed().as_nanos();
        println!(
            "B1 parser indexing (21,000 rows, pre-loaded): parse peak={peak} B; \
             full load-and-admit {full_ns}ns (the parse's share rides inside)"
        );
        assert!(peak > 0, "the parse allocates (the census window saw it)");
    }

    /// B2's API proof (GREEN at this tree — the equivalence the
    /// landing rides on): the existing incremental SHA-256
    /// (`engine_core::sha256::Sha256`) fed in fixed chunks yields the
    /// BIT-IDENTICAL digest of the whole-file form at every size,
    /// chunk boundaries included — "stream through the existing
    /// incremental API" with no acceptance change is provable BEFORE
    /// the admission path switches to it.
    #[test]
    fn the_streaming_sha256_form_matches_the_whole_digest_at_every_size() {
        for &len in &[
            0usize,
            1,
            1_023,
            1_024,
            1_025,
            65_536,
            (1 << 20) - 1,
            1 << 20,
            (1 << 20) + 1,
            5 << 20,
        ] {
            let bytes = probe_bytes(len as u8, len);
            let whole = engine_core::sha256::digest(&bytes);
            let mut hasher = engine_core::sha256::Sha256::new();
            let mut feed = &bytes[..];
            while !feed.is_empty() {
                let take = feed.len().min(1 << 20);
                hasher.update(&feed[..take]);
                feed = &feed[take..];
            }
            assert_eq!(
                whole,
                hasher.finish(),
                "the chunked feed is bit-identical at size {len}"
            );
        }
    }

    /// BOUNDED RESIDENCY, NO ACCEPTANCE CHANGE (the D4 ruling's B2 —
    /// the RED candidate converted): the streaming asset digest must
    /// not lift the process peak by an asset's size — the 8 MiB
    /// asset's admission peak is the chunk + report + parse footprint,
    /// flat in asset size (the census harness measures the window's
    /// peak live bytes; VmHWM rides alongside, printed never pinned —
    /// the E2 residency law). The 80 MiB rung still ADMITS (the
    /// ruling defers additional caps; existing admissible sizes
    /// stay) — the ladder test carries it.
    #[test]
    fn the_streaming_asset_digest_holds_no_whole_file_residency() {
        let root = Scratch::new("stream-peak");
        let assets = [("probe/asset.bin", 8 << 20)];
        synth_package(root.path(), 210, &assets, 0);
        let hwm_before = vm_hwm_kib();
        let (admitted, peak) =
            crate::test_allocations::measure_peak(|| load_and_admit(root.path()).unwrap());
        let hwm_after = vm_hwm_kib();
        assert!(admitted.is_ok(), "the true digest admits");
        assert!(
            peak < 2 * 1024 * 1024,
            "an 8 MiB asset must not be held whole for its digest — the \
             streaming form's peak is the chunk + report + parse footprint \
             (peak {peak} B; VmHWM {hwm_before:?} -> {hwm_after:?} KiB)"
        );
        println!(
            "B2 streaming digest: 8 MiB asset admitted, peak={peak} B \
             (VmHWM {hwm_before:?} -> {hwm_after:?} KiB, printed never pinned)"
        );
    }
}
