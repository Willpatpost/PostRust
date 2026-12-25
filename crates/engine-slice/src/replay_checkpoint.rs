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
//! checkpoint that fails the strict wire decode, its own internal
//! consistency (the driver's state IS its last trace entry; its
//! accounting invariants), or the one-crate boundary refuses typed
//! in the schema family; an out-of-range target refuses typed naming
//! the report's own tick range; and — before any replay — the
//! ANCHOR VALIDATION checks the restored session's digests against
//! the report's own row at the boundary (an exact-boundary seek
//! verifies its anchor; a consistent-but-wrong checkpoint reports
//! the boundary tick as an execution divergence) and every
//! continuation-affecting field the digests do not read (the look
//! state, the pending inputs, the pose hold, and — R02, the
//! owner's 2026-12-19 handoff — the trace-recording policy byte)
//! against the verified reconstruction (G's format-free fold); a
//! replay that diverges reports the FIRST divergent tick and the
//! state domains that differ there — exactly the report's execution
//! shape (a corrupted checkpoint state surfaces here, at the anchor
//! or the first replayed tick: the divergence the package carries,
//! never an I/O escape).
//!
//! ## Determinism discipline
//!
//! The checkpoint is a pure function of the recorded run's state:
//! fixed field order, f32 as bit patterns, u64 counts, no clocks,
//! no paths, no unordered iteration (the checkpoint listing sorts
//! by tick). Two recordings produce byte-identical checkpoint
//! files; the same package produces byte-identical seek verdicts
//! at every location (the black-box battery pins both).

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use engine_core::MoveIntent;
use engine_core::sha256;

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

/// The bound on the ENGINE-NAME-GRAMMAR population (the D4 ruling's
/// B3 — the proposal's dir(b), adopted): a directory whose owned-name
/// count exceeds it refuses typed at the seek/session door BEFORE any
/// sort (a hostile owned-name flood cannot force the sort or the
/// ambiguity surface — the bounded-enumeration clause). 12× the
/// retention bound; the recorder writes at most [`CHECKPOINT_RETENTION`].
/// The walk over FOREIGN entries stays O(entries) — the OS `read_dir`
/// contract (dir(a), documented: foreign entries are never selected,
/// never touched, only walked). Lane-R extends the same VALUE to the
/// loose-claim population (the alias-flood bound — see the
/// PROPOSAL-FIRST note above the private `inspect_checkpoint_dir`
/// walker [a plain span by design: an intra-doc link from a PUBLIC
/// item doc to a private item fails the rustdoc leg]), so no
/// engine-name-grammar surface grows past it.
pub const CHECKPOINT_OWNED_BOUND: usize = 64;

/// The checkpoint wire's FIXED byte overhead (the owner's ratified
/// L2 ceiling's closed form, MEASURED: the recorder's own retained
/// files match `342 + 26·boundary` exactly at every cadence
/// boundary — probe-verified at boundaries 90..210 of the canonical
/// package; the per-tick slope is the trace entry's 26 wire bytes).
/// The boundary-consistent ceiling this constant defines refuses a
/// padded or foreign file BEFORE any full-file read (the owner's
/// bounded-read amendment closing seek_anchor's whole-file defect).
/// Future checkpoint format evolution revisits this constant
/// explicitly — a versioned contract, never a silent widening.
pub const CHECKPOINT_FIXED_WIRE_BYTES: u64 = 342;

/// The checkpoint wire's per-boundary-tick byte slope (one trace
/// entry per executed tick — the recorder's sessions record the
/// trace, so a checkpoint filed at boundary T carries exactly T
/// entries).
pub const CHECKPOINT_TRACE_BYTES_PER_TICK: u64 = 26;

/// The boundary-consistent byte ceiling for a checkpoint filed at
/// `boundary` (the owner's ratified L2): `342 + 26·boundary`, with
/// CHECKED arithmetic — a boundary tick near u64::MAX cannot wrap
/// the budget into an accepting value (the None is the typed
/// overflow refusal's input; the file-name parser admits any u64,
/// so the arm is reachable defense-in-depth for direct callers).
fn checkpoint_byte_ceiling(boundary: u64) -> Option<u64> {
    CHECKPOINT_TRACE_BYTES_PER_TICK
        .checked_mul(boundary)
        .and_then(|slope| slope.checked_add(CHECKPOINT_FIXED_WIRE_BYTES))
}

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
/// directory iteration order is never trusted). ONLY the engine-owned
/// EXACT spellings are selected (`checkpoint_tick_of`): the alias
/// forms the loose grammar admits (`checkpoint-+90.bin`,
/// `checkpoint-0090.bin`) are IGNORED by discovery, PRESERVED by
/// cleanup, and DETECTED as ambiguity when two names loose-parse to
/// the same tick (the D4 ruling's B3; the seek/session doors inspect
/// the directory before anchoring). File names that are not
/// checkpoint names cannot be selected and are ignored by the listing
/// (the engine-owned name set; foreign files are not the recorder's
/// to touch either way).
#[must_use]
pub fn retained_checkpoints(root: &Path) -> Vec<u64> {
    let Ok(entries) = std::fs::read_dir(root.join(CHECKPOINT_DIR)) else {
        return Vec::new();
    };
    let mut ticks: Vec<u64> = entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name();
            let name = name.to_str()?;
            checkpoint_tick_of(name)
        })
        .collect();
    ticks.sort_unstable();
    ticks
}

/// The boundary tick an ENGINE-OWNED checkpoint file name carries —
/// the WRITER'S EXACT SPELLING and nothing else: `checkpoint-<tick>.bin`
/// with `<tick>` the canonical decimal form (ASCII digits, no leading
/// zeros unless the value is exactly `0`, no sign). This is the
/// ownership predicate discovery, seek, and cleanup share (the D4
/// ruling's B3 — exact writer spellings consistently): the alias forms
/// the loose [`u64`] parse admits (`checkpoint-+90.bin`,
/// `checkpoint-0090.bin`) are NOT owned — ignored by the listing,
/// preserved by the reset, and the duplicate-tick ambiguity they can
/// create is detected at the doors ([`inspect_checkpoint_dir`]), never
/// silently resolved.
fn checkpoint_tick_of(name: &str) -> Option<u64> {
    let stem = name.strip_suffix(".bin")?;
    let tick = stem.strip_prefix("checkpoint-")?;
    if tick.is_empty() || !tick.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // Leading zeros are the alias grammar (the writer's Display never
    // emits them); the bare "0" IS the canonical form.
    if tick.len() > 1 && tick.starts_with('0') {
        return None;
    }
    tick.parse::<u64>().ok()
}

/// The LOOSE grammar the directory can carry beyond the writer's
/// exact spellings: any `<tick>` form `u64::from_str` admits — leading
/// zeros (`checkpoint-0090.bin`) and the explicit-plus form
/// (`checkpoint-+90.bin`) included. The writer NEVER emits these; a
/// hostile or hand-edited directory can. The ambiguity scan's surface
/// only (the duplicate-tick detection the inventory observed); the
/// selection doors use the exact predicate alone.
fn loose_checkpoint_tick(name: &str) -> Option<u64> {
    let stem = name.strip_suffix(".bin")?;
    let tick = stem.strip_prefix("checkpoint-")?;
    tick.parse::<u64>().ok()
}

/// The directory inspection the decision doors share (the D4 ruling's
/// B3): ONE walk yielding the owned boundaries (exact spellings,
/// ascending, sorted only when the population is within
/// [`CHECKPOINT_OWNED_BOUND`]) or the typed refusal the directory
/// carries — the DUPLICATE-TICK AMBIGUITY (two or more names
/// loose-parsing to the same tick: an owned exact spelling beside an
/// alias, or two aliases — detected, never silently resolved; the
/// operator resolves the directory), the OWNED-NAME FLOOD (the owned
/// population past the bound — refused BEFORE any sort, so a hostile
/// flood cannot force the sort surface), or the ALIAS-CLAIM FLOOD
/// (the loose population past the bound — Lane-R's bounded work, see
/// the PROPOSAL-FIRST note below). A missing directory is the empty
/// listing (the floor's parity); foreign entries are walked, never
/// selected, never touched.
enum ListingInspection {
    /// The owned boundaries, ascending (bounded population).
    Ok { boundaries: Vec<u64> },
    /// The duplicate-tick ambiguity: the tick two or more names
    /// loose-parse to, and every claiming file name (sorted).
    Ambiguous { tick: u64, files: Vec<String> },
    /// The owned-name population past the bound (the count over the
    /// bound — the refusal names both).
    OwnedFlood { count: usize },
    /// The LOOSE-claim population past the bound (Lane-R's alias-flood
    /// bound — see the PROPOSAL-FIRST note on [`CHECKPOINT_OWNED_BOUND`]):
    /// every loose-parseable name counts (owned spellings included),
    /// refused typed BEFORE the ambiguity scan and any sort, so a
    /// hostile alias flood cannot grow the claims' population and its
    /// sorts as a separate unbounded surface.
    AliasFlood { count: usize },
}

/// PROPOSAL-FIRST (Lane-R, the review's "Bound the work and measure"
/// directive on `inspect_checkpoint_dir`): the bounded-enumeration law
/// extends from the owned-name population to the LOOSE-claim
/// population, at the same [`CHECKPOINT_OWNED_BOUND`] value. Before
/// the bound the directory behaves exactly as the D4 ruling's B3
/// prescribes (aliases ignored by selection, preserved by cleanup,
/// duplicate ticks detected with their sorted claiming files — every
/// claimant list is then within the bound, so every sort is bounded
/// work). Past it the directory refuses `AliasFlood` typed at the
/// doors — the acceptance of a past-bound loose flood (accepted,
/// walked, and sorted-as-claims at unbounded cost) is retired as a
/// trade: no reachable seek answer depends on claim arithmetic past
/// the bound, and the walk's O(entries) time contract now carries an
/// O(bound) memory and sort surface with it. The recorder never emits
/// alias spellings, so no engine-written package sits on the refused
/// side of this line.
fn inspect_checkpoint_dir(root: &Path) -> std::io::Result<ListingInspection> {
    let dir = root.join(CHECKPOINT_DIR);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ListingInspection::Ok {
                boundaries: Vec::new(),
            });
        }
        Err(error) => return Err(error),
    };
    // THE BOUNDED WALK: both engine-name-grammar populations are COUNTED
    // fully but STORED no further than the bound's deciding value, so
    // the walk's time is O(entries) (the `read_dir` contract) while its
    // memory, the ambiguity scan, and every downstream sort stay within
    // the bound no matter what the directory carries.
    let mut owned: Vec<u64> = Vec::new();
    let mut owned_count = 0usize;
    // The ambiguity scan's claims (every loose-parseable name and the
    // tick it carries) — counted through the whole walk, stored only
    // while the population stays within the bound (past it the count
    // alone decides, so the stored prefix is never consulted).
    let mut claims: Vec<(u64, String)> = Vec::new();
    let mut claim_count = 0usize;
    for entry in entries {
        let Ok(entry) = entry else { continue };
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if let Some(tick) = checkpoint_tick_of(&name) {
            owned_count += 1;
            if owned.len() <= CHECKPOINT_OWNED_BOUND {
                owned.push(tick);
            }
        }
        if let Some(tick) = loose_checkpoint_tick(&name) {
            claim_count += 1;
            if claims.len() <= CHECKPOINT_OWNED_BOUND {
                claims.push((tick, name));
            }
        }
    }
    // THE FLOOD BOUNDS BEFORE ANY SORT (the bounded-enumeration clause).
    // Both decide on the COUNTS alone, which are read-order independent,
    // so the deciding arm is deterministic whatever order the directory
    // walks in (the owned flood keeps the ambiguity-adjacent priority
    // the pre-bound inspection had).
    if owned_count > CHECKPOINT_OWNED_BOUND {
        return Ok(ListingInspection::OwnedFlood { count: owned_count });
    }
    if claim_count > CHECKPOINT_OWNED_BOUND {
        return Ok(ListingInspection::AliasFlood { count: claim_count });
    }
    // THE AMBIGUITY DETECTION (the duplicate-tick ruling): two names
    // loose-parsing to the same tick. The population is within the
    // bound here, so the scan and the claimant sort are bounded work
    // (the ambiguous-tick list is sorted — the first, the canonical
    // answer — is reported; the claiming files are sorted before they
    // ride the refusal line).
    let mut counts: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    for (tick, _) in &claims {
        *counts.entry(*tick).or_insert(0) += 1;
    }
    let mut ambiguous_ticks: Vec<u64> = counts
        .iter()
        .filter(|(_, count)| **count >= 2)
        .map(|(tick, _)| *tick)
        .collect();
    ambiguous_ticks.sort_unstable();
    if let Some(&tick) = ambiguous_ticks.first() {
        let mut files: Vec<String> = claims
            .iter()
            .filter(|(claimed, _)| *claimed == tick)
            .map(|(_, name)| name.clone())
            .collect();
        files.sort();
        return Ok(ListingInspection::Ambiguous { tick, files });
    }
    // The bounded sort (the population is within the bound here).
    owned.sort_unstable();
    Ok(ListingInspection::Ok { boundaries: owned })
}

// ------------------------------------------------------------------
// THE TWO DECISION LAYERS (the D4 ruling's door shape, the separation
// the session-bounds brief carries): the LISTING layer decides what
// the directory's OWNERSHIP + AMBIGUITY facts are (the owner-reported
// "which files the grammar selects, and which directory facts refuse
// it"); the SERVING layer decides which of those facts can actually
// SERVE the admitted report. Neither layer sees the other's input:
// the listing walk carries NO report knowledge, and the serving mint
// carries NO directory knowledge. The two doors run the same sequence
// (the listing step, then the serving mint), so the layers are
// structurally distinct at every call site — with no observable
// contract moved: the doors keep their typed refusals verbatim, and
// the serving range keeps the report-total filter's semantics (the
// stale law it inherited from Lane-R).
// ------------------------------------------------------------------

/// One bounded, ambiguity-checked directory walk's TYPED DECISION
/// (the listing layer's output): the owned boundaries the engine-name
/// grammar selects, or the typed refusal the directory carries. Every
/// classification rides the ONE map [`ListingInspection::into_listing`],
/// so a directory fact is classified the same at every door; which
/// owned names can then serve the admitted report is the serving
/// layer's separate decision ([`serving_surface`]).
#[derive(Debug)]
enum InspectedListing {
    /// The owned boundaries the grammar selects (ascending, bounded).
    Owned { boundaries: Vec<u64> },
    /// The typed refusal the directory carries (the ambiguity /
    /// flood classes — the refusal shape the doors replay verbatim).
    Refused(CheckpointRefusal),
}

impl ListingInspection {
    /// THE LISTING LAYER'S TYPED MAP: the bounded inspection's
    /// decision — the owned boundaries pass through, and every
    /// directory fact (the duplicate-tick ambiguity with its sorted
    /// claiming files, the owned-name flood, the alias-claim flood)
    /// maps to its established [`CheckpointRefusal`], the exact
    /// classes the doors' batteries pin. Deterministic on the walk's
    /// counts (read-order independent), and the one classification
    /// both decision doors share.
    fn into_listing(self) -> InspectedListing {
        match self {
            ListingInspection::Ok { boundaries } => InspectedListing::Owned { boundaries },
            ListingInspection::Ambiguous { tick, files } => {
                InspectedListing::Refused(CheckpointRefusal::Ambiguous { tick, files })
            }
            ListingInspection::OwnedFlood { count } => {
                InspectedListing::Refused(CheckpointRefusal::OwnedFlood {
                    count,
                    max: CHECKPOINT_OWNED_BOUND,
                })
            }
            ListingInspection::AliasFlood { count } => {
                InspectedListing::Refused(CheckpointRefusal::AliasFlood {
                    count,
                    max: CHECKPOINT_OWNED_BOUND,
                })
            }
        }
    }
}

/// The LISTING LAYER's step at both decision doors: ONE bounded,
/// ambiguity-checked walk ([`inspect_checkpoint_dir`]) mapped through
/// the ONE typed map ([`ListingInspection::into_listing`]). The
/// uncancellable verifier door and the replay session door both run
/// THIS step — the directory's ownership + ambiguity facts are
/// classified identically whatever the report carries and whatever
/// the call site is.
fn admitted_listing(root: &Path) -> std::io::Result<InspectedListing> {
    Ok(inspect_checkpoint_dir(root)?.into_listing())
}

/// THE SERVING LAYER'S MINT (the separation's serving half — where
/// the serving range meets the admitted report): of the owned
/// boundaries the listing layer selects, ONLY the ones at or below
/// the admitted report's own tick count can SERVE a seek answer. The
/// report's range is the universe every door stands on (the request
/// door refuses targets outside `1..=total`; anchoring selects at or
/// below the target), so a boundary ABOVE the horizon is unreachable:
/// no seek answer, at any target, can ever read such a file. The
/// horizon itself is INCLUDED — a boundary exactly at the report's
/// total serves a seek to the total (an exact-boundary anchor).
///
/// The refusal shape is non-advertisement, not a door refusal
/// (Lane-R's stale law, now one named structure at both doors): the
/// cleanup law still owns every stale exact spelling (the reset
/// deletes them), the serving surface never advertises a dropped
/// name, and the generation identity never lets unreachable contents
/// speak through it. An in-range checkpoint whose contents disagree
/// with its name keeps the established typed refusals untouched
/// (`TickMismatch`/`Counters` at the anchored read — fail-closed
/// exactly as before).
///
/// THE PAYLOAD HORIZON (the retention law this mint carries): this
/// is the ONE place a checkpoint's bytes can enter a replay session's
/// memory — every held payload is an owned name within the report's
/// horizon, read through the door's one-handle bounded read at its
/// boundary-consistent ceiling. No payload past the horizon is
/// retained at any door. The report itself is the admitted report's
/// own structure (the 16 MiB report rule governs its ingestion —
/// ruled unchanged), and the asset payload is never held at all (the
/// streamed digests — ruled unchanged; the deferred additional asset
/// limits stay deferred, per the brief).
fn serving_surface(total_ticks: u64, owned: Vec<u64>) -> Vec<u64> {
    owned
        .into_iter()
        .filter(|&boundary| boundary <= total_ticks)
        .collect()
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
/// The reset touches ONLY the engine-owned recording artifacts (the
/// `checkpoint-<tick>.bin` files THIS recorder writes — the
/// writer's exact spellings, the names it owns outright, including a
/// stale boundary from a longer previous record): foreign files, the
/// ALIAS spellings (`checkpoint-+90.bin`, `checkpoint-0090.bin` —
/// the loose grammar the writer never emits), and directories inside
/// `checkpoints/` are not the engine's to delete and survive the
/// re-record (the finding-C ownership law, extended by the D4
/// ruling's B3 to the alias forms).
///
/// # Errors
///
/// Propagates filesystem errors (a missing directory is the clean
/// start; the directory is created if absent).
pub fn reset_checkpoint_dir(root: &Path) -> std::io::Result<()> {
    let dir = root.join(CHECKPOINT_DIR);
    std::fs::create_dir_all(&dir)?;
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if checkpoint_tick_of(name).is_some() {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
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
    /// The restored session's tick counter disagrees with the
    /// boundary the checkpoint is filed under (a doctored or
    /// spliced artifact: the state's own accounting must stand at
    /// the boundary it claims — the counter's next increment, its
    /// intent indexing, and the anchor's row arithmetic all stand
    /// on that equality).
    Counters {
        file: String,
        boundary: u64,
        executed: u64,
    },
    /// The strict wire decode failed (truncated, trailing bytes, a
    /// noncanonical flag or discriminant, a wrong domain tag — the
    /// house `SaveError` surface, named with the file).
    Malformed { file: String, reason: String },
    /// The file's byte length exceeds the boundary-consistent
    /// ceiling `342 + 26·boundary` (the owner's ratified L2): a
    /// padded or foreign artifact, refused before any walk. `len`
    /// is the length the refusing observation saw — the handle's
    /// own stat at the fast refusal (the file is then not read at
    /// all), or the capped read's observed length, the ceiling
    /// plus the one overflow byte, when content outgrew the stat
    /// under the one pinned handle (the item-7 amendment).
    OverBudget { file: String, len: u64, max: u64 },
    /// The closed-form ceiling itself is not representable for the
    /// boundary the file names (checked arithmetic refusing a
    /// near-u64::MAX boundary tick — the typed overflow refusal the
    /// owner's L2 amendment requires; never a wrap into
    /// acceptance). The one-handle read extends the same class to
    /// its own derived bound: a read cap (`ceiling + 1`, or its
    /// `usize` conversion on a 32-bit target) that cannot be
    /// represented refuses here too — never an unchecked length.
    Overflow { file: String, boundary: u64 },
    /// The directory carries more than one name loose-parsing to the
    /// same tick (the duplicate-tick alias ambiguity — an owned exact
    /// spelling beside an alias form such as `checkpoint-+90.bin` or
    /// `checkpoint-0090.bin`, or two aliases; the D4 ruling's B3):
    /// detected, never silently resolved — the operator resolves the
    /// directory. `files` carries every claiming name, sorted.
    Ambiguous { tick: u64, files: Vec<String> },
    /// The engine-owned name population exceeds
    /// [`CHECKPOINT_OWNED_BOUND`] (the bounded-enumeration ruling):
    /// refused typed at the door BEFORE any sort — a hostile
    /// owned-name flood cannot force the sort or ambiguity surface.
    OwnedFlood { count: usize, max: usize },
    /// The loose-claim population (every loose-parseable name, owned
    /// spellings included) exceeds [`CHECKPOINT_OWNED_BOUND`] (the
    /// alias-flood bound, Lane-R): refused typed at the door BEFORE
    /// the ambiguity scan or any sort, so a hostile alias flood
    /// cannot grow the claim population and its sorts as a separate
    /// unbounded surface. `count` is the total loose-claim population
    /// the walk counted.
    AliasFlood { count: usize, max: usize },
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
    let boundaries = retained_checkpoints(root);
    seek_anchor_from_boundaries(root, snapshot, target, &boundaries)
}

/// The anchor resume over an ALREADY-MINTED SERVING SURFACE (the two
/// decision doors share the same two-layer sequence: [`verify_seek`]
/// and the replay session run the listing layer's walk + typed map
/// and the serving layer's horizon mint once each, then anchor from
/// the surface they hand in; this is the same resume [`seek_anchor`]
/// performs — the nearest selected boundary at or below the target —
/// over the surface it is handed).
fn seek_anchor_from_boundaries(
    root: &Path,
    snapshot: [f32; 3],
    target: u64,
    boundaries: &[u64],
) -> std::io::Result<Result<SeekAnchor, CheckpointRefusal>> {
    let Some(boundary) = boundaries
        .iter()
        .copied()
        .rfind(|boundary| *boundary <= target)
    else {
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
    Ok(
        read_checkpoint_file(&path, boundary, &file)?.and_then(|bytes| {
            restore_checkpoint(boundary, &bytes, &file).map(|session| SeekAnchor {
                session,
                from_tick: boundary,
            })
        }),
    )
}

/// The ONE-HANDLE bounded read for a checkpoint file at `boundary`
/// (the owner's item-7 amendment — R02's TOCTOU ruling 5 dispatching
/// on the ratified word — shared by the door's resume and the replay
/// session's held read, so both doors read the file the same way):
/// the file is opened ONCE and the HANDLE's own metadata decides the
/// fast refusal — never a second stat on the path, which the read
/// would not honor anyway (a grow-or-replace between a path stat and
/// a fresh-path read escapes the intended allocation bound; the
/// handle pins the inode against replacement, and the read is capped
/// at the ceiling plus exactly ONE overflow byte, so no content the
/// ceiling refuses is ever read or allocated).
fn read_checkpoint_file(
    path: &Path,
    boundary: u64,
    file: &str,
) -> std::io::Result<Result<Vec<u8>, CheckpointRefusal>> {
    let Some(ceiling) = checkpoint_byte_ceiling(boundary) else {
        return Ok(Err(CheckpointRefusal::Overflow {
            file: file.to_owned(),
            boundary,
        }));
    };
    let mut handle = std::fs::File::open(path)?;
    let stat_len = handle.metadata()?.len();
    read_bounded(&mut handle, stat_len, boundary, ceiling, file)
}

/// The one-handle capped read (the owner's item-7 shape, R02's
/// ruling-5 spec): `handle` is the ONE opened checkpoint file — its
/// inode is pinned for the read's whole lifetime, so a replacement
/// of the path cannot swap content under it — and `stat_len` is the
/// length the HANDLE's own metadata reported. The read takes at
/// most `ceiling + 1` bytes: the budget plus exactly ONE overflow
/// byte, whose arrival refuses `OverBudget` at the OBSERVED read
/// length (the ceiling plus one — the read consumed nothing past
/// it). The buffer is pre-bounded by the stat and grows only by
/// bytes that actually arrive (a huge-boundary ceiling over a small
/// file allocates only the small file), never by an unchecked
/// length: the cap and the pre-bound are computed with checked
/// arithmetic and `usize::try_from` — a target whose word cannot
/// hold the cap refuses typed, never a wrap into acceptance. A
/// short read (EOF before the stat's length — the file shrank
/// under the handle) proceeds with the prefix actually present and
/// stays the decoder's own truncation class.
fn read_bounded(
    handle: &mut std::fs::File,
    stat_len: u64,
    boundary: u64,
    ceiling: u64,
    file: &str,
) -> std::io::Result<Result<Vec<u8>, CheckpointRefusal>> {
    // The fast refusal, PRESERVED (the owner's clause): the length
    // the handle's own metadata reported already exceeds the budget
    // — the file is not read at all, and no content is allocated
    // for it. The `len` diagnostic keeps the stat's own value (the
    // padded-file battery's contract).
    if stat_len > ceiling {
        return Ok(Err(CheckpointRefusal::OverBudget {
            file: file.to_owned(),
            len: stat_len,
            max: ceiling,
        }));
    }
    // The read's hard cap: the budget plus exactly one overflow
    // byte, checked end-to end (the `usize` conversion included —
    // a 32-bit target whose word cannot hold a huge boundary's cap
    // refuses typed through the existing Overflow class).
    let Some(cap) = ceiling
        .checked_add(1)
        .and_then(|cap| usize::try_from(cap).ok())
    else {
        return Ok(Err(CheckpointRefusal::Overflow {
            file: file.to_owned(),
            boundary,
        }));
    };
    // The stat's pre-bound plus the overflow slot: unreachable past
    // the cap conversion (stat_len ≤ ceiling < cap), checked
    // regardless — fail closed, never an unchecked length.
    let Some(prebound) = stat_len
        .checked_add(1)
        .and_then(|bound| usize::try_from(bound).ok())
    else {
        return Ok(Err(CheckpointRefusal::Overflow {
            file: file.to_owned(),
            boundary,
        }));
    };
    let mut bytes = Vec::with_capacity(prebound);
    let mut scratch = [0u8; 4096];
    let mut filled = 0usize;
    while filled < cap {
        let wants = (cap - filled).min(scratch.len());
        let read = handle.read(&mut scratch[..wants])?;
        if read == 0 {
            // EOF on the pinned inode: the file shrank under the
            // stat (or matched it exactly) — the prefix actually
            // present proceeds to the decoder's own classes.
            break;
        }
        // Growth only by bytes that arrived, in exact increments:
        // the buffer's capacity never exceeds the cap.
        bytes.reserve_exact(read);
        bytes.extend_from_slice(&scratch[..read]);
        filled += read;
    }
    if filled == cap {
        // THE ONE EXTRA BYTE: content arrived past the budget — the
        // file outgrew the stat under the handle (or the stat
        // under-reported a stream). Refused at the observed read
        // length, the ceiling plus the one overflow byte.
        return Ok(Err(CheckpointRefusal::OverBudget {
            file: file.to_owned(),
            len: cap as u64,
            max: ceiling,
        }));
    }
    Ok(Ok(bytes))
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
    // The owner's ratified L2 ceiling, at the door's HEAD (before
    // any walk): the closed form with checked arithmetic, refusing
    // a padded or foreign artifact — and a boundary whose ceiling
    // is not representable — typed, never a wrap into acceptance.
    let Some(ceiling) = checkpoint_byte_ceiling(boundary) else {
        return Err(CheckpointRefusal::Overflow {
            file: file.to_owned(),
            boundary,
        });
    };
    if bytes.len() as u64 > ceiling {
        return Err(CheckpointRefusal::OverBudget {
            file: file.to_owned(),
            len: bytes.len() as u64,
            max: ceiling,
        });
    }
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
    // The two sections ride #278's settled one-crate boundary (the
    // same `admitted_restored_state` the mid-course save/restore
    // surface stands on — no alternate restoration path) and the
    // driver's own fail-closed restore; both error surfaces carry
    // their typed detail through the Display into the refusal's
    // reason.
    let session = PlaySession::restore_checkpoint_sections(&mut decoder, DEMO_TICK_HZ)
        .map_err(|error| malformed(error.to_string()))?;
    decoder
        .finish()
        .map_err(|error| malformed(error.to_string()))?;
    // The restored session's own tick accounting must stand at the
    // boundary the file is filed under: the replay's row arithmetic,
    // the driver's intent indexing, and its counter increments all
    // assume it (a doctored counter is the deferred-panic class the
    // review round's finding A closed — `tick += 1` on u64::MAX, or
    // a silently misindexed continuation).
    let executed = session.readout().tick;
    if executed != boundary {
        return Err(CheckpointRefusal::Counters {
            file: file.to_owned(),
            boundary,
            executed,
        });
    }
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
    /// the report verifier's execution shape. The `look` domain (G,
    /// the owner's 2026-12-18 directive, extended by R02's
    /// 2026-12-19 handoff) carries the anchor validation's
    /// continuation-state divergence: a doctored checkpoint whose
    /// unchecked-at-the-boundary fields (the look state, the
    /// pending inputs, the pose hold, the trace-recording policy)
    /// disagree with the report's own verified reconstruction is
    /// reported divergent AT the boundary, never silently `Match`.
    Execution {
        first_tick: u64,
        /// (expected, actual) when the player trace diverged.
        trace: Option<(String, String)>,
        /// (expected, actual) when the crate dynamics diverged.
        dynamics: Option<(String, String)>,
        /// (expected, actual) when the anchor's continuation state
        /// diverged (bit-pattern hex of the compared fields).
        look: Option<(String, String)>,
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
                    CheckpointRefusal::Counters {
                        file,
                        boundary,
                        executed,
                    } => lines.push(format!(
                        "divergence checkpoint-counters {file} boundary {boundary} executed {executed}"
                    )),
                    CheckpointRefusal::Malformed { file, reason } => {
                        lines.push(format!("divergence checkpoint-malformed {file} {reason}"));
                    }
                    CheckpointRefusal::OverBudget { file, len, max } => lines.push(format!(
                        "divergence checkpoint-over-budget {file} len {len} max {max}"
                    )),
                    CheckpointRefusal::Overflow { file, boundary } => lines.push(format!(
                        "divergence checkpoint-ceiling-overflow {file} boundary {boundary}"
                    )),
                    CheckpointRefusal::Ambiguous { tick, files } => lines.push(format!(
                        "divergence checkpoint-ambiguous tick {tick} files {}",
                        files.join(" ")
                    )),
                    CheckpointRefusal::OwnedFlood { count, max } => lines.push(format!(
                        "divergence checkpoint-owned-flood {count} max {max}"
                    )),
                    CheckpointRefusal::AliasFlood { count, max } => lines.push(format!(
                        "divergence checkpoint-alias-flood {count} max {max}"
                    )),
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
                look,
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
                if look.is_some() {
                    domains.push("driver-look");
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
                if let Some((expected, actual)) = look {
                    lines.push(format!(
                        "divergence look expected {expected} actual {actual}"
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
/// range against the report's own ticks, the bounded directory
/// inspection, the anchor resume, then the shared verdict core (the
/// anchor validation + the forward replay comparing every per-tick
/// digest — the SAME core the replay session drives, so the agent
/// door and any session answer byte for byte).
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
    // THE TWO LAYERS, IN ORDER (the D4 ruling's door shape — the
    // session-bounds brief's separation): the LISTING layer — the
    // bounded, ambiguity-checked walk the ruling's B3 carries,
    // refused typed through the ONE shared map (the owned-name flood
    // bound — refused BEFORE any sort — and the duplicate-tick
    // ambiguity, detected never silently resolved) — then the SERVING
    // layer, whose mint scopes the owned names to the report's own
    // horizon (a boundary above the report's total is unreachable at
    // every target, so it never joins this door's surface either —
    // the serving rule is stated once, the mint's). One walk per
    // call, the same frequency the pre-ruling listing had.
    let owned = match admitted_listing(root)? {
        InspectedListing::Owned { boundaries } => boundaries,
        InspectedListing::Refused(detail) => {
            return Ok(SeekVerdict::Checkpoint { detail });
        }
    };
    let boundaries = serving_surface(report.total_ticks, owned);
    let anchor = match seek_anchor_from_boundaries(root, report.snapshot, target, &boundaries)? {
        Ok(anchor) => anchor,
        Err(detail) => return Ok(SeekVerdict::Checkpoint { detail }),
    };
    match seek_core(&report, anchor, target, &|_| false) {
        SeekOutcome::Verdict(verdict) => Ok(verdict),
        // The uncancellable door passes a constant-false hook: the
        // Cancelled arm is structurally unreachable here.
        SeekOutcome::Cancelled => {
            unreachable!("the uncancellable door never observes cancellation")
        }
    }
}

/// The shared verdict core's outcome (ONE verdict path — the D5
/// ruling): a verdict, or the cancellation's NO-verdict (never a
/// partial Match — the in-flight cancellation law).
enum SeekOutcome {
    Verdict(SeekVerdict),
    Cancelled,
}

/// The shared verdict core (the D5 ruling's one verdict path): the
/// anchor validation + the forward replay over the report's own rows,
/// driving BOTH doors — the uncancellable [`verify_seek`] and the
/// replay session (whose held generation feeds the same core, so its
/// answers are the same bytes at every target). The cancellation hook
/// is consulted at the request door and per replay batch (the tick):
/// a cancellation mid-replay yields NO verdict — never a partial
/// Match. The engine-core free functions (`fingerprint_hex`, the
/// dynamics digest) are pure over the session state; the core reads
/// nothing from the filesystem.
fn seek_core(
    report: &Report,
    anchor: SeekAnchor,
    target: u64,
    cancelled: &dyn Fn(u64) -> bool,
) -> SeekOutcome {
    // The request-door cancellation check (a cancelled request yields
    // no verdict before any work).
    if cancelled(target) {
        return SeekOutcome::Cancelled;
    }

    // THE ANCHOR VALIDATION (the review round's finding B): the
    // restored checkpoint is checked against the report's OWN row at
    // the boundary before any replay — the trace digest and the
    // dynamics digest the report recorded for that very tick. An
    // exact-boundary seek therefore verifies its anchor (the empty
    // row range `[from..from]` alone checked nothing at the pre-fix
    // tree — a doctored checkpoint sought to its own boundary
    // reported `match` without a single comparison); a doctored
    // trace or dynamics world surfaces as an execution divergence
    // AT the boundary, with its domains named. The tick-0 anchor
    // (below every retained boundary) IS the report's own snapshot
    // — its construction is the evidence, and the first replayed
    // row's comparison covers everything from tick 1.
    if anchor.from_tick >= 1 {
        let row = &report.ticks[(anchor.from_tick - 1) as usize];
        let trace = anchor.session.fingerprint_hex();
        let dynamics = dynamics_digest(&anchor.session);
        let trace_diverged = trace != row.trace;
        let dynamics_diverged = dynamics != row.dynamics;
        if trace_diverged || dynamics_diverged {
            return SeekOutcome::Verdict(SeekVerdict::Execution {
                first_tick: anchor.from_tick,
                trace: trace_diverged.then(|| (row.trace.clone(), trace)),
                dynamics: dynamics_diverged.then(|| (row.dynamics.clone(), dynamics)),
                look: None,
            });
        }
        // THE CONTINUATION-STATE VALIDATION (G, the owner's
        // 2026-12-18 directive; R02's 2026-12-19 handoff adds the
        // recording policy): the per-tick digests are look-blind —
        // a doctored checkpoint state (yaw, pitch) or pending input
        // passes the digest comparison at the exact boundary and
        // only surfaces as a forward divergence at the first
        // replayed tick, so an exact-boundary seek reported `Match`
        // over a corrupt anchor. The verified reconstruction closes
        // it format-free: the report's own segment table plus the
        // build's spawn constants determine the expected
        // continuation EXACTLY (the look fold is `step_player`'s
        // own application, factored in
        // `engine_core::scripted_look_state`; the scripted path
        // consumes every intent inline and holds the latest pose —
        // the recorder's shape at every boundary). R02 completes
        // the field enumeration: the trace-recording POLICY is
        // continuation-affecting state the digests do not read (a
        // resumed recorder that stops appending trace entries
        // diverges on the first replayed tick), so it joins the
        // comparison — the charter's single doctored byte at
        // checkpoint-90's offset 333 (the driver block + 145)
        // reports divergent AT the boundary, never a silent
        // `Match`. A mismatch is reported divergent AT the
        // boundary, in the `driver-look` domain — a changed anchor
        // is never silently `Match`.
        let Some(expected) = continuation_at(report, anchor.from_tick) else {
            // The same unreachable-for-an-admitted-report coverage
            // guard the forward replay uses — fail closed.
            return SeekOutcome::Verdict(SeekVerdict::Admission(Verdict::Schema {
                detail: crate::replay_report::SchemaRefusal::Malformed {
                    line: crate::replay_report::MalformedLine {
                        line_number: 0,
                        reason: "the segment table does not cover every tick".to_owned(),
                    },
                },
            }));
        };
        let actual = anchor.session.driver_continuation();
        let look_diverged = actual.yaw.to_bits() != expected.yaw.to_bits()
            || actual.pitch.to_bits() != expected.pitch.to_bits()
            || actual.pending_look.0.to_bits() != expected.pending_look.0.to_bits()
            || actual.pending_look.1.to_bits() != expected.pending_look.1.to_bits()
            || actual.pending_jump != expected.pending_jump
            || actual.hold_scripted_pose != expected.hold_scripted_pose
            || actual.record_trace != expected.record_trace;
        if look_diverged {
            return SeekOutcome::Verdict(SeekVerdict::Execution {
                first_tick: anchor.from_tick,
                trace: None,
                dynamics: None,
                look: Some((continuation_hex(&expected), continuation_hex(&actual))),
            });
        }
    }

    // The forward replay: the report's own script from the anchor,
    // one tick at a time (the same drive the report verifier uses),
    // comparing every per-tick digest from the first replayed tick
    // to the target.
    let mut session = anchor.session;
    let from = anchor.from_tick as usize;
    let to = target as usize;
    for row in &report.ticks[from..to] {
        // THE IN-FLIGHT CANCELLATION LAW (the D5 ruling): the hook is
        // consulted per replay batch (the tick) — a cancellation
        // mid-replay yields NO verdict, never a partial Match.
        if cancelled(row.tick) {
            return SeekOutcome::Cancelled;
        }
        let Some(intent) = intent_at(report, row.tick - 1) else {
            // The parse pinned the segment table to the total, so
            // this is unreachable for an admitted report; fail
            // closed regardless rather than guess an intent.
            return SeekOutcome::Verdict(SeekVerdict::Admission(Verdict::Schema {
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
            return SeekOutcome::Verdict(SeekVerdict::Execution {
                first_tick: row.tick,
                trace: trace_diverged.then(|| (row.trace.clone(), trace)),
                dynamics: dynamics_diverged.then(|| (row.dynamics.clone(), dynamics)),
                look: None,
            });
        }
    }

    SeekOutcome::Verdict(SeekVerdict::Match {
        build_version: report.build_version.clone(),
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

/// The expected driver continuation at `tick` (G's verified
/// reconstruction): the report's own segment table folded through
/// the exact look application from the build's spawn state — the
/// value every recorder-produced checkpoint at that boundary
/// carries. `None` when the segment table does not cover the tick
/// (the same coverage guard the forward replay applies — fail
/// closed, never a zeroed-intent fold).
fn continuation_at(report: &Report, tick: u64) -> Option<engine_core::DriverContinuation> {
    crate::app::play::expected_scripted_continuation(tick, |t| intent_at(report, t))
}

/// The continuation's exact comparison form: the f32 bit patterns
/// and flags as one hex word (the divergence line's payload —
/// bit-exact, never a float `==`). The flags read pending-jump
/// `j`, pose-hold `h`, trace-policy `t` (R02).
fn continuation_hex(state: &engine_core::DriverContinuation) -> String {
    let mut text = String::new();
    for value in [
        state.yaw.to_bits(),
        state.pitch.to_bits(),
        state.pending_look.0.to_bits(),
        state.pending_look.1.to_bits(),
    ] {
        text.push_str(&format!("{value:08x}"));
    }
    text.push_str(if state.pending_jump { "j1" } else { "j0" });
    text.push_str(if state.hold_scripted_pose { "h1" } else { "h0" });
    text.push_str(if state.record_trace { "t1" } else { "t0" });
    text
}

// ------------------------------------------------------------------
// The shared read-only replay session (the D5 ruling's adopted
// seam — C2 §7.1's proposed production surface)
// ------------------------------------------------------------------

/// The generation identity's domain tag — new and separate; it
/// reinterprets no historical fingerprint or save domain (the house
/// law's tag discipline).
const REPLAY_GENERATION_DOMAIN: &str = "engine-slice/replay-generation/1";

/// One held checkpoint boundary's open-time state: the bytes read
/// (the generation's boundary state), the door's typed refusal the
/// boundary produced at open (replays as the same verdict when a
/// seek anchors on it — the door-parity law), or the open-time io
/// failure (the door's io error class, replayed at the anchor).
#[derive(Debug)]
enum HeldCheckpoint {
    Bytes(Vec<u8>),
    Refused(CheckpointRefusal),
    Unreadable(std::io::ErrorKind, String),
}

/// The shared read-only replay session (the D5 ruling: "Build a
/// shared, read-only replay session with a batch CLI. Admit a
/// coherent immutable generation or explicitly invalidate on
/// change."). ONE admission per open — the ceiling-bounded report
/// read, the streaming asset digests, the bounded ambiguity-checked
/// listing, and every owned checkpoint's bytes — then every seek
/// answers from the HELD generation with ZERO filesystem contact:
/// the COHERENT IMMUTABLE GENERATION arm of the ruling. All data
/// sources (the report, the verified asset digests, the checkpoints)
/// ride the same open; no mixing between generations is possible;
/// the generation identity is exposed ([`ReplaySession::
/// generation_hex`]) so a session's answers are attributed to it.
///
/// The ruling's other arm (explicit invalidation on change) would
/// require re-reading the sources per seek to detect a change —
/// exactly the repeated work the session exists to remove (the C4/C2
/// measurement: the admission share is ~99.8% of a seek at a 32 MiB
/// asset). The trade is recorded in DECISIONS: a session that
/// disagrees with a fresh door reports the disk's CURRENT generation
/// — reconcile by re-opening; the identity makes the discrepancy
/// checkable, and the answers never silently straddle generations.
///
/// The held bytes' bound composes from the ratified ceilings: owned
/// names ≤ [`CHECKPOINT_OWNED_BOUND`] (B3) × the boundary-consistent
/// L2 ceiling per file (`342 + 26·boundary`), and every HELD
/// boundary ≤ the report's own tick count — the serving layer's mint
/// (`serving_surface`) enforcing the horizon BEFORE any read (Lane-R;
/// the mint is the ONE path checkpoint payload can ride into a
/// session, so nothing past the report's horizon is retained at any
/// door), itself bounded by the 16 MiB report ceiling (the M1 line
/// guard) — worst case ≈ 490 MB for a hostile package at the composed
/// bounds; the canonical package ≈ 29 KB. Flat in the directory's
/// population; nothing unbounded rides it.
#[derive(Debug)]
pub struct ReplaySession {
    report: Report,
    boundaries: Vec<u64>,
    held: BTreeMap<u64, HeldCheckpoint>,
    generation: String,
}

impl ReplaySession {
    /// Opens the package: the ONE admission (the verifier's own
    /// sequence — the same door the agent CLI drives), then the two
    /// decision layers in their structural order — the LISTING layer
    /// (the bounded, ambiguity-checked walk the D4 ruling's B3
    /// carries, refused typed through the ONE shared map) and the
    /// SERVING layer (the horizon mint scopes the owned names to the
    /// report's own tick count — Lane-R's stale law, now one named
    /// structure at both doors) — then holds the serving surface's
    /// bytes THROUGH THE DOOR'S OWN one-handle bounded read. A
    /// checkpoint read failure is DEFERRED to the anchor — the
    /// door-parity law: the door only touches a checkpoint when a
    /// seek anchors on it, so the recorded open-time failure replays
    /// there (same class), and a boundary no seek would anchor on
    /// never fails the open.
    ///
    /// # Errors
    ///
    /// Only filesystem errors reaching the report or the checkpoint
    /// directory itself; every admission divergence the package
    /// carries is the returned [`SeekVerdict`], never an error.
    pub fn open(root: &Path) -> std::io::Result<Result<ReplaySession, SeekVerdict>> {
        let report = match load_and_admit(root)? {
            Ok(report) => report,
            Err(verdict) => return Ok(Err(SeekVerdict::Admission(verdict))),
        };
        let owned = match admitted_listing(root)? {
            InspectedListing::Owned { boundaries } => boundaries,
            InspectedListing::Refused(detail) => {
                return Ok(Err(SeekVerdict::Checkpoint { detail }));
            }
        };
        // THE SERVING SURFACE (the horizon the held payloads ride):
        // the mint is the ONE place a checkpoint's bytes can enter
        // this session's memory — every held boundary sits at or
        // below the report's own tick count, read at its
        // boundary-consistent ceiling (the payload-horizon law; the
        // mint's doc carries the full form).
        let boundaries = serving_surface(report.total_ticks, owned);
        let mut held = BTreeMap::new();
        for &boundary in &boundaries {
            let path = checkpoint_path(root, boundary);
            let file = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("checkpoint")
                .to_owned();
            let state = match read_checkpoint_file(&path, boundary, &file) {
                Ok(Ok(bytes)) => HeldCheckpoint::Bytes(bytes),
                Ok(Err(refusal)) => HeldCheckpoint::Refused(refusal),
                // Fresh-door errors keep their original object and raw OS
                // code. Only the held kind/string gains the base name;
                // generation hashing this message intentionally attributes
                // corrupt generations to that diagnostic.
                Err(error) => HeldCheckpoint::Unreadable(error.kind(), format!("{file}: {error}")),
            };
            held.insert(boundary, state);
        }
        let generation = generation_identity(&report, &held);
        Ok(Ok(ReplaySession {
            report,
            boundaries,
            held,
            generation,
        }))
    }

    /// The report's own tick count — the timeline's length (the D5
    /// ruling: "derive length from the report"; the controller never
    /// infers it from the markers or the last verdict).
    #[must_use]
    pub fn total_ticks(&self) -> u64 {
        self.report.total_ticks
    }

    /// The SERVING SURFACE — the owned boundaries within the
    /// report's own horizon, ascending (the readable markers; the
    /// serving mint at open drops every beyond-horizon name BEFORE
    /// any read, so such a name is never advertised and never held —
    /// Lane-R's stale law, carried by the shared serving layer).
    #[must_use]
    pub fn boundaries(&self) -> &[u64] {
        &self.boundaries
    }

    /// The generation identity (the ruling's "expose its identity"):
    /// the deterministic digest over the admitted state. Two opens
    /// of the same package produce the same identity (the
    /// cross-process determinism witness pins it); a changed package
    /// re-opened yields a different one.
    #[must_use]
    pub fn generation_hex(&self) -> &str {
        &self.generation
    }

    /// Seeks to `target` over the held generation (the
    /// uncancellable convenience form of [`ReplaySession::
    /// seek_cancellable`]).
    ///
    /// # Errors
    ///
    /// Only the replayed open-time checkpoint failure for an anchor
    /// the session could not hold (the door-parity class); every
    /// divergence the generation carries is the returned verdict.
    pub fn seek(&self, target: u64) -> std::io::Result<SeekVerdict> {
        match self.seek_cancellable(target, |_| false)? {
            Some(verdict) => Ok(verdict),
            None => unreachable!("the constant-false hook never cancels"),
        }
    }

    /// The cancellable seek (the D5 ruling's in-flight cancellation):
    /// `cancelled` is consulted at the request door and per replay
    /// batch (the tick) — a cancellation mid-replay yields NO verdict
    /// (`None`), never a partial Match; the caller's position stands.
    ///
    /// # Errors
    ///
    /// Only the replayed open-time checkpoint failure for an anchor
    /// the session could not hold (the door-parity class).
    pub fn seek_cancellable(
        &self,
        target: u64,
        cancelled: impl Fn(u64) -> bool,
    ) -> std::io::Result<Option<SeekVerdict>> {
        if target == 0 || target > self.report.total_ticks {
            return Ok(Some(SeekVerdict::Target {
                requested: target,
                total: self.report.total_ticks,
            }));
        }
        let Some(boundary) = self.boundaries.iter().copied().rfind(|b| *b <= target) else {
            let anchor = SeekAnchor {
                session: PlaySession::start(self.report.snapshot),
                from_tick: 0,
            };
            return Ok(Some(
                match seek_core(&self.report, anchor, target, &cancelled) {
                    SeekOutcome::Verdict(verdict) => verdict,
                    SeekOutcome::Cancelled => return Ok(None),
                },
            ));
        };
        let anchor = match self.held.get(&boundary) {
            Some(HeldCheckpoint::Bytes(bytes)) => {
                // The refusal's file name rides the writer's exact
                // spelling (the same string the door's path carries).
                let file = format!("checkpoint-{boundary}.bin");
                match restore_checkpoint(boundary, bytes, &file) {
                    Ok(session) => SeekAnchor {
                        session,
                        from_tick: boundary,
                    },
                    Err(detail) => return Ok(Some(SeekVerdict::Checkpoint { detail })),
                }
            }
            Some(HeldCheckpoint::Refused(detail)) => {
                return Ok(Some(SeekVerdict::Checkpoint {
                    detail: detail.clone(),
                }));
            }
            Some(HeldCheckpoint::Unreadable(kind, message)) => {
                return Err(std::io::Error::new(*kind, message.clone()));
            }
            None => unreachable!("every inspected boundary is held at open"),
        };
        Ok(Some(
            match seek_core(&self.report, anchor, target, &cancelled) {
                SeekOutcome::Verdict(verdict) => verdict,
                SeekOutcome::Cancelled => return Ok(None),
            },
        ))
    }
}

/// The generation identity (the ruling's "expose its identity"): a
/// deterministic digest over the ADMITTED state — the report's own
/// fields in fixed order (the Encoder's wire discipline: f32 axes as
/// bit patterns, i8 axes as their two's-complement bits, no float
/// formatting, no clocks, no paths) + every HELD boundary's state
/// (bytes digest / typed refusal / io failure, ascending by tick) —
/// held means the owned boundaries within the report's range, so no
/// file no answer can reach speaks through the identity (Lane-R's
/// stale law). Two opens of the same package produce the
/// byte-identical identity (the determinism witness pins it across
/// processes); the identity names the admitted generation a session's
/// answers are attributed to.
fn generation_identity(report: &Report, held: &BTreeMap<u64, HeldCheckpoint>) -> String {
    let mut encoder = engine_core::Encoder::new();
    encoder.write_str(REPLAY_GENERATION_DOMAIN);
    encoder.write_u32(report.format);
    encoder.write_str(&report.build_version);
    encoder.write_str(&report.trace_algo);
    encoder.write_str(&report.dynamics_algo);
    encoder.write_str(&report.commit);
    encoder.write_str(&report.tree);
    encoder.write_str(&report.provenance);
    encoder.write_u32(report.tick_hz);
    encoder.write_u64(report.total_ticks);
    for axis in report.snapshot {
        encoder.write_u32(axis.to_bits());
    }
    for asset in &report.assets {
        encoder.write_str(&asset.name);
        encoder.write_str(&asset.sha256_hex);
    }
    for segment in &report.segments {
        encoder.write_u64(segment.ticks);
        encoder.write_u8(segment.intent.forward as u8);
        encoder.write_u8(segment.intent.strafe as u8);
        encoder.write_u8(u8::from(segment.intent.jump_pressed));
        encoder.write_u8(u8::from(segment.intent.sprint));
        encoder.write_u32(segment.intent.look.0.to_bits());
        encoder.write_u32(segment.intent.look.1.to_bits());
    }
    for row in &report.ticks {
        encoder.write_u64(row.tick);
        encoder.write_str(&row.trace);
        encoder.write_str(&row.dynamics);
    }
    for (boundary, state) in held {
        encoder.write_u64(*boundary);
        match state {
            HeldCheckpoint::Bytes(bytes) => {
                encoder.write_u8(1);
                encoder.write_bytes(&sha256::digest(bytes));
            }
            HeldCheckpoint::Refused(detail) => {
                encoder.write_u8(2);
                encoder.write_str(&format!("{detail:?}"));
            }
            HeldCheckpoint::Unreadable(kind, message) => {
                encoder.write_u8(3);
                encoder.write_str(&format!("{kind:?} {message}"));
            }
        }
    }
    let digest = sha256::digest(&encoder.into_bytes());
    crate::replay_report::sha256_hex_of_digest(&digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay_report::{
        CANONICAL_CRATE_TRANSLATION, TOTAL_TICKS, Verdict, canonical_intent_at, dynamics_digest,
    };
    use engine_core::{DynamicsConfig, DynamicsWorld};
    use std::io::Write as _;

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

        // Trailing bytes past the composed stream. [RATIFIED-AMENDED,
        // L2] The byte ceiling now refuses this padded artifact BEFORE
        // decode — the diagnostic class moves Malformed→OverBudget
        // (the refusal still happens, earlier; the ceiling is the
        // owner's ratified precedence at this door, the same class
        // change L1 documents at the play doors).
        let mut trailing = good.clone();
        trailing.push(0);
        assert!(matches!(
            restore_checkpoint(90, &trailing, "checkpoint-90.bin"),
            Err(CheckpointRefusal::OverBudget { .. })
        ));

        // Truncated mid-section (SHORTER stays the decoder's own
        // class — the ceiling never short-circuits a length a
        // legitimate form could carry).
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

    /// The fail-closed restore witnesses for the review round's
    /// findings (A/B): byte surgery on a REAL checkpoint's wire —
    /// the offsets are the wire's own fixed order (the header, the
    /// length-prefixed dynamics blob, then the driver section:
    /// domain 39 B, version 4 B, the state 34 B, the previous state
    /// 34 B, the hold flag, the pending input, then the counters).
    struct WireOffsets {
        driver_start: usize,
    }

    fn wire_offsets(bytes: &[u8]) -> WireOffsets {
        let blob_len = u64::from_le_bytes(bytes[56..64].try_into().unwrap()) as usize;
        WireOffsets {
            driver_start: 64 + blob_len,
        }
    }

    /// Doctors the driver STATE's position-X low byte (a decodable
    /// but wrong state — the exact-boundary false-green shape).
    fn doctor_state_position(bytes: &[u8]) -> Vec<u8> {
        let mut doctored = bytes.to_vec();
        let at = wire_offsets(bytes).driver_start + 43;
        doctored[at] ^= 0x01;
        doctored
    }

    /// Doctors the driver's EXECUTED-TICK counter (8 B little-endian,
    /// past the two states, the hold flag, and the pending input).
    fn doctor_executed_ticks(bytes: &[u8], value: u64) -> Vec<u8> {
        let mut doctored = bytes.to_vec();
        let at = wire_offsets(bytes).driver_start + 129;
        doctored[at..at + 8].copy_from_slice(&value.to_le_bytes());
        doctored
    }

    /// Splices a ZERO-BODY dynamics blob into a real checkpoint (a
    /// structurally valid wire — `DynamicsWorld::decode` admits an
    /// empty world — whose restore used to panic in the player
    /// world's crate-body expect, escaping the verdict contract).
    fn splice_empty_dynamics(bytes: &[u8]) -> Vec<u8> {
        let offsets = wire_offsets(bytes);
        let blob_len = offsets.driver_start - 64;
        let player = crate::player_demo::demo_player_config();
        let empty_world = DynamicsWorld::new(DynamicsConfig {
            gravity: player.gravity,
            terminal_fall: player.terminal_fall,
        });
        let mut encoder = engine_core::Encoder::new();
        empty_world.encode(&mut encoder);
        let empty = encoder.into_bytes();
        let mut doctored = bytes[..56].to_vec();
        doctored.extend_from_slice(&(empty.len() as u64).to_le_bytes());
        doctored.extend_from_slice(&empty);
        doctored.extend_from_slice(&bytes[64 + blob_len..]);
        doctored
    }

    /// FINDING B (the review round): an exact-boundary seek whose
    /// checkpoint carries a doctored STATE — structurally decodable,
    /// internally inconsistent (the state is not the trace's last
    /// entry) — must refuse typed, never report a silent match. At
    /// the pre-fix tree the empty row range `[from..from]` skipped
    /// every comparison and the verdict was `match` (the false
    /// green).
    #[test]
    fn a_doctored_state_at_an_exact_boundary_seek_refuses_typed() {
        let root = fresh_dir("finding-b-state");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();
        std::fs::write(checkpoint_path(&root, 90), doctor_state_position(&good)).unwrap();

        let verdict = verify_seek(&root, 90).expect("the package reads");
        let refusal = match &verdict {
            SeekVerdict::Checkpoint { detail } => detail.clone(),
            other => panic!(
                "the doctored state refuses typed at the exact boundary (got {:?})",
                other.output_lines()
            ),
        };
        assert!(
            matches!(refusal, CheckpointRefusal::Malformed { ref reason, .. } if reason
                .contains("the driver's state is not its last trace entry")),
            "the refusal names the internal inconsistency: {refusal:?}"
        );
        assert_eq!(verdict.exit_code(), 3);
    }

    /// FINDING B, the report-evidence half: a checkpoint whose TRACE
    /// HISTORY was doctored is caught BEFORE any replay — at the
    /// anchor, against the report's own row. Two shapes, two
    /// verdicts, both principled: a doctored LAST trace entry breaks
    /// the driver's own internal consistency (the state is no longer
    /// the entry the tick pushed) and refuses in the schema family;
    /// a doctored EARLIER entry is internally consistent but
    /// diverges from the report's row at the boundary — the first
    /// divergent tick IS the boundary, in the player-trace domain
    /// alone (the black-box arm pins the same shape through the CLI).
    #[test]
    fn a_doctored_trace_at_the_anchor_reports_the_boundary_tick() {
        let root = fresh_dir("finding-b-trace");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();

        // The LAST entry (the boundary tick's own): the internal
        // consistency check refuses it typed.
        let mut doctored = good.clone();
        let at = doctored.len() - 26;
        doctored[at] ^= 0x01;
        std::fs::write(checkpoint_path(&root, 90), doctored).unwrap();
        let verdict = verify_seek(&root, 105).expect("the package reads");
        match &verdict {
            SeekVerdict::Checkpoint { detail } => {
                assert!(
                    matches!(detail, CheckpointRefusal::Malformed { reason, .. } if reason
                        .contains("the driver's state is not its last trace entry")),
                    "the last-entry doctor breaks the internal consistency: {detail:?}"
                );
            }
            other => panic!(
                "the last-entry doctor refuses in the schema family (got {:?})",
                other.output_lines()
            ),
        }
        assert_eq!(verdict.exit_code(), 3);

        // An EARLIER entry (the previous tick's): internally
        // consistent, but the anchor's digests diverge from the
        // report's row at the boundary.
        let mut doctored = good.clone();
        let at = doctored.len() - 52;
        doctored[at] ^= 0x01;
        std::fs::write(checkpoint_path(&root, 90), doctored).unwrap();
        let verdict = verify_seek(&root, 105).expect("the package reads");
        match &verdict {
            SeekVerdict::Execution {
                first_tick,
                trace,
                dynamics,
                ..
            } => {
                assert_eq!(*first_tick, 90, "the divergence is the anchor's own row");
                assert!(trace.is_some(), "the trace domain diverged");
                assert!(dynamics.is_none(), "the dynamics row still matches");
            }
            other => panic!(
                "the earlier-entry doctor reports the boundary tick (got {:?})",
                other.output_lines()
            ),
        }
        assert_eq!(verdict.exit_code(), 6);
    }

    /// FINDING A (the counters): a checkpoint whose driver
    /// executed-tick counter disagrees with the boundary it is filed
    /// under refuses typed — the mismatched-counter shape (a seek
    /// that silently misreported, or worse, indexed past the
    /// script), and the u64::MAX shape whose next increment would
    /// overflow (`tick += 1` — a deferred panic at the pre-fix tree).
    #[test]
    fn a_checkpoint_with_foreign_counters_refuses_typed() {
        let root = fresh_dir("finding-a-counters");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();

        for value in [91u64, u64::MAX] {
            std::fs::write(
                checkpoint_path(&root, 90),
                doctor_executed_ticks(&good, value),
            )
            .unwrap();
            let verdict = verify_seek(&root, 105).expect("the package reads");
            match &verdict {
                SeekVerdict::Checkpoint {
                    detail:
                        CheckpointRefusal::Counters {
                            boundary, executed, ..
                        },
                } => {
                    assert_eq!(*boundary, 90);
                    assert_eq!(*executed, value);
                }
                other => panic!(
                    "the counter {value} refuses typed (got {:?})",
                    other.output_lines()
                ),
            }
            assert_eq!(verdict.exit_code(), 3);
        }
    }

    /// FINDING A, the engine-core accounting-invariant leg (the
    /// review round's note 3 — the DIRECT witness): a checkpoint
    /// whose executed-tick counter was doctored DOWN (below its own
    /// honest trace count) violates the driver's accounting (every
    /// entry was pushed by an executed tick) and refuses typed at
    /// the engine-core restore — the leg the boundary-equality
    /// check (the counters witness above) does not cover on its
    /// own. (The count field itself cannot carry this shape: the
    /// wire's own byte-bound refuses an inflated count before the
    /// driver sees it — the invariant's honest reachable shape is
    /// the counter, not the count.)
    #[test]
    fn a_checkpoint_with_an_undercounted_trace_refuses_typed() {
        let root = fresh_dir("finding-a-trace-count");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();
        // The executed counter doctored to 80 while the trace
        // honestly carries 90 entries: the wire reads clean, the
        // accounting does not.
        std::fs::write(checkpoint_path(&root, 90), doctor_executed_ticks(&good, 80)).unwrap();

        let verdict = verify_seek(&root, 105).expect("the package reads");
        let refusal = match &verdict {
            SeekVerdict::Checkpoint { detail } => detail.clone(),
            other => panic!(
                "the undercounted trace refuses typed (got {:?})",
                other.output_lines()
            ),
        };
        assert!(
            matches!(refusal, CheckpointRefusal::Malformed { ref reason, .. } if reason
                .contains("tick accounting is inconsistent")),
            "the refusal names the accounting invariant: {refusal:?}"
        );
        assert_eq!(verdict.exit_code(), 3);
    }

    /// FINDING A (the world half): a checkpoint whose dynamics blob
    /// is a structurally valid ZERO-BODY world — the #278 class at
    /// this door: at the pre-fix tree the restore panicked inside
    /// the player world's crate-body `expect`, escaping the verdict
    /// contract (exit 101, no verdict). The one-crate boundary (this
    /// tree's minimal form; the rebase onto #278 routes it through
    /// the settled `admitted_restored_state`) refuses typed instead.
    #[test]
    fn an_empty_dynamics_world_in_a_checkpoint_refuses_typed() {
        let root = fresh_dir("finding-a-empty-world");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();
        std::fs::write(checkpoint_path(&root, 90), splice_empty_dynamics(&good)).unwrap();

        let verdict = verify_seek(&root, 105).expect("the package reads");
        let refusal = match &verdict {
            SeekVerdict::Checkpoint { detail } => detail.clone(),
            other => panic!(
                "the empty world refuses typed (got {:?})",
                other.output_lines()
            ),
        };
        assert!(
            matches!(refusal, CheckpointRefusal::Malformed { ref reason, .. } if reason
                .contains("exactly one crate body")),
            "the refusal names the one-crate boundary: {refusal:?}"
        );
        assert_eq!(verdict.exit_code(), 3);
    }

    /// FINDING C: the recorder's reset touches ONLY the engine-owned
    /// recording artifacts — a foreign file and a foreign directory
    /// inside `checkpoints/` survive a re-record (at the pre-fix
    /// tree the whole directory was removed, destroying them), and
    /// the retained set is still exactly the retention bound's.
    #[test]
    fn the_recorder_preserves_unrelated_files_in_the_checkpoints_directory() {
        let root = fresh_dir("finding-c-ownership");
        crate::replay_report::record_canonical_package(&root)
            .expect("the first recording succeeds");
        let dir = root.join(CHECKPOINT_DIR);
        std::fs::write(dir.join("operators-notes.txt"), "not the engine's").unwrap();
        std::fs::create_dir_all(dir.join("operator-data")).unwrap();
        std::fs::write(dir.join("operator-data/keep.txt"), "kept").unwrap();
        // A stale ENGINE-OWNED checkpoint from a longer recording is
        // still removed (the recorder owns the checkpoint-*.bin
        // names outright — a re-record is a fresh artifact).
        std::fs::write(dir.join("checkpoint-999999.bin"), b"stale").unwrap();

        crate::replay_report::record_canonical_package(&root).expect("the re-record succeeds");

        assert_eq!(
            std::fs::read_to_string(dir.join("operators-notes.txt")).unwrap(),
            "not the engine's",
            "the foreign file survives the re-record"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("operator-data/keep.txt")).unwrap(),
            "kept",
            "the foreign directory survives the re-record"
        );
        assert!(
            !dir.join("checkpoint-999999.bin").exists(),
            "the stale engine-owned checkpoint is still removed"
        );
        assert_eq!(
            retained_checkpoints(&root),
            vec![90, 120, 150, 180, 210],
            "the retained set is exactly the retention bound's"
        );
    }

    /// G (the owner's 2026-12-18 directive): an exact-boundary seek
    /// whose checkpoint carries a doctored CONTINUATION STATE must
    /// report the divergence AT the boundary, in the `driver-look`
    /// domain, never a silent `Match`. At the pre-fix tree the anchor
    /// validation compared only the (look-blind) trace and dynamics
    /// digests, so this shape reported `match` at 90 and
    /// first-diverging 91 (the codex probe's reproduction, retained
    /// at `codex-probes-f30aeea0.patch`).
    ///
    /// THE PER-FIELD DOCTOR SWEEP (the review round's LOW fold, the
    /// directed stronger option): every field the anchor validation
    /// compares is witnessed DOCTORED in its own arm — all seven
    /// are STORED on the checkpoint wire (none derived), so each is
    /// doctorable at its source offset (the driver section's fixed
    /// order: domain 39, version 4, the state 34 [position 12,
    /// velocity 12, yaw 4, pitch 4, on-ground 1, camera 1], the
    /// previous state 34, the hold flag, the pending-look pair, the
    /// pending-jump flag, the three counters, then the
    /// trace-recording policy flag — R02's field).
    #[test]
    fn a_doctored_anchor_continuation_field_reports_the_boundary_tick_in_the_look_domain() {
        let root = fresh_dir("finding-g-look");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();
        let offsets = wire_offsets(&good);
        let yaw_at = offsets.driver_start + 43 + 24;
        let pitch_at = offsets.driver_start + 43 + 28;
        let hold_at = offsets.driver_start + 111;
        let pending_look_yaw_at = offsets.driver_start + 112;
        let pending_look_pitch_at = offsets.driver_start + 116;
        let pending_jump_at = offsets.driver_start + 120;
        let record_trace_at = offsets.driver_start + 145;

        let add_one = |at: usize| {
            move |bytes: &[u8]| {
                let mut doctored = bytes.to_vec();
                let original = f32::from_le_bytes(doctored[at..at + 4].try_into().unwrap());
                doctored[at..at + 4].copy_from_slice(&(original + 1.0).to_le_bytes());
                doctored
            }
        };
        let set_word = |at: usize| {
            move |bytes: &[u8]| {
                let mut doctored = bytes.to_vec();
                doctored[at..at + 4].copy_from_slice(&1.0f32.to_le_bytes());
                doctored
            }
        };
        let set_flag = |at: usize, value: u8| {
            move |bytes: &[u8]| {
                let mut doctored = bytes.to_vec();
                doctored[at] = value;
                doctored
            }
        };
        /// One field-doctor: byte surgery at a fixed offset.
        type Doctor = Box<dyn Fn(&[u8]) -> Vec<u8>>;
        let doctors: Vec<(&str, Doctor)> = vec![
            (
                "the state's yaw (the codex probe's shape)",
                Box::new(add_one(yaw_at)),
            ),
            (
                "the state's pitch (still inside the clamp, decodable)",
                Box::new(add_one(pitch_at)),
            ),
            (
                "the pending-look yaw word",
                Box::new(set_word(pending_look_yaw_at)),
            ),
            (
                "the pending-look pitch word",
                Box::new(set_word(pending_look_pitch_at)),
            ),
            (
                "the pending-jump flag",
                Box::new(set_flag(pending_jump_at, 1)),
            ),
            (
                "the pose-hold flag (the honest hold at a recorder boundary is SET)",
                Box::new(set_flag(hold_at, 0)),
            ),
            (
                "the trace-recording policy flag (the recorder never disables it)",
                Box::new(set_flag(record_trace_at, 0)),
            ),
        ];

        for (label, doctor) in doctors {
            std::fs::write(checkpoint_path(&root, 90), doctor(&good)).unwrap();
            let verdict = verify_seek(&root, 90).expect("the package reads");
            match &verdict {
                SeekVerdict::Execution {
                    first_tick,
                    trace,
                    dynamics,
                    look,
                } => {
                    assert_eq!(
                        *first_tick, 90,
                        "{label}: the divergence is AT the anchor's boundary"
                    );
                    assert!(trace.is_none(), "{label}: the trace digest still matches");
                    assert!(
                        dynamics.is_none(),
                        "{label}: the dynamics digest still matches"
                    );
                    assert!(
                        look.is_some(),
                        "{label}: the look domain carries the divergence"
                    );
                }
                other => panic!(
                    "{label}: the doctored field reports the boundary in the look domain \
                     (got {:?})",
                    other.output_lines()
                ),
            }
            assert_eq!(verdict.exit_code(), 6, "{label}: the execution exit code");
            let lines = verdict.output_lines();
            assert!(
                lines.contains(&"divergence-domains driver-look".to_owned()),
                "{label}: the domains line names the look domain: {lines:?}"
            );
        }

        // The forward half of the yaw shape (the codex probe's own
        // signal): a seek PAST the doctored anchor reports the SAME
        // boundary divergence — the anchor validation runs before
        // any replay on every seek, so the corrupt anchor is reported
        // AT 90 on the forward path too (the pre-G tree's only signal
        // was the first replayed tick, 91 — the anchor check now
        // precedes and names it at the boundary).
        let yaw_doctor = add_one(yaw_at);
        std::fs::write(checkpoint_path(&root, 90), yaw_doctor(&good)).unwrap();
        let verdict = verify_seek(&root, 91).expect("the package reads");
        match &verdict {
            SeekVerdict::Execution {
                first_tick, look, ..
            } => {
                assert_eq!(
                    *first_tick, 90,
                    "the forward seek reports the anchor's boundary divergence"
                );
                assert!(
                    look.is_some(),
                    "the look domain carries it on the forward path too"
                );
            }
            other => panic!(
                "the forward seek reports the boundary divergence (got {:?})",
                other.output_lines()
            ),
        }

        // The honest file restored: the package verifies again.
        std::fs::write(checkpoint_path(&root, 90), &good).unwrap();
        let verdict = verify_seek(&root, 90).expect("the package reads");
        assert_eq!(
            verdict.exit_code(),
            0,
            "the honest anchor verifies: {:?}",
            verdict.output_lines()
        );
    }

    /// R02 (the owner's 2026-12-19 handoff, item 2 — the anchor's
    /// policy byte): a checkpoint whose TRACE-RECORDING POLICY byte
    /// ALONE is corrupted — the single byte at checkpoint-90's
    /// offset 333 (the driver block + 145: past the wire's header,
    /// the length-prefixed dynamics blob, the driver section's
    /// domain, version, the two states, the hold and pending flags,
    /// and the three counters) flipped from the recorder's 1 to 0.
    /// The policy is CONTINUATION-AFFECTING state — a resumed
    /// session whose policy says stop recording appends no trace
    /// entries, so its per-tick digests diverge from the report's
    /// rows on the FIRST replayed tick — so an incompatible
    /// recording policy must fail AT the anchor: at the pre-fix
    /// tree the exact-boundary seek reported `Match` (the
    /// boundary's own digests still matched; the policy touched
    /// nothing the comparison read) and the first divergence
    /// surfaced only at 91.
    #[test]
    fn a_doctored_trace_policy_reports_divergence_at_the_anchor() {
        let root = fresh_dir("r02-policy-byte");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();
        // The policy byte's site: the wire's own framing (the blob
        // length prefix at 56, the driver section's fixed order) —
        // the charter's computed offset 333 for the one-crate blob.
        let at = wire_offsets(&good).driver_start + 145;
        assert_eq!(
            at, 333,
            "the policy byte sits at the charter's computed site"
        );
        assert_eq!(good[at], 1, "the recorder's policy is trace-on");

        let mut doctored = good.clone();
        doctored[at] = 0;
        std::fs::write(checkpoint_path(&root, 90), &doctored).unwrap();

        // The exact-boundary seek: the doctored policy diverges AT
        // the anchor, in the driver-look domain alone (the trace
        // and dynamics digests still match — only the policy
        // differs).
        let verdict = verify_seek(&root, 90).expect("the package reads");
        match &verdict {
            SeekVerdict::Execution {
                first_tick,
                trace,
                dynamics,
                look,
            } => {
                assert_eq!(
                    *first_tick, 90,
                    "the divergence is AT the anchor's boundary"
                );
                assert!(trace.is_none(), "the trace digest still matches");
                assert!(dynamics.is_none(), "the dynamics digest still matches");
                assert!(
                    look.is_some(),
                    "the look domain carries the policy divergence"
                );
            }
            other => panic!(
                "the doctored policy reports the boundary in the look domain \
                 (got {:?})",
                other.output_lines()
            ),
        }
        assert_eq!(verdict.exit_code(), 6);

        // The forward seek: the anchor validation runs before any
        // replay, so the divergence is reported AT 90 — never the
        // pre-fix tree's first replayed tick 91.
        let verdict = verify_seek(&root, 91).expect("the package reads");
        match &verdict {
            SeekVerdict::Execution {
                first_tick, look, ..
            } => {
                assert_eq!(
                    *first_tick, 90,
                    "the forward seek reports the anchor's boundary divergence"
                );
                assert!(
                    look.is_some(),
                    "the look domain carries it on the forward path"
                );
            }
            other => panic!(
                "the forward seek reports the boundary divergence (got {:?})",
                other.output_lines()
            ),
        }

        // The honest file restored: the package verifies again (the
        // no-drift pin now covers the policy too).
        std::fs::write(checkpoint_path(&root, 90), &good).unwrap();
        let verdict = verify_seek(&root, 90).expect("the package reads");
        assert_eq!(
            verdict.exit_code(),
            0,
            "the honest anchor verifies: {:?}",
            verdict.output_lines()
        );
    }

    /// L2 (the owner's ratified ceiling): the checkpoint file's byte
    /// length is boundary-consistent — `342 + 26·boundary` exactly.
    /// The full matrix: the exact limit (the recorder's own file),
    /// ONE BYTE OVER (the padded artifact), the checked-arithmetic
    /// overflow arm (a near-u64::MAX boundary in a direct restore
    /// call), truncation (the existing decode arms), and a valid
    /// earlier package (the honest anchor one tick forward).
    #[test]
    fn the_checkpoint_file_ceiling_is_boundary_consistent() {
        let root = fresh_dir("l2-ceiling");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();

        // The exact limit: the recorder's own file IS the ceiling.
        assert_eq!(
            good.len(),
            (CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90) as usize,
            "the recorder's boundary-90 file matches the closed form exactly"
        );
        let verdict = verify_seek(&root, 90).expect("the package reads");
        assert_eq!(
            verdict.exit_code(),
            0,
            "the exact-limit file verifies: {:?}",
            verdict.output_lines()
        );

        // One byte over: the padded artifact refuses OVERBUDGET on
        // the seek path — before the file is read (the bounded read;
        // the metadata length alone decides).
        let mut padded = good.clone();
        padded.push(0xAA);
        std::fs::write(checkpoint_path(&root, 90), padded).unwrap();
        let verdict = verify_seek(&root, 90).expect("the package reads");
        match &verdict {
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::OverBudget { file, len, max },
            } => {
                assert!(
                    file.ends_with("checkpoint-90.bin"),
                    "the refusal names the file"
                );
                assert_eq!(*len, good.len() as u64 + 1);
                assert_eq!(
                    *max,
                    CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90
                );
            }
            other => panic!(
                "the padded file refuses over-budget (got {:?})",
                other.output_lines()
            ),
        }
        assert_eq!(verdict.exit_code(), 3);

        // The overflow arm: a boundary tick whose closed-form ceiling
        // is not representable refuses typed (checked arithmetic,
        // never a wrap into acceptance) — reachable for direct
        // restore callers (the file-name parser admits any u64).
        let refusal = match restore_checkpoint(u64::MAX, &good, "checkpoint-max.bin") {
            Err(refusal) => refusal,
            Ok(_) => panic!("the u64::MAX boundary refuses typed"),
        };
        assert!(
            matches!(refusal, CheckpointRefusal::Overflow { boundary, .. } if boundary == u64::MAX),
            "the overflow arm refuses typed: {refusal:?}"
        );

        // Truncation: the existing decode arms keep their class (the
        // ceiling never short-circuits a length a legitimate form
        // could carry).
        let mut truncated = good.clone();
        truncated.truncate(truncated.len() - 1);
        let refusal = match restore_checkpoint(90, &truncated, "checkpoint-90.bin") {
            Err(refusal) => refusal,
            Ok(_) => panic!("the truncated file refuses typed"),
        };
        assert!(
            matches!(refusal, CheckpointRefusal::Malformed { .. }),
            "truncation stays the decode's own class: {refusal:?}"
        );

        // A valid earlier package: the honest anchor, one replayed
        // tick forward, verifies Match (the no-drift pin — the
        // continuation fold equals the real state on every honest
        // checkpoint).
        std::fs::write(checkpoint_path(&root, 90), good).unwrap();
        let verdict = verify_seek(&root, 91).expect("the package reads");
        assert_eq!(
            verdict.exit_code(),
            0,
            "the honest anchor verifies forward: {:?}",
            verdict.output_lines()
        );
    }

    /// THE PEAK-ALLOCATION WITNESS (the item-7 matrix's "peak
    /// allocation" arm): the crate's own `test_allocations`
    /// counting-allocator facility, extended with the live-bytes
    /// watermark — `measure_peak` (see `test_allocations.rs`; the
    /// engine-animation crowd-census and engine-persist
    /// hash-stream precedents). The harness's parallel tests run on
    /// other threads and never pollute the window; a free of
    /// pre-window memory can only deflate the count, never inflate
    /// it, so the watermark bounds exactly what the measured call
    /// itself allocated at its peak.
    use crate::test_allocations::measure_peak;

    /// The item-7 battery's shared fixture: a checkpoint STREAM —
    /// a fifo standing in for `checkpoints/checkpoint-90.bin` whose
    /// stat is always empty while a connected writer delivers
    /// `stream` bytes past the ceiling. This is the deterministic
    /// PUBLIC-DOOR growth shape (the R02 review's stat→read escape:
    /// the stat under-reports, the content arrives under the read);
    /// the open handshake synchronizes reader and writer, so no
    /// timing race exists. `stream` stays under the pipe's 64 KiB
    /// buffer so the writer never blocks when the capped reader
    /// stops early (its unread remainder is refused with EPIPE —
    /// deliberately ignored). cfg(unix): the Windows arm is OPEN
    /// (the marker convention); the seam battery's growth and
    /// replacement arms below cover the behavior there.
    #[cfg(unix)]
    fn stream_checkpoint(
        root: &Path,
        boundary: u64,
        stream: Vec<u8>,
    ) -> std::thread::JoinHandle<()> {
        std::fs::create_dir_all(root.join(CHECKPOINT_DIR)).unwrap();
        let fifo = checkpoint_path(root, boundary);
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo runs on the unix leg");
        assert!(status.success(), "the stream fixture exists");
        let writer_path = fifo.clone();
        std::thread::spawn(move || {
            let mut writer = std::fs::OpenOptions::new()
                .write(true)
                .open(&writer_path)
                .expect("the stream's writer end connects");
            let _ = writer.write_all(&stream);
        })
    }

    /// ITEM 7, the growth arm at the PUBLIC door: a stream that
    /// outgrows the stat the reader trusted is refused `OverBudget`
    /// at the OBSERVED READ LENGTH — the ceiling plus exactly ONE
    /// overflow byte — never read whole. At the pre-fix tree the
    /// read was `std::fs::read` to EOF: the whole 60,000-byte
    /// stream was consumed and allocated before the (correct)
    /// over-budget refusal — the allocation escape this fix closes
    /// (the gap's shape per the R02 review; RED at `520e3d57`,
    /// rebound-evidence/red-*.log).
    #[cfg(unix)]
    #[test]
    fn a_stream_that_outgrows_its_stat_is_refused_at_the_ceiling_plus_one() {
        let root = fresh_dir("r07-fifo-shape");
        let writer = stream_checkpoint(&root, 90, vec![0xD5u8; 60_000]);
        let ceiling = CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90;

        let refusal = match seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, 105)
            .expect("the scratch root reads")
        {
            Err(refusal) => refusal,
            Ok(anchor) => panic!(
                "the grown stream refuses (anchored at {})",
                anchor.from_tick
            ),
        };
        match refusal {
            CheckpointRefusal::OverBudget { file, len, max } => {
                assert!(
                    file.ends_with("checkpoint-90.bin"),
                    "the refusal names the file: {file}"
                );
                assert_eq!(
                    len,
                    ceiling + 1,
                    "the observed read length: the ceiling plus the one overflow byte"
                );
                assert_eq!(
                    max, ceiling,
                    "the budget is the boundary-consistent ceiling"
                );
            }
            other => panic!("the grown stream refuses over-budget (got {other:?})"),
        }
        writer.join().expect("the stream's writer completes");
    }

    /// ITEM 7, the peak-allocation arm at the PUBLIC door: reading
    /// a stream far past the ceiling allocates no more than the
    /// capped bound — the stat-prebounded buffer grown by arriving
    /// bytes, at worst two cap-sized buffers transiently (the vec's
    /// exact-reserve growth reallocates the stat-sized initial
    /// buffer away) — never the stream's own 60,000 bytes. At the
    /// pre-fix tree `std::fs::read` allocated the whole stream
    /// (read-to-EOF growth) — the escape witnessed RED at
    /// `520e3d57`.
    #[cfg(unix)]
    #[test]
    fn a_stream_that_outgrows_its_stat_is_read_without_allocating_its_content() {
        let root = fresh_dir("r07-fifo-peak");
        let writer = stream_checkpoint(&root, 90, vec![0xD5u8; 60_000]);
        let ceiling = CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90;

        let (refusal, peak) = measure_peak(|| {
            match seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, 105)
                .expect("the scratch root reads")
            {
                Err(refusal) => refusal,
                Ok(anchor) => panic!(
                    "the grown stream refuses (anchored at {})",
                    anchor.from_tick
                ),
            }
        });
        assert!(
            matches!(refusal, CheckpointRefusal::OverBudget { .. }),
            "the grown stream refuses over-budget: {refusal:?}"
        );
        assert!(
            peak <= 2 * (ceiling as i64 + 1) + 512,
            "the capped read's peak live bytes {peak} stay within the ceiling-derived bound \
             (two cap-sized buffers at worst, plus name-scale locals) — never the stream's \
             own 60,000 bytes"
        );
        writer.join().expect("the stream's writer completes");
    }

    /// ITEM 7, the PRESERVED fast refusal (the brief's clause): a
    /// file the ceiling already refuses — a padded boundary-90
    /// artifact of 60,000 bytes — refuses `OverBudget` on the STAT
    /// alone, with ZERO content allocation (the peak stays at the
    /// name-and-path scale, an order below the 2,682-byte content
    /// bound the ceiling names). The `len` diagnostic keeps the
    /// stat's own value (the padded-file battery's contract, R02's
    /// residual note).
    #[test]
    fn the_oversized_checkpoint_refusal_allocates_no_content() {
        let root = fresh_dir("r07-oversized");
        std::fs::create_dir_all(root.join(CHECKPOINT_DIR)).unwrap();
        std::fs::write(checkpoint_path(&root, 90), vec![0x5Au8; 60_000]).unwrap();
        let ceiling = CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90;

        let (refusal, peak) = measure_peak(|| {
            match seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, 105)
                .expect("the scratch root reads")
            {
                Err(refusal) => refusal,
                Ok(anchor) => panic!(
                    "the oversized file refuses (anchored at {})",
                    anchor.from_tick
                ),
            }
        });
        match refusal {
            CheckpointRefusal::OverBudget { file, len, max } => {
                assert!(
                    file.ends_with("checkpoint-90.bin"),
                    "the refusal names the file: {file}"
                );
                assert_eq!(len, 60_000, "the len diagnostic keeps the stat's own value");
                assert_eq!(
                    max, ceiling,
                    "the budget is the boundary-consistent ceiling"
                );
            }
            other => panic!("the oversized file refuses over-budget (got {other:?})"),
        }
        assert!(
            peak <= 2048,
            "the fast refusal allocates names and paths only: {peak} live bytes at peak \
             (the 60,000-byte content is never allocated)"
        );
    }

    /// ITEM 7, the overflow arm at the PUBLIC door (the existing
    /// typed refusal, pinned): a boundary whose closed-form ceiling
    /// is not representable — a near-u64::MAX tick the file-name
    /// parser admits — refuses `Overflow` through the checked
    /// arithmetic, never a wrap into acceptance.
    #[test]
    fn a_boundary_whose_ceiling_is_unrepresentable_refuses_typed_at_the_seek() {
        let root = fresh_dir("r07-ceiling-overflow");
        std::fs::create_dir_all(root.join(CHECKPOINT_DIR)).unwrap();
        std::fs::write(checkpoint_path(&root, u64::MAX), b"anything at all").unwrap();

        let refusal = match seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, u64::MAX)
            .expect("the scratch root reads")
        {
            Err(refusal) => refusal,
            Ok(anchor) => panic!(
                "the unrepresentable ceiling refuses (anchored at {})",
                anchor.from_tick
            ),
        };
        assert!(
            matches!(refusal, CheckpointRefusal::Overflow { boundary, .. } if boundary == u64::MAX),
            "the overflow arm refuses typed: {refusal:?}"
        );
    }

    /// ITEM 7, the replacement arm (the seam the R3 relay named —
    /// stat one file, replace the path, read the pinned handle): a
    /// longer foreign file that takes the checkpoint's path CANNOT
    /// swap content under the ONE opened handle — the read returns
    /// the original inode's bytes whole (the exact-fit read), they
    /// still restore (the valid continuation of the pinned
    /// content), and a FRESH open of the path re-resolves to the
    /// replacement and refuses it at the fast refusal (the stat's
    /// own 60,000 in the `len` diagnostic). At the pre-fix tree the
    /// path was re-opened for the read, so the replacement's whole
    /// content was read and allocated instead — the other half of
    /// the stat→read escape.
    #[test]
    fn the_one_handle_read_pins_the_inode_against_replacement() {
        let root = fresh_dir("r07-replacement");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let path = checkpoint_path(&root, 90);
        let good = std::fs::read(&path).unwrap();
        let ceiling = CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90;
        assert_eq!(
            good.len() as u64,
            ceiling,
            "the honest file is the exact fit"
        );

        // The one handle, opened BEFORE the replacement: its inode
        // is pinned for the read's whole lifetime.
        let mut handle = std::fs::File::open(&path).unwrap();
        let stat_len = handle.metadata().unwrap().len();
        assert_eq!(stat_len, good.len() as u64);

        // The replacement: a 60,000-byte foreign file renamed over
        // the path (a fresh inode at the same name).
        let staging = root.join(CHECKPOINT_DIR).join("replacement.tmp");
        std::fs::write(&staging, vec![0x5Au8; 60_000]).unwrap();
        std::fs::rename(&staging, &path).unwrap();

        let (bytes, peak) = measure_peak(|| {
            read_bounded(&mut handle, stat_len, 90, ceiling, "checkpoint-90.bin")
                .expect("the pinned inode reads")
        });
        let bytes = bytes.expect("the pinned inode's content is in budget");
        assert_eq!(
            bytes, good,
            "the replacement cannot swap content under the one handle"
        );
        assert!(
            peak <= ceiling as i64 + 1 + 512,
            "the pinned read's peak live bytes {peak} stay at the cap plus name-scale \
             locals (the stat-prebounded buffer never grows past the cap)"
        );
        assert!(
            restore_checkpoint(90, &bytes, "checkpoint-90.bin").is_ok(),
            "the pinned original content still restores (the valid continuation)"
        );

        // The path-level view re-resolves on a fresh open: the
        // replacement's own stat refuses it before any read.
        let refusal = match seek_anchor(&root, CANONICAL_CRATE_TRANSLATION, 105)
            .expect("the scratch root reads")
        {
            Err(refusal) => refusal,
            Ok(anchor) => panic!("the replacement refuses (anchored at {})", anchor.from_tick),
        };
        match refusal {
            CheckpointRefusal::OverBudget { file, len, max } => {
                assert!(
                    file.ends_with("checkpoint-90.bin"),
                    "the refusal names the file"
                );
                assert_eq!(
                    len, 60_000,
                    "the fresh open's stat is the replacement's own"
                );
                assert_eq!(max, ceiling);
            }
            other => panic!("the replacement refuses over-budget (got {other:?})"),
        }
    }

    /// ITEM 7, the growth arm at the seam (cross-platform — the
    /// Windows coverage for the cfg(unix) public-door witness): a
    /// file that GROWS under the one handle after its stat was
    /// taken (content appended to the pinned inode) is read only to
    /// the ceiling plus exactly ONE overflow byte, refusing
    /// `OverBudget` at that OBSERVED read length — never the grown
    /// file's whole content.
    #[test]
    fn a_file_that_grows_under_the_handle_is_capped_at_the_ceiling_plus_one() {
        let root = fresh_dir("r07-growth");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let path = checkpoint_path(&root, 90);
        let good = std::fs::read(&path).unwrap();
        let ceiling = CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90;

        let mut handle = std::fs::File::open(&path).unwrap();
        let stat_len = handle.metadata().unwrap().len();
        assert_eq!(stat_len, good.len() as u64);

        // The growth: 4,000 bytes appended to the SAME inode, after
        // the handle's stat, before its read.
        let mut appender = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        appender.write_all(&[0xAAu8; 4_000]).unwrap();
        drop(appender);

        let (outcome, peak) = measure_peak(|| {
            read_bounded(&mut handle, stat_len, 90, ceiling, "checkpoint-90.bin")
                .expect("the grown file reads to its cap")
        });
        match outcome {
            Err(CheckpointRefusal::OverBudget { file, len, max }) => {
                assert!(
                    file.ends_with("checkpoint-90.bin"),
                    "the refusal names the file"
                );
                assert_eq!(len, ceiling + 1, "the observed read length: the cap");
                assert_eq!(
                    max, ceiling,
                    "the budget is the boundary-consistent ceiling"
                );
            }
            other => panic!("the grown file refuses over-budget (got {other:?})"),
        }
        assert!(
            peak <= ceiling as i64 + 1 + 512,
            "the capped read's peak live bytes {peak} stay at the cap plus name-scale \
             locals (the stat-prebounded buffer never grows past the cap)"
        );
    }

    /// ITEM 7, the truncation arm: a file that SHRINKS under the
    /// one handle after its stat was taken reads only the prefix
    /// actually present, and the short prefix stays the decoder's
    /// OWN truncation class (`Malformed`) — the ceiling never
    /// short-circuits a length a legitimate form could carry, and
    /// no behavior changes for the shrunk file (R02's spec clause).
    #[test]
    fn a_file_that_shrinks_under_the_handle_keeps_the_decoders_truncation_class() {
        let root = fresh_dir("r07-shrink");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let path = checkpoint_path(&root, 90);
        let good = std::fs::read(&path).unwrap();
        let ceiling = CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90;

        let mut handle = std::fs::File::open(&path).unwrap();
        let stat_len = handle.metadata().unwrap().len();
        assert_eq!(stat_len, good.len() as u64);

        // The shrink: the same inode truncated to 2,000 bytes,
        // after the handle's stat, before its read.
        let shrinker = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        shrinker.set_len(2_000).unwrap();
        drop(shrinker);

        let bytes = read_bounded(&mut handle, stat_len, 90, ceiling, "checkpoint-90.bin")
            .expect("the shrunk file reads its prefix")
            .expect("the shrunk prefix is in budget");
        assert_eq!(
            bytes,
            good[..2_000],
            "the read returns exactly the prefix actually present"
        );
        let refusal = restore_checkpoint(90, &bytes, "checkpoint-90.bin")
            .err()
            .expect("the truncated prefix refuses");
        assert!(
            matches!(refusal, CheckpointRefusal::Malformed { .. }),
            "truncation stays the decode's own class: {refusal:?}"
        );
    }

    /// ITEM 7, the exact-fit arm: the honest checkpoint — whose
    /// length IS the boundary-consistent ceiling — reads WHOLE
    /// through the one handle (every byte present, none invented,
    /// none dropped) with the peak allocation at exactly the
    /// stat-prebounded buffer (the cap; the read never grows past
    /// it), and restores. The valid-continuation arm rides the
    /// public batteries (the oracle's every-tick resume, and the
    /// ceiling battery's honest-anchor-verifies-forward tail).
    #[test]
    fn an_exact_fit_checkpoint_reads_whole_through_the_one_handle() {
        let root = fresh_dir("r07-exact-fit");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let path = checkpoint_path(&root, 90);
        let good = std::fs::read(&path).unwrap();
        let ceiling = CHECKPOINT_FIXED_WIRE_BYTES + CHECKPOINT_TRACE_BYTES_PER_TICK * 90;
        assert_eq!(
            good.len() as u64,
            ceiling,
            "the honest file is the exact fit"
        );

        let mut handle = std::fs::File::open(&path).unwrap();
        let stat_len = handle.metadata().unwrap().len();
        let (bytes, peak) = measure_peak(|| {
            read_bounded(&mut handle, stat_len, 90, ceiling, "checkpoint-90.bin")
                .expect("the exact-fit file reads")
        });
        let bytes = bytes.expect("the exact-fit file is in budget");
        assert_eq!(bytes, good, "the whole file, byte-identical");
        assert!(
            peak <= ceiling as i64 + 1,
            "the read's peak live bytes {peak} stay at the stat-prebounded buffer (the \
             vec is the window's only allocation)"
        );
        let session = restore_checkpoint(90, &bytes, "checkpoint-90.bin")
            .expect("the exact-fit content restores");
        assert_eq!(
            session.readout().tick,
            90,
            "the restored session stands at the boundary it is filed under"
        );
    }

    /// ITEM 7, the overflow arm at the read's OWN derived bound
    /// (the matrix's checked-arithmetic clause): a cap the word
    /// cannot hold — `ceiling + 1` past u64::MAX — refuses typed
    /// through the existing `Overflow` class, never a wrap into
    /// acceptance. The `usize`-conversion half of the arm is the
    /// 32-bit target's defense-in-depth (unreachable on this
    /// 64-bit leg; the checked conversion stands at the source).
    #[test]
    fn a_read_cap_the_word_cannot_hold_refuses_typed() {
        let root = fresh_dir("r07-cap-overflow");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let path = checkpoint_path(&root, 90);
        let mut handle = std::fs::File::open(&path).unwrap();
        let stat_len = handle.metadata().unwrap().len();

        let refusal = read_bounded(&mut handle, stat_len, 90, u64::MAX, "checkpoint-90.bin")
            .expect("the scratch root reads")
            .expect_err("the unrepresentable cap refuses");
        assert!(
            matches!(refusal, CheckpointRefusal::Overflow { boundary, .. } if boundary == 90),
            "the read-cap overflow arm refuses typed: {refusal:?}"
        );
    }

    /// THE REGISTER-DRIFT WITNESS (Tier 2 of the drift check — the
    /// owner's 2026-12-19 brief item 6 ratifying the DRIFT-CHECK
    /// proposal): the worst-seek windows the entry documents claim
    /// are derived from ALL targets on the canonical fixture —
    /// every tick 1..=210 of a freshly recorded canonical package
    /// sought through the same `verify_seek` the CLI drives, the
    /// `replayed-ticks` read from the same `SeekVerdict::Match`
    /// fields the printed verdict lines carry — and compared
    /// against the marked claims in DECISIONS.md (the marked docs
    /// are the claims table: the figures live in the documents,
    /// never in this witness — the count-gate forced-touchpoint
    /// shape, so a format change that moves the windows and a doc
    /// edit that moves a claim each fail HERE until both move
    /// together). Machine timings are never pinned (this witness
    /// asserts window arithmetic alone); unapproved numbers are
    /// never tests (no tolerance, no TRS figure — the marked
    /// worst-seek spans are the owner's item-6 derivation, the only
    /// claims read).
    #[test]
    fn the_worst_seek_windows_match_the_marked_documented_claims() {
        let root = fresh_dir("drift-worst-seek");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let retained = retained_checkpoints(&root);
        let first_retained = *retained.first().expect("the package retains checkpoints");

        // The all-target sweep: EVERY tick of the canonical fixture,
        // both sides of the retained window, every verdict a Match
        // (the seek verifier validates on every use — this rides the
        // same #293 G law; a divergence anywhere is a failure, never
        // a skip).
        let mut worst_below = 0;
        let mut worst_in_window = 0;
        for target in 1..=TOTAL_TICKS {
            let verdict = verify_seek(&root, target).expect("the package reads");
            match verdict {
                SeekVerdict::Match { replayed_ticks, .. } => {
                    if target < first_retained {
                        worst_below = worst_below.max(replayed_ticks);
                    } else {
                        worst_in_window = worst_in_window.max(replayed_ticks);
                    }
                }
                other => panic!(
                    "every canonical target seeks to a match (target {target} got {:?})",
                    other.output_lines()
                ),
            }
        }

        // The marked claims (DECISIONS.md's drift-check markers —
        // the same enumeration scripts/register-drift-check.sh
        // checks metadata-side: two sites per figure, both must
        // agree with the sweep).
        let (claim_below, claim_in_window) = marked_worst_seek_claims();
        assert_eq!(
            worst_below, claim_below,
            "the below-window worst seek over ALL {TOTAL_TICKS} canonical targets equals the \
             marked documented claim"
        );
        assert_eq!(
            worst_in_window, claim_in_window,
            "the in-window worst seek over ALL {TOTAL_TICKS} canonical targets equals the \
             marked documented claim"
        );
        println!(
            "drift-check worst-seek sweep (all {TOTAL_TICKS} targets): below-window worst \
             {worst_below}, in-window worst {worst_in_window} — both equal the marked claims"
        );
    }

    /// The marked worst-seek claims in DECISIONS.md: every
    /// `<!-- drift-check: worst-seek-below -->` /
    /// `<!-- drift-check: worst-seek-in-window -->` marker's line,
    /// the first integer after the marker (the same grammar
    /// `scripts/register-drift-check.sh` checks metadata-side). A
    /// missing marker, a wrong site count, or a figure-free claim
    /// line panics — the enumeration is the contract, a lost or
    /// garbled claim is a failure, never a silent pass.
    fn marked_worst_seek_claims() -> (u64, u64) {
        let doc = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/engineering-excellence/DECISIONS.md"
        );
        let text = std::fs::read_to_string(doc)
            .unwrap_or_else(|error| panic!("read the marked decisions doc {doc}: {error}"));
        let claim = |marker: &str, expected_sites: usize| -> u64 {
            let mut claims = Vec::new();
            for line in text.lines() {
                let Some(position) = line.find(marker) else {
                    continue;
                };
                let rest = &line[position + marker.len()..];
                let figure = rest
                    .split(|c: char| !c.is_ascii_digit())
                    .find(|text| !text.is_empty())
                    .unwrap_or_else(|| {
                        panic!("the marked claim carries no integer: {marker} on {rest:?}")
                    });
                claims.push(figure.parse::<u64>().unwrap_or_else(|error| {
                    panic!("the marked claim's figure parses: {figure} ({error})")
                }));
            }
            assert_eq!(
                claims.len(),
                expected_sites,
                "exactly {expected_sites} {marker} sites (the drift check's enumeration)"
            );
            let first = claims[0];
            assert!(
                claims.iter().all(|figure| *figure == first),
                "every {marker} site claims the same figure: {claims:?}"
            );
            first
        };
        (
            claim("<!-- drift-check: worst-seek-below -->", 2),
            claim("<!-- drift-check: worst-seek-in-window -->", 2),
        )
    }

    // ------------------------------------------------------------------
    // The L5/L6 measured inventory (the C4 charter, the owner's
    // 2026-12-19 overnight handoff §4): the checkpoint-directory
    // surface the ratified restore-limits proposal left as its
    // follow-up duty — `retained_checkpoints`'s enumeration and
    // sort over the directory's WHOLE population (engine-owned
    // names and UNRELATED foreign entries varied independently).
    // Measurements print (cold/warm latency); the assertions pin
    // the deterministic structure (the sorted selection, the
    // ownership predicate, the typed classes) — never a timing,
    // never a pod-observational value. NO LIMIT IS IMPOSED here:
    // the O(unrelated) enumeration cost is measured as CURRENT
    // TRUTH and returned in the proposal at
    // `docs/engineering-excellence/L5L6-REPLAY-PACKAGE-LIMITS.md`;
    // the RED commit `aa7c1435` holds the flatness bound as the
    // FAILING candidate assertion (the teeth of the eventual
    // ratified limit, re-derivable at that commit).
    // ------------------------------------------------------------------

    use std::time::Instant;

    /// The median of an odd-length sample set (the warm-latency
    /// statistic; the ladder prints it per rung).
    fn median_of(samples: &mut [u128]) -> u128 {
        samples.sort_unstable();
        samples[samples.len() / 2]
    }

    /// The scratch listing ladder's foreign-file byte payload (the
    /// name is the only thing the listing reads — the bytes are
    /// inert filler).
    const LISTING_FILLER: &[u8] = b"unrelated";

    /// Creates `count` engine-owned checkpoint names at SHUFFLED
    /// boundary ticks (a deterministic stride — no RNG, no clocks;
    /// the creation order must not be the sorted order the listing
    /// must produce) plus `foreign` unrelated files and one
    /// unrelated subdirectory.
    fn populate_listing_ladder(root: &Path, count: u64, foreign: usize) {
        let dir = root.join(CHECKPOINT_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        // A coprime stride scatters the creation order across the
        // tick range (7 is coprime to every ladder size used).
        for index in 0..count {
            let tick = (index * 7) % (count * 3) + 1;
            std::fs::write(dir.join(format!("checkpoint-{tick}.bin")), LISTING_FILLER).unwrap();
        }
        for index in 0..foreign {
            std::fs::write(dir.join(format!("foreign-{index}.txt")), LISTING_FILLER).unwrap();
        }
        std::fs::create_dir_all(dir.join("foreign-directory")).unwrap();
    }

    /// THE LISTING LADDER: enumeration + sort cost against the
    /// directory's own population — valid engine-owned names and
    /// unrelated foreign entries varied INDEPENDENTLY; the sorted
    /// selection asserted at every rung (foreign never selected,
    /// ticks ascending, exactly the created set), the missing
    /// directory and malformed-name classes asserted, the
    /// duplicate-tick ambiguity's RESOLUTION asserted (the writer's
    /// exact spellings select a tick once; the alias form is ignored —
    /// the D4 ruling; the doors' typed enforcement rides the
    /// `the_ambiguous_directory…` witness), and the ownership
    /// predicate's reset behavior re-proven (foreign survive, owned
    /// pruned). Cold means first-touch in this process on the freshly
    /// written directory; warm is the median of seven (the pod cannot
    /// force a dentry-cache eviction — the disclosed observational
    /// limit).
    #[test]
    fn the_checkpoint_listing_ladder_is_measured() {
        // A missing checkpoint directory is the empty listing (the
        // below-window seek's own anchor law).
        let root = fresh_dir("l5l6-missing-dir");
        assert!(
            retained_checkpoints(&root).is_empty(),
            "a package without checkpoints lists nothing"
        );

        for &(valid, foreign) in &[(5u64, 0usize), (5, 2_000), (2_000, 0), (2_000, 2_000)] {
            let root = fresh_dir("l5l6-listing");
            populate_listing_ladder(&root, valid, foreign);
            let started = Instant::now();
            let listed = retained_checkpoints(&root);
            let cold_ns = started.elapsed().as_nanos();
            // The sorted selection: exactly the created ticks,
            // ascending, foreign never selected.
            let mut expected: Vec<u64> = (0..valid)
                .map(|index| (index * 7) % (valid * 3) + 1)
                .collect();
            expected.sort_unstable();
            expected.dedup();
            assert_eq!(
                listed, expected,
                "the listing returns exactly the engine-owned ticks, sorted \
                 (foreign entries never selected)"
            );
            let mut warm = [0u128; 7];
            for sample in &mut warm {
                let started = Instant::now();
                let _ = retained_checkpoints(&root);
                *sample = started.elapsed().as_nanos();
            }
            let warm_median = median_of(&mut warm);
            println!(
                "L5 listing ladder: valid={valid} foreign={foreign} \
                 cold={cold_ns}ns warm-median={warm_median}ns \
                 warm-per-entry={}ns",
                warm_median / (valid as u128 + foreign as u128 + 2)
            );
        }

        // Malformed names are not engine-owned (the ownership
        // predicate's grammar: `checkpoint-<u64>.bin` exactly).
        let root = fresh_dir("l5l6-malformed-names");
        let dir = root.join(CHECKPOINT_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "checkpoint-x.bin",
            "checkpoint-1.txt",
            "CHECKPOINT-2.BIN",
            "checkpoint-.bin",
            "checkpoint.bin",
            "checkpoint-3.bin.bak",
        ] {
            std::fs::write(dir.join(name), LISTING_FILLER).unwrap();
        }
        assert!(
            retained_checkpoints(&root).is_empty(),
            "no malformed name is engine-owned"
        );

        // THE DUPLICATE-TICK AMBIGUITY (the inventory's sub-item,
        // RESOLVED by the bigzip D4 ruling — the pin moves with it):
        // the name grammar accepts leading zeros, so a hostile or
        // hand-edited directory can carry two names claiming one
        // tick. The writer's EXACT spellings now own the listing —
        // `checkpoint-7.bin` selects tick 7 ONCE; the alias form
        // (`checkpoint-007.bin`) is ignored, never enumerated, never
        // selected. The ambiguity the directory carries is DETECTED
        // typed at the decision doors (the `the_ambiguous_directory…`
        // witness carries the enforcement), never silently resolved.
        let root = fresh_dir("l5l6-duplicate-tick");
        let dir = root.join(CHECKPOINT_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("checkpoint-7.bin"), LISTING_FILLER).unwrap();
        std::fs::write(dir.join("checkpoint-007.bin"), LISTING_FILLER).unwrap();
        assert_eq!(
            retained_checkpoints(&root),
            vec![7],
            "the writer's exact spelling selects tick 7 once (the alias is \
             ignored — the D4 ruling resolved the inventory's sub-item)"
        );

        // The ownership predicate's reset behavior re-proven beside
        // the ladder: the reset removes EVERY engine-owned name
        // (including a stale boundary) and preserves every foreign
        // entry (the review round's finding C law).
        let root = fresh_dir("l5l6-reset");
        populate_listing_ladder(&root, 6, 3);
        reset_checkpoint_dir(&root).unwrap();
        assert!(
            retained_checkpoints(&root).is_empty(),
            "the reset removes every engine-owned name"
        );
        let dir = root.join(CHECKPOINT_DIR);
        assert!(
            dir.join("foreign-0.txt").is_file(),
            "the reset preserves foreign files"
        );
        assert!(
            dir.join("foreign-directory").is_dir(),
            "the reset preserves foreign directories"
        );
    }

    /// THE FLATNESS OBSERVATION (the O(unrelated) shape, measured
    /// as current truth for the proposal): the listing's warm cost
    /// at 2,000 foreign entries against the empty directory — the
    /// ratio printed, never asserted (a timing pin is not a test;
    /// the RED commit `aa7c1435` holds the ≤3× candidate bound as
    /// the failing assertion the ratified limit would satisfy).
    #[test]
    fn the_listing_cost_ratio_in_unrelated_entries_is_measured() {
        let mut empty_median = 0u128;
        let mut crowded_median = 0u128;
        for &(valid, foreign, is_crowded) in &[(5u64, 0usize, false), (5, 2_000, true)] {
            let root = fresh_dir("l5l6-flatness");
            populate_listing_ladder(&root, valid, foreign);
            let mut warm = [0u128; 7];
            for sample in &mut warm {
                let started = Instant::now();
                let _ = retained_checkpoints(&root);
                *sample = started.elapsed().as_nanos();
            }
            if is_crowded {
                crowded_median = median_of(&mut warm);
            } else {
                empty_median = median_of(&mut warm);
            }
        }
        println!(
            "L5 listing flatness: empty {empty_median}ns vs +2,000 foreign \
             entries {crowded_median}ns (ratio {}x — the enumeration walks \
             every entry the directory carries)",
            crowded_median / empty_median.max(1)
        );
    }

    /// THE READ-ONLY LAW (the design's scrubbing proof, carried onto
    /// the production session): a full scrub — every tick 1..=210, the
    /// boundaries, and refused targets — leaves the package
    /// BYTE-IDENTICAL on disk (every file's digest + the file set,
    /// before vs after), and the seeks' cold/warm latencies measure
    /// for both the real door (admission per seek) and the session
    /// (admit once) — the repeated-work answer in production form.
    #[test]
    fn scrubbing_leaves_the_package_unchanged_and_measures_the_seeks() {
        let root = fresh_dir("c2-scrub");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");

        // The whole-tree digest (sorted paths, every file's bytes).
        fn tree_digest(root: &Path) -> Vec<(std::path::PathBuf, String)> {
            fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
                let mut entries: Vec<_> = std::fs::read_dir(dir)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .collect();
                entries.sort();
                for path in entries {
                    if path.is_dir() {
                        walk(&path, out);
                    } else {
                        out.push(path);
                    }
                }
            }
            let mut files = Vec::new();
            walk(root, &mut files);
            files
                .into_iter()
                .map(|path| {
                    let bytes = std::fs::read(&path).unwrap();
                    (
                        path.strip_prefix(root).unwrap().to_owned(),
                        engine_core::sha256::digest(&bytes)
                            .iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect::<String>(),
                    )
                })
                .collect()
        }

        let before = tree_digest(&root);
        assert_eq!(before.len(), 7, "the canonical package's seven files");

        // THE SCRUB: every tick, plus the refused out-of-range
        // targets (the full interaction surface). Both doors: the
        // real door (admission per seek) and the PRODUCTION session
        // (admit once — the C2 prototype's cached_seek converted; the
        // verdict-equality battery in the B4 section pins the same
        // law at every target).
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        let mut cold_door_ns = 0u128;
        let mut cold_cached_ns = 0u128;
        for target in 1..=210u64 {
            let started = Instant::now();
            let door = verify_seek(&root, target).unwrap();
            cold_door_ns += started.elapsed().as_nanos();
            let started = Instant::now();
            let cached = session.seek(target).unwrap();
            cold_cached_ns += started.elapsed().as_nanos();
            assert_eq!(
                door.output_lines(),
                cached.output_lines(),
                "the session answers IDENTICALLY at target {target} \
                 (people and agents get the same answer either way)"
            );
            assert_eq!(door.exit_code(), 0);
        }
        for refused in [0u64, 211, u64::MAX] {
            assert!(matches!(
                verify_seek(&root, refused).unwrap(),
                SeekVerdict::Target { .. }
            ));
            assert!(matches!(
                session.seek(refused).unwrap(),
                SeekVerdict::Target { .. }
            ));
        }

        let after = tree_digest(&root);
        assert_eq!(
            before, after,
            "the full scrub leaves every file byte-identical (the read-only law)"
        );

        // Cold vs warm (the first sweep above is the cold pass; the
        // warm median over the four seek classes: below-window 45,
        // boundary 90, in-window 119, the total 210).
        let classes = [45u64, 90, 119, 210];
        let mut warm_door = [0u128; 7];
        let mut warm_cached = [0u128; 7];
        for (door_sample, cached_sample) in warm_door.iter_mut().zip(warm_cached.iter_mut()) {
            let mut door_total = 0u128;
            let mut cached_total = 0u128;
            for &target in &classes {
                let started = Instant::now();
                let _ = verify_seek(&root, target).unwrap();
                door_total += started.elapsed().as_nanos();
                let started = Instant::now();
                let _ = session.seek(target).unwrap();
                cached_total += started.elapsed().as_nanos();
            }
            *door_sample = door_total / classes.len() as u128;
            *cached_sample = cached_total / classes.len() as u128;
        }
        println!(
            "C2 scrub: 210 targets both doors, every verdict identical, the \
             package byte-identical; cold sweep totals door={}ns session={}ns; \
             warm-median 4-class door={}ns session={}ns (the admission's \
             per-seek share is the repeated work the session removes)",
            cold_door_ns,
            cold_cached_ns,
            median_of(&mut warm_door),
            median_of(&mut warm_cached)
        );
    }

    /// THE FIRST-DIVERGENCE MARKER (the design's stop law, carried
    /// onto the production controller): a doctored anchor (the R02
    /// policy byte at checkpoint-90's offset 333) surfaces as the
    /// Execution verdict AT the boundary in the driver-look domain —
    /// the strip pins `X` at tick 90, the controller NEVER advances
    /// past it, and the divergence's domains are carried for display.
    /// The doctoring PRECEDES the open (the session holds the admitted
    /// generation — zero disk contact after open).
    #[test]
    fn the_first_divergence_marker_pins_the_divergent_tick() {
        let root = fresh_dir("c2-divergence");
        crate::replay_report::record_canonical_package(&root)
            .expect("the canonical package records");
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();
        let at = wire_offsets(&good).driver_start + 145;
        assert_eq!(at, 333, "the R02 policy byte's computed site");
        let mut doctored = good.clone();
        doctored[at] = 0;
        std::fs::write(checkpoint_path(&root, 90), &doctored).unwrap();

        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the doctored package still admits (the anchor is post-admission)");
        let mut timeline = crate::timeline::TimelineController::open(session);
        use crate::timeline::TimelineKey;
        timeline.press(TimelineKey::Goto(100));
        timeline.run_pending();
        let (tick, lines) = timeline.divergence().expect("the doctored anchor diverges");
        assert_eq!(
            tick, 90,
            "the first divergent tick is the anchor's boundary"
        );
        assert!(
            lines.iter().any(|line| line.contains("driver-look")),
            "the divergence's domain is carried for display: {lines:?}"
        );
        assert!(
            timeline.displayed() < 90,
            "the controller never advances past the marker"
        );
        assert_eq!(
            timeline.displayed(),
            0,
            "the completed position is the pre-marker state"
        );
        let strip = timeline.render();
        assert!(strip.contains('X'), "the strip pins the divergence marker");
        assert!(
            !strip.contains('c'),
            "no completed position renders past the open state"
        );

        // A further request INSIDE the doctored anchor's window
        // still reports AT the marker (the divergence is the answer
        // for every target that anchor serves — never a silent
        // pass; targets anchored at honest boundaries verify their
        // own windows independently, the design's recorded trade).
        timeline.press(TimelineKey::Goto(119));
        timeline.run_pending();
        assert_eq!(
            timeline.divergence().map(|(tick, _)| tick),
            Some(90),
            "the window seek reports the same first divergence"
        );
        assert_eq!(
            timeline.displayed(),
            0,
            "the marker still bounds the position"
        );

        // The anti-drift pin on the divergence path: the session
        // answers IDENTICALLY to the real door on the doctored
        // package too (the scrub battery pins the Match path; the
        // B4 section's pin carries Execution — the session can never
        // silently drift from the surface it shares its core with).
        // A second open rides the comparison (the first session is
        // the controller's — the generation is deterministic across
        // opens, the identity witness pins it).
        let verification = ReplaySession::open(&root)
            .unwrap()
            .expect("the doctored package still admits");
        for target in [90u64, 91, 100, 119] {
            let door = verify_seek(&root, target).unwrap();
            let held = verification.seek(target).unwrap();
            assert_eq!(
                door.output_lines(),
                held.output_lines(),
                "the session answers identically on the divergence \
                 path at target {target}"
            );
            assert_eq!(door.exit_code(), 6);
        }
    }

    // ------------------------------------------------------------------
    // LANE B (the bigzip handoff's D4+D5 charter) — the ADOPTED-ruling
    // landings' batteries (the #321 RED-first precedent: the RED
    // candidates at 1b02fe02 landed first, each converted to its
    // final current-truth assertion by its item's landing). B3 =
    // exact spellings / alias preservation / ambiguity detection /
    // bounded enumeration; B4 = the shared read-only session (the C2
    // prototype's cached_seek converted; the timeline's laws ride
    // `crate::timeline`).
    // ------------------------------------------------------------------

    /// THE SESSION ATTRIBUTES ITS ANSWERS TO THE EXPOSED GENERATION
    /// (the D5 ruling's coherent-immutable-generation arm — the
    /// asset-swap case the RED witness recorded, now closed): after
    /// open, swapping the package's asset leaves the session answering
    /// about the admitted generation (its identity unchanged, its
    /// verdicts unchanged — ZERO filesystem contact after open), while
    /// a FRESH open and the fresh door report the disk's CURRENT
    /// generation (the swap refuses). The pair is no longer incoherent:
    /// the session never claimed the disk, and the exposed identity
    /// makes the discrepancy checkable.
    #[test]
    fn the_session_attributes_its_answers_to_the_exposed_generation() {
        let root = fresh_dir("b4-generation");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        let generation = session.generation_hex().to_owned();
        assert_eq!(generation.len(), 64, "the identity is 64 lowercase hex");
        assert_eq!(session.seek(200).unwrap().exit_code(), 0);

        // The swap: the copied asset's bytes change under the session.
        let asset = root
            .join(crate::replay_report::INPUTS_DIR)
            .join(crate::replay_report::CANONICAL_ASSET_NAME);
        std::fs::write(&asset, b"swapped bytes, different content\n").unwrap();

        // The session: the held generation's answers stand — the
        // identity names the admitted generation, not the disk.
        assert_eq!(
            session.generation_hex(),
            generation,
            "the identity names the admitted generation"
        );
        assert_eq!(
            session.seek(200).unwrap().exit_code(),
            0,
            "the held generation's answers stand"
        );

        // The fresh door AND a fresh open: the disk's CURRENT
        // generation refuses the swap.
        let fresh = verify_seek(&root, 200).unwrap();
        assert_eq!(
            fresh.exit_code(),
            5,
            "the fresh door refuses the swapped package"
        );
        let reopened = ReplaySession::open(&root).unwrap();
        assert!(
            matches!(reopened, Err(SeekVerdict::Admission(Verdict::Asset { .. }))),
            "a fresh open refuses the swapped package: {reopened:?}"
        );

        // ZERO filesystem contact after open: the package REMOVED —
        // the session still answers (the held generation), a fresh
        // open reports the io error.
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            session.seek(200).unwrap().exit_code(),
            0,
            "the held generation answers with the disk gone"
        );
        assert_eq!(session.generation_hex(), generation);
        assert!(
            ReplaySession::open(&root).is_err(),
            "a fresh open of the removed package is the io error"
        );
    }

    /// THE ANTI-DRIFT PIN (the C2 prototype's acceptance test, mounted
    /// onto the production session — its verdict-equality law carries
    /// over): the session answers IDENTICALLY to the real door at
    /// every target — the Match path (all 210, under the shared
    /// verdict core) and the refused targets — byte for byte. The
    /// session can never silently drift from the surface it shares
    /// its core with.
    #[test]
    fn the_session_answers_identically_to_the_door_at_every_target() {
        let root = fresh_dir("b4-anti-drift");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        for target in 1..=TOTAL_TICKS {
            let door = verify_seek(&root, target).unwrap();
            let held = session.seek(target).unwrap();
            assert_eq!(
                door.output_lines(),
                held.output_lines(),
                "the session answers identically at target {target}"
            );
            assert_eq!(door.exit_code(), held.exit_code());
        }
        for refused in [0u64, TOTAL_TICKS + 1, u64::MAX] {
            assert_eq!(
                verify_seek(&root, refused).unwrap().output_lines(),
                session.seek(refused).unwrap().output_lines(),
                "the refused targets answer identically at {refused}"
            );
        }
    }

    /// THE ANTI-DRIFT PIN, EXECUTION PATH: the doctored anchor (the
    /// R02 policy byte at checkpoint-90's offset 333 — the C2 design's
    /// witness site) — the session answers IDENTICALLY to the real
    /// door on the divergence path at every target the anchor serves.
    #[test]
    fn the_session_answers_identically_on_the_divergence_path() {
        let root = fresh_dir("b4-divergence-drift");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let good = std::fs::read(checkpoint_path(&root, 90)).unwrap();
        let at = wire_offsets(&good).driver_start + 145;
        assert_eq!(at, 333, "the R02 policy byte's computed site");
        let mut doctored = good.clone();
        doctored[at] = 0;
        std::fs::write(checkpoint_path(&root, 90), &doctored).unwrap();

        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the doctored package still admits (the anchor is post-admission)");
        for target in [90u64, 91, 100, 119] {
            let door = verify_seek(&root, target).unwrap();
            let held = session.seek(target).unwrap();
            assert_eq!(
                door.output_lines(),
                held.output_lines(),
                "the session answers identically on the divergence path at target {target}"
            );
            assert_eq!(door.exit_code(), 6);
        }
    }

    /// THE DOOR-PARITY LAW under a corrupt anchor: a doctored
    /// checkpoint's bytes ride the session's held state; a seek that
    /// anchors on it gets the door's own refusal (the shared
    /// restore_checkpoint), verdict byte-for-byte — and the held-
    /// REFUSAL arm (the over-ceiling padding) replays the door's own
    /// typed class. A boundary no seek anchors on never fails the open
    /// or the seeks above it.
    #[test]
    fn the_session_replays_the_door_s_refusal_on_a_corrupt_anchor() {
        // The truncated anchor: the decoder's truncation class.
        let root = fresh_dir("b4-corrupt-anchor");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let path = checkpoint_path(&root, 90);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the truncated anchor still holds (its bytes read)");
        for target in [90u64, 95, 100] {
            let door = verify_seek(&root, target).unwrap();
            let held = session.seek(target).unwrap();
            assert_eq!(
                door.output_lines(),
                held.output_lines(),
                "the corrupt anchor's refusal is byte-identical at target {target}"
            );
            assert_eq!(door.exit_code(), 3, "the wire refusal is the schema family");
        }
        // 120's window is honest and matches on both doors.
        let door = verify_seek(&root, 120).unwrap();
        let held = session.seek(120).unwrap();
        assert_eq!(door.output_lines(), held.output_lines());
        assert_eq!(held.exit_code(), 0);

        // The held-REFUSAL arm: a padded checkpoint (over its
        // boundary-consistent ceiling) refuses at the held read — the
        // door's own OverBudget class replays at the anchor.
        let root = fresh_dir("b4-padded-anchor");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let path = checkpoint_path(&root, 90);
        let bytes = std::fs::read(&path).unwrap();
        let ceiling = crate::replay_checkpoint::checkpoint_byte_ceiling(90).unwrap();
        let mut padded = bytes.clone();
        padded.resize(ceiling as usize + 1, 0);
        std::fs::write(&path, &padded).unwrap();
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the padded anchor's refusal is held");
        let door = verify_seek(&root, 90).unwrap();
        let held = session.seek(90).unwrap();
        assert_eq!(
            door.output_lines(),
            held.output_lines(),
            "the held refusal replays the door's OverBudget class byte-identically"
        );
        assert_eq!(held.exit_code(), 3);
        assert!(
            held.output_lines()
                .iter()
                .any(|line| line.contains("checkpoint-over-budget")),
            "the class is named: {:?}",
            held.output_lines()
        );
    }

    /// The fresh door keeps its original error object and raw OS code;
    /// only the held reconstruction adds the checkpoint base name. Valid
    /// seeks after that error remain honest, and generation is stable
    /// within one session and across repeated opens of the same bytes.
    #[cfg(unix)]
    #[test]
    fn the_fresh_door_preserves_raw_os_error_and_the_held_diagnostic_names_the_checkpoint() {
        let root = fresh_dir("b4-fresh-raw-os");
        crate::replay_report::record_canonical_package(&root).unwrap();
        assert_eq!(
            verify_seek(&root, 90).unwrap().exit_code(),
            0,
            "the honest package matches before the dangling fixture"
        );

        let path = checkpoint_path(&root, 90);
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("missing-checkpoint-target", &path).unwrap();
        let direct = std::fs::File::open(&path).unwrap_err();
        let fresh = verify_seek(&root, 90).unwrap_err();
        assert_eq!(fresh.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(fresh.raw_os_error(), Some(2));
        assert_eq!(fresh.kind(), direct.kind());
        assert_eq!(fresh.raw_os_error(), direct.raw_os_error());
        assert_eq!(fresh.to_string(), direct.to_string());

        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the dangling checkpoint is held as an open-time I/O failure");
        let generation = session.generation_hex().to_owned();
        let held = session.seek(90).unwrap_err();
        assert_eq!(held.kind(), fresh.kind());
        assert_eq!(
            held.to_string(),
            format!("checkpoint-90.bin: {fresh}"),
            "only the held reconstruction adds checkpoint context"
        );
        for target in [120, 45, 120, 210] {
            assert_eq!(
                session.seek(target).unwrap().exit_code(),
                0,
                "the valid out-of-order/duplicate seek to {target} continues after the error"
            );
        }
        assert_eq!(session.generation_hex(), generation.as_str());
        let reopened = ReplaySession::open(&root)
            .unwrap()
            .expect("the same candidate bytes reopen");
        assert_eq!(reopened.generation_hex(), generation.as_str());
    }

    /// THE DOOR-PARITY LAW on a directory standing where a checkpoint
    /// belongs — platform-invariant form (the CI portability fold, run
    /// 50551262080): the two observation paths differ per platform —
    /// where the directory's OWN stat exceeds the boundary-consistent
    /// ceiling (Linux's block-sized directory), the L2 fast refusal
    /// catches it BEFORE any read and both doors answer the same typed
    /// verdict; where it does not (macOS/Windows), the read's
    /// EISDIR-class / the open's access-class surfaces as the same io
    /// kind from both; the held message additionally names the checkpoint
    /// base while the fresh-door object and raw code stay untouched.
    /// Either way THE LAW is the agreement — parity, never a silent
    /// pass — and the windows anchoring above it are untouched Match on
    /// every platform.
    #[test]
    fn the_session_matches_the_door_on_a_directory_standing_for_a_checkpoint() {
        let root = fresh_dir("b4-directory-anchor");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let path = checkpoint_path(&root, 90);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the open stands (the directory's failure defers to the anchor)");
        // Anchoring on it: the doors AGREE — the typed over-budget
        // verdict (the stat path) or the same io kind from both, with
        // only the held diagnostic's checkpoint prefix added (the
        // read/open path); any other disagreement is the failure.
        for target in [90u64, 95, 100] {
            match (verify_seek(&root, target), session.seek(target)) {
                (Ok(door), Ok(held)) => {
                    assert_eq!(
                        door.output_lines(),
                        held.output_lines(),
                        "parity at target {target}"
                    );
                    assert_eq!(
                        held.exit_code(),
                        3,
                        "the typed refusal is the schema family"
                    );
                    assert!(
                        door.output_lines()
                            .iter()
                            .any(|line| line.contains("checkpoint-over-budget")),
                        "the class the stat decided is named: {:?}",
                        door.output_lines()
                    );
                }
                (Err(door_err), Err(held_err)) => {
                    assert_eq!(
                        door_err.kind(),
                        held_err.kind(),
                        "the io classes agree at target {target}"
                    );
                    let door_message = door_err.to_string();
                    assert_eq!(
                        held_err.to_string(),
                        format!("checkpoint-90.bin: {door_message}"),
                        "the held diagnostic adds only the checkpoint base name at target {target}"
                    );
                }
                (Ok(_), Err(_)) | (Err(_), Ok(_)) => {
                    panic!(
                        "the doors DISAGREE on the directory at target {target} — parity broken"
                    );
                }
            }
        }
        // Windows anchoring above it: untouched, parity Match.
        for target in [120u64, 200] {
            assert_eq!(
                verify_seek(&root, target).unwrap().output_lines(),
                session.seek(target).unwrap().output_lines(),
                "parity at target {target}"
            );
        }
    }

    /// THE GENERATION'S DETERMINISM: two independent recordings of
    /// the canonical package (byte-identical packages — the transfer
    /// battery's own double-record law) open to the SAME identity;
    /// re-opening the same package yields it unchanged.
    #[test]
    fn the_generation_identity_is_deterministic_across_opens_and_packages() {
        let first = fresh_dir("b4-gen-first");
        crate::replay_report::record_canonical_package(&first).unwrap();
        let second = fresh_dir("b4-gen-second");
        crate::replay_report::record_canonical_package(&second).unwrap();
        let a = ReplaySession::open(&first)
            .unwrap()
            .expect("admits")
            .generation_hex()
            .to_owned();
        let b = ReplaySession::open(&second)
            .unwrap()
            .expect("admits")
            .generation_hex()
            .to_owned();
        assert_eq!(
            a, b,
            "two identical recordings share the generation identity"
        );
        let reopened = ReplaySession::open(&first)
            .unwrap()
            .expect("admits")
            .generation_hex()
            .to_owned();
        assert_eq!(a, reopened, "re-opening yields the identity unchanged");
    }

    /// THE IN-FLIGHT CANCELLATION LAW (the D5 ruling): the hook is
    /// consulted at the request door and per replay batch — a
    /// cancellation mid-replay yields NO verdict (never a partial
    /// Match); an entry cancellation yields none before any work; the
    /// empty replay window (the exact-boundary seek) completes with
    /// its verdict (nothing is in flight).
    #[test]
    fn the_cancellable_seek_yields_no_verdict_when_cancelled_mid_replay() {
        let root = fresh_dir("b4-cancel");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        // Mid-replay: anchor 90, rows 91..=100 — cancel at tick 95.
        assert!(
            session
                .seek_cancellable(100, |tick| tick == 95)
                .unwrap()
                .is_none(),
            "the mid-replay cancellation yields no verdict"
        );
        // Entry: cancelled before any work.
        assert!(
            session.seek_cancellable(100, |_| true).unwrap().is_none(),
            "the entry cancellation yields no verdict"
        );
        // The constant-false form equals the plain seek.
        let plain = session.seek(100).unwrap();
        let hooked = session
            .seek_cancellable(100, |_| false)
            .unwrap()
            .expect("the uncancellable form answers");
        assert_eq!(plain.output_lines(), hooked.output_lines());
        // The empty replay window completes (nothing in flight).
        let exact = session
            .seek_cancellable(90, |tick| tick == 95)
            .unwrap()
            .expect("the empty window completes");
        assert_eq!(exact.exit_code(), 0);
        // The entry check reaches the exact-boundary target too.
        assert!(
            session
                .seek_cancellable(90, |tick| tick == 90)
                .unwrap()
                .is_none()
        );
    }

    /// THE ALIAS LAW (the D4 ruling's B3 — the RED candidate
    /// converted): the writer's exact spellings own cleanup; the ALIAS
    /// forms (`checkpoint-+90.bin`, `checkpoint-0090.bin` — the loose
    /// `u64::from_str` grammar the writer never emits) are PRESERVED,
    /// never deleted (the finding-C ownership law extended to the
    /// spellings the ruling names).
    #[test]
    fn the_reset_preserves_the_alias_spellings() {
        let root = fresh_dir("b3-alias-reset");
        std::fs::create_dir_all(root.join(CHECKPOINT_DIR)).unwrap();
        for name in [
            "checkpoint-90.bin",
            "checkpoint-+90.bin",
            "checkpoint-0090.bin",
        ] {
            std::fs::write(root.join(CHECKPOINT_DIR).join(name), b"payload").unwrap();
        }
        reset_checkpoint_dir(&root).unwrap();
        let left: Vec<String> = std::fs::read_dir(root.join(CHECKPOINT_DIR))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_str().unwrap().to_owned())
            .collect();
        for name in ["checkpoint-+90.bin", "checkpoint-0090.bin"] {
            assert!(
                left.iter().any(|kept| kept == name),
                "reset must PRESERVE the alias {name} (left: {left:?})"
            );
        }
        assert!(
            !left.iter().any(|kept| kept == "checkpoint-90.bin"),
            "the writer's exact spelling is the recorder's own artifact and IS cleared"
        );
    }

    /// THE LISTING CARRIES NO DUPLICATE TICK (the duplicate-tick
    /// ambiguity the inventory observed, resolved): `checkpoint-7.bin`
    /// beside `checkpoint-007.bin` — the exact spelling selects tick
    /// 7 ONCE; the alias is ignored, never enumerated twice.
    #[test]
    fn the_listing_carries_no_duplicate_tick() {
        let root = fresh_dir("b3-dup-listing");
        std::fs::create_dir_all(root.join(CHECKPOINT_DIR)).unwrap();
        std::fs::write(root.join(CHECKPOINT_DIR).join("checkpoint-7.bin"), b"a").unwrap();
        std::fs::write(root.join(CHECKPOINT_DIR).join("checkpoint-007.bin"), b"b").unwrap();
        let listing = retained_checkpoints(&root);
        assert_eq!(listing, vec![7], "the exact spelling selects tick 7 once");
    }

    /// THE OWNED-NAME FLOOD, TYPED AND BOUNDED (the proposal's dir(b),
    /// the ruling's "no unbounded sorting"): past
    /// [`CHECKPOINT_OWNED_BOUND`] the door refuses typed BEFORE any
    /// sort; AT the bound the directory is still walkable (the matrix
    /// at/over — the flood files never open, never replay: they exist
    /// only to force the enumeration surface).
    #[test]
    fn the_owned_name_flood_refuses_typed_at_the_bound() {
        // The flood files (exact spellings ABOVE the report's own tick
        // range — never opened, never replayed: they exist only to
        // force the enumeration surface). The canonical package
        // carries 5 owned boundaries, so the flood counts are
        // 59 (total 64 — AT the bound) and 60 (total 65 — OVER).
        let owned_flood = |root: &Path, count: u64| {
            let dir = root.join(CHECKPOINT_DIR);
            for tick in 1_000_000u64..1_000_000 + count {
                std::fs::write(dir.join(format!("checkpoint-{tick}.bin")), b"flood").unwrap();
            }
        };
        // AT the bound (5 owned + 59 flood = 64): no refusal on the
        // population — the seek answers from the tick-0 snapshot
        // (the flood is above the report's own range; nothing anchors
        // on it).
        let root = fresh_dir("b3-flood-at");
        crate::replay_report::record_canonical_package(&root).unwrap();
        owned_flood(&root, CHECKPOINT_OWNED_BOUND as u64 - 5);
        let verdict = verify_seek(&root, 200).expect("the package reads");
        assert_eq!(
            verdict.exit_code(),
            0,
            "at the bound the directory is still walkable: {verdict:?}"
        );

        // OVER the bound (5 owned + 60 flood = 65): typed refusal at
        // the door — the OwnedFlood class, exit 3, naming the count
        // and the max.
        let root = fresh_dir("b3-flood-over");
        crate::replay_report::record_canonical_package(&root).unwrap();
        owned_flood(&root, CHECKPOINT_OWNED_BOUND as u64 - 4);
        match verify_seek(&root, 200) {
            Ok(SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::OwnedFlood { count, max },
            }) => {
                assert_eq!(count, CHECKPOINT_OWNED_BOUND + 1);
                assert_eq!(max, CHECKPOINT_OWNED_BOUND);
            }
            other => panic!("the flood refuses as OwnedFlood typed (got {other:?})"),
        }
    }

    /// THE ALIAS-ONLY DIRECTORY (the RED candidate converted): the
    /// sole boundary-90 artifact exists under the ALIAS spelling;
    /// discovery ignores it (engine-owned = exact spellings only) and
    /// the seek anchors from the report's own snapshot — the door
    /// never escapes an io error, and the alias is preserved.
    #[test]
    fn the_alias_only_directory_anchors_from_the_snapshot() {
        let root = fresh_dir("b3-alias-only");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let dir = root.join(CHECKPOINT_DIR);
        std::fs::rename(
            dir.join("checkpoint-90.bin"),
            dir.join("checkpoint-+90.bin"),
        )
        .unwrap();
        match verify_seek(&root, 90) {
            Ok(SeekVerdict::Match {
                from_checkpoint,
                replayed_ticks,
                ..
            }) => {
                assert_eq!(
                    from_checkpoint, 0,
                    "the alias is ignored: the snapshot anchors"
                );
                assert_eq!(replayed_ticks, 90);
            }
            Ok(other) => panic!(
                "the alias-only directory must anchor and match (got exit {})",
                other.exit_code()
            ),
            Err(error) => {
                panic!("the door must not escape an io error on an alias-only directory: {error}")
            }
        }
        assert!(
            dir.join("checkpoint-+90.bin").exists(),
            "the alias is preserved (never deleted)"
        );
    }

    /// THE AMBIGUITY DETECTION (the duplicate-tick ruling's teeth): an
    /// owned exact spelling beside an alias of the same tick — or two
    /// aliases of the same tick — refuses TYPED at the door
    /// (`CheckpointRefusal::Ambiguous`, the sorted claiming files,
    /// exit 3), never silently resolved. The refusal is deterministic
    /// across repeated seeks (the same bytes every time).
    #[test]
    fn the_ambiguous_directory_refuses_typed_at_the_door() {
        // Owned beside alias (the inventory's exact shape).
        let root = fresh_dir("b3-ambiguous-owned-alias");
        crate::replay_report::record_canonical_package(&root).unwrap();
        std::fs::write(
            root.join(CHECKPOINT_DIR).join("checkpoint-+90.bin"),
            b"alias of boundary 90",
        )
        .unwrap();
        for _ in 0..3 {
            match verify_seek(&root, 90) {
                Ok(SeekVerdict::Checkpoint {
                    detail: CheckpointRefusal::Ambiguous { tick, files },
                }) => {
                    assert_eq!(tick, 90);
                    assert_eq!(
                        files,
                        vec![
                            "checkpoint-+90.bin".to_owned(),
                            "checkpoint-90.bin".to_owned()
                        ],
                        "the claiming files ride the refusal, sorted"
                    );
                }
                other => panic!("the ambiguity refuses as Ambiguous typed (got {other:?})"),
            }
        }
        // Two aliases, no owned name — still ambiguous (two names
        // loose-parse to the same tick; the directory is anomalous).
        let root = fresh_dir("b3-ambiguous-alias-alias");
        crate::replay_report::record_canonical_package(&root).unwrap();
        std::fs::remove_file(root.join(CHECKPOINT_DIR).join("checkpoint-90.bin")).unwrap();
        std::fs::write(
            root.join(CHECKPOINT_DIR).join("checkpoint-0090.bin"),
            b"zero-padded",
        )
        .unwrap();
        std::fs::write(
            root.join(CHECKPOINT_DIR).join("checkpoint-+90.bin"),
            b"explicit-plus",
        )
        .unwrap();
        match verify_seek(&root, 90) {
            Ok(SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::Ambiguous { tick, files },
            }) => {
                assert_eq!(tick, 90);
                assert_eq!(files.len(), 2, "both aliases claim the tick: {files:?}");
            }
            other => panic!("the alias pair refuses as Ambiguous typed (got {other:?})"),
        }
        // Ambiguity is a DIRECTORY fact, not a target fact: a seek
        // outside the ambiguous tick's window still refuses (the
        // directory inspection precedes the anchor either way).
        assert!(matches!(
            verify_seek(&root, 200).unwrap(),
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::Ambiguous { .. }
            }
        ));
    }

    /// PRUNE KEEPS OWNED ONLY (the cleanup symmetry): the retention
    /// prune deletes the oldest OWNED boundaries (the recorder's
    /// artifacts) and preserves every alias form beside them.
    #[test]
    fn the_prune_keeps_owned_only() {
        let root = fresh_dir("b3-prune-owned");
        crate::replay_report::record_canonical_package(&root).unwrap();
        // An EXCESS owned boundary (a stale boundary from a longer
        // previous record — the recorder's own artifact class) + an
        // alias of a retained boundary. The canonical retention set
        // is exactly 5, so the excess is the one pruned.
        std::fs::write(
            root.join(CHECKPOINT_DIR).join("checkpoint-60.bin"),
            b"stale owned boundary",
        )
        .unwrap();
        std::fs::write(
            root.join(CHECKPOINT_DIR).join("checkpoint-+180.bin"),
            b"alias of boundary 180",
        )
        .unwrap();
        let before = retained_checkpoints(&root);
        assert_eq!(before, vec![60, 90, 120, 150, 180, 210]);
        prune_to_retention(&root).unwrap();
        let after = retained_checkpoints(&root);
        assert_eq!(
            after,
            vec![90, 120, 150, 180, 210],
            "the excess owned boundary is pruned (the alias never enters the set)"
        );
        assert!(
            !root.join(CHECKPOINT_DIR).join("checkpoint-60.bin").exists(),
            "the pruned owned file is gone"
        );
        assert!(
            root.join(CHECKPOINT_DIR)
                .join("checkpoint-+180.bin")
                .exists(),
            "the alias survives the prune"
        );
    }

    /// THE STALE-BEYOND-RANGE CHECKPOINT IS NEVER ADVERTISED (Lane-R,
    /// the review's stale-240 control): a stale OWNED name above the
    /// report's own end is unreachable — every door refuses targets
    /// outside `1..=total`, so no seek answer can read it. The session
    /// therefore neither holds its bytes, advertises it as a boundary,
    /// nor lets its contents ride the generation identity: two opens
    /// over CHANGED stale contents carry the SAME identity (the owner
    /// probe's flip witness — pre-fix the identity churned). The
    /// cleanup law is untouched (the stale owned name is the
    /// recorder's to delete at the next reset) and the door's
    /// walkable answer at every in-range target stands.
    #[test]
    fn the_stale_beyond_range_checkpoint_is_never_advertised() {
        let root = fresh_dir("stale-beyond-range");
        crate::replay_report::record_canonical_package(&root).unwrap();
        // The probe's exact shape: `checkpoint-240.bin` carrying the
        // boundary-210 bytes on a package whose report ends at 210.
        let older = std::fs::read(checkpoint_path(&root, 210)).unwrap();
        std::fs::write(checkpoint_path(&root, 240), &older).unwrap();
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits (the stale name is unreachable, not an admission failure)");
        assert_eq!(
            session.boundaries(),
            &[90, 120, 150, 180, 210],
            "the stale name never enters the advertised boundaries"
        );
        let first = session.generation_hex().to_owned();
        for target in [1u64, 90, 120, 200, 210] {
            assert_eq!(
                session.seek(target).unwrap().exit_code(),
                0,
                "the reachable answers stand at {target}"
            );
        }
        // The probe's control: ONLY the stale file's contents change
        // (to the boundary-180 bytes). A fresh open carries the SAME
        // identity — unreachable contents cannot speak through it.
        std::fs::write(
            checkpoint_path(&root, 240),
            std::fs::read(checkpoint_path(&root, 180)).unwrap(),
        )
        .unwrap();
        let reopened = ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        assert_eq!(
            reopened.generation_hex(),
            first,
            "the stale checkpoint's contents do not move the generation identity"
        );
        // The door answers walkably beside the stale name (targets are
        // in range; the stale boundary is never anchored on).
        assert_eq!(verify_seek(&root, 200).unwrap().exit_code(), 0);
        // The cleanup law is PRESERVED: the stale owned spelling is
        // still the recorder's to delete (non-advertisement is not
        // ownership).
        reset_checkpoint_dir(&root).unwrap();
        assert!(
            !checkpoint_path(&root, 240).exists(),
            "the reset still owns the stale beyond-range spelling"
        );
    }

    /// THE ALIAS-CLAIM FLOOD, TYPED AND BOUNDED (Lane-R's bounded
    /// work, the proposal-first extension of the D4 enumeration law):
    /// the loose-claim population — every name the loose grammar
    /// parses, the surface the pre-bound inspection collected WHOLE
    /// before testing the owned guard — is now itself bounded at
    /// [`CHECKPOINT_OWNED_BOUND`]. AT the bound the directory stays
    /// walkable (the owned-flood matrix's shape carries over); OVER it
    /// the doors refuse `AliasFlood` typed, exit 3, naming the count —
    /// byte-identical across repeats, owned-flood-priority kept when
    /// both floods ride, and no claimant list or sort grows with the
    /// flood. Alias SEMANTICS are preserved below the bound (the
    /// ambiguity witnesses stand); the flood refuses, it never
    /// selects.
    #[test]
    fn the_alias_claim_flood_refuses_typed_at_the_bound() {
        // Zero-padded spellings: LOOSE claims the writer never emits,
        // each a DISTINCT tick (no ambiguity — the flood is pure
        // population, the exact shape the unbounded claims vector
        // used to collect and scan).
        let alias_flood = |root: &Path, count: u64| {
            let dir = root.join(CHECKPOINT_DIR);
            for tick in 300_000u64..300_000 + count {
                std::fs::write(dir.join(format!("checkpoint-0{tick}.bin")), b"alias").unwrap();
            }
        };
        // AT the bound (5 owned + 59 aliases = 64 claims): no refusal
        // — the seek answers from the retained checkpoints.
        let root = fresh_dir("alias-flood-at");
        crate::replay_report::record_canonical_package(&root).unwrap();
        alias_flood(&root, CHECKPOINT_OWNED_BOUND as u64 - 5);
        assert_eq!(
            verify_seek(&root, 200).unwrap().exit_code(),
            0,
            "at the bound the directory is still walkable"
        );
        // OVER the bound (5 owned + 60 aliases = 65 claims): typed
        // refusal, the count named, exit 3 — deterministic across
        // repeats (the counts decide, never the readdir order).
        let root = fresh_dir("alias-flood-over");
        crate::replay_report::record_canonical_package(&root).unwrap();
        alias_flood(&root, CHECKPOINT_OWNED_BOUND as u64 - 4);
        let first = verify_seek(&root, 200).unwrap();
        match &first {
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::AliasFlood { count, max },
            } => {
                assert_eq!(*count, CHECKPOINT_OWNED_BOUND + 1);
                assert_eq!(*max, CHECKPOINT_OWNED_BOUND);
            }
            other => panic!("the alias flood refuses as AliasFlood typed (got {other:?})"),
        }
        assert_eq!(
            first.exit_code(),
            3,
            "the schema family carries the refusal"
        );
        let repeat = verify_seek(&root, 200).unwrap();
        assert_eq!(
            first.output_lines(),
            repeat.output_lines(),
            "the refusal is deterministic"
        );
        // The session door answers the SAME bytes (door parity).
        match ReplaySession::open(&root) {
            Ok(Err(verdict)) => assert_eq!(verdict.output_lines(), first.output_lines()),
            other => panic!("the session refuses the alias flood too (got {other:?})"),
        }
        // Both floods riding: the OWNED flood keeps its priority (the
        // deciding arm is a count fact, not a walk-order fact).
        for tick in 1_000_000u64..1_000_000 + CHECKPOINT_OWNED_BOUND as u64 - 4 {
            std::fs::write(
                root.join(CHECKPOINT_DIR)
                    .join(format!("checkpoint-{tick}.bin")),
                b"flood",
            )
            .unwrap();
        }
        assert!(matches!(
            verify_seek(&root, 200).unwrap(),
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::OwnedFlood { .. }
            }
        ));
    }

    /// THE TWO DECISION LAYERS STAY STRUCTURALLY SEPARATED (the
    /// session-bounds brief's separation — unit witness): the
    /// LISTING layer's map is ONE typed function every door shares
    /// (each directory fact maps to its ESTABLISHED refusal — the
    /// schema classes the doors' batteries pin — and the owned
    /// boundaries pass through), and the SERVING layer is the
    /// report's horizon alone (the boundary AT the total serves —
    /// the horizon is inclusive; every beyond-horizon name is
    /// dropped, unreachable at every target — Lane-R's stale law).
    /// Neither layer sees the other's input: the map takes the
    /// walk's decision, never a report; the mint takes the horizon,
    /// never a directory.
    #[test]
    fn the_listing_map_and_the_serving_mint_are_separate_layers() {
        // The listing layer's map: every directory fact carries its
        // established refusal (the max the doors name).
        match (ListingInspection::Ambiguous {
            tick: 90,
            files: vec![
                "checkpoint-+90.bin".to_owned(),
                "checkpoint-90.bin".to_owned(),
            ],
        })
        .into_listing()
        {
            InspectedListing::Refused(CheckpointRefusal::Ambiguous { tick, files }) => {
                assert_eq!(tick, 90);
                assert_eq!(files.len(), 2, "the sorted claiming files ride");
            }
            other => panic!("the ambiguity maps to its established class (got {other:?})"),
        }
        match (ListingInspection::OwnedFlood { count: 65 }).into_listing() {
            InspectedListing::Refused(CheckpointRefusal::OwnedFlood { count, max }) => {
                assert_eq!(count, 65);
                assert_eq!(max, CHECKPOINT_OWNED_BOUND);
            }
            other => panic!("the owned flood maps to its established class (got {other:?})"),
        }
        match (ListingInspection::AliasFlood { count: 50_000 }).into_listing() {
            InspectedListing::Refused(CheckpointRefusal::AliasFlood { count, max }) => {
                assert_eq!(count, 50_000);
                assert_eq!(max, CHECKPOINT_OWNED_BOUND);
            }
            other => panic!("the alias flood maps to its established class (got {other:?})"),
        }
        match (ListingInspection::Ok {
            boundaries: vec![90, 120],
        })
        .into_listing()
        {
            InspectedListing::Owned { boundaries } => assert_eq!(boundaries, vec![90, 120]),
            other => panic!("the owned boundaries pass through the map (got {other:?})"),
        }
        // The serving mint: the report's horizon INCLUDED; everything
        // beyond it dropped (the unreachable-at-every-target names).
        assert_eq!(
            serving_surface(210, vec![90, 120, 150, 180, 210, 240, 241, u64::MAX]),
            vec![90, 120, 150, 180, 210],
            "the horizon is inclusive (210 serves) and the beyond-horizon drop"
        );
    }

    /// THE PAYLOAD HORIZON BENEATH AN ALIAS HEAVY INVENTORY (the
    /// coexistence witness): a walkable AT-the-bound inventory (6
    /// owned spellings — the canonical 5 + the stale beyond-horizon
    /// 240 — beside 58 zero-padded alias claims: 64 loose claims, the
    /// bound exactly) where the serving mint STILL drops the stale
    /// name from the held payloads. The listing layer refuses nothing
    /// AT the bound; the serving layer hides the beyond-horizon name
    /// beneath the inventory (its contents changing cannot move the
    /// generation identity — the unreachable file never speaks, the
    /// payload-horizon law); the aliases stay ignored by selection
    /// and preserved; and the ONE claim past the bound (65) refuses
    /// BOTH doors typed — R's established AliasFlood shape, proven
    /// beside the coexisting stale name.
    #[test]
    fn the_payload_horizon_holds_beneath_an_alias_inventory() {
        let root = fresh_dir("sb-horizon-inventory");
        crate::replay_report::record_canonical_package(&root).unwrap();
        // The probe's stale shape: checkpoint-240 carrying the
        // boundary-210 bytes on a report ending at 210.
        let stale = root.join(CHECKPOINT_DIR).join("checkpoint-240.bin");
        std::fs::write(&stale, std::fs::read(checkpoint_path(&root, 210)).unwrap()).unwrap();
        // The alias claims: zero-padded, distinct ticks (no
        // ambiguity — pure population), 58 of them (6 + 58 = 64 — AT
        // the bound).
        for tick in 300_000u64..300_000 + (CHECKPOINT_OWNED_BOUND as u64 - 6) {
            std::fs::write(
                root.join(CHECKPOINT_DIR)
                    .join(format!("checkpoint-0{tick}.bin")),
                b"alias",
            )
            .unwrap();
        }
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the inventory sits AT the bound: the directory stays walkable");
        assert_eq!(
            session.boundaries(),
            &[90, 120, 150, 180, 210],
            "the serving surface is the report's horizon even beneath the \
             inventory (the stale name never serves, the aliases never select)"
        );
        for target in [1u64, 90, 200, 210] {
            assert_eq!(
                session.seek(target).unwrap().exit_code(),
                0,
                "the session answers walkably at {target}"
            );
            assert_eq!(
                verify_seek(&root, target).unwrap().exit_code(),
                0,
                "the door answers walkably at {target}"
            );
        }
        // THE PAYLOAD-HORIZON WITNESS: the stale file's contents
        // change and the generation identity does not move — the held
        // payloads are exactly the serving surface's (the mint is
        // the one path checkpoint bytes ride into the session).
        let first = session.generation_hex().to_owned();
        std::fs::write(&stale, std::fs::read(checkpoint_path(&root, 180)).unwrap()).unwrap();
        let reopened = ReplaySession::open(&root)
            .unwrap()
            .expect("the package still admits");
        assert_eq!(
            reopened.generation_hex(),
            first,
            "the beyond-horizon contents never speak through the identity \
             beneath the inventory"
        );
        // ONE claim past the bound (59 aliases + 6 owned = 65): the
        // established AliasFlood shape at BOTH doors, byte-identical.
        std::fs::write(
            root.join(CHECKPOINT_DIR).join("checkpoint-0300058.bin"),
            b"the one past",
        )
        .unwrap();
        let door = verify_seek(&root, 200).unwrap();
        assert!(matches!(
            door,
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::AliasFlood { count: 65, max: 64 }
            }
        ));
        match ReplaySession::open(&root) {
            Ok(Err(verdict)) => assert_eq!(verdict.output_lines(), door.output_lines()),
            other => panic!("the session door refuses the same shape (got {other:?})"),
        }
    }

    /// THE MIXED-SPELLING TOTAL-CLAIM BOUNDARY (the owners' adoption
    /// verification, mixed-grammar cells): the bound counts the TOTAL
    /// loose-parsable population — canonical names included — whatever
    /// spellings carry it. Distinct mixed combinations of the writer's
    /// exact spellings, the zero-padded alias and the explicit-plus
    /// alias reach 64 claims and stay walkable (the distribution
    /// between the grammars is not a deciding fact); one claim past 64
    /// — in any mix of the three spellings — refuses `AliasFlood`
    /// typed with the FULL counted total, exit 3, byte-identical at
    /// both doors; five claims past report the full 69 (the refusal
    /// never clips to the bound). The refused open is READ-ONLY: the
    /// flooded inventory, the stale names and every foreign name
    /// survive it untouched.
    #[test]
    fn the_total_claim_bound_decides_on_mixed_spellings() {
        // Write `pads` zero-padded and `pluses` explicit-plus alias
        // names, each a DISTINCT tick (the flood is pure population —
        // no ambiguity rides it), above the report's range.
        let mixed_aliases = |root: &Path, pads: u64, pluses: u64| {
            let dir = root.join(CHECKPOINT_DIR);
            for tick in 300_000u64..300_000 + pads {
                std::fs::write(dir.join(format!("checkpoint-0{tick}.bin")), b"pad").unwrap();
            }
            for tick in 400_000u64..400_000 + pluses {
                std::fs::write(dir.join(format!("checkpoint-+{tick}.bin")), b"plus").unwrap();
            }
        };
        let claim_total = |pads: u64, pluses: u64| 5 + pads + pluses; // the 5 canonical count too.
        // AT 64 in three different mixed distributions (the canonical
        // package's 5 retained names are part of every total): the
        // directory stays walkable — the bound is the TOTAL, never a
        // per-grammar count.
        for (pads, pluses) in [(20, 39), (39, 20), (32, 27)] {
            assert_eq!(claim_total(pads, pluses), CHECKPOINT_OWNED_BOUND as u64);
            let root = fresh_dir(&format!("mixed-at-{pads}-{pluses}"));
            crate::replay_report::record_canonical_package(&root).unwrap();
            mixed_aliases(&root, pads, pluses);
            std::fs::write(root.join(CHECKPOINT_DIR).join("notes.txt"), b"foreign").unwrap();
            assert_eq!(
                verify_seek(&root, 200).unwrap().exit_code(),
                0,
                "{pads} padded + {pluses} plus + 5 canonical = 64 claims stays walkable"
            );
        }
        // ONE past the bound, mixed all three spellings (5 canonical +
        // 30 padded + 30 plus = 65): typed `AliasFlood`, the FULL count,
        // exit 3, the established line, both doors byte-identical, and
        // a READ-ONLY refusal (nothing the directory carries is touched).
        let root = fresh_dir("mixed-over-one");
        crate::replay_report::record_canonical_package(&root).unwrap();
        mixed_aliases(&root, 30, 30);
        let dir = root.join(CHECKPOINT_DIR);
        let foreign = dir.join("notes.txt");
        std::fs::write(&foreign, b"foreign").unwrap();
        let door = verify_seek(&root, 200).unwrap();
        match &door {
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::AliasFlood { count, max },
            } => {
                assert_eq!(*count, CHECKPOINT_OWNED_BOUND + 1);
                assert_eq!(*max, CHECKPOINT_OWNED_BOUND);
            }
            other => panic!("the mixed flood refuses as AliasFlood typed (got {other:?})"),
        }
        assert_eq!(door.exit_code(), 3, "the schema family carries the refusal");
        assert!(
            door.output_lines()
                .contains(&"divergence checkpoint-alias-flood 65 max 64".to_owned()),
            "the refusal names the exact total: {:?}",
            door.output_lines()
        );
        match ReplaySession::open(&root) {
            Ok(Err(verdict)) => assert_eq!(
                verdict.output_lines(),
                door.output_lines(),
                "the session door answers the same bytes"
            ),
            other => panic!("the session refuses the mixed flood too (got {other:?})"),
        }
        // The refused open is READ-ONLY (the adopted rule): the flood,
        // the canonical set and the foreign name all stand exactly as
        // they were — the door refuses, it never deletes.
        assert_eq!(std::fs::read_to_string(&foreign).unwrap(), "foreign");
        assert_eq!(
            std::fs::read(dir.join("checkpoint-0300000.bin")).unwrap(),
            b"pad".to_vec(),
            "the refused open leaves the flood's own names standing"
        );
        assert_eq!(
            retained_checkpoints(&root),
            vec![90, 120, 150, 180, 210],
            "the refused inspection leaves the owned set standing"
        );
        assert_eq!(
            std::fs::read_dir(root.join(CHECKPOINT_DIR))
                .unwrap()
                .count(),
            5 + 60 + 1,
            "5 owned + 60 aliases + the foreign file survive the refusal untouched"
        );
        // FIVE past the bound: the refusal reports the FULL count (69),
        // never a clipped one (the adopted rule's "report the FULL
        // count + schema exit 3").
        let root = fresh_dir("mixed-over-five");
        crate::replay_report::record_canonical_package(&root).unwrap();
        mixed_aliases(&root, 32, 32);
        match verify_seek(&root, 200).unwrap() {
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::AliasFlood { count, max },
            } => {
                assert_eq!(count, CHECKPOINT_OWNED_BOUND + 5);
                assert_eq!(max, CHECKPOINT_OWNED_BOUND);
            }
            other => panic!("the five-past flood reports the full total (got {other:?})"),
        }
    }

    /// THE AMBIGUITY DIAGNOSTIC IS A CREATION-ORDER FACT'S ABSENCE
    /// (reversed creation orders): the same three claimant names for
    /// one tick — the writer's exact spelling beside the zero-padded
    /// and the explicit-plus alias — created in forward order, in
    /// swapped order, and with the whole creation sequence REVERSED
    /// (the canonical name last), refuse `Ambiguous` with the same
    /// tick and the same sorted claiming-file list, byte-identical
    /// across the directories: the diagnostic is a set fact (sorted
    /// claimants, lowest ambiguous tick), never an artifact of the
    /// order the names were written or the directory walked in.
    #[test]
    fn the_ambiguity_diagnostic_survives_reversed_creation_order() {
        let expected_files = || {
            vec![
                "checkpoint-+90.bin".to_owned(),
                "checkpoint-0090.bin".to_owned(),
                "checkpoint-90.bin".to_owned(),
            ]
        };
        // Order A (forward): the recorder writes checkpoint-90 first,
        // then +90, then 0090.
        let forward = fresh_dir("amb-order-forward");
        crate::replay_report::record_canonical_package(&forward).unwrap();
        std::fs::write(
            forward.join(CHECKPOINT_DIR).join("checkpoint-+90.bin"),
            b"plus",
        )
        .unwrap();
        std::fs::write(
            forward.join(CHECKPOINT_DIR).join("checkpoint-0090.bin"),
            b"padded",
        )
        .unwrap();
        // Order B (swapped aliases): the same content, aliases in the
        // opposite creation order.
        let swapped = fresh_dir("amb-order-swapped");
        crate::replay_report::record_canonical_package(&swapped).unwrap();
        std::fs::write(
            swapped.join(CHECKPOINT_DIR).join("checkpoint-0090.bin"),
            b"padded",
        )
        .unwrap();
        std::fs::write(
            swapped.join(CHECKPOINT_DIR).join("checkpoint-+90.bin"),
            b"plus",
        )
        .unwrap();
        // Order C (the whole creation sequence reversed): 0090 first,
        // +90 next, the canonical exact spelling LAST.
        let reversed = fresh_dir("amb-order-reversed");
        crate::replay_report::record_canonical_package(&reversed).unwrap();
        let canonical_path = checkpoint_path(&reversed, 90);
        let canonical_bytes = std::fs::read(&canonical_path).unwrap();
        std::fs::remove_file(&canonical_path).unwrap();
        std::fs::write(
            reversed.join(CHECKPOINT_DIR).join("checkpoint-0090.bin"),
            b"padded",
        )
        .unwrap();
        std::fs::write(
            reversed.join(CHECKPOINT_DIR).join("checkpoint-+90.bin"),
            b"plus",
        )
        .unwrap();
        std::fs::write(&canonical_path, canonical_bytes).unwrap();
        // All three directories refuse the SAME typed fact.
        let first = match verify_seek(&forward, 90).unwrap() {
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::Ambiguous { tick, files },
            } => {
                assert_eq!(tick, 90);
                assert_eq!(files, expected_files(), "the claimants ride sorted");
                verify_seek(&forward, 90).unwrap().output_lines()
            }
            other => panic!("three claimants refuse as Ambiguous (got {other:?})"),
        };
        for (label, root) in [("swapped", &swapped), ("reversed", &reversed)] {
            match verify_seek(root, 90).unwrap() {
                SeekVerdict::Checkpoint {
                    detail: CheckpointRefusal::Ambiguous { tick, files },
                } => {
                    assert_eq!(tick, 90, "{label}: the ambiguous tick stands");
                    assert_eq!(files, expected_files(), "{label}: the sorted list stands");
                }
                other => panic!("{label}: the reversal refuses as Ambiguous (got {other:?})"),
            }
            assert_eq!(
                verify_seek(root, 90).unwrap().output_lines(),
                first,
                "{label}: the refusal bytes are identical to the forward order"
            );
        }
    }

    /// THE OWNED-OVERFLOW AND THE ALIAS FLOOD ARE DISTINCT PATHS (the
    /// adopted precedence: owned flood precedes alias flood, then
    /// ambiguity): at 64 owned names the directory stands (both
    /// counts exactly at the bound); ONE alias past carries the SAME
    /// 64-owned directory into `AliasFlood` — the alias arm decides
    /// with the owned population AT the bound; ONE more OWNED name
    /// carries it into `OwnedFlood` — a different class, a different
    /// refusal line, with the identical total claim count (65) that
    /// the alias arm also saw. The classes never blur: identical
    /// counts, distinct paths, owned priority when both ride.
    #[test]
    fn the_owned_overflow_and_the_alias_flood_are_distinct_paths() {
        let owned_flood = |root: &Path, count: u64| {
            for tick in 1_000_000u64..1_000_000 + count {
                std::fs::write(
                    root.join(CHECKPOINT_DIR)
                        .join(format!("checkpoint-{tick}.bin")),
                    b"owned",
                )
                .unwrap();
            }
        };
        // AT the bound on BOTH counts (5 + 59 owned = 64 owned, 64
        // loose): walkable — neither arm decides at equality.
        let at = fresh_dir("owned-at-both");
        crate::replay_report::record_canonical_package(&at).unwrap();
        owned_flood(&at, CHECKPOINT_OWNED_BOUND as u64 - 5);
        assert_eq!(
            verify_seek(&at, 200).unwrap().exit_code(),
            0,
            "64 owned names, 64 claims: neither flood arm decides at the bound"
        );
        // ONE ALIAS past (owned stays 64, claims 65): the ALIAS path.
        let alias_arm = fresh_dir("owned-at-alias-over");
        crate::replay_report::record_canonical_package(&alias_arm).unwrap();
        owned_flood(&alias_arm, CHECKPOINT_OWNED_BOUND as u64 - 5);
        std::fs::write(
            alias_arm
                .join(CHECKPOINT_DIR)
                .join("checkpoint-0300000.bin"),
            b"the one past",
        )
        .unwrap();
        let alias_refusal = verify_seek(&alias_arm, 200).unwrap();
        match &alias_refusal {
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::AliasFlood { count, max },
            } => {
                assert_eq!(*count, CHECKPOINT_OWNED_BOUND + 1);
                assert_eq!(*max, CHECKPOINT_OWNED_BOUND);
            }
            other => panic!("the alias arm decides with owned AT the bound (got {other:?})"),
        }
        assert_eq!(alias_refusal.exit_code(), 3);
        // ONE OWNED name past (owned 65, claims 65 — the SAME total):
        // the OWNED path — a distinct class naming itself, not the
        // alias class the same count wore in the directory above.
        let owned_arm = fresh_dir("owned-over");
        crate::replay_report::record_canonical_package(&owned_arm).unwrap();
        owned_flood(&owned_arm, CHECKPOINT_OWNED_BOUND as u64 - 4);
        let owned_refusal = verify_seek(&owned_arm, 200).unwrap();
        match &owned_refusal {
            SeekVerdict::Checkpoint {
                detail: CheckpointRefusal::OwnedFlood { count, max },
            } => {
                assert_eq!(*count, CHECKPOINT_OWNED_BOUND + 1);
                assert_eq!(*max, CHECKPOINT_OWNED_BOUND);
            }
            other => panic!("the owned arm refuses as OwnedFlood typed (got {other:?})"),
        }
        assert_eq!(owned_refusal.exit_code(), 3);
        // The paths print apart (the refusal lines name their classes —
        // the identical 65/64 numbers never blur them).
        let alias_line = alias_refusal
            .output_lines()
            .into_iter()
            .find(|line| line.starts_with("divergence checkpoint-"))
            .unwrap();
        let owned_line = owned_refusal
            .output_lines()
            .into_iter()
            .find(|line| line.starts_with("divergence checkpoint-"))
            .unwrap();
        assert_eq!(alias_line, "divergence checkpoint-alias-flood 65 max 64");
        assert_eq!(owned_line, "divergence checkpoint-owned-flood 65 max 64");
        // Ambiguity stands BEHIND both flood arms (the adopted
        // precedence): a directory carrying both a duplicate-tick pair
        // and a past-bound loose population reports the FLOOD, never
        // the ambiguity the flood directory also carries.
        let both = fresh_dir("flood-over-ambiguity");
        crate::replay_report::record_canonical_package(&both).unwrap();
        std::fs::write(
            both.join(CHECKPOINT_DIR).join("checkpoint-+90.bin"),
            b"plus",
        )
        .unwrap();
        for tick in 300_000u64..300_000 + CHECKPOINT_OWNED_BOUND as u64 - 4 {
            std::fs::write(
                both.join(CHECKPOINT_DIR)
                    .join(format!("checkpoint-0{tick}.bin")),
                b"pad",
            )
            .unwrap();
        }
        assert!(
            matches!(
                verify_seek(&both, 90).unwrap(),
                SeekVerdict::Checkpoint {
                    detail: CheckpointRefusal::AliasFlood { .. }
                }
            ),
            "the alias flood is typed BEFORE the ambiguity scan (the adopted precedence)"
        );
    }

    /// BEYOND-REPORT NAMES COUNT FOR INSPECTION AND NEVER SERVE (the
    /// two layers' distinct accounting for stale names, in the ALIAS
    /// spelling the stale battery carried only as an owned name): the
    /// LISTING layer is report-agnostic — every loose name counts
    /// toward the bound, in range or past the total; the SERVING layer
    /// never lets a beyond-total name serve (the horizon is the
    /// report's total) or be advertised; the CLEANUP law owns the
    /// exact spellings only — an alias-stale survives the reset while
    /// an owned-stale does not. One beyond-report alias past the
    /// 64-claim directory refuses the doors: a name that can NEVER
    /// serve can still close the door (bounded inspection is a
    /// directory fact, not a serving-reachability fact).
    #[test]
    fn beyond_report_names_count_for_inspection_and_never_serve() {
        let root = fresh_dir("beyond-report-count");
        crate::replay_report::record_canonical_package(&root).unwrap();
        let dir = root.join(CHECKPOINT_DIR);
        std::fs::write(dir.join("notes.txt"), b"foreign").unwrap();
        // 58 IN-RANGE distinct padded aliases (claims 63) + ONE
        // beyond-total padded alias (tick 240 past the report's 210):
        // 64 claims — walkable.
        for tick in 1u64..1 + 58 {
            std::fs::write(dir.join(format!("checkpoint-0{tick}.bin")), b"pad").unwrap();
        }
        let stale_alias = dir.join("checkpoint-0000240.bin");
        std::fs::write(&stale_alias, b"beyond the total").unwrap();
        assert_eq!(
            verify_seek(&root, 200).unwrap().exit_code(),
            0,
            "64 claims (59 in-range names + the beyond-total alias) walk"
        );
        // The serving half: the beyond-total alias is never advertised
        // and never serves — the boundaries stay the recorder's five,
        // and the seek to the exact total anchors on the IN-RANGE
        // boundary 210 (the horizon serves; the beyond-total name
        // rides no answer).
        let session = ReplaySession::open(&root)
            .unwrap()
            .expect("the directory admits (the beyond-total alias is unreachable, not a refusal)");
        assert_eq!(session.boundaries(), &[90, 120, 150, 180, 210]);
        let at_total = session.seek(210).unwrap();
        assert_eq!(at_total.exit_code(), 0);
        assert!(
            at_total
                .output_lines()
                .contains(&"from-checkpoint 210".to_owned()),
            "the horizon boundary serves the total: {:?}",
            at_total.output_lines()
        );
        // The listing half: the beyond-total name COUNTED toward the
        // bound (the listing carries no report knowledge) — one more
        // beyond-total alias crosses 64 and closes BOTH doors typed.
        std::fs::write(dir.join("checkpoint-0000241.bin"), b"one past").unwrap();
        let door = verify_seek(&root, 200).unwrap();
        assert!(
            matches!(
                door,
                SeekVerdict::Checkpoint {
                    detail: CheckpointRefusal::AliasFlood { count: 65, max: 64 }
                }
            ),
            "a name that can never serve still counts at the listing layer: {door:?}"
        );
        match ReplaySession::open(&root) {
            Ok(Err(verdict)) => assert_eq!(verdict.output_lines(), door.output_lines()),
            other => panic!("the session closes on the beyond-total count too (got {other:?})"),
        }
        // The cleanup half (separate from both): the reset owns the
        // EXACT spellings and nothing else — the beyond-total ALIAS
        // spellings survive it (with the foreign name), while the
        // recorder's own names clear. The stale law keeps owned
        // beyond-total spellings deletable (the owned variant is
        // pinned by the stale battery); alias preservation is spelling
        // law, never range law.
        reset_checkpoint_dir(&root).unwrap();
        assert!(
            stale_alias.exists(),
            "the reset never deletes alias spellings, in range or beyond the report"
        );
        assert!(
            dir.join("checkpoint-0000241.bin").exists(),
            "the flood's beyond-total aliases survive too (cleanup never consults the bound)"
        );
        assert!(dir.join("notes.txt").exists(), "the foreign name survives");
        assert_eq!(
            retained_checkpoints(&root),
            Vec::<u64>::new(),
            "the cleanup cleared every owned spelling (the recording's own set)"
        );
    }

    /// THE RETAINED SET MEASURED AT RECORD, CLEANUP AND INSPECTION AS
    /// THREE SEPARATE OBSERVABLES (the ruling's separation, the
    /// WASHER LAW carried): on ONE poisoned directory — the canonical
    /// five beside a 70-name alias flood, a beyond-report owned stale
    /// name, a foreign file and a subdirectory — the three paths give
    /// three independently measured answers: INSPECTION refuses the
    /// whole directory typed (71 claims past 64), READ-ONLY; RECORD
    /// (the recorder's own path: reset, record, prune) never consults
    /// the door — it rebuilds its five-boundary retained set THROUGH
    /// the refused directory and preserves every name it does not own;
    /// CLEANUP (the reset alone) clears ALL owned spellings — measured
    /// with SEVENTY owned names, past the inspection bound — because
    /// its walk is total by necessity. THE WASHER LAW (recorded,
    /// measured, never inferred): the inspection path's 64 bound
    /// bounds the LISTING SURFACE at the doors by construction; the
    /// record and cleanup paths carry their OWN accounting (full
    /// walks — 70 removals measured, a 71-claim record measured) and
    /// NO whole-inventory boundedness claim rides the inspection path.
    #[test]
    fn the_retained_set_is_measured_at_record_cleanup_and_inspection_separately() {
        // One poison recipe, applied fresh to each path's directory.
        let poison = |root: &Path| {
            crate::replay_report::record_canonical_package(root).unwrap();
            let dir = root.join(CHECKPOINT_DIR);
            for tick in 300_000u64..300_000 + 65 {
                std::fs::write(dir.join(format!("checkpoint-0{tick}.bin")), b"alias").unwrap();
            }
            std::fs::write(
                checkpoint_path(root, 240),
                std::fs::read(checkpoint_path(root, 210)).unwrap(),
            )
            .unwrap();
            std::fs::write(dir.join("notes.txt"), b"foreign").unwrap();
            std::fs::create_dir_all(dir.join("subdir")).unwrap();
        };
        // 1 — INSPECTION measures the refusal (the whole-directory
        // claim total: 5 canonical + 65 aliases + the beyond-total
        // OWNED name loose-parses too = 71), and the refusal is
        // READ-ONLY on everything it refuses.
        let inspection = fresh_dir("three-way-inspection");
        poison(&inspection);
        let door = verify_seek(&inspection, 200).unwrap();
        assert!(
            matches!(
                door,
                SeekVerdict::Checkpoint {
                    detail: CheckpointRefusal::AliasFlood { count: 71, max: 64 }
                }
            ),
            "the listing counts the WHOLE directory, owned spellings included: {door:?}"
        );
        match ReplaySession::open(&inspection) {
            Ok(Err(verdict)) => assert_eq!(verdict.output_lines(), door.output_lines()),
            other => panic!("the session refuses the same inventory (got {other:?})"),
        }
        let dir = inspection.join(CHECKPOINT_DIR);
        assert!(
            dir.join("subdir").is_dir()
                && std::fs::read_to_string(dir.join("notes.txt")).unwrap() == "foreign"
                && checkpoint_path(&inspection, 240).exists()
                && retained_checkpoints(&inspection) == vec![90, 120, 150, 180, 210, 240],
            "the refused inspection touched nothing (read-only refusal — even the \
             stale name's OWNED spelling stands in the listing)"
        );
        // 2 — RECORD measures its own retained set THROUGH the refused
        // directory: the recorder never consults the doors, rebuilds
        // exactly the CHECKPOINT_RETENTION boundaries, clears the
        // beyond-total owned name at its reset, and PRESERVES every
        // alias and foreign name (cleanup semantics preserved at the
        // record path).
        let record = fresh_dir("three-way-record");
        poison(&record);
        crate::replay_report::record_canonical_package(&record)
            .expect("the record path answers where the doors refuse (separate accounting)");
        assert_eq!(
            retained_checkpoints(&record),
            vec![90, 120, 150, 180, 210],
            "the RECORD path's retained set is its own retention (measured, not the doors' verdict)"
        );
        assert_eq!(
            CHECKPOINT_RETENTION, 5,
            "the record-side retained count IS the retention bound"
        );
        let dir = record.join(CHECKPOINT_DIR);
        assert!(
            !checkpoint_path(&record, 240).exists(),
            "the record's reset owns the beyond-total OWNED spelling"
        );
        assert_eq!(
            std::fs::read_dir(&dir)
                .unwrap()
                .filter(|entry| {
                    entry
                        .as_ref()
                        .unwrap()
                        .file_name()
                        .to_str()
                        .unwrap()
                        .starts_with("checkpoint-0300")
                })
                .count(),
            65,
            "the record path preserved all 65 aliases (it never deletes what it does not own)"
        );
        assert!(dir.join("notes.txt").exists() && dir.join("subdir").is_dir());
        // And the doors STILL refuse after the record (the paths stay
        // independent: the record's success never reopens the listing
        // surface — 5 owned + 65 preserved aliases = 70 claims).
        assert!(
            matches!(
                verify_seek(&record, 200).unwrap(),
                SeekVerdict::Checkpoint {
                    detail: CheckpointRefusal::AliasFlood { count: 70, max: 64 }
                }
            ),
            "the record path never laundered the refused inventory"
        );
        // 3 — CLEANUP measures a TOTAL walk: SEVENTY owned names —
        // past the inspection bound, a directory the doors refuse with
        // OwnedFlood — clear completely under the reset, because the
        // cleanup's accounting is bounded by NOTHING except the
        // directory itself. Foreign and alias names survive.
        let cleanup = fresh_dir("three-way-cleanup");
        crate::replay_report::record_canonical_package(&cleanup).unwrap();
        let dir = cleanup.join(CHECKPOINT_DIR);
        for boundary in [90u64, 120, 150, 180, 210] {
            std::fs::remove_file(checkpoint_path(&cleanup, boundary)).unwrap();
        }
        for tick in 1_000_000u64..1_000_000 + 70 {
            std::fs::write(dir.join(format!("checkpoint-{tick}.bin")), b"owned").unwrap();
        }
        std::fs::write(dir.join("checkpoint-01234567.bin"), b"alias").unwrap();
        std::fs::write(dir.join("notes.txt"), b"foreign").unwrap();
        assert!(
            matches!(
                verify_seek(&cleanup, 1).unwrap(),
                SeekVerdict::Checkpoint {
                    detail: CheckpointRefusal::OwnedFlood { count: 70, max: 64 }
                }
            ),
            "inspection refuses this directory (70 owned past the bound)…"
        );
        reset_checkpoint_dir(&cleanup).unwrap();
        assert_eq!(
            retained_checkpoints(&cleanup),
            Vec::<u64>::new(),
            "…while CLEANUP walks and clears all SEVENTY (the inspection bound does NOT carry the cleanup path)"
        );
        assert!(
            dir.join("checkpoint-01234567.bin").exists() && dir.join("notes.txt").exists(),
            "the cleanup keeps what it does not own"
        );
    }
}
