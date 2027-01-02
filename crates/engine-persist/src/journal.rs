//! The durable T1 journal (`journal/1`) — §5.5.1's atomic transaction
//! frames and §5.5.2's lifecycle discipline, the third of the six
//! Batch 3 modules.
//!
//! **The frame protocol.** One append-only file per campaign: a
//! versioned header, then length-framed records forming a
//! hash-chained stream (each record carries the SHA-256 of the
//! previous record's bytes, anchored at the header's hash —
//! tamper-evidence for every byte, including commit and cancellation
//! records no digest otherwise covers). A transaction is **capture
//! records then an explicit transaction-commit record** carrying the
//! transaction identity, the ordered journal sequence, the record
//! count, the SHA-256 digest over the full capture record set, the
//! consequential identities, the source-position binding, the
//! durability classification, the causal dependencies, the monotonic
//! identity-frontier entries, and the complete plan data for the
//! future B4 prepared-transition integration. A transaction is
//! **actionable iff its commit record is present, complete, verified
//! (count, digest, sequence, identity derivation), and durably
//! acknowledged** — capture records without a valid trailing commit
//! are incomplete preparation, inert by construction.
//!
//! **The four durability states (the review's binding distinction —
//! never interchangeable):**
//!
//! 1. **Readable transaction data** — frames exist on disk and parse
//!    (an aborted attempt's captures, still inert).
//! 2. **Valid committed frame** — the complete transaction with its
//!    trailing commit record, count, sequence, and digest verified.
//! 3. **Acknowledged T1 durability** — the required filesystem
//!    synchronization completed **and the caller received the
//!    receipt**. The acknowledgment is a *caller-observed event in
//!    one session*: it is never persisted, and a reloaded journal
//!    never claims a historical acknowledgment its caller never
//!    observed. Recovery may make a discovered committed frame
//!    actionable per its evidence — that is not a fabricated ack.
//! 4. **Confirmed canonical T3** — established only by the pipeline
//!    from verified chain inclusion under the applicable
//!    storage-provider contract; the journal alone can never confirm
//!    it, and [`TransactionDurability`] keeps the four states one
//!    non-interchangeable type so the pipeline cannot conflate them.
//!
//! **One fsync per completed transaction, at the commit record.** A
//! receipt never returns before the sync completes (requirement C);
//! a commit-phase write or sync failure is the typed
//! [`JournalError::AmbiguousCommit`] — never a guessed outcome — and
//! the documented next step is [`T1Journal::reconcile_write`]:
//! reread the file, verify the frame (§5.5.2 case 9 — present and
//! valid ⇒ re-establish the durability barrier before returning the intent;
//! absent ⇒ not committed, retry-safe).
//! The append handle opens with WRITE access so `sync_all` works on
//! Windows (`FlushFileBuffers` requires it — the B2 lesson). The
//! capture-phase failure (`AbortedBeforeCommit`) is definitive — no
//! commit record was attempted, so nothing actionable exists.
//! (nov29audit PERSIST-07) The ONE exception is the rotation's
//! batched re-anchor mode (`T1Journal::begin_batched_reanchor`):
//! the successor journal is inert until the pointer flip, so its
//! re-appended records defer the barrier to the batch's single
//! pre-flip fsync — the live commit path's per-transaction contract
//! above is unchanged.
//!
//! **Torn tails and committed-history corruption (the documented
//! rules).** The writer never appends past an unresolved tail
//! (open-for-write truncates the inert region to the last valid
//! commit/cancellation boundary first; the observed tail — kind and
//! byte length — is reported for diagnostics). Therefore, under the
//! single-writer discipline, at the moment a commit record was
//! written every byte before it was exactly what the writer wrote.
//! It follows that:
//!
//! - A **decodable** commit or cancellation record whose semantic
//!   checks fail (count, digest, sequence continuity, the identity
//!   set, the identity derivation, a duplicate transaction id, an
//!   unknown or double cancellation target) is **post-write
//!   corruption of committed history: fail closed, evidence
//!   preserved** — never truncated, never skipped, never
//!   reinterpreted as an ordinary incomplete tail. The writer
//!   computes every one of these values from the bytes it just
//!   wrote, so a mismatch proves later modification.
//! - A torn, truncated, or undecodable trailing region **after the
//!   last valid commit** is the crash window's inert tail (a
//!   filesystem zero-fill is the documented artifact and classifies
//!   the same way): reported, truncated by the next open-for-write,
//!   never replayed. The crash matrix's W1 — nothing there was ever
//!   actionable or acknowledged.
//! - Damage detected anywhere **before a later validating commit**
//!   is, by the same discipline, corruption within committed
//!   history: fail closed (the record-chain and the walk continue
//!   past damaged frames to find the later anchor).
//!
//! **Supersession is causal, never positional.** A later journal
//!   sequence alone never supersedes an earlier durable, unapplied
//!   consequence. A transaction stops being actionable only through
//!   the contractually valid, durable, explicitly reason-coded
//!   `CancellationRecord` (validated before suppression: the
//!   target must be committed and not already canceled); the
//!   causally-valid-later-transition path arrives with B4's
//!   RegionDirector integration and is carried, not implemented, by
//!   the reason codes here.
//!
//! **Transaction identity** (§5.5.2 case 8): the
//! [`TransactionId`] is the SHA-256 over the stable identity
//! material — the consequential identities, the classification, the
//! plan bytes — deliberately excluding the position, tick, spans,
//! and deltas a retry legitimately re-derives. A retry therefore
//! re-derives the same id, the journal recognizes it, and a
//! duplicate append returns the existing committed state
//! idempotently (no second frame, no second application).
//!
//! **Placement and efficiency:** the journal operates at
//! deactivation, milestone, and encounter boundaries — never in
//! per-NPC hot paths, never per tick; exactly one fsync per
//! completed transaction (and one at creation; the rotation's
//! re-anchor batch carries ONE pre-flip barrier instead — see
//! `T1Journal::begin_batched_reanchor`); bounded parsing
//! throughout (every count and blob is checked against its
//! documented maximum and the remaining input before allocation);
//! synchronous-first. The journal's own tier mirrors the medium's:
//! Linux carries the full fsync contract, Windows the process-crash
//! tier — never presented as power-loss durability (the SQLite
//! fallback decision remains the lead's).
//!
//! **The streaming scan (B02's bounded working set):** every scan
//! path — open, bound open, bound creation admission, `scan_file`,
//! `scan_bound_file`, and the ambiguous-write reread — reads the
//! file through the framed streaming reader: the fixed header probe
//! first (a bounded prefix), then one length-framed record at a
//! time, each record's bytes landing in a reused buffer bounded by
//! the largest record the documented field maxima can compose. A
//! scan's working set is the decoded state plus ONE frame — never
//! the file (the 4 GiB ceiling stays a fail-closed cap, never a
//! working-set budget). The whole-file classification walk this
//! replaced remains in-tree, compile-time isolated to tests, as the
//! differential oracle's reference: the streaming reader's outputs
//! — states and error surfaces alike — are pinned byte-identical to
//! it over an adversarial corpus
//! (`journal_streaming_differential`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_core::{Decoder, Encoder, SaveError, sha256::Sha256};

use crate::consequence::ConsequenceId;
use crate::envelope::{ClassifiedSpan, ConsequenceEnvelope, DurabilityClass, SourcePosition};
use crate::fault::FaultAction;
use crate::hash::{Hash, hash_object};
use crate::medium::SyncTier;

/// The journal-file header's domain (versioned).
pub const JOURNAL_DOMAIN: &str = "sektor7/engine-persist/journal/1";
/// The framed-record domain (versioned; the kind byte follows).
pub const JOURNAL_RECORD_DOMAIN: &str = "sektor7/engine-persist/journal-record/1";
/// The transaction-identity derivation domain (versioned).
pub const TRANSACTION_ID_DOMAIN: &str = "sektor7/engine-persist/transaction-id/1";

pub const JOURNAL_SCHEMA: u8 = 1;
pub const JOURNAL_RECORD_SCHEMA: u8 = 1;
pub const TRANSACTION_ID_SCHEMA: u8 = 1;

/// Documented maxima (bounded decode — every count is also bounded
/// by the remaining input before any allocation may trust it).
pub const MAX_JOURNAL_ENVELOPES: u64 = 1 << 16;
pub const MAX_JOURNAL_IDENTITIES: u64 = 1 << 16;
pub const MAX_JOURNAL_DEPENDENCIES: u64 = 1 << 16;
pub const MAX_JOURNAL_FRONTIER: u64 = 1 << 16;
pub const MAX_JOURNAL_ENVELOPE_BYTES: u64 = 1 << 20;
pub const MAX_JOURNAL_PLAN_BYTES: u64 = 1 << 20;
pub const MAX_JOURNAL_DETAIL_BYTES: u64 = 1 << 16;
/// (B02, lane P3-L5) The largest record the writer can ever produce
/// — the documented per-field maxima summed over the largest frame
/// shape (the commit record). Strict decode consumes a frame
/// EXACTLY, one bounded field at a time, so a frame declaring more
/// than this can never decode: the streaming reader treats such a
/// declaration as the undecodable frame it is and skips its bytes
/// WITHOUT buffering them — the identical `Undecodable` walk-past
/// the whole-file reader's failed decode produced, without the
/// frame ever landing in memory. This is the streaming reader's
/// per-frame working-set bound (a derived consequence of the wire
/// maxima above, not a new format rule: no encoder or decoder
/// enforces it as a limit).
const MAX_JOURNAL_RECORD_BYTES: u64 = (8 + JOURNAL_RECORD_DOMAIN.len() as u64) // the domain tag
    + 1 // schema
    + 1 // kind
    + (8 + Hash::WIDTH) // the prev-hash field
    + (8 + Hash::WIDTH) // the commit's transaction id
    + 8 // sequence
    + 8 // record_count
    + (8 + Hash::WIDTH) // the capture-set digest
    + (8 + MAX_JOURNAL_IDENTITIES * 16) // identities
    + (1 + 8 + Hash::WIDTH + 8) // position (the Some(head) maximum)
    + 1 // the classification discriminant
    + (8 + MAX_JOURNAL_DEPENDENCIES * (8 + Hash::WIDTH)) // dependencies
    + (8 + MAX_JOURNAL_FRONTIER * 12) // frontier entries
    + (8 + MAX_JOURNAL_PLAN_BYTES); // plan
/// (B02, lane P3-L5) The streaming header probe's length for the
/// legacy header: the larger of the fixed header itself and the
/// largest domain tag the wire decoder accepts (plus its length
/// prefix). The whole-file reader handed `read_header` the ENTIRE
/// file; the decoder's domain read can fail with a
/// remaining-dependent error (a corrupted domain-length field
/// claiming more bytes than the slice holds), so a shorter probe
/// would turn some of the whole-file reader's `Domain`/`Utf8`
/// refusals into `Limit` refusals with different detail strings. At
/// this probe length the domain read's own `MAX_TAG_LEN` bound is
/// the binding limit whenever the file outgrows the probe (and a
/// file shorter than the probe yields its full content — the L1
/// `read_prefix` contract), so every `read_header` outcome, error
/// detail included, is byte-identical to the whole-file reader's.
/// The probe over-reads the fixed header; the walk rewinds to the
/// header's end.
const LEGACY_HEADER_PROBE_LEN: usize = 8 + engine_core::wire::MAX_TAG_LEN as usize;
// The probe must dominate the fixed header's own length (it does
// with every realistic domain; a compile-time refusal if that ever
// changes — the probe would need to grow with the header).
const _: () = assert!(LEGACY_HEADER_PROBE_LEN > 8 + JOURNAL_DOMAIN.len());
/// Documented maximum for the journal file itself — the fail-closed
/// ceiling every scan enforces (the open-time length check plus the
/// streaming reader's read budget; growth beyond it refuses typed
/// rather than allocating or scanning unbounded). Since the P3-L5
/// streaming reader landed, no scan path holds the file: this is a
/// ceiling, never a working-set budget (the per-frame bound is
/// `MAX_JOURNAL_RECORD_BYTES`).
pub const MAX_JOURNAL_FILE_BYTES: u64 = 1 << 32;

fn check_journal_length(length: u64) -> Result<u64, JournalError> {
    if length > MAX_JOURNAL_FILE_BYTES {
        return Err(JournalError::Format(SaveError::Limit {
            section: "journal",
            kind: "file-length",
            value: length,
            max: MAX_JOURNAL_FILE_BYTES,
        }));
    }
    Ok(length)
}

/// Reads a bounded prefix of the journal file (for header-only uses):
/// at most `len` bytes — a file shorter than the requested prefix
/// yields its FULL content (exactly what a whole-file read would have
/// given the header parser, so legacy and torn shapes keep their
/// existing semantics; the bound only saves the read when the file is
/// larger). Enforces the 4 GiB file ceiling.
pub fn read_prefix(path: &Path, len: usize) -> Result<Vec<u8>, JournalError> {
    let read_error = |e| io_err("read journal prefix", path, e);
    let file = File::open(path).map_err(read_error)?;
    let _ = check_journal_length(file.metadata().map_err(read_error)?.len())?;
    let mut bytes = Vec::with_capacity(len);
    file.take(len as u64)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    Ok(bytes)
}

/// Reads the WHOLE journal file into one exact-reserved `Vec` — the
/// bounded read for callers that legitimately need every byte (the
/// backup manifest's journal hash) and the differential oracle's
/// reference scans. The scan paths do NOT use this (P3-L5): they
/// stream through the framed reader with a per-frame buffer. The
/// reader also enforces the ceiling if a writer grows the file
/// during an unlocked read.
pub fn read_journal_bytes(path: &Path) -> Result<Vec<u8>, JournalError> {
    let read_error = |e| io_err("read journal", path, e);
    let mut file = File::open(path).map_err(read_error)?;
    let length = check_journal_length(file.metadata().map_err(read_error)?.len())?;
    let mut bytes = Vec::new();
    let capacity =
        usize::try_from(length).map_err(|_| read_error(io::ErrorKind::OutOfMemory.into()))?;
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| read_error(io::ErrorKind::OutOfMemory.into()))?;
    (&mut file)
        .take(MAX_JOURNAL_FILE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    if bytes.len() as u64 == MAX_JOURNAL_FILE_BYTES && file.read(&mut [0]).map_err(read_error)? != 0
    {
        check_journal_length(MAX_JOURNAL_FILE_BYTES + 1)?;
    }
    Ok(bytes)
}

/// (CA-18) The streaming whole-file hash — the SAME byte digest and
/// length [`read_journal_bytes`] would return, computed through one
/// bounded buffer instead of one file-sized `Vec`. The manifest's
/// journal binding needs every byte READ (the SHA-256 is over the
/// complete file), never every byte HELD: this is the last
/// whole-file consumer (P3-L5 left the backup's hash sites as the
/// documented legitimate whole-file reads; this retires the
/// materialization while keeping the read).
///
/// **Semantics identical to the whole-file shape, by construction:**
/// the metadata-first ceiling check at the same position
/// (`check_journal_length` on `metadata().len()`), the read budgeted
/// against the cap with the same fail-closed growth refusal (a file
/// that exceeds [`MAX_JOURNAL_FILE_BYTES`] during the read refuses
/// with the same typed `Limit` error the whole-file reader's
/// tail-probe produced — both refuse, neither truncates), and the
/// digest over exactly the bytes `read_journal_bytes` would have
/// returned. The truncation behavior is therefore also identical: a
/// truncated file hashes to its truncated bytes (the MANIFEST
/// binding catches the mismatch downstream — the coherence check,
/// unchanged). Working set: one `HASH_STREAM_CHUNK_BYTES` buffer
/// regardless of file length, against the whole-file reader's
/// exact-reserved O(file) allocation.
pub fn hash_journal_file(path: &Path) -> Result<(Hash, u64), JournalError> {
    let read_error = |e| io_err("hash journal", path, e);
    let file = File::open(path).map_err(read_error)?;
    check_journal_length(file.metadata().map_err(read_error)?.len())?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; HASH_STREAM_CHUNK_BYTES];
    // The budget mirrors the whole-file reader's take-cap, plus one
    // byte so an over-cap growth surfaces as the typed refusal rather
    // than a silent truncation of the hashed prefix.
    let mut reader = file.take(MAX_JOURNAL_FILE_BYTES + 1);
    let mut hashed: u64 = 0;
    loop {
        let read = reader.read(&mut buffer).map_err(read_error)?;
        if read == 0 {
            break;
        }
        hashed += read as u64;
        if hashed > MAX_JOURNAL_FILE_BYTES {
            // The same refusal the whole-file reader's tail probe
            // produced (identical error bytes: the cap + 1 value).
            check_journal_length(MAX_JOURNAL_FILE_BYTES + 1)?;
        }
        digest.update(&buffer[..read]);
    }
    let hash = Hash::from_bytes(digest.finish().as_slice())
        .expect("the sha-256 digest is exactly the hash width");
    Ok((hash, hashed))
}

/// (CA-18) The streaming hash's buffer — one bounded working set for
/// any journal length (the FrameReader discipline applied to the raw
/// byte digest; the value is a standard chunk, not a format rule).
const HASH_STREAM_CHUNK_BYTES: usize = 64 * 1024;

/// The stable transaction identity — the SHA-256 over the stable
/// identity material (consequential identities, classification,
/// plan). A retry re-derives the same id; a genuinely new operation
/// receives a fresh one; no issued durable identity is ever reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TransactionId(pub Hash);

/// One monotonic identity-frontier entry: the advanced episode for a
/// region, journaled with the commit that advanced it (the frontier
/// advances only when a transaction commits durably — §5.5.1 case 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FrontierEntry {
    pub region: u32,
    pub episode: u64,
}

/// The explicit, reason-coded cancellation cause (validated before
/// suppression; a higher journal sequence alone never supersedes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancellationReason {
    /// The application's explicit policy decision.
    ApplicationPolicy,
    /// A causally valid later transition covers the target (the B4
    /// RegionDirector path; carried here as the reason code).
    CausalSupersession,
    /// A governed resolution after divergence evidence.
    GovernedResolution,
}

/// Which phase of the commit boundary an ambiguous failure occurred
/// in (the receipt never returned; the on-disk state is unknown
/// pending reconciliation — never guessed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitStage {
    Write,
    Sync,
}

/// One transaction submitted to the journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionInput {
    /// The complete consequential-state envelopes (the capture
    /// records — one per envelope, in order).
    pub envelopes: Vec<ConsequenceEnvelope>,
    /// The transaction-level source-position binding.
    pub position: SourcePosition,
    /// The transaction-level durability classification (the
    /// envelopes' per-span classes refine it — the transaction lane
    /// composes with mixed spans).
    pub classification: DurabilityClass,
    /// Causal dependencies on prior transactions (normalized to
    /// ascending canonical order, unique).
    pub dependencies: Vec<TransactionId>,
    /// The monotonic identity-frontier entries this commit carries
    /// (strictly ascending by region, unique).
    pub frontier: Vec<FrontierEntry>,
    /// Complete plan data for the future prepared-transition
    /// integration (B4 owns the schema; carried transparently,
    /// covered by the transaction identity).
    pub plan: Vec<u8>,
}

impl TransactionInput {
    /// The stable transaction identity — SHA-256 over the stable
    /// identity material (sorted unique consequential identities +
    /// classification + plan), excluding everything a retry
    /// legitimately re-derives (position, tick, spans, deltas,
    /// dependencies). Duplicate identities within one transaction
    /// are a conflicting reuse and fail closed.
    pub fn transaction_id(&self) -> Result<TransactionId, SaveError> {
        let ids = sorted_unique_identities(&self.envelopes)?;
        Ok(derive_transaction_id(&ids, self.classification, &self.plan))
    }
}

/// The receipt returned only after the transaction's durability
/// completed (requirement C: never before the fsync).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalReceipt {
    pub id: TransactionId,
    pub sequence: u64,
    pub record_count: u64,
    pub digest: Hash,
    pub classification: DurabilityClass,
}

/// One committed, verified transaction — actionable unless canceled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedTransaction {
    pub id: TransactionId,
    pub sequence: u64,
    pub record_count: u64,
    pub digest: Hash,
    /// The complete envelopes, in journal order.
    pub envelopes: Vec<ConsequenceEnvelope>,
    pub position: SourcePosition,
    pub classification: DurabilityClass,
    pub dependencies: Vec<TransactionId>,
    pub frontier: Vec<FrontierEntry>,
    pub plan: Vec<u8>,
}

impl CommittedTransaction {
    /// The receipt form (the same fields the appending caller
    /// observed — reconstruction never fabricates an acknowledgment).
    pub fn receipt(&self) -> JournalReceipt {
        JournalReceipt {
            id: self.id,
            sequence: self.sequence,
            record_count: self.record_count,
            digest: self.digest,
            classification: self.classification,
        }
    }
}

/// One durable, validated cancellation record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCancellation {
    pub sequence: u64,
    pub target: TransactionId,
    pub reason: CancellationReason,
    pub detail: Vec<u8>,
}

/// The four durability states — the review's binding distinction.
/// [`TransactionDurability::ConfirmedT3`] is established only by the
/// pipeline from verified canonical-chain inclusion; the journal
/// itself never returns it (a journal-only view can never confirm
/// T3), and the single type keeps the states non-interchangeable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionDurability {
    /// Frames exist on disk and parse (an aborted attempt's capture
    /// records — inert, never replayed).
    Readable,
    /// The complete transaction with its trailing commit record,
    /// count, sequence, and digest verified — actionable unless
    /// canceled.
    Committed,
    /// The synchronization completed and **this session's caller**
    /// received the receipt. Session-scoped, never persisted; a
    /// reloaded journal reports at most `Committed`.
    AcknowledgedT1,
    /// Confirmed through the verified canonical revision chain under
    /// the applicable storage-provider contract (pipeline-owned).
    ConfirmedT3,
}

/// The outcome of reconciling an ambiguous append (§5.5.2 case 9 —
/// reread and verify, never guess).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteReconciliation {
    /// The transaction's commit frame is present and fully valid —
    /// the intent is durable and actionable. This is **not** a
    /// fabricated acknowledgment: the receipt is reconstructed from
    /// the verified frame, and the acknowledgment bit stays unset.
    Committed { receipt: JournalReceipt },
    /// No valid commit frame exists for the attempted identity —
    /// nothing actionable was written; an idempotent retry is safe
    /// (the inert tail, if any, is resolved first).
    NotCommitted,
    /// A transaction with this identity IS committed — but with a
    /// DIFFERENT consequential payload. The identity-level
    /// `TransactionId` matched because identity is content-blind by
    /// design; the committed effects differ from the attempt, so
    /// this is never the attempted committed transaction and never a
    /// matching receipt. Fail closed — never retry as though it were
    /// the same attempt.
    ConflictingPayload { id: TransactionId },
}

/// What the trailing inert region beyond the last valid record is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TailKind {
    /// The file ends inside a frame's length prefix or record bytes
    /// (the classical torn write), or a committed transaction's
    /// record was truncated away.
    TornFrame,
    /// Capture frames parse but no commit record follows —
    /// incomplete preparation, inert by construction.
    MissingCommit,
    /// A complete frame region that does not decode, or a
    /// zero-filled region (the documented filesystem artifact).
    Undecodable,
    /// Record-chain damage in the trailing (post-last-commit)
    /// region — inert because no later valid commit anchors it.
    ChainDamage,
    /// The header itself is a torn creation prefix (re-initialized
    /// by open-for-write; nothing could ever have been journaled).
    TornCreation,
}

/// The journal's trailing state beyond the last valid record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TailState {
    Clean,
    /// The inert region (never actionable, never acknowledged):
    /// reported for diagnostics, truncated by the next
    /// open-for-write, never replayed. Committed history is never
    /// touched.
    Inert {
        byte_len: u64,
        kind: TailKind,
    },
}

/// A complete read-only classification of a journal file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalScan {
    /// The committed transactions, in journal-sequence order.
    pub committed: Vec<CommittedTransaction>,
    /// The validated cancellation records, in sequence order.
    pub cancellations: Vec<RecordedCancellation>,
    /// The trailing state observed by the scan.
    pub tail: TailState,
}

// (PERSIST-03 instrumentation) The journal bytes consumed by
// whole-file classifications on THIS THREAD — every streaming walk (the opens,
// the ambiguous-write rereads, `T1Journal::scan_file`) and the
// test-gated whole-file reference adds the bytes it actually
// walked. This is the capture-path measurement surface: a snapshot
// capture that reparses the journal adds the file's bytes here,
// while a capture served from the live journal's retained frontier
// adds nothing. Thread-local BY DESIGN: every classification runs on
// its calling thread (the capture path, the scans, and each test own
// their thread), so a measurement window around one caller's
// captures reads exactly that caller's journal work — never a
// concurrently running test's. A running total for diagnostics —
// never an input to any decision, never a behavioral surface.
thread_local! {
    static CLASSIFIED_BYTES_TOTAL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// (PERSIST-03 instrumentation) This thread's current
/// [`CLASSIFIED_BYTES_TOTAL`] reading.
#[doc(hidden)]
pub fn classified_bytes_total() -> u64 {
    CLASSIFIED_BYTES_TOTAL.with(|total| total.get())
}

// (PERSIST-03 instrumentation) Adds `bytes` to this thread's
// classification total (the walk cores' single accounting point).
#[doc(hidden)]
fn classified_bytes_add(bytes: u64) {
    CLASSIFIED_BYTES_TOTAL.with(|total| total.set(total.get().saturating_add(bytes)));
}

/// (PERSIST-03) One immutable append-order node of a journal
/// generation's committed-identity segment: every committed
/// transaction — including one later durably canceled; membership is
/// the committed set, never the actionable subset, exactly the
/// [`JournalScan::committed`] treatment the pre-PERSIST-03 capture
/// scanned — extends the chain by exactly one node, and no node is
/// ever mutated or removed, so a retained handle's named prefix is
/// stable for the handle's whole life across later commits, refresh
/// rebuilds, and the journal instance's own drop. The per-node
/// allocation (the `Arc` header plus the identity and the
/// predecessor link — see [`FRONTIER_NODE_BYTES`]) is the
/// generation's ONE shared copy of the identity history; the
/// pre-PERSIST-03 shape copied the full set into every capture and
/// every completion record (the audit's n(n+1)/2 retained payload).
struct FrontierNode {
    id: TransactionId,
    prev: Option<Arc<FrontierNode>>,
}

/// (PERSIST-03, the CA-17 formula discipline) The estimated per-node
/// allocation behind one [`Arc<FrontierNode>`]: the two reference
/// counts plus the node's own identity-and-link bytes. An ESTIMATE —
/// the allocator's exact overhead is its own business — structurally
/// testable through [`JournalFrontier::segment_retained_bytes`].
const FRONTIER_NODE_BYTES: u64 =
    (2 * std::mem::size_of::<u64>() + std::mem::size_of::<FrontierNode>()) as u64;

/// (PERSIST-03) The immutable journal-generation witness: a shared
/// append-only committed-identity segment (the `FrontierNode`
/// chain) plus the prefix length a capture names, carrying the
/// generation's identity — the journal path (a rotation creates a
/// new generation file and a new segment; a recovered or reopened
/// campaign builds its own chain over the same generation's
/// records). Cloning a handle is O(1): the segment is shared behind
/// `Arc`s and never copied, and a handle names a PREFIX of the
/// append order (the committed count at capture), so later commits
/// never change what an earlier handle materializes.
///
/// **The generation-lifetime agreement with the rotation authority
/// (PERSIST-01's landed semantics):** a retired generation's FILE
/// lifetime stays solely the rotation/reclamation protocol's — these
/// handles are decoded in-memory evidence that never open, lock, or
/// retain the file, so a retained frontier survives the generation's
/// reclamation exactly as long as its last handle does, and never
/// blocks a deletion. The AUTHORITY to PUBLISH a fresh frontier
/// belongs to the authenticated live journal only (the crossing's
/// validation boundary refuses a `Lost` or `DurabilityUnresolved`
/// journal — PERSIST-01's rebind suspension); the handles themselves
/// are passive evidence.
#[derive(Clone)]
pub struct JournalFrontier {
    head: Option<Arc<FrontierNode>>,
    count: u64,
    generation: Arc<PathBuf>,
}

impl fmt::Debug for JournalFrontier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JournalFrontier")
            .field("count", &self.count)
            .field("generation", &self.generation.display().to_string())
            .field("newest", &self.head.as_ref().map(|node| node.id))
            .finish()
    }
}

impl JournalFrontier {
    /// The number of committed identities this handle's prefix names.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Whether the named prefix is empty.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The generation identity the segment belongs to (the journal
    /// path — the same file the witness was published from).
    pub fn journal_path(&self) -> &Path {
        &self.generation
    }

    /// Whether `id` is within this handle's named prefix (a walk of
    /// at most `count` nodes; no allocation).
    pub fn contains(&self, id: TransactionId) -> bool {
        let mut node = self.head.as_deref();
        while let Some(current) = node {
            if current.id == id {
                return true;
            }
            node = current.prev.as_deref();
        }
        false
    }

    /// The full-history membership view — the committed-transaction
    /// identity set, exactly the set the pre-PERSIST-03 capture
    /// scanned and retained (identity, never ordering). Materialized
    /// on demand from the shared segment: O(count) time and
    /// allocation, O(1) retained. Callers that only need membership
    /// against a known id use [`Self::contains`].
    pub fn to_set(&self) -> BTreeSet<TransactionId> {
        let mut ids = BTreeSet::new();
        let mut node = self.head.as_deref();
        while let Some(current) = node {
            ids.insert(current.id);
            node = current.prev.as_deref();
        }
        ids
    }

    /// The named prefix's identities in journal append order (the
    /// walk is newest-first; the reversal is the materialization
    /// cost). The ordering is diagnostic — membership semantics are
    /// identity-based.
    pub fn append_order_ids(&self) -> Vec<TransactionId> {
        let mut ids = Vec::with_capacity(self.count as usize);
        let mut node = self.head.as_deref();
        while let Some(current) = node {
            ids.push(current.id);
            node = current.prev.as_deref();
        }
        ids.reverse();
        ids
    }

    /// (PERSIST-03 measurement surface) Whether two handles name the
    /// same physical head node — i.e. they were captured at the same
    /// committed count of the same chain (an later capture of the
    /// same generation has a DIFFERENT head: its prefix includes the
    /// newer commits, while the two chains still SHARE every older
    /// node through the `prev` links — physical sharing that
    /// [`Self::retained_bytes_of`] dedups by node, never by head).
    pub fn shares_segment(&self, other: &Self) -> bool {
        match (&self.head, &other.head) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// (PERSIST-03 measurement surface, the CA-17 formula discipline)
    /// The estimated retained bytes of a SET of handles — the honest
    /// union: one handle's worth of retained fields per record, each
    /// DISTINCT segment node counted exactly once no matter how many
    /// handles' prefixes include it (handles captured at different
    /// times share every node older than the later capture), and one
    /// generation path witness per distinct journal path. Linear in
    /// records plus the union's node count — never the per-record
    /// full-chain sum the head-equality heuristic would overcount.
    pub fn retained_bytes_of(handles: &[&JournalFrontier]) -> u64 {
        // The retained handle itself: the clone-stable witness fields
        // plus the amortized Arc header share.
        const HANDLE_BYTES: u64 =
            std::mem::size_of::<JournalFrontier>() as u64 + 2 * std::mem::size_of::<u64>() as u64;
        // The shared generation path witness (the PathBuf and its Arc
        // header), counted once per distinct journal path.
        const GENERATION_BYTES: u64 = 64;
        let mut nodes: BTreeSet<usize> = BTreeSet::new();
        let mut generations: BTreeSet<&Path> = BTreeSet::new();
        for handle in handles {
            let mut node = handle.head.as_ref();
            while let Some(current) = node {
                nodes.insert(Arc::as_ptr(current) as *const () as usize);
                node = current.prev.as_ref();
            }
            generations.insert(handle.generation.as_path());
        }
        HANDLE_BYTES * handles.len() as u64
            + FRONTIER_NODE_BYTES * nodes.len() as u64
            + GENERATION_BYTES * generations.len() as u64
    }
}

/// Typed journal failures. `AmbiguousCommit` and
/// `AbortedBeforeCommit` carry the attempted identity semantics;
/// `CorruptCommitted` is fail-closed with the evidence preserved.
#[derive(Debug)]
pub enum JournalError {
    /// The journal sidecar or creation gate remained unavailable.
    Busy { path: PathBuf },
    Io {
        op: &'static str,
        path: String,
        source: io::Error,
    },
    /// The header exists but is neither a valid header nor a torn
    /// creation prefix — fail closed.
    CorruptHeader { detail: String },
    /// Post-write corruption of committed history — the file is
    /// never truncated, skipped, or repaired; the rule names what
    /// failed and `at` is the byte offset of the evidence.
    CorruptCommitted { at: u64, rule: &'static str },
    /// A codec or input validation failure (typed, pre-write when
    /// raised by an append).
    Format(SaveError),
    /// A capture-phase I/O failure: no commit record was attempted,
    /// so the transaction is definitively not committed. The inert
    /// tail is resolved by the next open-for-write; retry-safe.
    AbortedBeforeCommit { source: io::Error },
    /// A commit-phase write or sync failure: the frame's presence
    /// and durability are unknown. Reconcile via
    /// [`T1Journal::reconcile_write`] — never a guessed outcome, and
    /// never a fabricated acknowledgment.
    AmbiguousCommit {
        id: TransactionId,
        stage: CommitStage,
        source: io::Error,
    },
    /// The cancellation target is not a committed transaction.
    UnknownTarget { id: TransactionId },
    /// The cancellation target is already canceled.
    AlreadyCanceled { id: TransactionId },
    /// A transaction with this identity is already committed with a
    /// DIFFERENT consequential payload — the identity-level
    /// `TransactionId` matched (identity is content-blind by design;
    /// retry-stable identities must not conflate with effect
    /// equivalence), but the committed effects differ from the
    /// attempt. Never mistaken for an idempotent duplicate: fail
    /// closed.
    ConflictingPayload { id: TransactionId },
}

const CREATION_GATE_DUAL_OP: &str = "open journal lock and release creation gate";

/// Preserve the actual primary error for standard Error::source traversal.
/// A WouldBlock kind alone cannot distinguish Busy from an ordinary I/O error.
#[derive(Debug)]
struct CreationGateDualError {
    primary: JournalError,
    cleanup: JournalError,
}

impl fmt::Display for CreationGateDualError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}; creation-gate cleanup also failed: {}",
            self.primary, self.cleanup
        )
    }
}

impl std::error::Error for CreationGateDualError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.primary)
    }
}

impl fmt::Display for JournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JournalError::Busy { path } => {
                write!(f, "journal is already in use: {}", path.display())
            }
            JournalError::Io { op, path, source } => {
                write!(f, "journal I/O failure during {op} at {path}: {source}")
            }
            JournalError::CorruptHeader { detail } => {
                write!(f, "the journal header is corrupt: {detail}")
            }
            JournalError::CorruptCommitted { at, rule } => write!(
                f,
                "committed journal history is corrupt at byte {at} ({rule}) — \
                 fail closed, evidence preserved"
            ),
            JournalError::Format(error) => write!(f, "journal format failure: {error}"),
            JournalError::AbortedBeforeCommit { source } => write!(
                f,
                "journal capture write aborted before the commit record \
                 (not committed; retry-safe): {source}"
            ),
            JournalError::AmbiguousCommit { id, stage, source } => write!(
                f,
                "ambiguous journal commit for {id:?} at the {stage:?} stage — \
                 reconcile by rereading, never guess: {source}"
            ),
            JournalError::UnknownTarget { id } => {
                write!(f, "cancellation target {id:?} is not committed")
            }
            JournalError::AlreadyCanceled { id } => {
                write!(f, "cancellation target {id:?} is already canceled")
            }
            JournalError::ConflictingPayload { id } => write!(
                f,
                "transaction {id:?} is already committed with a different \
                 consequential payload — identity equality is never effect \
                 equivalence; fail closed"
            ),
        }
    }
}

impl std::error::Error for JournalError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            JournalError::Io { source, .. }
            | JournalError::AbortedBeforeCommit { source, .. }
            | JournalError::AmbiguousCommit { source, .. } => Some(source),
            JournalError::Format(error) => Some(error),
            _ => None,
        }
    }
}

/// The journal's own crash-window fault seam (mirrors the B2 medium
/// seam; a journal constructed without a
/// [`JournalFaultControl`] never consults it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum JournalFaultPoint {
    /// Before the first capture frame is written (pre-window — a
    /// clean, retryable failure; nothing written).
    BeforeCaptures,
    /// After the first capture frame (mid-transaction).
    MidCaptureWrite,
    /// All capture frames written, before the commit record
    /// (the incomplete-preparation window).
    CapturesWritten,
    /// The commit frame fully written, before the synchronization —
    /// the strongest ambiguity: the frame may be present and valid.
    CommitWritten,
    /// After the synchronization succeeded, before the receipt
    /// returns — durable but unacknowledged; a crash here is
    /// recovered as committed with **no** fabricated acknowledgment.
    AfterSync,
}

impl JournalFaultPoint {
    /// The stable name used by the process-test harness environment.
    pub fn name(&self) -> &'static str {
        match self {
            JournalFaultPoint::BeforeCaptures => "before-captures",
            JournalFaultPoint::MidCaptureWrite => "mid-capture-write",
            JournalFaultPoint::CapturesWritten => "captures-written",
            JournalFaultPoint::CommitWritten => "commit-written",
            JournalFaultPoint::AfterSync => "after-sync",
        }
    }

    /// Parses the harness name form.
    pub fn from_name(name: &str) -> Option<Self> {
        const POINTS: &[JournalFaultPoint] = &[
            JournalFaultPoint::BeforeCaptures,
            JournalFaultPoint::MidCaptureWrite,
            JournalFaultPoint::CapturesWritten,
            JournalFaultPoint::CommitWritten,
            JournalFaultPoint::AfterSync,
        ];
        POINTS.iter().copied().find(|point| point.name() == name)
    }
}

/// An armed map of journal point → action (test infrastructure).
#[derive(Debug, Clone, Default)]
pub struct JournalFaultControl {
    armed: BTreeMap<JournalFaultPoint, FaultAction>,
}

impl JournalFaultControl {
    pub fn new() -> Self {
        Self::default()
    }

    /// Arms a point (builder form).
    pub fn arm(mut self, point: JournalFaultPoint, action: FaultAction) -> Self {
        self.armed.insert(point, action);
        self
    }

    /// Fires the armed action for `point`, if any: `Abort` terminates
    /// the process at the boundary; `InjectError` surfaces as the
    /// mapped failure for the phase.
    fn check(&self, point: JournalFaultPoint) -> Result<(), io::Error> {
        match self.armed.get(&point) {
            None => Ok(()),
            Some(FaultAction::Abort) => std::process::abort(),
            Some(FaultAction::InjectError) => Err(io::Error::other("fault-injected")),
        }
    }
}

/// (nov29audit PERSIST-07 witness) TEST-ONLY: the per-path
/// durability-barrier census — every successful `sync_all` a
/// journal instance issues, keyed by the journal's own path (a
/// fresh nanos-unique rotation generation starts at an implicitly
/// zero entry; the path key isolates concurrently running tests in
/// the shared test process). This bridges the observability gap the
/// rotation's internal successor journal creates: its per-instance
/// [`T1Journal::sync_count`] dies with the instance, while the
/// rotation's cost contract (one pre-flip barrier per re-anchor
/// batch, not one per retained record) is a property of the FILE's
/// barrier history. The counter lives and dies with the test build
/// — production builds carry nothing. (A `Vec` of pairs, not a
/// map: `Vec::new` is a const initializer; the census is
/// test-build-only and small.)
#[cfg(test)]
pub(crate) static SYNC_CENSUS: std::sync::Mutex<Vec<(PathBuf, u64)>> =
    std::sync::Mutex::new(Vec::new());

// (nov29audit PERSIST-10, test-build-only) The capture path's
// envelope-batch deep-clone census: one increment at EACH site the
// staged batch is deep-copied — the pipeline's staged clone that
// builds the append input (`STAGED_BATCH_CLONES`) and the journal's
// committed-state clone that retains the envelopes after the append
// (`COMMITTED_BATCH_CLONES`). Counted per capture (a batch clone,
// whatever the envelope count; the deep cost is one clone times the
// batch's envelopes — sub-spans and dependencies included). The
// audit's fixed path (the append takes `&mut` and DRAINS the batch
// into the committed state; the capture moves `mem::take`) carries
// ZERO at both sites — the pinned invariant the pipeline witness
// asserts. Thread-attributed (the na11 census precedent): each
// test's thread counts only its own captures, never a parallel
// test's.
#[cfg(test)]
thread_local! {
    pub(crate) static STAGED_BATCH_CLONES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
    pub(crate) static COMMITTED_BATCH_CLONES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
}

// ------------------------------------------------------------ wire forms

fn durability_discriminant(class: DurabilityClass) -> u8 {
    match class {
        DurabilityClass::DurableEligible => 0,
        DurabilityClass::EncounterProvisional => 1,
    }
}

fn read_durability(dec: &mut Decoder<'_>) -> Result<DurabilityClass, SaveError> {
    match dec.read_u8()? {
        0 => Ok(DurabilityClass::DurableEligible),
        1 => Ok(DurabilityClass::EncounterProvisional),
        discriminant => Err(SaveError::Enum {
            section: "journal",
            discriminant: u64::from(discriminant),
        }),
    }
}

fn cancellation_discriminant(reason: CancellationReason) -> u8 {
    match reason {
        CancellationReason::ApplicationPolicy => 0,
        CancellationReason::CausalSupersession => 1,
        CancellationReason::GovernedResolution => 2,
    }
}

fn read_cancellation_reason(dec: &mut Decoder<'_>) -> Result<CancellationReason, SaveError> {
    match dec.read_u8()? {
        0 => Ok(CancellationReason::ApplicationPolicy),
        1 => Ok(CancellationReason::CausalSupersession),
        2 => Ok(CancellationReason::GovernedResolution),
        discriminant => Err(SaveError::Enum {
            section: "journal",
            discriminant: u64::from(discriminant),
        }),
    }
}

fn write_position(enc: &mut Encoder, position: &SourcePosition) {
    match position.head {
        Some(head) => {
            enc.write_u8(1);
            enc.write_bytes(head.as_bytes());
        }
        None => enc.write_u8(0),
    }
    enc.write_u64(position.tick);
}

fn read_position(dec: &mut Decoder<'_>) -> Result<SourcePosition, SaveError> {
    let head = match dec.read_u8()? {
        0 => None,
        1 => {
            let bytes = dec.read_bytes(Hash::WIDTH, "journal")?;
            Some(Hash::from_bytes(bytes).ok_or(SaveError::Integrity("journal/hash-width"))?)
        }
        discriminant => {
            return Err(SaveError::Enum {
                section: "journal",
                discriminant: u64::from(discriminant),
            });
        }
    };
    let tick = dec.read_u64()?;
    Ok(SourcePosition { head, tick })
}

fn write_identities(enc: &mut Encoder, ids: &[ConsequenceId]) {
    enc.write_count(ids.len());
    for id in ids {
        enc.write_u32(id.region);
        enc.write_u64(id.episode);
        enc.write_u32(id.npc);
    }
}

/// Strictly ascending, unique identity list (16 bytes per entry).
fn read_identities(
    dec: &mut Decoder<'_>,
    max: u64,
    kind: &'static str,
) -> Result<Vec<ConsequenceId>, SaveError> {
    const SECTION: &str = "journal";
    let count = dec.read_count(max, SECTION, kind)?;
    let remaining = dec.remaining() as u64;
    if count > remaining / 16 {
        return Err(SaveError::Limit {
            section: SECTION,
            kind,
            value: count,
            max: remaining / 16,
        });
    }
    let mut ids: Vec<ConsequenceId> = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let id = ConsequenceId {
            region: dec.read_u32()?,
            episode: dec.read_u64()?,
            npc: dec.read_u32()?,
        };
        if let Some(prior) = ids.last()
            && id <= *prior
        {
            return Err(SaveError::Order { section: SECTION });
        }
        ids.push(id);
    }
    Ok(ids)
}

fn write_transaction_ids(enc: &mut Encoder, ids: &[TransactionId]) {
    enc.write_count(ids.len());
    for id in ids {
        enc.write_bytes(id.0.as_bytes());
    }
}

/// Strictly ascending, unique transaction-id list (40 bytes per
/// entry: length prefix + hash).
fn read_transaction_ids(dec: &mut Decoder<'_>) -> Result<Vec<TransactionId>, SaveError> {
    const SECTION: &str = "journal";
    let count = dec.read_count(MAX_JOURNAL_DEPENDENCIES, SECTION, "dependency-count")?;
    let remaining = dec.remaining() as u64;
    if count > remaining / 40 {
        return Err(SaveError::Limit {
            section: SECTION,
            kind: "dependency-count",
            value: count,
            max: remaining / 40,
        });
    }
    let mut ids: Vec<TransactionId> = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let bytes = dec.read_bytes(Hash::WIDTH, SECTION)?;
        let hash = Hash::from_bytes(bytes).ok_or(SaveError::Integrity("journal/hash-width"))?;
        let id = TransactionId(hash);
        if let Some(prior) = ids.last()
            && id <= *prior
        {
            return Err(SaveError::Order { section: SECTION });
        }
        ids.push(id);
    }
    Ok(ids)
}

fn write_frontier(enc: &mut Encoder, frontier: &[FrontierEntry]) {
    enc.write_count(frontier.len());
    for entry in frontier {
        enc.write_u32(entry.region);
        enc.write_u64(entry.episode);
    }
}

/// Strictly ascending regions, unique (12 bytes per entry).
fn read_frontier(dec: &mut Decoder<'_>) -> Result<Vec<FrontierEntry>, SaveError> {
    const SECTION: &str = "journal";
    let count = dec.read_count(MAX_JOURNAL_FRONTIER, SECTION, "frontier-count")?;
    let remaining = dec.remaining() as u64;
    if count > remaining / 12 {
        return Err(SaveError::Limit {
            section: SECTION,
            kind: "frontier-count",
            value: count,
            max: remaining / 12,
        });
    }
    let mut entries: Vec<FrontierEntry> = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let entry = FrontierEntry {
            region: dec.read_u32()?,
            episode: dec.read_u64()?,
        };
        if let Some(prior) = entries.last()
            && entry.region <= prior.region
        {
            return Err(SaveError::Integrity("journal/frontier-region-order"));
        }
        entries.push(entry);
    }
    Ok(entries)
}

/// The canonical empty-header bytes (the header is one write + one
/// fsync at creation — a crash can only leave a prefix).
fn header_bytes() -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(JOURNAL_DOMAIN);
    enc.write_u8(JOURNAL_SCHEMA);
    enc.into_bytes()
}

fn read_hash_field(dec: &mut Decoder<'_>) -> Result<Hash, SaveError> {
    let bytes = dec.read_bytes(Hash::WIDTH, "journal")?;
    Hash::from_bytes(bytes).ok_or(SaveError::Integrity("journal/hash-width"))
}

/// One decoded framed record (strict; structural checks included).
enum JournalRecord {
    Capture {
        envelope_bytes: Vec<u8>,
    },
    Commit {
        id: TransactionId,
        sequence: u64,
        record_count: u64,
        digest: Hash,
        identities: Vec<ConsequenceId>,
        position: SourcePosition,
        classification: DurabilityClass,
        dependencies: Vec<TransactionId>,
        frontier: Vec<FrontierEntry>,
        plan: Vec<u8>,
    },
    Cancellation {
        target: TransactionId,
        sequence: u64,
        reason: CancellationReason,
        detail: Vec<u8>,
    },
}

/// Encodes a capture record (the chain field first, then the complete
/// envelope bytes).
fn encode_capture(prev: Hash, envelope_bytes: &[u8]) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(JOURNAL_RECORD_DOMAIN);
    enc.write_u8(JOURNAL_RECORD_SCHEMA);
    enc.write_u8(0);
    enc.write_bytes(prev.as_bytes());
    enc.write_bytes(envelope_bytes);
    enc.into_bytes()
}

/// The commit record's fields (bundled to keep the encoder's
/// signature small).
struct CommitFields<'a> {
    id: TransactionId,
    sequence: u64,
    record_count: u64,
    digest: Hash,
    identities: &'a [ConsequenceId],
    position: &'a SourcePosition,
    classification: DurabilityClass,
    dependencies: &'a [TransactionId],
    frontier: &'a [FrontierEntry],
    plan: &'a [u8],
}

fn encode_commit(prev: Hash, fields: &CommitFields<'_>) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(JOURNAL_RECORD_DOMAIN);
    enc.write_u8(JOURNAL_RECORD_SCHEMA);
    enc.write_u8(1);
    enc.write_bytes(prev.as_bytes());
    enc.write_bytes(fields.id.0.as_bytes());
    enc.write_u64(fields.sequence);
    enc.write_u64(fields.record_count);
    enc.write_bytes(fields.digest.as_bytes());
    write_identities(&mut enc, fields.identities);
    write_position(&mut enc, fields.position);
    enc.write_u8(durability_discriminant(fields.classification));
    write_transaction_ids(&mut enc, fields.dependencies);
    write_frontier(&mut enc, fields.frontier);
    enc.write_bytes(fields.plan);
    enc.into_bytes()
}

fn encode_cancellation(
    prev: Hash,
    target: TransactionId,
    sequence: u64,
    reason: CancellationReason,
    detail: &[u8],
) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(JOURNAL_RECORD_DOMAIN);
    enc.write_u8(JOURNAL_RECORD_SCHEMA);
    enc.write_u8(2);
    enc.write_bytes(prev.as_bytes());
    enc.write_bytes(target.0.as_bytes());
    enc.write_u64(sequence);
    enc.write_u8(cancellation_discriminant(reason));
    enc.write_bytes(detail);
    enc.into_bytes()
}

/// Strict decode of one framed record's bytes.
fn decode_record(bytes: &[u8]) -> Result<(Hash, JournalRecord), SaveError> {
    const SECTION: &str = "journal";
    let mut dec = Decoder::new(bytes);
    dec.read_domain(JOURNAL_RECORD_DOMAIN)?;
    let schema = dec.read_u8()?;
    if schema != JOURNAL_RECORD_SCHEMA {
        return Err(SaveError::Version {
            observed: u32::from(schema),
            supported: u32::from(JOURNAL_RECORD_SCHEMA),
        });
    }
    let kind = dec.read_u8()?;
    let prev = read_hash_field(&mut dec)?;
    let record = match kind {
        0 => JournalRecord::Capture {
            envelope_bytes: dec
                .read_bytes(MAX_JOURNAL_ENVELOPE_BYTES, SECTION)?
                .to_vec(),
        },
        1 => {
            let id = TransactionId(read_hash_field(&mut dec)?);
            let sequence = dec.read_u64()?;
            let record_count = dec.read_u64()?;
            let digest = read_hash_field(&mut dec)?;
            let identities = read_identities(&mut dec, MAX_JOURNAL_IDENTITIES, "identity-count")?;
            let position = read_position(&mut dec)?;
            let classification = read_durability(&mut dec)?;
            let dependencies = read_transaction_ids(&mut dec)?;
            let frontier = read_frontier(&mut dec)?;
            let plan = dec.read_bytes(MAX_JOURNAL_PLAN_BYTES, SECTION)?.to_vec();
            JournalRecord::Commit {
                id,
                sequence,
                record_count,
                digest,
                identities,
                position,
                classification,
                dependencies,
                frontier,
                plan,
            }
        }
        2 => {
            let target = TransactionId(read_hash_field(&mut dec)?);
            let sequence = dec.read_u64()?;
            let reason = read_cancellation_reason(&mut dec)?;
            let detail = dec.read_bytes(MAX_JOURNAL_DETAIL_BYTES, SECTION)?.to_vec();
            JournalRecord::Cancellation {
                target,
                sequence,
                reason,
                detail,
            }
        }
        discriminant => {
            return Err(SaveError::Enum {
                section: SECTION,
                discriminant: u64::from(discriminant),
            });
        }
    };
    dec.finish()?;
    Ok((prev, record))
}

/// Frames a record: `[u64 length][record bytes]`.
fn frame(record: &[u8]) -> Vec<u8> {
    let mut framed = Vec::with_capacity(8 + record.len());
    framed.extend_from_slice(&(record.len() as u64).to_le_bytes());
    framed.extend_from_slice(record);
    framed
}

fn sorted_unique_identities(
    envelopes: &[ConsequenceEnvelope],
) -> Result<Vec<ConsequenceId>, SaveError> {
    let mut ids: Vec<ConsequenceId> = envelopes.iter().map(|envelope| envelope.id).collect();
    ids.sort_unstable();
    let before = ids.len();
    ids.dedup();
    if ids.len() != before {
        return Err(SaveError::Integrity(
            "journal/duplicate-identity-in-transaction",
        ));
    }
    Ok(ids)
}

// ------------------------------------------------------ scan/classify

enum HeaderState {
    /// Zero bytes (never initialized, or created empty).
    Fresh,
    Valid {
        header_hash: Hash,
    },
    /// A prefix of the canonical header — a crashed creation; nothing
    /// could ever have been journaled.
    TornCreation {
        byte_len: u64,
    },
}

fn read_header(bytes: &[u8]) -> Result<HeaderState, JournalError> {
    let header = header_bytes();
    if bytes.is_empty() {
        return Ok(HeaderState::Fresh);
    }
    if bytes.len() < header.len() {
        if bytes == &header[..bytes.len()] {
            return Ok(HeaderState::TornCreation {
                byte_len: bytes.len() as u64,
            });
        }
        return Err(JournalError::CorruptHeader {
            detail: "not a header prefix".into(),
        });
    }
    let mut dec = Decoder::new(bytes);
    dec.read_domain(JOURNAL_DOMAIN)
        .map_err(|error| JournalError::CorruptHeader {
            detail: error.to_string(),
        })?;
    let schema = dec.read_u8().map_err(|error| JournalError::CorruptHeader {
        detail: error.to_string(),
    })?;
    if schema != JOURNAL_SCHEMA {
        return Err(JournalError::CorruptHeader {
            detail: format!("unsupported journal schema {schema}"),
        });
    }
    Ok(HeaderState::Valid {
        header_hash: hash_object(&header),
    })
}

// ------------------------- the V2-W F4 bound journal header
//
// The owner-ratified Option A contract's journal side: a NEW
// versioned header shape carrying the canonical founding hash and
// the stable journal-root ID, beside the unchanged legacy format.
// The framing chain anchors over the COMPLETE bound header (its
// hash is the first frame's expected prev); the strict decode gates
// the domain, the schema, the exact hash widths, and the
// nonzero-identity refusals; a torn bound-creation prefix is the
// same crashed-creation evidence as the legacy's (nothing could
// ever have been journaled). The legacy format, its readers, and
// its writers are UNTOUCHED — no migration, no reinterpretation.

/// The bound journal header's versioned domain.
pub const BOUND_JOURNAL_DOMAIN: &str = "sektor7/engine-persist/journal-bound/1";
pub const BOUND_JOURNAL_SCHEMA: u8 = 1;

/// The bound header's canonical bytes (deterministic in the founding
/// and root ID).
pub fn bound_header_bytes(founding: &crate::hash::Hash, root_id: &crate::hash::Hash) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(BOUND_JOURNAL_DOMAIN);
    enc.write_u8(BOUND_JOURNAL_SCHEMA);
    enc.write_bytes(founding.as_bytes());
    enc.write_bytes(root_id.as_bytes());
    enc.into_bytes()
}

/// The bound header's parsed state.
pub enum BoundHeaderState {
    Fresh,
    /// A prefix of the canonical bound header — a crashed creation;
    /// nothing could ever have been journaled.
    TornCreation {
        byte_len: u64,
    },
    /// The exact expected identities.
    Matching {
        header_hash: crate::hash::Hash,
    },
}

/// The strict bound-header read: the expected identities are
/// PARAMETERS (the caller verified them against the canonical
/// binding); a well-formed bound header with DIFFERENT identities,
/// a legacy header, a corrupt header, or an unknown version
/// refuses typed — never silently treated as the expected journal.
pub fn read_bound_header(
    bytes: &[u8],
    founding: &crate::hash::Hash,
    root_id: &crate::hash::Hash,
) -> Result<BoundHeaderState, JournalError> {
    let header = bound_header_bytes(founding, root_id);
    if bytes.is_empty() {
        return Ok(BoundHeaderState::Fresh);
    }
    if bytes.len() < header.len() {
        if bytes == &header[..bytes.len()] {
            return Ok(BoundHeaderState::TornCreation {
                byte_len: bytes.len() as u64,
            });
        }
        // Not a prefix of the expected bound header: a legacy or
        // foreign header at this path — refuse (the strict rule:
        // never reinterpret).
        return Err(JournalError::CorruptHeader {
            detail: "not the expected bound header".into(),
        });
    }
    if &bytes[..header.len()] != header.as_slice() {
        return Err(JournalError::CorruptHeader {
            detail: "bound header identity mismatch".into(),
        });
    }
    Ok(BoundHeaderState::Matching {
        header_hash: crate::hash::hash_object(&header),
    })
}

// ----------------- the streaming framed reader (B02, lane P3-L5)
//
// The frame format is streaming-shaped by construction: every frame
// is `[u64 little-endian length][record bytes]` — the length
// PREFIXES its record — and the record chain hashes run forward from
// the header's anchor, so one sequential pass with a per-frame
// buffer reproduces the whole-file walk's every decision. This
// block is the bounded-buffer replacement for the whole-file
// `read_journal_bytes` in every scan path; the whole-file walk it
// replaced survives below, test-gated, as the differential oracle.

/// The 8-byte frame length prefix's read outcome.
enum LengthPrefix {
    /// The scan ended cleanly: the file or the read budget is
    /// exactly exhausted (the whole-file loop's `offset ==
    /// bytes.len()`).
    End,
    /// A partial prefix — the classical torn tail (the whole-file
    /// walk's `remaining < 8` arm, take-cap truncation included).
    Torn,
    /// The complete prefix and the payload length it declares.
    Full(u64),
}

/// One frame's read outcome.
enum FrameOutcome {
    /// The complete frame; its record bytes are in the reused
    /// per-frame buffer.
    Buffered,
    /// The complete frame, consumed WITHOUT buffering: its declared
    /// size exceeds [`MAX_JOURNAL_RECORD_BYTES`], so no strict decode
    /// could ever accept it — the identical `Undecodable` walk-past
    /// the whole-file reader's failed decode produced, without the
    /// bytes ever landing in memory.
    Skipped,
    /// The declared payload exceeds the scan budget or the bytes the
    /// file actually holds — the whole-file `frame_end`'s `None`.
    Torn,
}

/// (B02, P3-L5) THE STREAMING FRAMED READER — the bounded-buffer
/// journal read. One open read handle (the single-writer lock lives
/// on the sidecar, so the data file's bytes are never range-locked
/// and every scan reads through its own handle); the walk cursor
/// counts consumed bytes, budgeted against the 4 GiB ceiling exactly
/// as the whole-file reader's `take` cap was; the end-of-walk length
/// observation is the whole-file reader's `bytes.len()` (with the
/// grew-past-the-ceiling probe). The working set is ONE frame's
/// bytes plus the I/O buffer — never the file.
///
/// **The equivalence contract (the differential oracle's
/// subject):** on identical bytes, every classification decision,
/// every `JournalState`/`JournalScan` field, and every
/// `JournalError` surface is byte-identical to the whole-file
/// reader's, pinned by the differential corpus. The one deliberate
/// divergence lives inside the untimestampable concurrent-growth
/// race PAST the ceiling: the whole-file reader probed before
/// classifying anything, the streaming reader classifies as it
/// reads, so a file that both exceeds the cap AND carries
/// committed-history damage can surface a different fail-closed
/// error depending on which reader ran — both refuse, neither
/// truncates, and no static fixture (the oracle's domain) can
/// distinguish them. A mid-read I/O failure likewise surfaces where
/// the walk meets it rather than before the first frame; on every
/// readable file the two are indistinguishable.
struct FrameReader {
    reader: BufReader<File>,
    path: PathBuf,
    /// The walk cursor — bytes consumed so far (the whole-file
    /// walk's `offset`). Never exceeds [`MAX_JOURNAL_FILE_BYTES`].
    consumed: u64,
    /// (test instrumentation) the largest frame this reader ever
    /// buffered — the working-set bound's observable (the
    /// differential corpus asserts it stays under
    /// [`MAX_JOURNAL_RECORD_BYTES`] even over giant-declared frames).
    #[cfg(test)]
    peak_frame_bytes: u64,
}

impl FrameReader {
    /// Opens the data file and enforces the file-length ceiling on
    /// the observed length, exactly where the whole-file read
    /// enforced it. The whole-file reader's exact-reserve step has
    /// no streaming counterpart (there is no file-sized allocation
    /// to reserve); its failure mapping is preserved per frame
    /// ([`Self::read_frame`]'s bounded reserve).
    fn open(path: &Path) -> Result<Self, JournalError> {
        let read_error = |e| io_err("read journal", path, e);
        let file = File::open(path).map_err(read_error)?;
        check_journal_length(file.metadata().map_err(read_error)?.len())?;
        Ok(FrameReader {
            reader: BufReader::new(file),
            path: path.to_path_buf(),
            consumed: 0,
            #[cfg(test)]
            peak_frame_bytes: 0,
        })
    }

    /// The whole-file reader's read-error surface (`read journal`
    /// at this path) — byte-identical, so the differential oracle's
    /// error comparisons see the same strings.
    fn read_error(&self, source: io::Error) -> JournalError {
        io_err("read journal", &self.path, source)
    }

    /// The walk cursor (bytes consumed so far).
    fn consumed(&self) -> u64 {
        self.consumed
    }

    /// Reads at most `len` bytes — the header probe: a file shorter
    /// than the probe yields its FULL content (the L1
    /// [`read_prefix`] contract — exactly the bytes the whole-file
    /// reader would have handed the header parser).
    fn read_probe(&mut self, len: usize) -> Result<Vec<u8>, JournalError> {
        let mut bytes = Vec::with_capacity(len);
        let mut chunk = [0u8; 8192];
        while bytes.len() < len {
            let want = (len - bytes.len()).min(chunk.len());
            let read = self
                .reader
                .read(&mut chunk[..want])
                .map_err(|e| self.read_error(e))?;
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
            self.consumed += read as u64;
        }
        Ok(bytes)
    }

    /// Repositions the walk cursor: the legacy header probe may
    /// over-read the fixed header (the probe is sized for error
    /// identity, not for the header alone), so the walk rewinds to
    /// the header's end before the first frame.
    fn seek_to(&mut self, offset: u64) -> Result<(), JournalError> {
        self.reader
            .seek(SeekFrom::Start(offset))
            .map_err(|e| self.read_error(e))?;
        self.consumed = offset;
        Ok(())
    }

    /// Reads the next frame's 8-byte length prefix (budgeted: a
    /// prefix the remaining scan budget cannot hold whole is the
    /// torn tail the whole-file `take` truncation produced).
    fn read_length_prefix(&mut self) -> Result<LengthPrefix, JournalError> {
        let mut prefix = [0u8; 8];
        let budget = MAX_JOURNAL_FILE_BYTES - self.consumed;
        let want = usize::try_from(budget.min(8)).expect("at most 8");
        let mut read = 0;
        while read < want {
            let n = self
                .reader
                .read(&mut prefix[read..want])
                .map_err(|e| self.read_error(e))?;
            if n == 0 {
                break;
            }
            read += n;
            self.consumed += n as u64;
        }
        if read == 0 {
            Ok(LengthPrefix::End)
        } else if read < 8 {
            Ok(LengthPrefix::Torn)
        } else {
            Ok(LengthPrefix::Full(u64::from_le_bytes(prefix)))
        }
    }

    /// Reads one frame's declared payload into the reused `buf` —
    /// or past it, unbuffered, when the declaration exceeds
    /// [`MAX_JOURNAL_RECORD_BYTES`] (no strict decode could accept
    /// such a frame; the classification is the whole-file reader's
    /// decode failure, and the bytes never land in memory).
    fn read_frame(
        &mut self,
        declared: u64,
        buf: &mut Vec<u8>,
    ) -> Result<FrameOutcome, JournalError> {
        let budget = MAX_JOURNAL_FILE_BYTES - self.consumed;
        if declared > budget {
            // The frame declares past the scan's ceiling — the torn
            // tail the whole-file `take` cap produced.
            return Ok(FrameOutcome::Torn);
        }
        if declared > MAX_JOURNAL_RECORD_BYTES {
            let mut remaining = declared;
            while remaining > 0 {
                let take = {
                    // The path-only error mapping keeps this borrow
                    // disjoint from the buffer's lifetime (fill_buf's
                    // slice borrows the reader through the arm).
                    let chunk = self
                        .reader
                        .fill_buf()
                        .map_err(|e| io_err("read journal", &self.path, e))?;
                    if chunk.is_empty() {
                        return Ok(FrameOutcome::Torn);
                    }
                    chunk
                        .len()
                        .min(usize::try_from(remaining).unwrap_or(usize::MAX))
                };
                self.reader.consume(take);
                self.consumed += take as u64;
                remaining -= take as u64;
            }
            return Ok(FrameOutcome::Skipped);
        }
        let len = usize::try_from(declared).expect("≤ MAX_JOURNAL_RECORD_BYTES");
        buf.clear();
        buf.try_reserve(len)
            .map_err(|_| self.read_error(io::Error::from(io::ErrorKind::OutOfMemory)))?;
        buf.resize(len, 0);
        let mut filled = 0;
        while filled < len {
            let n = self
                .reader
                .read(&mut buf[filled..])
                .map_err(|e| self.read_error(e))?;
            if n == 0 {
                return Ok(FrameOutcome::Torn);
            }
            filled += n;
            self.consumed += n as u64;
        }
        #[cfg(test)]
        self.record_peak(len as u64);
        Ok(FrameOutcome::Buffered)
    }

    #[cfg(test)]
    fn record_peak(&mut self, len: u64) {
        self.peak_frame_bytes = self.peak_frame_bytes.max(len);
    }

    /// The whole-file reader's `bytes.len()`: the file's actual
    /// length, observed once at the end of the walk. A length beyond
    /// the ceiling is the grew-past-the-cap probe — the whole-file
    /// reader's post-read check, the same fail-closed refusal.
    fn file_length(&mut self) -> Result<u64, JournalError> {
        let actual = self
            .reader
            .seek(SeekFrom::End(0))
            .map_err(|e| self.read_error(e))?;
        if actual > MAX_JOURNAL_FILE_BYTES {
            check_journal_length(MAX_JOURNAL_FILE_BYTES + 1)?;
        }
        Ok(actual.min(MAX_JOURNAL_FILE_BYTES))
    }
}

/// (V2-W F4) The bound-journal scan: the identity-verifying
/// read-only classification. An ABSENT file is a typed missing-
/// evidence refusal — never the empty-journal fallback (once the
/// canonical binding exists, a missing journal is missing
/// authoritative evidence). (F4-R9) A TORN bound header is DAMAGED
/// EVIDENCE, never an inert empty scan: after the binding is
/// installed the active journal must carry a COMPLETE matching
/// header — an empty file, a torn-creation prefix, or a corrupt
/// header refuses typed, and nothing downstream (the bootstrap
/// re-entry, the recovery, the plan publication's collection) may
/// repair or replace it with an empty valid journal. The torn-
/// creation resolution remains the exclusive province of the
/// PRE-BINDING creation path (`T1Journal::open_bound_creating`'s
/// initialization of a journal whose binding was never published).
/// (P3-L5) The scan STREAMS: the bound header probe (a bounded
/// prefix — the header parser is pure byte comparison, so the probe
/// is exactly the header's length), then the framed walk with a
/// per-frame buffer; the whole-file body this replaced is preserved
/// verbatim below as the differential oracle.
pub fn scan_bound_file(
    path: impl AsRef<Path>,
    founding: &crate::hash::Hash,
    root_id: &crate::hash::Hash,
) -> Result<JournalScan, JournalError> {
    let path = path.as_ref();
    let mut reader = FrameReader::open(path)?;
    let header = bound_header_bytes(founding, root_id);
    match read_bound_header(&reader.read_probe(header.len())?, founding, root_id)? {
        BoundHeaderState::Fresh => Err(JournalError::Io {
            op: "read bound journal",
            path: path.display().to_string(),
            source: io::Error::from(io::ErrorKind::NotFound),
        }),
        BoundHeaderState::TornCreation { byte_len } => Err(JournalError::CorruptHeader {
            detail: format!(
                "torn bound header — damaged evidence, never an inert scan \
                 (prefix of {byte_len} bytes)"
            ),
        }),
        BoundHeaderState::Matching { header_hash } => {
            let state = classify_streaming(
                JournalState::empty_bound(header_hash, header.len() as u64),
                &mut reader,
                header_hash,
            )?;
            Ok(JournalScan {
                committed: state.committed,
                cancellations: state.cancellations,
                tail: state.observed_tail,
            })
        }
    }
}

/// (P3-L5) THE DIFFERENTIAL ORACLE'S WHOLE-FILE REFERENCE — the
/// exact pre-streaming `scan_bound_file` body (the whole-file read,
/// the whole-file `classify_bound`), compile-time isolated to tests.
/// The differential corpus (`journal_streaming_differential`)
/// asserts this function's output byte-identical to the production
/// streaming path's on identical fixtures — states and error
/// surfaces. Retained for exactly as long as the oracle is; never a
/// production path.
#[cfg(test)]
fn scan_bound_file_whole_file(
    path: impl AsRef<Path>,
    founding: &crate::hash::Hash,
    root_id: &crate::hash::Hash,
) -> Result<JournalScan, JournalError> {
    let path = path.as_ref();
    let bytes = read_journal_bytes(path)?;
    match read_bound_header(&bytes, founding, root_id)? {
        BoundHeaderState::Fresh => Err(JournalError::Io {
            op: "read bound journal",
            path: path.display().to_string(),
            source: io::Error::from(io::ErrorKind::NotFound),
        }),
        BoundHeaderState::TornCreation { byte_len } => Err(JournalError::CorruptHeader {
            detail: format!(
                "torn bound header — damaged evidence, never an inert scan \
                 (prefix of {byte_len} bytes)"
            ),
        }),
        BoundHeaderState::Matching { header_hash } => {
            let state = classify_bound(
                &bytes,
                header_hash,
                bound_header_bytes(founding, root_id).len(),
            )?;
            Ok(JournalScan {
                committed: state.committed,
                cancellations: state.cancellations,
                tail: state.observed_tail,
            })
        }
    }
}

/// The classified in-memory state derived from one scan.
struct JournalState {
    committed: Vec<CommittedTransaction>,
    cancellations: Vec<RecordedCancellation>,
    committed_index: BTreeMap<TransactionId, usize>,
    canceled_ids: BTreeSet<TransactionId>,
    /// Identities visible in the inert tail's capture frames (the
    /// `Readable` state — data exists and parses; never actionable).
    inert_ids: BTreeSet<ConsequenceId>,
    /// The observed trailing state (diagnostic truth — retained even
    /// after the tail is resolved).
    observed_tail: TailState,
    /// The file offset where the next frame must be written (the end
    /// of the last valid commit or cancellation record).
    append_offset: u64,
    /// Whether every inert tail has been truncated away.
    tail_resolved: bool,
    next_sequence: u64,
    /// The hash of the last validly processed record (the chain
    /// anchor for the next append).
    chain_prev: Hash,
    /// (PERSIST-03) The append-order committed-identity segment —
    /// the shared immutable chain every `JournalFrontier` handle
    /// names a prefix of. Maintained beside `committed` at every
    /// site that admits one (the classification walks and
    /// `append_transaction`); a refresh rebuild replaces it wholesale
    /// (earlier handles keep the earlier chain alive through their
    /// `Arc`s — the old generation's decoded evidence).
    frontier_head: Option<Arc<FrontierNode>>,
    /// (PERSIST-03) The segment's length (the committed count).
    frontier_count: u64,
}

impl JournalState {
    fn empty(header_hash: Hash) -> Self {
        JournalState {
            committed: Vec::new(),
            cancellations: Vec::new(),
            committed_index: BTreeMap::new(),
            canceled_ids: BTreeSet::new(),
            inert_ids: BTreeSet::new(),
            observed_tail: TailState::Clean,
            append_offset: header_bytes().len() as u64,
            tail_resolved: true,
            next_sequence: 1,
            chain_prev: header_hash,
            frontier_head: None,
            frontier_count: 0,
        }
    }

    /// (V2-W F4) The bound-journal form: identical discipline, the
    /// bound header's own length as the frame offset base.
    fn empty_bound(header_hash: Hash, header_len: u64) -> Self {
        JournalState {
            committed: Vec::new(),
            cancellations: Vec::new(),
            committed_index: BTreeMap::new(),
            canceled_ids: BTreeSet::new(),
            inert_ids: BTreeSet::new(),
            observed_tail: TailState::Clean,
            append_offset: header_len,
            tail_resolved: true,
            next_sequence: 1,
            chain_prev: header_hash,
            frontier_head: None,
            frontier_count: 0,
        }
    }

    /// (PERSIST-03) Extends the append-order identity segment by one
    /// committed transaction — one immutable node linked in front of
    /// the current head. O(1); outstanding handles are untouched
    /// (they name earlier prefixes).
    fn frontier_push(&mut self, id: TransactionId) {
        self.frontier_head = Some(Arc::new(FrontierNode {
            id,
            prev: self.frontier_head.take(),
        }));
        self.frontier_count += 1;
    }
}

/// One damage site detected during the walk (the first one stands).
struct Damage {
    offset: u64,
    kind: TailKind,
}

/// (P3-L5) The whole-file classification walk — the differential
/// oracle's reference (compile-time isolated to tests; the
/// production walk is [`classify_streaming`]). The documented rules
/// of the module docs, applied in one sequential pass over the
/// whole file's bytes.
#[cfg(test)]
fn classify(bytes: &[u8], header_hash: Hash) -> Result<JournalState, JournalError> {
    let state = JournalState::empty(header_hash);
    classify_from(state, bytes, header_hash, header_bytes().len())
}

/// (P3-L5) The whole-file bound-journal classification walk — the
/// differential oracle's reference (test-gated; the production walk
/// is [`classify_streaming`]). The identical documented rules over
/// the bound header's anchor and length.
#[cfg(test)]
fn classify_bound(
    bytes: &[u8],
    header_hash: Hash,
    header_len: usize,
) -> Result<JournalState, JournalError> {
    let state = JournalState::empty_bound(header_hash, header_len as u64);
    classify_from(state, bytes, header_hash, header_len)
}

/// (P3-L5) The whole-file strict bound state — the differential
/// oracle's reference for the bound open and the ambiguous-write
/// reread (test-gated; the production path is
/// [`strict_bound_state_streaming`]).
#[cfg(test)]
fn strict_bound_state(
    bytes: &[u8],
    founding: &Hash,
    root_id: &Hash,
) -> Result<JournalState, JournalError> {
    match read_bound_header(bytes, founding, root_id)? {
        BoundHeaderState::Matching { header_hash } => classify_bound(
            bytes,
            header_hash,
            bound_header_bytes(founding, root_id).len(),
        ),
        BoundHeaderState::Fresh => Err(JournalError::CorruptHeader {
            detail: "the bound journal is empty — no complete header".into(),
        }),
        BoundHeaderState::TornCreation { byte_len } => Err(JournalError::CorruptHeader {
            detail: format!("torn bound header — damaged evidence (prefix of {byte_len} bytes)"),
        }),
    }
}

/// (P3-L5) The whole-file walk's frame-boundary arithmetic — the
/// oracle's companion (test-gated; the streaming reader expresses
/// the same boundary as "declared length vs. the bytes actually
/// available until EOF, budgeted by the ceiling").
#[cfg(test)]
fn frame_end(payload_start: usize, declared: u64, file_len: usize) -> Option<u64> {
    let end = (payload_start as u64).checked_add(declared)?;
    (end <= file_len as u64).then_some(end)
}

/// (P3-L5) The whole-file shared sequential walk — the differential
/// oracle's core (compile-time isolated to tests; the production
/// walk is [`classify_streaming`], decision for decision). The
/// state's append_offset carries the header length; the chain
/// anchors at the header's hash.
#[cfg(test)]
fn classify_from(
    mut state: JournalState,
    bytes: &[u8],
    header_hash: Hash,
    header_len: usize,
) -> Result<JournalState, JournalError> {
    let mut offset = header_len;
    let mut expected_prev = header_hash;
    let mut chain_ok = true;
    let mut damage: Option<Damage> = None;
    // The pending (uncommitted) capture group.
    let mut pending: Vec<ConsequenceEnvelope> = Vec::new();
    let mut pending_ids: Vec<ConsequenceId> = Vec::new();
    let mut pending_digest = Sha256::new();
    let mut last_valid_end = offset as u64;

    while offset < bytes.len() {
        let remaining = bytes.len() - offset;
        if remaining < 8 {
            // A partial length prefix — the classical torn tail.
            damage = Some(Damage {
                offset: offset as u64,
                kind: TailKind::TornFrame,
            });
            break;
        }
        let len = u64::from_le_bytes(bytes[offset..offset + 8].try_into().expect("8 bytes"));
        let Some(frame_end) = frame_end(offset + 8, len, bytes.len()) else {
            // The frame claims more bytes than remain — torn.
            damage = Some(Damage {
                offset: offset as u64,
                kind: TailKind::TornFrame,
            });
            break;
        };
        if len == 0 {
            // A zero-length frame is the documented zero-fill
            // artifact (or garbage): damage, walked past.
            if damage.is_none() {
                damage = Some(Damage {
                    offset: offset as u64,
                    kind: TailKind::Undecodable,
                });
            }
            chain_ok = false;
            offset += 8;
            continue;
        }
        let record_bytes = &bytes[offset + 8..frame_end as usize];
        let (prev, record) = match decode_record(record_bytes) {
            Ok(decoded) => decoded,
            Err(_) => {
                if damage.is_none() {
                    damage = Some(Damage {
                        offset: offset as u64,
                        kind: TailKind::Undecodable,
                    });
                }
                chain_ok = false;
                offset = frame_end as usize;
                continue;
            }
        };
        if chain_ok && prev != expected_prev {
            if damage.is_none() {
                damage = Some(Damage {
                    offset: offset as u64,
                    kind: TailKind::ChainDamage,
                });
            }
            chain_ok = false;
            offset = frame_end as usize;
            continue;
        }
        let record_hash = hash_object(record_bytes);
        match record {
            JournalRecord::Capture { envelope_bytes } => {
                match ConsequenceEnvelope::decode(&envelope_bytes) {
                    Ok(envelope) => {
                        state.inert_ids.insert(envelope.id);
                        pending_ids.push(envelope.id);
                        pending.push(envelope);
                        pending_digest.update(record_bytes);
                    }
                    Err(_) => {
                        // The frame decodes as a record but the
                        // envelope inside is damaged.
                        if damage.is_none() {
                            damage = Some(Damage {
                                offset: offset as u64,
                                kind: TailKind::Undecodable,
                            });
                        }
                        chain_ok = false;
                    }
                }
            }
            JournalRecord::Commit {
                id,
                sequence,
                record_count,
                digest,
                identities,
                position,
                classification,
                dependencies,
                frontier,
                plan,
            } => {
                // A decodable commit record whose semantic checks
                // fail is post-write corruption of committed history
                // (the single-writer, no-append-past-tail discipline
                // makes a mismatch unreachable at write time): fail
                // closed, evidence preserved.
                let frame_offset = offset as u64;
                let fail_closed = |rule: &'static str| {
                    Err(JournalError::CorruptCommitted {
                        at: frame_offset,
                        rule,
                    })
                };
                if sequence != state.next_sequence {
                    return fail_closed(if sequence < state.next_sequence {
                        "sequence-regression"
                    } else {
                        "sequence-gap"
                    });
                }
                if record_count != pending.len() as u64 {
                    return fail_closed("count-mismatch");
                }
                // The consuming form of the registry crate's
                // finalize_reset: the digest is taken and the hasher
                // is re-initialized for the next pending group.
                let group_digest = pending_digest.finish();
                pending_digest = Sha256::new();
                if digest.as_bytes()[..] != group_digest[..] {
                    return fail_closed("digest-mismatch");
                }
                if identities != pending_ids {
                    return fail_closed("identity-set-mismatch");
                }
                let derived = derive_transaction_id(&identities, classification, &plan);
                if id != derived {
                    return fail_closed("identity-derivation");
                }
                if state.committed_index.contains_key(&id) {
                    return fail_closed("duplicate-transaction-id");
                }
                if let Some(site) = damage {
                    // A fully validating commit after earlier damage:
                    // the writer wrote this commit over a clean file,
                    // so the damage modified committed history.
                    return Err(JournalError::CorruptCommitted {
                        at: site.offset,
                        rule: "damage-within-committed-history",
                    });
                }
                state.committed_index.insert(id, state.committed.len());
                state.committed.push(CommittedTransaction {
                    id,
                    sequence,
                    record_count,
                    digest,
                    envelopes: std::mem::take(&mut pending),
                    position,
                    classification,
                    dependencies,
                    frontier,
                    plan,
                });
                state.frontier_push(id);
                pending_ids.clear();
                state.next_sequence += 1;
                last_valid_end = frame_end;
                state.append_offset = frame_end;
                // A validated commit proves its own bytes; the chain
                // re-anchors here — and the append chain anchors at
                // the last durable record (an unresolved tail's
                // captures are truncated before any append).
                chain_ok = true;
                expected_prev = record_hash;
                state.chain_prev = record_hash;
                offset = frame_end as usize;
                continue;
            }
            JournalRecord::Cancellation {
                target,
                sequence,
                reason,
                detail,
            } => {
                let frame_offset = offset as u64;
                let fail_closed = |rule: &'static str| {
                    Err(JournalError::CorruptCommitted {
                        at: frame_offset,
                        rule,
                    })
                };
                if sequence != state.next_sequence {
                    return fail_closed(if sequence < state.next_sequence {
                        "sequence-regression"
                    } else {
                        "sequence-gap"
                    });
                }
                if !state.committed_index.contains_key(&target) {
                    return fail_closed("cancel-unknown-target");
                }
                if state.canceled_ids.contains(&target) {
                    return fail_closed("cancel-duplicate-target");
                }
                if let Some(site) = damage {
                    return Err(JournalError::CorruptCommitted {
                        at: site.offset,
                        rule: "damage-within-committed-history",
                    });
                }
                state.canceled_ids.insert(target);
                state.cancellations.push(RecordedCancellation {
                    sequence,
                    target,
                    reason,
                    detail,
                });
                state.next_sequence += 1;
                last_valid_end = frame_end;
                state.append_offset = frame_end;
                chain_ok = true;
                expected_prev = record_hash;
                state.chain_prev = record_hash;
                offset = frame_end as usize;
                continue;
            }
        }
        expected_prev = record_hash;
        offset = frame_end as usize;
    }

    // The trailing classification: damage or pending captures beyond
    // the last valid record are the inert tail (never actionable,
    // never acknowledged). Committed history ended at
    // `last_valid_end`.
    if let Some(site) = damage {
        state.observed_tail = TailState::Inert {
            byte_len: bytes.len() as u64 - last_valid_end,
            kind: site.kind,
        };
    } else if !pending.is_empty() {
        state.observed_tail = TailState::Inert {
            byte_len: bytes.len() as u64 - last_valid_end,
            kind: TailKind::MissingCommit,
        };
    } else {
        state.observed_tail = TailState::Clean;
    }
    state.tail_resolved = state.append_offset == bytes.len() as u64;
    // Identities that landed in committed transactions are not
    // `Readable`-tail state.
    for transaction in &state.committed {
        for identity in transaction.envelopes.iter().map(|e| e.id) {
            state.inert_ids.remove(&identity);
        }
    }
    // (PERSIST-03 instrumentation) this whole-file classification
    // consumed the file's bytes.
    classified_bytes_add(bytes.len() as u64);
    Ok(state)
}

/// (P3-L5) THE STREAMING CLASSIFICATION WALK — the whole-file
/// [`classify_from`] walk's documented rules over the streaming
/// reader, decision for decision: the same damage-first-wins rule,
/// the same chain re-anchoring at validating commits, the same
/// fail-closed corruption rules with the same `at` offsets (each
/// frame's start) and the same trailing classification over the
/// file's actual length. The state's `append_offset` carries the
/// header length and the reader's cursor sits there (the header
/// probe consumed exactly that much, or was rewound to it); the
/// chain anchors at the header's hash; the per-frame buffer is
/// reused across frames and bounded by
/// [`MAX_JOURNAL_RECORD_BYTES`] — the whole file never lands in
/// memory.
fn classify_streaming(
    mut state: JournalState,
    reader: &mut FrameReader,
    header_hash: Hash,
) -> Result<JournalState, JournalError> {
    let mut expected_prev = header_hash;
    let mut chain_ok = true;
    let mut damage: Option<Damage> = None;
    // The pending (uncommitted) capture group.
    let mut pending: Vec<ConsequenceEnvelope> = Vec::new();
    let mut pending_ids: Vec<ConsequenceId> = Vec::new();
    let mut pending_digest = Sha256::new();
    let mut last_valid_end = reader.consumed();
    // The reused per-frame buffer: one frame's bytes at most.
    let mut record_buf: Vec<u8> = Vec::new();

    loop {
        let frame_start = reader.consumed();
        let declared = match reader.read_length_prefix()? {
            LengthPrefix::End => break,
            LengthPrefix::Torn => {
                // A partial length prefix — the classical torn tail.
                damage = Some(Damage {
                    offset: frame_start,
                    kind: TailKind::TornFrame,
                });
                break;
            }
            LengthPrefix::Full(len) => len,
        };
        if declared == 0 {
            // A zero-length frame is the documented zero-fill
            // artifact (or garbage): damage, walked past.
            if damage.is_none() {
                damage = Some(Damage {
                    offset: frame_start,
                    kind: TailKind::Undecodable,
                });
            }
            chain_ok = false;
            continue;
        }
        let record_bytes: &[u8] = match reader.read_frame(declared, &mut record_buf)? {
            FrameOutcome::Torn => {
                // The frame claims more bytes than the budget or the
                // file holds — torn.
                damage = Some(Damage {
                    offset: frame_start,
                    kind: TailKind::TornFrame,
                });
                break;
            }
            FrameOutcome::Skipped => {
                // A declaration no bounded-field decode could accept:
                // the whole-file reader's undecodable walk-past,
                // without the bytes.
                if damage.is_none() {
                    damage = Some(Damage {
                        offset: frame_start,
                        kind: TailKind::Undecodable,
                    });
                }
                chain_ok = false;
                continue;
            }
            FrameOutcome::Buffered => record_buf.as_slice(),
        };
        let (prev, record) = match decode_record(record_bytes) {
            Ok(decoded) => decoded,
            Err(_) => {
                if damage.is_none() {
                    damage = Some(Damage {
                        offset: frame_start,
                        kind: TailKind::Undecodable,
                    });
                }
                chain_ok = false;
                continue;
            }
        };
        if chain_ok && prev != expected_prev {
            if damage.is_none() {
                damage = Some(Damage {
                    offset: frame_start,
                    kind: TailKind::ChainDamage,
                });
            }
            chain_ok = false;
            continue;
        }
        let record_hash = hash_object(record_bytes);
        match record {
            JournalRecord::Capture { envelope_bytes } => {
                match ConsequenceEnvelope::decode(&envelope_bytes) {
                    Ok(envelope) => {
                        state.inert_ids.insert(envelope.id);
                        pending_ids.push(envelope.id);
                        pending.push(envelope);
                        pending_digest.update(record_bytes);
                    }
                    Err(_) => {
                        // The frame decodes as a record but the
                        // envelope inside is damaged.
                        if damage.is_none() {
                            damage = Some(Damage {
                                offset: frame_start,
                                kind: TailKind::Undecodable,
                            });
                        }
                        chain_ok = false;
                    }
                }
            }
            JournalRecord::Commit {
                id,
                sequence,
                record_count,
                digest,
                identities,
                position,
                classification,
                dependencies,
                frontier,
                plan,
            } => {
                // A decodable commit record whose semantic checks
                // fail is post-write corruption of committed history
                // (the single-writer, no-append-past-tail discipline
                // makes a mismatch unreachable at write time): fail
                // closed, evidence preserved.
                let fail_closed = |rule: &'static str| {
                    Err(JournalError::CorruptCommitted {
                        at: frame_start,
                        rule,
                    })
                };
                if sequence != state.next_sequence {
                    return fail_closed(if sequence < state.next_sequence {
                        "sequence-regression"
                    } else {
                        "sequence-gap"
                    });
                }
                if record_count != pending.len() as u64 {
                    return fail_closed("count-mismatch");
                }
                // The consuming form of the registry crate's
                // finalize_reset: the digest is taken and the hasher
                // is re-initialized for the next pending group.
                let group_digest = pending_digest.finish();
                pending_digest = Sha256::new();
                if digest.as_bytes()[..] != group_digest[..] {
                    return fail_closed("digest-mismatch");
                }
                if identities != pending_ids {
                    return fail_closed("identity-set-mismatch");
                }
                let derived = derive_transaction_id(&identities, classification, &plan);
                if id != derived {
                    return fail_closed("identity-derivation");
                }
                if state.committed_index.contains_key(&id) {
                    return fail_closed("duplicate-transaction-id");
                }
                if let Some(site) = damage {
                    // A fully validating commit after earlier damage:
                    // the writer wrote this commit over a clean file,
                    // so the damage modified committed history.
                    return Err(JournalError::CorruptCommitted {
                        at: site.offset,
                        rule: "damage-within-committed-history",
                    });
                }
                let frame_end = reader.consumed();
                state.committed_index.insert(id, state.committed.len());
                state.committed.push(CommittedTransaction {
                    id,
                    sequence,
                    record_count,
                    digest,
                    envelopes: std::mem::take(&mut pending),
                    position,
                    classification,
                    dependencies,
                    frontier,
                    plan,
                });
                state.frontier_push(id);
                pending_ids.clear();
                state.next_sequence += 1;
                last_valid_end = frame_end;
                state.append_offset = frame_end;
                // A validated commit proves its own bytes; the chain
                // re-anchors here — and the append chain anchors at
                // the last durable record (an unresolved tail's
                // captures are truncated before any append).
                chain_ok = true;
                expected_prev = record_hash;
                state.chain_prev = record_hash;
                continue;
            }
            JournalRecord::Cancellation {
                target,
                sequence,
                reason,
                detail,
            } => {
                let fail_closed = |rule: &'static str| {
                    Err(JournalError::CorruptCommitted {
                        at: frame_start,
                        rule,
                    })
                };
                if sequence != state.next_sequence {
                    return fail_closed(if sequence < state.next_sequence {
                        "sequence-regression"
                    } else {
                        "sequence-gap"
                    });
                }
                if !state.committed_index.contains_key(&target) {
                    return fail_closed("cancel-unknown-target");
                }
                if state.canceled_ids.contains(&target) {
                    return fail_closed("cancel-duplicate-target");
                }
                if let Some(site) = damage {
                    return Err(JournalError::CorruptCommitted {
                        at: site.offset,
                        rule: "damage-within-committed-history",
                    });
                }
                state.canceled_ids.insert(target);
                state.cancellations.push(RecordedCancellation {
                    sequence,
                    target,
                    reason,
                    detail,
                });
                state.next_sequence += 1;
                let frame_end = reader.consumed();
                last_valid_end = frame_end;
                state.append_offset = frame_end;
                chain_ok = true;
                expected_prev = record_hash;
                state.chain_prev = record_hash;
                continue;
            }
        }
        expected_prev = record_hash;
    }

    // The trailing classification: damage or pending captures beyond
    // the last valid record are the inert tail (never actionable,
    // never acknowledged). Committed history ended at
    // `last_valid_end`; the file's actual length — observed once at
    // the walk's end, ceiling-probed — is the whole-file reader's
    // `bytes.len()` (the saturating subtraction only guards the
    // uncontracted shrink-during-scan race; on every quiescent file
    // the actual length covers every walk position).
    let file_len = reader.file_length()?;
    if let Some(site) = damage {
        state.observed_tail = TailState::Inert {
            byte_len: file_len.saturating_sub(last_valid_end),
            kind: site.kind,
        };
    } else if !pending.is_empty() {
        state.observed_tail = TailState::Inert {
            byte_len: file_len.saturating_sub(last_valid_end),
            kind: TailKind::MissingCommit,
        };
    } else {
        state.observed_tail = TailState::Clean;
    }
    state.tail_resolved = state.append_offset == file_len;
    // Identities that landed in committed transactions are not
    // `Readable`-tail state.
    for transaction in &state.committed {
        for identity in transaction.envelopes.iter().map(|e| e.id) {
            state.inert_ids.remove(&identity);
        }
    }
    // (PERSIST-03 instrumentation) this streaming classification
    // consumed the bytes up to the reader's final cursor.
    classified_bytes_add(reader.consumed());
    Ok(state)
}

/// (P3-L5) The legacy header's streaming classification: the rewind
/// over the header probe's over-read (see
/// [`LEGACY_HEADER_PROBE_LEN`]), then the walk. The whole-file
/// [`classify`] remains in-tree, test-gated, as this path's
/// differential oracle.
fn classify_legacy_streaming(
    reader: &mut FrameReader,
    header_hash: Hash,
) -> Result<JournalState, JournalError> {
    reader.seek_to(header_bytes().len() as u64)?;
    classify_streaming(JournalState::empty(header_hash), reader, header_hash)
}

/// (P3-L5) The strict bound classification's streaming form — the
/// whole-file [`strict_bound_state`]'s decisions and refusal
/// strings: the bound header probe at exactly the header's length
/// (the bound header parser is pure byte comparison — no decoder,
/// no over-read), then the walk. The whole-file function remains
/// in-tree, test-gated, as this path's differential oracle.
fn strict_bound_state_streaming(
    reader: &mut FrameReader,
    founding: &Hash,
    root_id: &Hash,
) -> Result<JournalState, JournalError> {
    let header = bound_header_bytes(founding, root_id);
    match read_bound_header(&reader.read_probe(header.len())?, founding, root_id)? {
        BoundHeaderState::Matching { header_hash } => classify_streaming(
            JournalState::empty_bound(header_hash, header.len() as u64),
            reader,
            header_hash,
        ),
        BoundHeaderState::Fresh => Err(JournalError::CorruptHeader {
            detail: "the bound journal is empty — no complete header".into(),
        }),
        BoundHeaderState::TornCreation { byte_len } => Err(JournalError::CorruptHeader {
            detail: format!("torn bound header — damaged evidence (prefix of {byte_len} bytes)"),
        }),
    }
}

/// (P3-L5) THE DIFFERENTIAL ORACLE'S WHOLE-FILE REFERENCE for the
/// legacy `T1Journal::scan_file` — the exact pre-streaming body
/// (the whole-file read, the whole-file `classify`), compile-time
/// isolated to tests. The differential corpus
/// (`journal_streaming_differential`) asserts this function's
/// output byte-identical to the production streaming path's on
/// identical fixtures — states and error surfaces. (The production
/// `scan_file` lives inside the `T1Journal` impl; its reference
/// sits here with the other classification helpers.) Retained for
/// exactly as long as the oracle is; never a production path.
#[cfg(test)]
fn scan_file_whole_file(path: impl AsRef<Path>) -> Result<JournalScan, JournalError> {
    let path = path.as_ref();
    let bytes = match read_journal_bytes(path) {
        Ok(bytes) => bytes,
        Err(JournalError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
            return Ok(JournalScan {
                committed: Vec::new(),
                cancellations: Vec::new(),
                tail: TailState::Clean,
            });
        }
        Err(error) => return Err(error),
    };
    match read_header(&bytes)? {
        HeaderState::Fresh => Ok(JournalScan {
            committed: Vec::new(),
            cancellations: Vec::new(),
            tail: TailState::Clean,
        }),
        HeaderState::TornCreation { byte_len } => Ok(JournalScan {
            committed: Vec::new(),
            cancellations: Vec::new(),
            tail: TailState::Inert {
                byte_len,
                kind: TailKind::TornCreation,
            },
        }),
        HeaderState::Valid { header_hash } => {
            let state = classify(&bytes, header_hash)?;
            Ok(JournalScan {
                committed: state.committed,
                cancellations: state.cancellations,
                tail: state.observed_tail,
            })
        }
    }
}

/// The stable-identity derivation (shared by the writer and the
/// scan's validation — the carried id must equal it).
fn derive_transaction_id(
    identities: &[ConsequenceId],
    classification: DurabilityClass,
    plan: &[u8],
) -> TransactionId {
    let mut enc = Encoder::new();
    enc.write_str(TRANSACTION_ID_DOMAIN);
    enc.write_u8(TRANSACTION_ID_SCHEMA);
    enc.write_u8(durability_discriminant(classification));
    enc.write_count(identities.len());
    for id in identities {
        enc.write_u32(id.region);
        enc.write_u64(id.episode);
        enc.write_u32(id.npc);
    }
    enc.write_bytes(plan);
    TransactionId(hash_object(&enc.into_bytes()))
}

/// The transaction's consequential payload — the canonical bytes of
/// each envelope, in input order. The identity-level `TransactionId`
/// is deliberately content-blind (retry-stable identities must not
/// conflate with effect equivalence), so duplicate recognition and
/// ambiguous-write reconciliation compare the PAYLOAD: a retry with
/// a different consequential payload is a conflicting claim under
/// the same identity, never an already-durable matching attempt.
fn envelope_payloads(envelopes: &[ConsequenceEnvelope]) -> Result<Vec<Vec<u8>>, SaveError> {
    envelopes
        .iter()
        .map(|envelope| envelope.canonical_bytes())
        .collect()
}

// ------------------------------------------------------------- the journal

/// The durable T1 journal. One instance owns the **sidecar lock
/// file's** exclusive OS-managed lock for its lifetime (process death
/// releases it); the single-writer discipline is the precondition of
/// the corruption-fail-closed rules. The lock never covers the
/// journal data file's bytes — see [`Self::open_with`] for why.
pub struct T1Journal {
    path: PathBuf,
    file: File,
    /// The sidecar lock handle, held for the instance's lifetime —
    /// dropping it (or process death) releases the exclusive lock.
    _lock: File,
    /// Expected identities from the campaign authority, retained across reconciliation.
    binding: Option<(Hash, Hash)>,
    /// A commit or cancellation may have reached disk despite an I/O failure.
    needs_reconciliation: bool,
    state: JournalState,
    /// (PERSIST-03) This instance's shared generation identity for
    /// every [`JournalFrontier`](crate::journal::JournalFrontier) it
    /// publishes — the journal path, one `Arc` for the instance's
    /// whole life (a rotation or a recovery creates its own).
    frontier_generation: Arc<PathBuf>,
    /// The sessions's caller-observed acknowledgments — never
    /// persisted, never claimed for a prior session.
    acknowledged: BTreeSet<TransactionId>,
    fault: Option<JournalFaultControl>,
    sync_count: u64,
    /// (nov29audit PERSIST-07) The batched re-anchor mode's arm —
    /// see [`Self::begin_batched_reanchor`].
    reanchor_batch: bool,
    #[cfg(test)]
    next_sync_handle: Option<File>,
    platform_tier: SyncTier,
}

impl T1Journal {
    /// Opens (creating if absent) and classifies. An inert tail is
    /// resolved by truncation (the documented torn-tail rule —
    /// committed history is never touched); committed-history
    /// corruption fails the open with the evidence preserved.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, JournalError> {
        Self::open_with(path, None)
    }

    /// Test-infrastructure constructor with the crash-window fault
    /// seam armed (production uses [`Self::open`]).
    pub fn open_with(
        path: impl Into<PathBuf>,
        fault: Option<JournalFaultControl>,
    ) -> Result<Self, JournalError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err("create journal dir", &path, e))?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| io_err("open journal", &path, e))?;
        // The exclusive OS-managed lock lives on a dedicated sidecar
        // lock file — NEVER on the journal data file, whose bytes
        // other handles must read (the open-time scan, `scan_file`,
        // and the ambiguous-write reread all read through fresh
        // handles): a Windows byte-range lock is enforced against
        // I/O through non-owning handles (ERROR_LOCK_VIOLATION),
        // while a Unix flock is advisory — the B2 `HEAD.lock`
        // precedent. The data handle carries full write access
        // because `set_len` and `FlushFileBuffers` both require
        // `FILE_WRITE_DATA` on Windows, which an append-only handle
        // lacks; every write seeks to the end first (the journal is
        // append-only by design under the single-writer lock).
        let lock = open_lock_file(&path)?;
        let mut reader = FrameReader::open(&path)?;
        let mut journal = T1Journal {
            path: path.clone(),
            file,
            _lock: lock,
            binding: None,
            needs_reconciliation: false,
            state: JournalState::empty(Hash::ZERO),
            frontier_generation: Arc::new(path.clone()),
            acknowledged: BTreeSet::new(),
            fault,
            sync_count: 0,
            reanchor_batch: false,
            #[cfg(test)]
            next_sync_handle: None,
            platform_tier: platform_tier(),
        };
        match read_header(&reader.read_probe(LEGACY_HEADER_PROBE_LEN)?)? {
            HeaderState::Fresh | HeaderState::TornCreation { .. } => {
                // (Re-)initialize: the header is one write + one fsync,
                // so a crash can only have left a prefix — nothing
                // could ever have been journaled or acknowledged.
                journal
                    .file
                    .set_len(0)
                    .map_err(|e| io_err("truncate journal", &path, e))?;
                let header = header_bytes();
                journal
                    .append_bytes(&header)
                    .map_err(|e| io_err("write journal header", &path, e))?;
                journal
                    .sync()
                    .map_err(|e| io_err("sync journal", &journal.path, e))?;
                sync_parent_dir(&path).map_err(|e| io_err("sync journal dir", &path, e))?;
                journal.state = JournalState::empty(hash_object(&header));
            }
            HeaderState::Valid { header_hash } => {
                journal.state = classify_legacy_streaming(&mut reader, header_hash)?;
                journal.resolve_tail()?;
            }
        }
        Ok(journal)
    }

    /// (F4-R7) The publication permit borrowing THIS journal's own
    /// held sidecar lock — proof the lock is held for the permit's
    /// lifetime. The publication core checks the permit's locked
    /// root against its own journal root, so a journal at any other
    /// path never authorizes a root's publication (the unrotated
    /// crossing's no-reacquisition path: its active journal IS the
    /// root, and this permit is exactly that held root lock).
    pub fn publication_permit(&self) -> PublicationPermit<'_> {
        PublicationPermit {
            locked_root: self.path.clone(),
            _root_lock: &self._lock,
        }
    }

    /// (F4-R11) THE STRICT BOUND OPEN — the ordinary public path for
    /// an EXISTING bound journal, and the ONLY public open once a
    /// journal-root binding is installed: the file must exist and
    /// carry a COMPLETE matching bound header, which is classified
    /// and resumed (the accepted inert-data-tail resolution
    /// included). An absent file, an empty file, a torn-creation
    /// prefix, or a corrupt/legacy/foreign header refuses typed —
    /// this path NEVER creates and NEVER repairs: the authoritative
    /// evidence is preserved exactly as found. Creation belongs to
    /// the trusted bootstrap (`Self::open_bound_creating` under
    /// the verified binding-absence authority) and to the rotation's
    /// unique successor (`Self::create_bound_generation`).
    pub fn open_bound(
        path: impl Into<PathBuf>,
        founding: &crate::hash::Hash,
        root_id: &crate::hash::Hash,
    ) -> Result<Self, JournalError> {
        Self::open_bound_strict(path, founding, root_id)
    }

    /// The strict open's implementation: no file creation, no header
    /// initialization, no torn resolution — an existing complete
    /// matching header or a typed refusal.
    fn open_bound_strict(
        path: impl Into<PathBuf>,
        founding: &crate::hash::Hash,
        root_id: &crate::hash::Hash,
    ) -> Result<Self, JournalError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err("create journal dir", &path, e))?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(false)
            .truncate(false)
            .open(&path)
            .map_err(|_error| JournalError::CorruptHeader {
                detail: "the bound journal is absent — an ordinary open never creates it".into(),
            })?;
        let lock = open_lock_file(&path)?;
        let mut reader = FrameReader::open(&path)?;
        let mut journal = T1Journal {
            path: path.clone(),
            file,
            _lock: lock,
            binding: Some((*founding, *root_id)),
            needs_reconciliation: false,
            state: JournalState::empty_bound(Hash::ZERO, 0),
            frontier_generation: Arc::new(path.clone()),
            acknowledged: BTreeSet::new(),
            fault: None,
            sync_count: 0,
            reanchor_batch: false,
            #[cfg(test)]
            next_sync_handle: None,
            platform_tier: platform_tier(),
        };
        journal.state = strict_bound_state_streaming(&mut reader, founding, root_id)?;
        journal.resolve_tail()?;
        Ok(journal)
    }

    /// (F4-R11/R11-B) THE ROTATION'S SUCCESSOR CREATION — the
    /// authorized creation of a UNIQUE bound generation, CRATE-
    /// PRIVATE to the trusted rotation (rotation and the journal
    /// implementation both live in engine-persist; no external
    /// caller can manufacture a generation): the data file is
    /// created ATOMICALLY (create-new — an existing path refuses
    /// with no check-then-create race; the rotation names a fresh
    /// nanos-unique generation, and an existing path is never
    /// overwritten — this constructor is structurally unable to
    /// replace authoritative evidence). The durable initialization
    /// is the bound form's (one write + one fsync + the
    /// parent-directory sync), preserving the established
    /// identity inheritance, pointer-flip, ownership-record, and
    /// durability ordering.
    pub(crate) fn create_bound_generation(
        path: impl Into<PathBuf>,
        founding: &crate::hash::Hash,
        root_id: &crate::hash::Hash,
    ) -> Result<Self, JournalError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err("create journal dir", &path, e))?;
        }
        // THE ATOMIC CREATE-NEW: the nonexistence proof and the
        // creation are one step (no check-then-create race).
        let file = match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(JournalError::CorruptHeader {
                    detail: "the bound generation path already exists — never overwritten".into(),
                });
            }
            Err(error) => {
                return Err(io_err("create bound generation", &path, error));
            }
        };
        // The generation path is nanos-unique to this rotation and
        // create-new refused any existing path — no competitor can
        // race this creation by construction, so the sidecar lock
        // is taken after the atomic create (the shared admission
        // requires the caller-held lock; the bootstrap creation
        // takes it BEFORE its data file — see open_bound_creating_at).
        let lock = open_lock_file(&path)?;
        Self::initialize_bound_at(&path, file, founding, root_id, true, lock)
    }

    /// (F4-R11/R11-A) THE TRUSTED BOOTSTRAP'S CREATION — CRATE-
    /// PRIVATE, reachable ONLY through
    /// [`crate::reclaim::create_campaign_bound_journal`]: the single
    /// narrowly controlled operation that verifies the campaign's
    /// CURRENT canonical lifecycle (the authenticated binding
    /// absence, at the moment of creation, against the campaign's
    /// own medium) and creates or adopts in one indivisible call —
    /// no detachable authority exists. THE CONSERVATIVE
    /// AMBIGUOUS-RECOVERY POLICY (the owner's Option B selection):
    /// a MISSING journal file is created only at a root showing NO
    /// prior journal life (the sidecar lock's absence), UNDER the
    /// sidecar lock — the race-safe new-file operation (exactly one
    /// concurrent initializer obtains creation ownership; a
    /// competing attempt either waits out the live creator through
    /// the lock's blocking acquisition and adopts the winner's
    /// COMPLETE empty journal, or refuses on genuinely preserved
    /// evidence — never truncating or replacing); an EXISTING file
    /// is NEVER (re)initialized or repaired — an empty (zero-byte)
    /// file, a torn creation prefix, a legacy, foreign, or corrupt
    /// header, or a populated journal is PRESERVED and refused (the
    /// original history cannot be authenticated; a crash during the
    /// initial creation sequence now requires a separately
    /// authorized recovery operation, deliberately NOT implemented
    /// in this checkpoint); only a COMPLETE matching header with
    /// clean empty history is adopted (F4-R12).
    ///
    /// (PERSIST-RACE, 2026-12-31) CREATION-GATE ORDERING: an atomic
    /// `create_dir` gate is acquired BEFORE the sidecar existence
    /// snapshot and lock-file creation, then released immediately
    /// after lock acquisition and BEFORE any data-file work. This
    /// closes the sidecar-create→try_lock window without making gate
    /// cleanup part of durable journal success. Every acquisition uses
    /// the same bounded timeout. Stale gates are never removed
    /// automatically: after confirming quiescence, an owner may remove
    /// the gate explicitly and retry normal adoption or refusal on the
    /// preserved bytes. Gate namespace operations are not durability
    /// evidence and need no parent sync; the journal's existing sync
    /// sequence is unchanged.
    pub(crate) fn open_bound_creating_at(
        path: &Path,
        founding: &crate::hash::Hash,
        root_id: &crate::hash::Hash,
    ) -> Result<Self, JournalError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err("create journal dir", path, e))?;
        }
        let deadline = std::time::Instant::now() + LOCK_TIMEOUT;
        let gate = CreationGate::acquire(path, deadline)?;
        #[cfg(feature = "crash-test-seams")]
        creation_gap_seam::pause_creator_before_sidecar();
        // (R11-A) THE PRIOR-LIFE EVIDENCE READ — taken UNDER the
        // creation gate acquired above. No competing creator can create
        // the sidecar before this snapshot. This call's own sidecar is
        // created only by the lock acquisition below, after the read, so
        // it is never mistaken for prior life. A competitor waits for the
        // gate and then the sidecar lock, observing only completed evidence.
        let sidecar_preexists = sidecar_lock_exists(path);
        // (PERSIST-RACE) THE CREATION-SERIALIZATION REORDER: the
        // sidecar lock FIRST (see the method doc — the create→lock
        // gap is the raced window this closes). (Review LOW truth-up:
        // the disclosed narrowing's trigger is ANY creation attempt
        // that exits between the sidecar creation and the data-file
        // creation — creator death or an error return in that window
        // (e.g. the data create_new failure arm below) — not creator
        // death alone.)
        let lock = match open_lock_file_until(path, deadline) {
            Ok(lock) => lock,
            Err(primary) => {
                return match gate.release() {
                    Ok(()) => Err(primary),
                    Err(cleanup) => Err(creation_gate_dual_error(path, primary, cleanup)),
                };
            }
        };
        // The gate is released before any data-file work. A cleanup
        // failure therefore cannot make a durable journal success ambiguous.
        gate.release()?;
        // The data-existence read is now UNDER the lock —
        // authoritative: no creator is mid-flight.
        let data_preexists = path.exists();
        if !data_preexists && sidecar_preexists {
            return Err(JournalError::CorruptHeader {
                detail: "the root shows prior journal life — never a fresh bootstrap's \
                         creation target"
                    .into(),
            });
        }
        // (Option B) THE RACE-SAFE NEW-FILE CREATION: for a genuinely
        // nonexistent root, create-new — the nonexistence proof and
        // the creation are one step, and exactly ONE concurrent
        // initializer obtains creation ownership (the creation rides
        // under the sidecar lock this call already holds). A
        // competing attempt can only reach this point after the
        // previous holder released the lock — a completed creation
        // (adopted or refused below on its actual bytes), never a
        // mid-creation window. A file that already existed is NEVER
        // opened for creation here — an existing data file is never
        // conflated with one this operation created itself.
        let (file, created_here) = if data_preexists {
            (
                OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(false)
                    .truncate(false)
                    .open(path)
                    .map_err(|e| io_err("open journal", path, e))?,
                false,
            )
        } else {
            match OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(path)
            {
                Ok(file) => {
                    // (PERSIST-RACE) The deterministic interleaving
                    // seam's creator park point — creation ownership
                    // just obtained (under the held lock), the bound
                    // header not yet published. Test-only
                    // (feature-gated); a no-op in every production
                    // build.
                    #[cfg(feature = "crash-test-seams")]
                    creation_gap_seam::pause_creator();
                    (file, true)
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    // Under the held lock this arm is reachable only
                    // for a protocol-violating writer that created a
                    // data file without holding the sidecar lock —
                    // treated exactly as preserved existing evidence
                    // (adopted or refused below on its actual bytes,
                    // never reinitialized).
                    (
                        OpenOptions::new()
                            .read(true)
                            .write(true)
                            .create(false)
                            .truncate(false)
                            .open(path)
                            .map_err(|e| io_err("open journal", path, e))?,
                        false,
                    )
                }
                Err(error) => return Err(io_err("create journal", path, error)),
            }
        };
        Self::initialize_bound_at(path, file, founding, root_id, created_here, lock)
    }

    /// The shared durable admission over an already-open data file
    /// and an ALREADY-HELD sidecar lock (the caller acquires the
    /// lock before the data file — the bootstrap creation's
    /// serialization ordering; the rotation's unique-generation
    /// creation acquires after its atomic create-new, which no
    /// competitor can race by construction): the bytes are
    /// classified, and ONLY this operation's own just-created empty
    /// file is initialized with the bound header (the race-safe
    /// winner); an existing zero-byte file, a torn creation prefix,
    /// a legacy, foreign, or corrupt header, or a populated journal
    /// is preserved and refused (Option B's conservative policy); a
    /// complete matching header is adopted ONLY when empty (F4-R12
    /// — the trusted ordering journals nothing before the binding,
    /// so any history is foreign to the residue, refused with the
    /// bytes preserved).
    fn initialize_bound_at(
        path: &Path,
        file: File,
        founding: &crate::hash::Hash,
        root_id: &crate::hash::Hash,
        created_here: bool,
        lock: File,
    ) -> Result<Self, JournalError> {
        let mut reader = FrameReader::open(path)?;
        let mut journal = T1Journal {
            path: path.to_path_buf(),
            file,
            _lock: lock,
            binding: Some((*founding, *root_id)),
            needs_reconciliation: false,
            state: JournalState::empty_bound(Hash::ZERO, 0),
            frontier_generation: Arc::new(path.to_path_buf()),
            acknowledged: BTreeSet::new(),
            fault: None,
            sync_count: 0,
            reanchor_batch: false,
            #[cfg(test)]
            next_sync_handle: None,
            platform_tier: platform_tier(),
        };
        let header = bound_header_bytes(founding, root_id);
        let header_state = read_bound_header(&reader.read_probe(header.len())?, founding, root_id);
        // (PERSIST-RACE) The deterministic interleaving seam's
        // admission-read report — the header state this attempt's
        // admission read observed, recorded for a competitor-armed
        // thread (the scenario's competing attempt). Test-only
        // (feature-gated); a no-op in every production build.
        #[cfg(feature = "crash-test-seams")]
        creation_gap_seam::note_header_read(match &header_state {
            Ok(BoundHeaderState::Fresh) => creation_gap_seam::ObservedHeader::Fresh,
            Ok(BoundHeaderState::TornCreation { .. }) => creation_gap_seam::ObservedHeader::Torn,
            Ok(BoundHeaderState::Matching { .. }) => creation_gap_seam::ObservedHeader::Matching,
            Err(_) => creation_gap_seam::ObservedHeader::Refused,
        });
        match header_state {
            Ok(BoundHeaderState::Fresh) => {
                if !created_here {
                    // (Option B) An EXISTING zero-byte file is
                    // preserved evidence of an unintelligible prior
                    // state — never treated as a fresh creation (a
                    // data file opened successfully is not a file
                    // this operation created itself).
                    return Err(JournalError::CorruptHeader {
                        detail: "an existing empty bound-journal file is preserved — \
                                 never treated as a fresh creation"
                            .into(),
                    });
                }
                // THE RACE-SAFE WINNER: this operation's own
                // just-created file — the durable initialization (one
                // write + one fsync + the parent-directory sync).
                journal
                    .append_bytes(&header)
                    .map_err(|e| io_err("write bound journal header", path, e))?;
                journal
                    .sync()
                    .map_err(|e| io_err("sync journal", &journal.path, e))?;
                sync_parent_dir(path).map_err(|e| io_err("sync journal dir", path, e))?;
                journal.state =
                    JournalState::empty_bound(hash_object(&header), header.len() as u64);
            }
            Ok(BoundHeaderState::TornCreation { byte_len }) => {
                // (Option B) THE CONSERVATIVE AMBIGUOUS-RECOVERY
                // POLICY (the owner's selection): the automatic
                // repair of a torn bound-header prefix is PROHIBITED
                // — the original journal history cannot be
                // authenticated, so the evidence is preserved and
                // the admission refuses (a separately authorized
                // recovery operation applies; deliberately not
                // implemented in this checkpoint).
                return Err(JournalError::CorruptHeader {
                    detail: format!(
                        "a torn bound-journal creation prefix ({} bytes) is preserved \
                         under the conservative recovery policy — automatic repair \
                         prohibited",
                        byte_len
                    ),
                });
            }
            Ok(BoundHeaderState::Matching { header_hash }) => {
                // (F4-R12) THE EMPTY-RESIDUE ADMISSION: the trusted
                // bootstrap's ordering journals nothing before the
                // binding publication, so a genuine interrupted-
                // bootstrap residue is EMPTY — committed
                // transactions, cancellations, or an unresolved
                // non-creation tail are foreign history, refused
                // with the bytes preserved (never silently adopted
                // as a fresh campaign's authoritative root, never
                // truncated).
                let state = classify_streaming(
                    JournalState::empty_bound(header_hash, header.len() as u64),
                    &mut reader,
                    header_hash,
                )?;
                if !state.committed.is_empty()
                    || !state.cancellations.is_empty()
                    || state.observed_tail != TailState::Clean
                {
                    return Err(JournalError::CorruptHeader {
                        detail: "the existing bound journal carries history — never \
                                 adopted as a fresh campaign's root"
                            .into(),
                    });
                }
                journal.state = state;
                journal.resolve_tail()?;
            }
            Err(error) => return Err(error),
        }
        Ok(journal)
    }

    /// A read-only classification of a journal file (no lock, no
    /// truncation — diagnostics and recovery over a quiescent or
    /// abandoned journal; a concurrent append can at worst add an
    /// inert-tail classification; portable even against a live
    /// writer, because the writer's exclusive lock lives on the
    /// sidecar file — the data file's bytes are never range-locked).
    /// An absent file is an empty journal: nothing pending.
    /// (P3-L5) The scan STREAMS: the header probe (a bounded
    /// prefix), then the framed walk with a per-frame buffer — the
    /// file never lands in memory. The whole-file body this
    /// replaced is preserved verbatim (test-gated) as
    /// `scan_file_whole_file`, the differential oracle's reference.
    pub fn scan_file(path: impl AsRef<Path>) -> Result<JournalScan, JournalError> {
        let path = path.as_ref();
        let mut reader = match FrameReader::open(path) {
            Ok(reader) => reader,
            Err(JournalError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                return Ok(JournalScan {
                    committed: Vec::new(),
                    cancellations: Vec::new(),
                    tail: TailState::Clean,
                });
            }
            Err(error) => return Err(error),
        };
        match read_header(&reader.read_probe(LEGACY_HEADER_PROBE_LEN)?)? {
            HeaderState::Fresh => Ok(JournalScan {
                committed: Vec::new(),
                cancellations: Vec::new(),
                tail: TailState::Clean,
            }),
            HeaderState::TornCreation { byte_len } => Ok(JournalScan {
                committed: Vec::new(),
                cancellations: Vec::new(),
                tail: TailState::Inert {
                    byte_len,
                    kind: TailKind::TornCreation,
                },
            }),
            HeaderState::Valid { header_hash } => {
                let state = classify_legacy_streaming(&mut reader, header_hash)?;
                Ok(JournalScan {
                    committed: state.committed,
                    cancellations: state.cancellations,
                    tail: state.observed_tail,
                })
            }
        }
    }

    /// Appends one transaction: the capture frames, then the commit
    /// record, then exactly one fsync — the receipt returns only
    /// after the synchronization (requirement C). A duplicate
    /// identity is recognized idempotently (the existing committed
    /// state returns; no second frame, no second application).
    /// (nov29audit PERSIST-10) The input is taken by MUTABLE
    /// reference and, on success, the envelope batch and plan MOVE
    /// into the journal's committed state — no deep clone of the
    /// consequential payload anywhere on the append path. Every
    /// failure path (including the ambiguous-commit window) returns
    /// BEFORE the move, leaving the input intact for the caller's
    /// reconciliation and retry.
    pub fn append_transaction(
        &mut self,
        input: &mut TransactionInput,
    ) -> Result<JournalReceipt, JournalError> {
        // Pre-write validation — nothing written on failure.
        if input.envelopes.len() as u64 > MAX_JOURNAL_ENVELOPES {
            return Err(JournalError::Format(SaveError::Limit {
                section: "journal",
                kind: "envelope-count",
                value: input.envelopes.len() as u64,
                max: MAX_JOURNAL_ENVELOPES,
            }));
        }
        if input.plan.len() as u64 > MAX_JOURNAL_PLAN_BYTES {
            return Err(JournalError::Format(SaveError::Limit {
                section: "journal",
                kind: "plan-length",
                value: input.plan.len() as u64,
                max: MAX_JOURNAL_PLAN_BYTES,
            }));
        }
        if self.needs_reconciliation {
            self.refresh_from_disk()?;
        }
        let identities =
            sorted_unique_identities(&input.envelopes).map_err(JournalError::Format)?;
        let mut dependencies = input.dependencies.clone();
        dependencies.sort_unstable();
        dependencies.dedup();
        if dependencies.len() as u64 > MAX_JOURNAL_DEPENDENCIES {
            return Err(JournalError::Format(SaveError::Limit {
                section: "journal",
                kind: "dependency-count",
                value: dependencies.len() as u64,
                max: MAX_JOURNAL_DEPENDENCIES,
            }));
        }
        let mut frontier = input.frontier.clone();
        frontier.sort_unstable_by_key(|entry| entry.region);
        // Same region twice (whatever the episode) is an incoherent
        // frontier — never silently repaired.
        for pair in frontier.windows(2) {
            if pair[0].region == pair[1].region {
                return Err(JournalError::Format(SaveError::Integrity(
                    "journal/frontier-region-order",
                )));
            }
        }
        if frontier.len() as u64 > MAX_JOURNAL_FRONTIER {
            return Err(JournalError::Format(SaveError::Limit {
                section: "journal",
                kind: "frontier-count",
                value: frontier.len() as u64,
                max: MAX_JOURNAL_FRONTIER,
            }));
        }
        let id = derive_transaction_id(&identities, input.classification, &input.plan);
        // Idempotent recognition: the journal knows this
        // transaction — the existing committed state returns (a
        // truthful present-moment receipt of an already-durable
        // transaction, never a fabricated historical one). Identity
        // equality is NOT effect equivalence: the TransactionId is
        // content-blind by design, so the committed payload must
        // match the attempt — a different consequential payload under
        // the same identity is a conflicting claim, never an
        // idempotent duplicate.
        if let Some(&index) = self.state.committed_index.get(&id) {
            let existing = &self.state.committed[index];
            if envelope_payloads(&existing.envelopes).map_err(JournalError::Format)?
                != envelope_payloads(&input.envelopes).map_err(JournalError::Format)?
            {
                return Err(JournalError::ConflictingPayload { id });
            }
            let receipt = existing.receipt();
            self.acknowledged.insert(id);
            return Ok(receipt);
        }
        // Prepare complete frames before the first write, so every accepted
        // transaction fits the exact envelope and file bounds its reader uses.
        let mut end = self.state.append_offset;
        let mut captures = Vec::with_capacity(input.envelopes.len());
        let mut chain_prev = self.state.chain_prev;
        let mut capture_digest = Sha256::new();
        for envelope in &input.envelopes {
            let bytes = envelope.canonical_bytes().map_err(JournalError::Format)?;
            if bytes.len() as u64 > MAX_JOURNAL_ENVELOPE_BYTES {
                return Err(JournalError::Format(SaveError::Limit {
                    section: "journal",
                    kind: "byte-length",
                    value: bytes.len() as u64,
                    max: MAX_JOURNAL_ENVELOPE_BYTES,
                }));
            }
            let record = encode_capture(chain_prev, &bytes);
            chain_prev = hash_object(&record);
            capture_digest.update(&record);
            end = check_journal_length(end + 8 + record.len() as u64)?;
            captures.push(frame(&record));
        }
        let digest = Hash::from_bytes(&capture_digest.finish()).expect("SHA-256 is 32 bytes");
        let sequence = self.state.next_sequence;
        let fields = CommitFields {
            id,
            sequence,
            record_count: input.envelopes.len() as u64,
            digest,
            identities: &identities,
            position: &input.position,
            classification: input.classification,
            dependencies: &dependencies,
            frontier: &frontier,
            plan: &input.plan,
        };
        let commit_record = encode_commit(chain_prev, &fields);
        let commit_hash = hash_object(&commit_record);
        let framed = frame(&commit_record);
        end = check_journal_length(end + framed.len() as u64)?;
        self.resolve_tail()?;
        self.fault_pre(JournalFaultPoint::BeforeCaptures)?;
        // Keep the last committed offset until the barrier succeeds. A
        // capture-phase error leaves a truncatable tail on this handle.
        self.state.tail_resolved = false;
        for (index, capture) in captures.into_iter().enumerate() {
            self.append_bytes(&capture)
                .map_err(|source| JournalError::AbortedBeforeCommit { source })?;
            if index == 0 {
                self.fault_pre(JournalFaultPoint::MidCaptureWrite)?;
            }
        }
        self.fault_pre(JournalFaultPoint::CapturesWritten)?;
        self.needs_reconciliation = true;
        self.append_bytes(&framed)
            .map_err(|e| JournalError::AmbiguousCommit {
                id,
                stage: CommitStage::Write,
                source: e,
            })?;
        // (nov29audit PERSIST-07) The completed transaction's
        // durability barrier: ONE per transaction on the live
        // commit path; inside the re-anchor batch it is DEFERRED to
        // the batch's single pre-flip barrier
        // ([`Self::finish_batched_reanchor`]) — the successor is
        // inert until the flip, and the flip never names an
        // un-barriered file.
        if !self.reanchor_batch {
            self.sync_commit(id)?;
            self.fault_commit(JournalFaultPoint::AfterSync, id)?;
        }
        self.state.append_offset = end;
        self.state.tail_resolved = true;
        self.needs_reconciliation = false;

        // (nov29audit PERSIST-10) The record count is captured
        // before the move — the receipt below reports it after the
        // batch has left the input.
        let record_count = input.envelopes.len() as u64;
        let transaction = CommittedTransaction {
            id,
            sequence,
            record_count,
            digest,
            // The MOVE (the audit's fix): the staged batch and the
            // plan become the journal's committed state exactly once
            // — never deep-cloned.
            envelopes: std::mem::take(&mut input.envelopes),
            position: input.position,
            classification: input.classification,
            dependencies,
            frontier,
            plan: std::mem::take(&mut input.plan),
        };
        self.state
            .committed_index
            .insert(id, self.state.committed.len());
        self.state.committed.push(transaction);
        self.state.frontier_push(id);
        self.state.next_sequence += 1;
        self.state.chain_prev = commit_hash;
        self.acknowledged.insert(id);
        Ok(JournalReceipt {
            id,
            sequence,
            record_count,
            digest,
            classification: input.classification,
        })
    }

    /// Appends one validated, durable, reason-coded cancellation
    /// record (its own completed record — its own fsync). Suppression
    /// happens only here: a higher journal sequence alone never
    /// supersedes.
    pub fn append_cancellation(
        &mut self,
        target: TransactionId,
        reason: CancellationReason,
        detail: &[u8],
    ) -> Result<u64, JournalError> {
        if detail.len() as u64 > MAX_JOURNAL_DETAIL_BYTES {
            return Err(JournalError::Format(SaveError::Limit {
                section: "journal",
                kind: "detail-length",
                value: detail.len() as u64,
                max: MAX_JOURNAL_DETAIL_BYTES,
            }));
        }
        if self.needs_reconciliation {
            self.refresh_from_disk()?;
        }
        if !self.state.committed_index.contains_key(&target) {
            return Err(JournalError::UnknownTarget { id: target });
        }
        if self.state.canceled_ids.contains(&target) {
            return Err(JournalError::AlreadyCanceled { id: target });
        }
        self.resolve_tail()?;
        let sequence = self.state.next_sequence;
        let record = encode_cancellation(self.state.chain_prev, target, sequence, reason, detail);
        let record_hash = hash_object(&record);
        let framed = frame(&record);
        let end = check_journal_length(self.state.append_offset + framed.len() as u64)?;
        self.needs_reconciliation = true;
        self.append_bytes(&framed)
            .map_err(|e| JournalError::AmbiguousCommit {
                id: target,
                stage: CommitStage::Write,
                source: e,
            })?;
        // (nov29audit PERSIST-07) The cancellation record's barrier
        // follows the same policy as the transaction's: one per
        // record on the live path, deferred to the batch's single
        // pre-flip barrier inside the re-anchor batch.
        if !self.reanchor_batch {
            self.sync_commit(target)?;
        }
        self.state.append_offset = end;
        self.needs_reconciliation = false;
        self.state.canceled_ids.insert(target);
        self.state.cancellations.push(RecordedCancellation {
            sequence,
            target,
            reason,
            detail: detail.to_vec(),
        });
        self.state.next_sequence += 1;
        self.state.chain_prev = record_hash;
        Ok(sequence)
    }

    /// Reconciles an ambiguous append (§5.5.2 case 9): reread the
    /// file, verify, never guess. `Committed` recovers a valid
    /// actionable frame **without** fabricating a caller
    /// acknowledgment (the acknowledgment bit stays unset); the
    /// in-memory state is refreshed from the file either way, and
    /// any inert tail is resolved so a retry appends cleanly.
    pub fn reconcile_write(
        &mut self,
        attempted: &TransactionInput,
    ) -> Result<WriteReconciliation, JournalError> {
        let id = attempted.transaction_id().map_err(JournalError::Format)?;
        self.refresh_from_disk()?;
        if let Some(&index) = self.state.committed_index.get(&id) {
            let existing = &self.state.committed[index];
            // Identity equality is NOT effect equivalence: the
            // reread transaction satisfies the ATTEMPT only when its
            // consequential payload matches — a different payload
            // under the same identity is never the attempted
            // committed transaction (never a matching receipt, never
            // a silent retry).
            if envelope_payloads(&existing.envelopes).map_err(JournalError::Format)?
                != envelope_payloads(&attempted.envelopes).map_err(JournalError::Format)?
            {
                return Ok(WriteReconciliation::ConflictingPayload { id });
            }
            return Ok(WriteReconciliation::Committed {
                receipt: existing.receipt(),
            });
        }
        Ok(WriteReconciliation::NotCommitted)
    }

    /// The committed transactions, in journal-sequence order.
    pub fn transactions(&self) -> &[CommittedTransaction] {
        &self.state.committed
    }

    /// One committed transaction's source position, by identity —
    /// the committed-index lookup (O(log n), where the alternative is
    /// a linear scan of every committed transaction per queried id).
    /// `None` for an identity outside the committed set — the same
    /// absence a linear search of [`Self::transactions`] produces.
    pub fn transaction_position(&self, id: TransactionId) -> Option<SourcePosition> {
        let index = *self.state.committed_index.get(&id)?;
        Some(self.state.committed[index].position)
    }

    /// The validated cancellation records, in sequence order.
    pub fn cancellations(&self) -> &[RecordedCancellation] {
        &self.state.cancellations
    }

    /// (R07) The decoded committed history's estimated resident bytes
    /// — the in-memory T1 state THIS session holds, the largest
    /// per-identity bookkeeping surface: per committed transaction,
    /// the fixed `CommittedTransaction` skeleton, the COMPLETE
    /// envelopes (the fixed struct plus the sub-span and dependency
    /// heap), the plan bytes, the frontier entries, and the causal
    /// dependencies; per cancellation, the record plus its detail;
    /// plus the committed-index, canceled-id, and session
    /// acknowledgment lookups (the BTree node share amortized per
    /// entry). The CA-17 formula discipline throughout: an ESTIMATE
    /// (std's exact node occupancy is its own business), structurally
    /// testable — linear in the generation's committed transactions
    /// at fixed live obligations, bounded generationally by the
    /// rotation's retirement (the reopened journal decodes the
    /// smaller generation). The on-disk journal remains the
    /// authority; this state is the session's decoded view of it.
    pub fn decoded_residency_bytes(&self) -> u64 {
        const BTREE_ENTRY_OVERHEAD: u64 = 48;
        let envelope_fixed = std::mem::size_of::<ConsequenceEnvelope>() as u64;
        let span = std::mem::size_of::<ClassifiedSpan>() as u64;
        let id = std::mem::size_of::<ConsequenceId>() as u64;
        let mut total = 0;
        for transaction in &self.state.committed {
            total += std::mem::size_of::<CommittedTransaction>() as u64;
            for envelope in &transaction.envelopes {
                total += envelope_fixed
                    + envelope.sub_spans.capacity() as u64 * span
                    + envelope.dependencies.capacity() as u64 * id;
            }
            total += transaction.plan.capacity() as u64;
            total += transaction.frontier.capacity() as u64
                * std::mem::size_of::<FrontierEntry>() as u64;
            total += transaction.dependencies.capacity() as u64
                * std::mem::size_of::<TransactionId>() as u64;
        }
        for cancellation in &self.state.cancellations {
            total += std::mem::size_of::<RecordedCancellation>() as u64
                + cancellation.detail.capacity() as u64;
        }
        total += (std::mem::size_of::<TransactionId>() as u64
            + std::mem::size_of::<usize>() as u64
            + BTREE_ENTRY_OVERHEAD)
            * self.state.committed_index.len() as u64;
        total += (std::mem::size_of::<TransactionId>() as u64 + BTREE_ENTRY_OVERHEAD)
            * (self.state.canceled_ids.len() + self.acknowledged.len()) as u64;
        total
    }

    /// The observed trailing state (diagnostic truth — retained even
    /// after the tail was resolved by truncation).
    pub fn tail(&self) -> TailState {
        self.state.observed_tail
    }

    pub fn next_sequence(&self) -> u64 {
        self.state.next_sequence
    }

    pub fn is_committed(&self, id: TransactionId) -> bool {
        self.state.committed_index.contains_key(&id)
    }

    pub fn is_canceled(&self, id: TransactionId) -> bool {
        self.state.canceled_ids.contains(&id)
    }

    /// The supersession rule: actionable iff committed and not
    /// canceled — a later journal sequence alone never suppresses.
    pub fn is_actionable(&self, id: TransactionId) -> bool {
        self.is_committed(id) && !self.is_canceled(id)
    }

    /// The four-state durability view of one transaction. The journal
    /// never returns `ConfirmedT3` (the pipeline establishes it from
    /// verified chain inclusion); a reloaded journal reports at most
    /// `Committed` — acknowledgments are this-session events only.
    /// An aborted attempt leaves no durable trace of its transaction
    /// identity (reconciliation classifies it `NotCommitted`); the
    /// `Readable` state of its capture frames is visible per
    /// consequence identity via [`Self::identity_status`] (hidden
    /// for its O(committed × envelopes) scan cost — see that
    /// method's note).
    pub fn transaction_status(&self, id: TransactionId) -> Option<TransactionDurability> {
        if self.state.committed_index.contains_key(&id) {
            if self.acknowledged.contains(&id) {
                Some(TransactionDurability::AcknowledgedT1)
            } else {
                Some(TransactionDurability::Committed)
            }
        } else {
            None
        }
    }

    /// The four-state durability view of one consequence identity —
    /// the pipeline's per-key view. `Readable` reports capture frames
    /// that exist and parse in the inert tail (an aborted attempt —
    /// never actionable); committed identities report the state of
    /// their containing transaction.
    ///
    /// (nov29audit PERSIST-08) **Hidden for cost — one call is a
    /// scan:** every committed transaction × every envelope, in
    /// journal-sequence order, per queried identity. A miss — or a
    /// hit on the newest transaction, the last in sequence order —
    /// touches every envelope: O(committed × envelopes), linear in
    /// the journal's whole history per query (measured at the audit
    /// base: 4,096 envelope touches and a ~46 µs median for ONE
    /// query over 256 committed transactions × 16 envelopes, ~139×
    /// the indexed lookup; the full A/B is recorded in the na12 lane
    /// report). The indexed per-key path is the `TransactionId`
    /// family — [`Self::transaction_position`],
    /// [`Self::is_committed`], [`Self::transaction_status`] — over
    /// the committed index, and a caller that submitted a
    /// transaction already holds the id its identities derive
    /// ([`TransactionInput::transaction_id`]). No production caller
    /// exists today; if a real per-key consumer appears, earn an
    /// identity → transaction index at the admission sites rather
    /// than scaling this scan.
    #[doc(hidden)]
    pub fn identity_status(&self, identity: ConsequenceId) -> Option<TransactionDurability> {
        for transaction in &self.state.committed {
            if transaction
                .envelopes
                .iter()
                .any(|envelope| envelope.id == identity)
            {
                return if self.acknowledged.contains(&transaction.id) {
                    Some(TransactionDurability::AcknowledgedT1)
                } else {
                    Some(TransactionDurability::Committed)
                };
            }
        }
        if self.state.inert_ids.contains(&identity) {
            Some(TransactionDurability::Readable)
        } else {
            None
        }
    }

    /// Whether **this session's** caller received a receipt for the
    /// transaction (never persisted; never claimed for prior
    /// sessions).
    pub fn acknowledged_this_session(&self, id: TransactionId) -> bool {
        self.acknowledged.contains(&id)
    }

    /// What `Accepted`-equivalent durability this platform's journal
    /// fsync establishes (the medium's honest tier boundary —
    /// Windows carries the process-crash tier, never presented as
    /// power-loss durability).
    pub fn sync_tier(&self) -> SyncTier {
        self.platform_tier
    }

    /// Successful durability barriers, including creation, ordinary commits
    /// and cancellations, and any barrier required to resolve an ambiguous write.
    pub fn sync_count(&self) -> u64 {
        self.sync_count
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    // ---------------------------------------------------------- internals

    /// Appends at the current end of file: the explicit seek keeps
    /// the full-write-access handle (required for `set_len` and the
    /// sync barrier on Windows) at append semantics — every write of
    /// this append-only format lands at the end under the single
    /// writer's sidecar lock.
    fn append_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.seek(SeekFrom::End(0))?;
        self.file.write_all(bytes)
    }

    fn refresh_from_disk(&mut self) -> Result<(), JournalError> {
        // (P3-L5) The reread STREAMS (the header probe plus the
        // framed walk — the file never lands in memory); the
        // classification and every refusal surface are the
        // whole-file shape's, pinned by the differential oracle.
        let state = self.classify_current()?;
        // A complete frame may be visible in the OS cache after a failed
        // flush. A fresh successful barrier is required before exposing it.
        if self.needs_reconciliation {
            self.sync()
                .map_err(|e| io_err("sync reconciled journal", &self.path, e))?;
        }
        self.state = state;
        self.resolve_tail()?;
        self.needs_reconciliation = false;
        Ok(())
    }

    /// (PERSIST-03) The read-only classification of the journal's
    /// CURRENT bytes — the validation boundary's required reread:
    /// the same streaming walk the open and the ambiguous-write
    /// refresh use ([`Self::refresh_from_disk`]'s classification
    /// half, extracted verbatim), WITHOUT the refresh's barrier,
    /// tail truncation, or adoption into the live state. A pure
    /// observation of the file as it stands: an inert tail is
    /// reported in the returned state's `observed_tail` (never
    /// resolved here), and the caller decides what to do with the
    /// truth. The walk counts into
    /// [`CLASSIFIED_BYTES_TOTAL`](crate::journal::CLASSIFIED_BYTES_TOTAL)
    /// like every classification.
    fn classify_current(&self) -> Result<JournalState, JournalError> {
        let mut reader = FrameReader::open(&self.path)?;
        match self.binding {
            Some((founding, root_id)) => {
                strict_bound_state_streaming(&mut reader, &founding, &root_id)
            }
            None => match read_header(&reader.read_probe(LEGACY_HEADER_PROBE_LEN)?)? {
                HeaderState::Valid { header_hash } => {
                    classify_legacy_streaming(&mut reader, header_hash)
                }
                _ => Err(JournalError::CorruptHeader {
                    detail: "an open journal lost its complete header".into(),
                }),
            },
        }
    }

    /// (PERSIST-03) The immutable committed-identity frontier of THIS
    /// journal generation — the shared append-only segment and the
    /// prefix a capture names. **The explicit validation boundary**
    /// (the capture path's contract, replacing the pre-PERSIST-03
    /// whole-file `scan_file` per capture): the live state is served
    /// ONLY when the file agrees with it — the journal's own
    /// verified end (`append_offset`) equals the file's current
    /// length AND no ambiguous write is outstanding
    /// (`needs_reconciliation` clear). Otherwise the REQUIRED REREAD
    /// runs: a read-only `Self::classify_current` whose classified
    /// truth backs the frontier (exactly the bytes the old scan
    /// would have read — an ambiguous-commit window's possibly
    /// present frame is included, a foreign truncation's absence is
    /// reproduced, a mid-frame cut fails closed), never adopted into
    /// the live state and never mutating the file. The fast path
    /// costs one `stat` — zero classifications; the reread costs one
    /// classification (measured by
    /// [`classified_bytes_total`]).
    ///
    /// The pointer resolution, the authority gate, and the
    /// generation agreement (the live journal must BE the
    /// pointer-selected active generation) live one level up, at the
    /// crossing's `committed_frontier` — this method trusts its
    /// caller to have validated those.
    pub fn committed_frontier(&self) -> Result<JournalFrontier, JournalError> {
        let file_len = fs::metadata(&self.path)
            .map_err(|e| io_err("stat journal", &self.path, e))?
            .len();
        if self.needs_reconciliation || file_len != self.state.append_offset {
            // THE REQUIRED REREAD: the file disagrees with the live
            // state's verified end, or an ambiguous write may have
            // reached disk — observe the file's own truth, read-only.
            let state = self.classify_current()?;
            return Ok(JournalFrontier {
                head: state.frontier_head,
                count: state.frontier_count,
                generation: Arc::clone(&self.frontier_generation),
            });
        }
        Ok(JournalFrontier {
            head: self.state.frontier_head.clone(),
            count: self.state.frontier_count,
            generation: Arc::clone(&self.frontier_generation),
        })
    }

    fn sync_commit(&mut self, id: TransactionId) -> Result<(), JournalError> {
        let barrier = match &self.fault {
            Some(control) => control.check(JournalFaultPoint::CommitWritten),
            None => Ok(()),
        };
        barrier
            .and_then(|()| self.sync())
            .map_err(|source| JournalError::AmbiguousCommit {
                id,
                stage: CommitStage::Sync,
                source,
            })
    }

    /// (nov29audit PERSIST-07) THE BATCHED RE-ANCHOR MODE —
    /// crate-private, for the rotation's successor construction
    /// only: while active, [`Self::append_transaction`] and
    /// [`Self::append_cancellation`] defer their per-record
    /// durability barrier to the batch's ONE pre-flip barrier
    /// ([`Self::finish_batched_reanchor`]). The mode changes the
    /// fsync POLICY and nothing else — the framing, the record
    /// order, the in-memory state transitions, and the capture-phase
    /// fault windows are byte-for-byte the live path's, so the
    /// successor file a valid rotation produces is identical to the
    /// per-record-barrier path's (the differential witness pins
    /// this). The successor is inert until the pointer flip, and
    /// the flip never names an un-barriered file: a death inside
    /// the batch leaves the pointer naming the legacy journal (a
    /// superset) and a partial or complete-but-inert successor the
    /// scan refuses or recovers correctly — never a silent
    /// corruption.
    pub(crate) fn begin_batched_reanchor(&mut self) {
        self.reanchor_batch = true;
    }

    /// (nov29audit PERSIST-07) The re-anchor batch's ONE durability
    /// barrier — the single fsync before the successor may be
    /// verified and flipped onto. A no-op when no batch is active;
    /// an I/O failure propagates typed (the rotation refuses with
    /// nothing flipped — the caller stays on the legacy journal,
    /// exactly like every other pre-flip failure).
    pub(crate) fn finish_batched_reanchor(&mut self) -> Result<(), JournalError> {
        if !self.reanchor_batch {
            return Ok(());
        }
        self.reanchor_batch = false;
        self.sync()
            .map_err(|e| io_err("sync re-anchor batch", &self.path, e))
    }

    #[cfg(test)]
    pub(crate) fn use_handle_for_next_sync(&mut self, handle: File) {
        self.next_sync_handle = Some(handle);
    }

    fn sync(&mut self) -> io::Result<()> {
        #[cfg(test)]
        let next = self.next_sync_handle.take();
        #[cfg(test)]
        let file = next.as_ref().unwrap_or(&self.file);
        #[cfg(not(test))]
        let file = &self.file;
        file.sync_all().map(|()| {
            self.sync_count += 1;
            #[cfg(test)]
            if let Ok(mut census) = SYNC_CENSUS.lock() {
                match census.iter_mut().find(|(path, _)| *path == self.path) {
                    Some(entry) => entry.1 += 1,
                    None => census.push((self.path.clone(), 1)),
                }
            }
        })
    }

    /// Truncates an unresolved inert tail to the last valid boundary
    /// (idempotent; committed history is never touched).
    fn resolve_tail(&mut self) -> Result<(), JournalError> {
        if self.state.tail_resolved {
            return Ok(());
        }
        self.file
            .set_len(self.state.append_offset)
            .map_err(|e| io_err("truncate inert tail", &self.path, e))?;
        self.state.tail_resolved = true;
        Ok(())
    }

    /// A pre-commit fault: an injected failure is a clean
    /// capture-phase abort (nothing actionable written, retry-safe).
    fn fault_pre(&self, point: JournalFaultPoint) -> Result<(), JournalError> {
        match &self.fault {
            Some(control) => control
                .check(point)
                .map_err(|source| JournalError::AbortedBeforeCommit { source }),
            None => Ok(()),
        }
    }

    /// A commit-phase fault: an injected failure is the ambiguous
    /// commit outcome (reconcile — never guess, never fabricate).
    fn fault_commit(
        &self,
        point: JournalFaultPoint,
        id: TransactionId,
    ) -> Result<(), JournalError> {
        match &self.fault {
            Some(control) => control
                .check(point)
                .map_err(|source| JournalError::AmbiguousCommit {
                    id,
                    stage: CommitStage::Sync,
                    source,
                }),
            None => Ok(()),
        }
    }
}

/// (V2-W F4, F4-R7) The nonforgeable, lifetime-bound publication
/// permit: proof that a journal root's EXCLUSIVE SIDECAR LOCK is
/// held for the permit's lifetime. Constructible ONLY inside this
/// crate — from a live journal handle's own held sidecar lock (the
/// unrotated crossing's no-reacquisition path: its active journal
/// IS the root), or from the explicitly held publication lock (the
/// rotated crossing and the standalone route). The reclamation plan
/// publication core requires it: no caller can reach the plan append
/// without proving the serialization boundary the production
/// rotation honors (the same root lock across its flip).
pub struct PublicationPermit<'a> {
    locked_root: PathBuf,
    _root_lock: &'a File,
}

impl<'a> PublicationPermit<'a> {
    /// The location of the locked root (the publication core's
    /// agreement check against its own journal root — a permit for a
    /// different root never authorizes this publication).
    pub fn locked_root(&self) -> &Path {
        &self.locked_root
    }
}

/// (V2-W F4, F4-R7) The explicitly held root publication lock — the
/// serialization boundary acquired by
/// [`hold_publication_lock`]. The guard owns the lock file (the
/// release is the drop); the lifetime-bound permit borrows it.
pub struct PublicationLockGuard {
    lock: File,
    root: PathBuf,
}

impl PublicationLockGuard {
    /// The lifetime-bound permit borrowing THIS held lock.
    pub fn permit(&self) -> PublicationPermit<'_> {
        PublicationPermit {
            locked_root: self.root.clone(),
            _root_lock: &self.lock,
        }
    }
}

/// (V2-W F4, F4-R7) Acquires the journal root's exclusive sidecar
/// lock — the publication serialization boundary (the same lock a
/// concurrent rotation honors; a live unrotated crossing holds it
/// through its own active-journal handle until release or timeout). The offline/standalone publication policy: the
/// provider-neutral plan publication is legal ONLY under this held
/// lock — never merely from possessing a bound root's path.
pub fn hold_publication_lock(path: &Path) -> Result<PublicationLockGuard, JournalError> {
    Ok(PublicationLockGuard {
        lock: open_lock_file(path)?,
        root: path.to_path_buf(),
    })
}

const LOCK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// Atomic serialization for bound-journal creation. The gate covers only
/// the sidecar existence snapshot and lock acquisition, closing the
/// sidecar-create→try_lock window before any data-file work. Stale gates
/// are never removed automatically: every acquisition shares one bounded
/// timeout, and recovery requires an explicit owner action after confirming
/// that no creator is live. Journal evidence is never rewritten.
struct CreationGate {
    path: PathBuf,
    armed: bool,
}

impl CreationGate {
    fn path(path: &Path) -> PathBuf {
        let mut name = path
            .file_name()
            .map(std::ffi::OsStr::to_os_string)
            .unwrap_or_else(|| std::ffi::OsString::from("journal"));
        name.push(".creating");
        path.with_file_name(name)
    }

    fn acquire(path: &Path, deadline: std::time::Instant) -> Result<Self, JournalError> {
        use std::time::{Duration, Instant};

        let gate = Self::path(path);
        loop {
            match fs::create_dir(&gate) {
                Ok(()) => {
                    return Ok(Self {
                        path: gate,
                        armed: true,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    #[cfg(feature = "crash-test-seams")]
                    creation_gap_seam::note_creation_gate_contended();
                    let now = Instant::now();
                    if now >= deadline {
                        return Err(JournalError::Busy { path: gate });
                    }
                    std::thread::sleep((deadline - now).min(Duration::from_millis(10)));
                }
                Err(error) => return Err(io_err("create journal creation gate", &gate, error)),
            }
        }
    }

    fn release(mut self) -> Result<(), JournalError> {
        // Do not retry a failed removal: the error is returned and the stale
        // gate makes the next acquisition fail closed.
        self.armed = false;
        fs::remove_dir(&self.path)
            .map_err(|error| io_err("remove journal creation gate", &self.path, error))
    }
}

impl Drop for CreationGate {
    fn drop(&mut self) {
        if self.armed {
            // Unwind cleanup only. Explicit release reports removal errors;
            // a stale gate is safer than silently retrying or deleting evidence.
            let _ = fs::remove_dir(&self.path);
        }
    }
}

fn creation_gate_dual_error(
    path: &Path,
    primary: JournalError,
    cleanup: JournalError,
) -> JournalError {
    let kind = match &primary {
        JournalError::Busy { .. } => io::ErrorKind::WouldBlock,
        JournalError::Io { source, .. } => source.kind(),
        _ => io::ErrorKind::Other,
    };
    let source = io::Error::new(kind, CreationGateDualError { primary, cleanup });
    JournalError::Io {
        op: CREATION_GATE_DUAL_OP,
        path: path.display().to_string(),
        source,
    }
}

/// (R11-A) Whether the sidecar lock file exists at the path (the
/// prior-journal-life evidence: created once, never unlinked — its
/// presence with no data file means a journal was removed).
fn sidecar_lock_exists(path: &Path) -> bool {
    let mut name = match path.file_name() {
        Some(name) => name.to_os_string(),
        None => return false,
    };
    name.push(".lock");
    path.with_file_name(name).exists()
}

/// Waits up to two seconds for a short handoff before returning
/// [`JournalError::Busy`]. Closing the handle releases the lock.
pub fn open_lock_file(path: &Path) -> Result<File, JournalError> {
    open_lock_file_until(path, std::time::Instant::now() + LOCK_TIMEOUT)
}

// Bound creation spends the same wait budget on the gate and the sidecar.
fn open_lock_file_until(path: &Path, deadline: std::time::Instant) -> Result<File, JournalError> {
    let mut name = path
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_else(|| std::ffi::OsString::from("journal"));
    name.push(".lock");
    let lock = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path.with_file_name(name))
        .map_err(|e| io_err("open journal lock", path, e))?;
    use std::fs::TryLockError;
    use std::time::{Duration, Instant};

    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::Error(source)) => return Err(io_err("lock journal", path, source)),
            Err(TryLockError::WouldBlock) => {
                // (PERSIST-RACE) The deterministic interleaving
                // seam's lock-contention report — this attempt's
                // sidecar-lock attempt found the lock held (a live
                // creator holds the serialization boundary),
                // recorded for a competitor-armed thread. Test-only
                // (feature-gated); a no-op in every production
                // build.
                #[cfg(feature = "crash-test-seams")]
                creation_gap_seam::note_lock_contended();
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(JournalError::Busy {
                        path: path.to_owned(),
                    });
                }
                std::thread::sleep(remaining.min(Duration::from_millis(10)));
            }
        }
    }
}

/// Test-only (the RMD-03/T2-B compile-time isolation pattern, the
/// ARM_RECLAIM precedent): the deterministic interleaving control
/// for the bound-journal bootstrap's create→header-publication gap
/// (PERSIST-RACE, 2026-12-12) — the window two independent CI runs
/// hit as a flaky corruption-typed refusal (PR #257 run 49014696810
/// and PR #260 run 49033827799, both the Windows g1 leg's
/// `the_concurrent_creation_is_race_safe`). A flaky-only witness is
/// not acceptable evidence for a window this narrow, so the seam
/// parks the creating thread deterministically INSIDE the gap
/// (creation ownership obtained, the bound header not yet
/// published) and passively reports the competing attempt's first
/// progress at the serialization boundary — letting the controlling
/// test hold the creator's release until the competitor has
/// actually reached the boundary, forcing the exact interleaving
/// the CI flake hit by luck (the racy ordering: the competitor's
/// admission read lands while the creator is still mid-gap) and
/// its fixed counterpart (the serialized ordering: the competitor's
/// first lock attempt finds the live creator's lock held).
///
/// The park and the progress hooks are MODE-SELECTED and
/// THREAD-LOCAL: a creator-armed thread parks once right after
/// obtaining creation ownership; a competitor-armed thread's
/// boundary events — its admission read completing, its first
/// sidecar-lock attempt finding the lock held — are recorded into
/// the scenario (first event wins). No armed thread ever blocks the
/// protocol itself: the competitor runs to completion on its own,
/// so the orchestration is deadlock-free in both the racy and the
/// fixed orderings.
///
/// (The PERSIST-11 lesson) THE ARMING IS THREAD-LOCAL: a
/// process-global arm sabotages every parallel test in the same
/// binary that creates a bound journal (the racing-seal incident's
/// exact shape). Only the thread that armed the seam parks or
/// reports; every other thread's creation proceeds untouched (the
/// thread-locality witness pins this). The handshake channel is
/// single-scenario: [`begin_scenario`] resets it, and the battery's
/// seam tests serialize themselves against each other (a test-file
/// mutex), so only one scenario is ever active.
///
/// COMPILE-TIME ISOLATED: exists ONLY under engine-persist's
/// `crash-test-seams` feature (forwarded from engine-slice's, which
/// the heavy shard's battery enables) — the production build
/// carries neither the arm nor the pause nor the progress hooks
/// (the CI's feature-disabled artifact check nm-verifies the
/// absence).
#[cfg(feature = "crash-test-seams")]
#[doc(hidden)]
pub mod creation_gap_seam {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, Instant};

    /// Every park's bound: a wedged or broken test fails on its own
    /// asserts; no armed thread ever waits forever.
    const CAP: Duration = Duration::from_secs(30);

    /// The arming modes — what THIS thread's attempt is in the
    /// controlled interleaving.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        /// The creating attempt parked before sidecar creation.
        CreatorBeforeSidecar,
        /// The creating attempt: parks once immediately after
        /// obtaining creation ownership (the data file created, the
        /// bound header not yet written).
        Creator,
        /// The competing attempt: its serialization-boundary events
        /// are reported into the scenario.
        Competitor,
    }

    thread_local! {
        /// The arming — set on THIS thread before the attempt whose
        /// interleaving the test controls.
        static ARMED: Cell<Option<Mode>> = const { Cell::new(None) };
    }

    /// The single-scenario handshake channel (the creator's park
    /// plus the competitor's first boundary event; the controlling
    /// test and the two armed threads are its only touchers — see
    /// the module doc's serialization contract).
    static HANDSHAKE: Mutex<Handshake> = Mutex::new(Handshake {
        creator_parked: false,
        creator_released: false,
        competitor_progress: None,
    });
    static SIGNAL: Condvar = Condvar::new();

    /// How many threads have actually parked (the thread-locality
    /// witness's oracle: exactly the armed thread, never a
    /// bystander).
    static PARKS: AtomicU32 = AtomicU32::new(0);

    struct Handshake {
        creator_parked: bool,
        creator_released: bool,
        competitor_progress: Option<CompetitorProgress>,
    }

    /// The competing attempt's first observable progress at the
    /// serialization boundary (first event wins).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum CompetitorProgress {
        /// Its admission read completed — the header state the
        /// competitor observed on the journal file.
        HeaderRead(ObservedHeader),
        /// Its sidecar-lock attempt found the lock held — a live
        /// creator holds the serialization boundary.
        LockContended,
        /// Its creation-gate attempt found the atomic gate held before
        /// any sidecar became visible.
        CreationGateContended,
    }

    /// The header state a competing attempt's admission read
    /// observed.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum ObservedHeader {
        /// An empty (zero-byte) file — the mid-creation state in
        /// the racy ordering, preserved evidence in any other.
        Fresh,
        /// A torn bound-header prefix.
        Torn,
        /// The complete expected header.
        Matching,
        /// A malformed, foreign, or mismatched header (the typed
        /// refusal preceded the classification).
        Refused,
    }

    /// Opens a fresh handshake scenario: resets the channels. The
    /// controlling test calls this BEFORE spawning either attempt
    /// (and holds the battery's seam serializer across the whole
    /// scenario — only one scenario is ever active).
    pub fn begin_scenario() {
        let mut handshake = HANDSHAKE.lock().unwrap();
        *handshake = Handshake {
            creator_parked: false,
            creator_released: false,
            competitor_progress: None,
        };
    }

    /// Arms the calling thread as the scenario's CREATING attempt —
    /// the creating thread's first action.
    pub fn arm_creator() {
        ARMED.with(|armed| armed.set(Some(Mode::Creator)));
    }

    /// Arms the calling thread to park before sidecar creation,
    /// independently of the original post-data-create/header arm.
    pub fn arm_creator_before_sidecar() {
        ARMED.with(|armed| armed.set(Some(Mode::CreatorBeforeSidecar)));
    }

    /// Arms the calling thread as the scenario's COMPETING attempt —
    /// the competing thread's first action.
    pub fn arm_competitor() {
        ARMED.with(|armed| armed.set(Some(Mode::Competitor)));
    }

    /// Blocks until the creator-armed thread parks inside the gap
    /// (panics with the honest message if it never does — a moved or
    /// broken seam, or an attempt that failed before the gap).
    pub fn wait_creator_parked() {
        let mut handshake = HANDSHAKE.lock().unwrap();
        let deadline = Instant::now() + CAP;
        while !handshake.creator_parked {
            let now = Instant::now();
            if now >= deadline {
                panic!("the creating thread never parked at the creation-gap seam");
            }
            let (guard, _) = SIGNAL.wait_timeout(handshake, deadline - now).unwrap();
            handshake = guard;
        }
    }

    /// Blocks until the competitor-armed thread reports its first
    /// serialization-boundary progress, and returns it (the same
    /// honest panic if it never does — an attempt that failed
    /// before the boundary).
    pub fn wait_competitor_progress() -> CompetitorProgress {
        let mut handshake = HANDSHAKE.lock().unwrap();
        let deadline = Instant::now() + CAP;
        while handshake.competitor_progress.is_none() {
            let now = Instant::now();
            if now >= deadline {
                panic!("the competing thread never reported boundary progress");
            }
            let (guard, _) = SIGNAL.wait_timeout(handshake, deadline - now).unwrap();
            handshake = guard;
        }
        handshake.competitor_progress.unwrap()
    }

    /// Releases the parked creator (the bound header's publication
    /// proceeds) — only AFTER the competitor's boundary progress:
    /// that ordering is what forces the interleaving.
    pub fn release_creator() {
        let mut handshake = HANDSHAKE.lock().unwrap();
        handshake.creator_released = true;
        SIGNAL.notify_all();
    }

    /// The total park count (the thread-locality witness's oracle).
    pub fn park_count() -> u32 {
        PARKS.load(Ordering::SeqCst)
    }

    fn park() {
        ARMED.with(|armed| armed.set(None));
        PARKS.fetch_add(1, Ordering::SeqCst);
        let mut handshake = HANDSHAKE.lock().unwrap();
        handshake.creator_parked = true;
        SIGNAL.notify_all();
        let deadline = Instant::now() + CAP;
        while !handshake.creator_released {
            let now = Instant::now();
            if now >= deadline {
                return;
            }
            let (guard, _) = SIGNAL.wait_timeout(handshake, deadline - now).unwrap();
            handshake = guard;
        }
    }

    /// Parks the original post-data-create/header-gap creator. This arm is
    /// independent of the pre-sidecar arm, so one cannot displace the other.
    pub(crate) fn pause_creator() {
        if ARMED.with(|armed| armed.get()) != Some(Mode::Creator) {
            return;
        }
        park();
    }

    /// Parks the creator after creation-gate acquisition but before
    /// sidecar existence is inspected or the sidecar is created.
    pub(crate) fn pause_creator_before_sidecar() {
        if ARMED.with(|armed| armed.get()) != Some(Mode::CreatorBeforeSidecar) {
            return;
        }
        park();
    }

    /// The competitor's lock-contention report (engine-internal):
    /// records the first boundary event when THIS thread armed the
    /// competitor mode and its sidecar-lock attempt found the lock
    /// held.
    pub(crate) fn note_lock_contended() {
        if ARMED.with(|armed| armed.get()) != Some(Mode::Competitor) {
            return;
        }
        let mut handshake = HANDSHAKE.lock().unwrap();
        if handshake.competitor_progress.is_none() {
            handshake.competitor_progress = Some(CompetitorProgress::LockContended);
        }
        SIGNAL.notify_all();
    }

    /// Records the competitor's first creation-gate contention before
    /// any sidecar becomes visible (engine-internal).
    pub(crate) fn note_creation_gate_contended() {
        if ARMED.with(|armed| armed.get()) != Some(Mode::Competitor) {
            return;
        }
        let mut handshake = HANDSHAKE.lock().unwrap();
        if handshake.competitor_progress.is_none() {
            handshake.competitor_progress = Some(CompetitorProgress::CreationGateContended);
        }
        SIGNAL.notify_all();
    }

    /// The competitor's admission-read report (engine-internal):
    /// records the header state THIS competitor-armed thread's
    /// admission read observed (first event wins).
    pub(crate) fn note_header_read(observed: ObservedHeader) {
        if ARMED.with(|armed| armed.get()) != Some(Mode::Competitor) {
            return;
        }
        let mut handshake = HANDSHAKE.lock().unwrap();
        if handshake.competitor_progress.is_none() {
            handshake.competitor_progress = Some(CompetitorProgress::HeaderRead(observed));
        }
        SIGNAL.notify_all();
    }
}

fn platform_tier() -> SyncTier {
    if cfg!(windows) {
        SyncTier::ProcessCrashOnly
    } else {
        SyncTier::FullPosixSequence
    }
}

pub(crate) fn io_err(op: &'static str, path: &Path, source: io::Error) -> JournalError {
    JournalError::Io {
        op,
        path: path.display().to_string(),
        source,
    }
}

/// The Unix parent-directory sync after creation (std exposes no
/// Windows directory flush — the tier carries the limitation).
#[cfg(unix)]
pub(crate) fn sync_parent_dir(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    File::open(parent)?.sync_all()
}

#[cfg(not(unix))]
pub(crate) fn sync_parent_dir(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
pub(crate) use tests::hash_stream_alloc_seam::PeakAllocScope;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consequence::{AwardCheckpoint, Coverage, OccurrenceSpan};
    use crate::envelope::{ClassifiedSpan, CounterValues, SignalLane, SourceBaseline};
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let seq = SEQ.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir()
                .join(format!("s7-j3-unit-{}-{label}-{seq}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create test root");
            TestDir(path)
        }

        fn journal(&self) -> PathBuf {
            self.0.join("journal.t1")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn tx_input(index: u64) -> TransactionInput {
        let identity = ConsequenceId::new(1, index, 1);
        let envelope = ConsequenceEnvelope::capture(
            identity,
            vec![ClassifiedSpan {
                span: OccurrenceSpan::new(2 * (index - 1), 2 * index).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            SignalLane::Captured,
            CounterValues::default(),
            SourceBaseline {
                counters: CounterValues::default(),
                award: AwardCheckpoint {
                    durable: Coverage::new(),
                    provisional: Coverage::new(),
                },
            },
            SourcePosition {
                head: None,
                tick: 100 + index,
            },
        )
        .unwrap();
        TransactionInput {
            envelopes: vec![envelope],
            position: SourcePosition {
                head: None,
                tick: 100 + index,
            },
            classification: DurabilityClass::DurableEligible,
            dependencies: Vec::new(),
            frontier: vec![FrontierEntry {
                region: 1,
                episode: index,
            }],
            plan: format!("plan-{index}").into_bytes(),
        }
    }

    /// The lane-conflict shape: the same identity, span,
    /// classification, plan, position, and baseline — the same
    /// content-blind `TransactionId` inputs — under a different
    /// valid uniform signal lane (+2 pending vs +2 captured).
    fn lane_input(lane: SignalLane) -> TransactionInput {
        let identity = ConsequenceId::new(1, 1, 1);
        let envelope = ConsequenceEnvelope::capture(
            identity,
            vec![ClassifiedSpan {
                span: OccurrenceSpan::new(0, 2).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            lane,
            CounterValues::default(),
            SourceBaseline {
                counters: CounterValues::default(),
                award: AwardCheckpoint {
                    durable: Coverage::new(),
                    provisional: Coverage::new(),
                },
            },
            SourcePosition {
                head: None,
                tick: 101,
            },
        )
        .unwrap();
        TransactionInput {
            envelopes: vec![envelope],
            position: SourcePosition {
                head: None,
                tick: 101,
            },
            classification: DurabilityClass::DurableEligible,
            dependencies: Vec::new(),
            frontier: vec![FrontierEntry {
                region: 1,
                episode: 1,
            }],
            plan: b"plan-lane-conflict".to_vec(),
        }
    }

    fn faulted(path: &Path, point: JournalFaultPoint) -> Result<T1Journal, JournalError> {
        T1Journal::open_with(
            path,
            Some(JournalFaultControl::new().arm(point, FaultAction::InjectError)),
        )
    }

    // ------------------------------------------------------------ basics

    #[test]
    fn open_creates_header_and_scans_clean() {
        let dir = TestDir::new("create");
        let path = dir.journal();
        let journal = T1Journal::open(&path).unwrap();
        assert!(path.exists());
        assert_eq!(journal.transactions().len(), 0);
        assert_eq!(journal.tail(), TailState::Clean);
        assert_eq!(journal.next_sequence(), 1);
        assert_eq!(journal.sync_count(), 1, "the creation barrier");
        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.tail, TailState::Clean);
        assert!(scan.committed.is_empty());
    }

    #[test]
    fn append_and_rescan_round_trips_transactions() {
        let dir = TestDir::new("round-trip");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let mut receipts = Vec::new();
        for index in 1..=3u64 {
            let receipt = journal.append_transaction(&mut tx_input(index)).unwrap();
            assert_eq!(receipt.sequence, index);
            receipts.push(receipt);
        }
        assert_eq!(journal.sync_count(), 1 + 3, "one fsync per transaction");

        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.tail, TailState::Clean);
        assert_eq!(scan.committed.len(), 3);
        for (transaction, receipt) in scan.committed.iter().zip(&receipts) {
            assert_eq!(transaction.id, receipt.id);
            assert_eq!(transaction.sequence, receipt.sequence);
            assert_eq!(transaction.record_count, receipt.record_count);
            assert_eq!(transaction.digest, receipt.digest);
            assert_eq!(
                transaction.envelopes,
                tx_input(transaction.sequence).envelopes
            );
            assert_eq!(transaction.plan, tx_input(transaction.sequence).plan);
        }
        // Byte-identical re-scan (repeated recovery is stable).
        let again = T1Journal::scan_file(&path).unwrap();
        assert_eq!(again, scan);
    }

    /// (depelim E-3, the SHA-256 implementation swap) The
    /// journal-chain digest witness: the chain's three digest
    /// surfaces — the transaction identity (the one-shot content
    /// hash over the stable identity material), the per-group
    /// capture digest sealed in each commit record, and the
    /// whole-file journal hash — pinned to the hex vectors
    /// measured from the sha2-crate path at the lane base 1dfadd8
    /// (capture run twice, byte-identical). The engine-core
    /// sha256 reuse must reproduce every vector byte for byte; the
    /// rescan below additionally re-derives each group digest
    /// through the recovery walk, so a divergence in either the
    /// write path or the verify path fails closed here before any
    /// count pin moves.
    #[test]
    fn the_journal_chain_digests_match_the_sha2_base_vectors() {
        // The pinned sha2 vectors (base 1dfadd8, 2026-12-06): one
        // (identity, group digest) pair per committed transaction,
        // then the whole-file hash and length.
        const PINNED_IDS: [&str; 3] = [
            "3baffaabb170f8fa547a569bffda33c6d2ea1a8e1b79e77dffe3627e0a3f1cb5",
            "892980673d3aafcf1c42e3ac337522735e2bcb8bfbd755596d12dd498fcb81f4",
            "b3b71709f955d851b59060b1e4c5c1b61757acb9aee45002f7f9d822e2b667ff",
        ];
        const PINNED_GROUP_DIGESTS: [&str; 3] = [
            "14867af3ec3e2c052a8de2a7ce2acab7105b392722bcda7286d66aad48713ec2",
            "bc6d04af92d661fdcf42912511068eefcb5a7443d18bfe77a31ede85905ca335",
            "0c877280e02c9d3edcd44629b7f74ccf3912beea38f18b51ffd556d5f833f166",
        ];
        const PINNED_FILE_HASH: &str =
            "5af3acd3ac22f1fb46dd170f71f9407c07a834e337f06b0f1828727a87442444";
        const PINNED_FILE_LEN: u64 = 1799;

        let dir = TestDir::new("sha-swap-witness");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        for index in 1..=3u64 {
            journal.append_transaction(&mut tx_input(index)).unwrap();
        }
        // The rescan re-derives every group digest through the
        // recovery walk and fails closed on any mismatch with what
        // the append path sealed, before the vector assertions.
        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.committed.len(), PINNED_IDS.len());
        for (slot, transaction) in scan.committed.iter().enumerate() {
            assert_eq!(transaction.sequence, slot as u64 + 1);
            assert_eq!(
                transaction.id.0.hex(),
                PINNED_IDS[slot],
                "transaction {} identity diverged from the sha2 base vector",
                slot + 1
            );
            assert_eq!(
                transaction.digest.hex(),
                PINNED_GROUP_DIGESTS[slot],
                "transaction {} group digest diverged from the sha2 base vector",
                slot + 1
            );
        }
        let (file_hash, file_len) = hash_journal_file(&path).unwrap();
        assert_eq!(
            file_hash.hex(),
            PINNED_FILE_HASH,
            "the journal file's whole-file SHA-256 diverged from the sha2 base vector"
        );
        assert_eq!(
            file_len, PINNED_FILE_LEN,
            "the journal file's length diverged from the sha2 base vector"
        );
    }

    /// (nov29audit PERSIST-07) The batched re-anchor mode's seam
    /// contract, directly on one instance: the whole batch —
    /// transactions AND cancellations — carries ONE durability
    /// barrier (the creation barrier plus the single pre-flip
    /// batch barrier), while the live path above keeps its one
    /// fsync per completed record. The bytes are the live path's:
    /// the scan verifies every record exactly as the per-record
    /// barrier path wrote them.
    #[test]
    fn the_batched_re_anchor_defers_the_whole_batch_to_one_barrier() {
        let dir = TestDir::new("reanchor-one-barrier");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.begin_batched_reanchor();
        let mut receipts = Vec::new();
        for index in 1..=3u64 {
            let receipt = journal.append_transaction(&mut tx_input(index)).unwrap();
            receipts.push(receipt);
        }
        let target = receipts[2].id;
        journal
            .append_cancellation(target, CancellationReason::ApplicationPolicy, b"reanchor")
            .unwrap();
        assert_eq!(
            journal.sync_count(),
            1,
            "the creation barrier alone — no per-record barrier inside the batch"
        );
        journal.finish_batched_reanchor().unwrap();
        assert_eq!(
            journal.sync_count(),
            1 + 1,
            "the creation barrier plus THE ONE pre-flip batch barrier"
        );
        drop(journal);
        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.tail, TailState::Clean);
        assert_eq!(scan.committed.len(), 3);
        assert_eq!(scan.cancellations.len(), 1);
        assert_eq!(scan.cancellations[0].target, target);
    }

    /// (nov29audit PERSIST-07) The dropped batch — the in-process
    /// twin of a death inside the batch: no barrier ran (the
    /// per-path census shows the creation barrier alone), and the
    /// next open resolves the file through the ordinary tail
    /// discipline — every completed record stands, nothing is
    /// fabricated, nothing replays partially.
    #[test]
    fn a_dropped_batched_re_anchor_runs_no_barrier_and_resolves_on_reopen() {
        let dir = TestDir::new("reanchor-dropped");
        let path = dir.journal();
        {
            let mut journal = T1Journal::open(&path).unwrap();
            journal.begin_batched_reanchor();
            journal.append_transaction(&mut tx_input(1)).unwrap();
            journal.append_transaction(&mut tx_input(2)).unwrap();
            // Dropped WITHOUT finish: the batch's barrier never
            // runs — the death shape.
        }
        {
            let census = SYNC_CENSUS.lock().unwrap();
            let barriers = census
                .iter()
                .find(|(censused, _)| *censused == path)
                .map(|&(_, count)| count)
                .unwrap_or(0);
            assert_eq!(
                barriers, 1,
                "the creation barrier alone — the batch's barrier never ran"
            );
        }
        let journal = T1Journal::open(&path).unwrap();
        assert_eq!(journal.transactions().len(), 2);
        assert_eq!(
            journal.sync_count(),
            0,
            "the reopen itself performs no barrier"
        );
        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.tail, TailState::Clean);
        assert_eq!(scan.committed.len(), 2);
    }

    /// (nov29audit PERSIST-07) The batched mode preserves the
    /// capture-phase abort windows verbatim: an injected failure
    /// during the capture frames is the clean, retry-safe
    /// `AbortedBeforeCommit` (nothing actionable written) — the
    /// deferred barrier changes nothing about the crash windows
    /// BEFORE the commit record.
    #[test]
    fn the_batched_mode_preserves_the_capture_phase_abort_windows() {
        let dir = TestDir::new("reanchor-capture-abort");
        let path = dir.journal();
        // The prefix on a clean handle (the fault arm fires at
        // EVERY capture phase — the journal_process discipline:
        // drop, then the faulted open for the batched append).
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        drop(journal);
        let control = JournalFaultControl::new()
            .arm(JournalFaultPoint::MidCaptureWrite, FaultAction::InjectError);
        let mut journal = T1Journal::open_with(&path, Some(control)).unwrap();
        journal.begin_batched_reanchor();
        let error = journal.append_transaction(&mut tx_input(2)).unwrap_err();
        assert!(matches!(error, JournalError::AbortedBeforeCommit { .. }));
        // The rotation's shape on a capture-phase failure: drop —
        // no finish, no barrier beyond the creation one.
        drop(journal);
        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.committed.len(), 1, "the first transaction stands");
        assert!(
            matches!(scan.tail, TailState::Inert { .. }),
            "the aborted attempt is the inert tail the scan refuses: {:?}",
            scan.tail
        );
        let mut journal = T1Journal::open(&path).unwrap();
        journal.begin_batched_reanchor();
        let receipt = journal.append_transaction(&mut tx_input(2)).unwrap();
        journal.finish_batched_reanchor().unwrap();
        assert_eq!(receipt.id, tx_input(2).transaction_id().unwrap());
        let rescan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(rescan.committed.len(), 2, "the retry commits exactly once");
        assert_eq!(rescan.tail, TailState::Clean);
    }

    #[test]
    fn acknowledged_is_session_scoped_never_fabricated() {
        let dir = TestDir::new("ack-session");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let receipt = journal.append_transaction(&mut tx_input(1)).unwrap();
        assert_eq!(
            journal.transaction_status(receipt.id),
            Some(TransactionDurability::AcknowledgedT1)
        );
        assert!(journal.acknowledged_this_session(receipt.id));
        drop(journal);

        // A reload observes the committed frame — never a historical
        // acknowledgment its caller never observed.
        let reloaded = T1Journal::open(&path).unwrap();
        assert_eq!(
            reloaded.transaction_status(receipt.id),
            Some(TransactionDurability::Committed)
        );
        assert!(!reloaded.acknowledged_this_session(receipt.id));
        assert!(reloaded.is_actionable(receipt.id));
    }

    // ------------------------------------------------------ inert tails

    #[test]
    fn captures_without_commit_are_inert_readable_state() {
        let dir = TestDir::new("missing-commit");
        let path = dir.journal();
        let mut input = tx_input(1);
        let mut journal = faulted(&path, JournalFaultPoint::CapturesWritten).unwrap();
        let error = journal.append_transaction(&mut input).unwrap_err();
        assert!(matches!(error, JournalError::AbortedBeforeCommit { .. }));
        drop(journal);

        // The frames exist and parse — the Readable state, distinct
        // from Committed.
        let scan = T1Journal::scan_file(&path).unwrap();
        assert!(matches!(
            scan.tail,
            TailState::Inert {
                kind: TailKind::MissingCommit,
                ..
            }
        ));
        let id = input.transaction_id().unwrap();
        let identity = input.envelopes[0].id;
        let reloaded = T1Journal::open(&path).unwrap();
        assert_eq!(
            reloaded.identity_status(identity),
            Some(TransactionDurability::Readable)
        );
        assert!(!reloaded.is_committed(id));
        // The inert tail was resolved by the open-for-write; a retry
        // appends cleanly.
        let mut retry = reloaded;
        let receipt = retry.append_transaction(&mut input).unwrap();
        assert_eq!(receipt.id, id, "the retry preserves the identity");
        assert_eq!(retry.transactions().len(), 1);
        assert_eq!(
            retry.transaction_status(id),
            Some(TransactionDurability::AcknowledgedT1)
        );
    }

    #[test]
    fn torn_tail_is_inert_and_committed_history_survives() {
        let dir = TestDir::new("torn-tail");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        drop(journal);

        // A torn trailing frame after two complete transactions.
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&[0u8, 0, 0, 0, 0, 0, 0, 100]).unwrap();
        file.write_all(b"partial-bytes").unwrap();
        drop(file);

        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.committed.len(), 2, "committed history survives");
        assert!(matches!(
            scan.tail,
            TailState::Inert {
                kind: TailKind::TornFrame,
                ..
            }
        ));

        // Open-for-write resolves the tail and appends cleanly.
        let mut journal = T1Journal::open(&path).unwrap();
        assert_eq!(journal.transactions().len(), 2);
        journal.append_transaction(&mut tx_input(3)).unwrap();
        let rescan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(rescan.committed.len(), 3);
        assert_eq!(rescan.tail, TailState::Clean);
    }

    #[test]
    fn zero_filled_tail_is_the_documented_inert_artifact() {
        let dir = TestDir::new("zero-fill");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        drop(journal);
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&[0u8; 16]).unwrap();
        drop(file);

        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.committed.len(), 1);
        assert!(matches!(
            scan.tail,
            TailState::Inert {
                kind: TailKind::Undecodable,
                ..
            }
        ));
        let mut journal = T1Journal::open(&path).unwrap();
        assert_eq!(journal.transactions().len(), 1);
        journal.append_transaction(&mut tx_input(2)).unwrap();
        assert_eq!(T1Journal::scan_file(&path).unwrap().committed.len(), 2);
    }

    #[test]
    fn contended_writer_returns_busy_then_reopens_after_release() {
        let dir = TestDir::new("writer-busy");
        let path = dir.journal();
        let first = T1Journal::open(&path).unwrap();
        let second_path = path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let second = std::thread::spawn(move || {
            let result = T1Journal::open(&second_path);
            let _ =
                tx.send(matches!(result, Err(JournalError::Busy { path }) if path == second_path));
        });
        let contention = rx.recv_timeout(std::time::Duration::from_secs(10));
        drop(first);
        second.join().unwrap();
        assert!(contention.unwrap());
        T1Journal::open(&path).unwrap();

        // Inspect the private payload as well as the public error chain
        // exercised by the crossing's live dual-failure scenario.
        fn dual_primary(error: &JournalError) -> Option<&JournalError> {
            let JournalError::Io {
                op: CREATION_GATE_DUAL_OP,
                source,
                ..
            } = error
            else {
                return None;
            };
            Some(
                &source
                    .get_ref()?
                    .downcast_ref::<CreationGateDualError>()?
                    .primary,
            )
        }
        let cleanup = || {
            io_err(
                "remove journal creation gate",
                &path,
                io::Error::new(io::ErrorKind::DirectoryNotEmpty, "blocked"),
            )
        };
        let primary_io = io_err(
            "lock journal",
            &path,
            io::Error::new(io::ErrorKind::WouldBlock, "primary io"),
        );
        let dual_io = creation_gate_dual_error(&path, primary_io, cleanup());
        assert!(
            matches!(dual_primary(&dual_io), Some(JournalError::Io { source, .. }) if source.kind() == io::ErrorKind::WouldBlock),
            "primary Io/WouldBlock is not primary Busy: {dual_io:?}"
        );
        match &dual_io {
            JournalError::Io { op, source, .. } => {
                assert_eq!(*op, CREATION_GATE_DUAL_OP);
                assert_eq!(source.kind(), io::ErrorKind::WouldBlock);
            }
            other => panic!("dual I/O evidence is preserved: {other:?}"),
        }
        let dual_message = dual_io.to_string();
        assert!(dual_message.contains("primary io"), "{dual_message}");
        assert!(
            dual_message.contains("remove journal creation gate"),
            "{dual_message}"
        );

        let synthetic = JournalError::Io {
            op: CREATION_GATE_DUAL_OP,
            path: path.display().to_string(),
            source: io::Error::new(io::ErrorKind::WouldBlock, "synthetic"),
        };
        assert!(
            dual_primary(&synthetic).is_none(),
            "operation and kind alone do not prove primary Busy: {synthetic:?}"
        );

        let dual_busy =
            creation_gate_dual_error(&path, JournalError::Busy { path: path.clone() }, cleanup());
        assert!(
            matches!(dual_primary(&dual_busy), Some(JournalError::Busy { path: busy }) if *busy == path)
        );
        match &dual_busy {
            JournalError::Io { op, source, .. } => {
                assert_eq!(*op, CREATION_GATE_DUAL_OP);
                assert_eq!(source.kind(), io::ErrorKind::WouldBlock);
            }
            other => panic!("dual Busy evidence is preserved: {other:?}"),
        }
        let busy_message = dual_busy.to_string();
        assert!(
            busy_message.contains("journal is already in use"),
            "{busy_message}"
        );
        assert!(
            busy_message.contains("remove journal creation gate"),
            "{busy_message}"
        );
    }

    #[test]
    fn declared_frame_length_must_fit_the_remaining_payload() {
        for start in [8, 128, 4096] {
            let file_len = start + 64;
            assert_eq!(frame_end(start, 64, file_len), Some(file_len as u64));
            assert_eq!(frame_end(start, 65, file_len), None);
            assert_eq!(frame_end(start, u64::MAX, file_len), None);
        }
    }

    #[test]
    fn truncated_committed_frame_is_a_torn_tail() {
        let dir = TestDir::new("truncated-frame");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        drop(journal);
        let full = fs::read(&path).unwrap();
        // Truncate into the second transaction's commit record — a
        // torn frame can never be actionable.
        let cut = full.len() - 5;
        fs::write(&path, &full[..cut]).unwrap();

        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.committed.len(), 1, "the first transaction survives");
        assert!(matches!(
            scan.tail,
            TailState::Inert {
                kind: TailKind::TornFrame,
                ..
            }
        ));
    }

    /// The wrap-window frame length — the audit's EMPIRICAL repro: a
    /// damaged length field of u64::MAX made the pre-guard loop's
    /// `offset + 8 + len` arithmetic wrap around (reproduced against
    /// the pre-fix tree in BOTH profiles: debug failed the add-overflow
    /// check, release took the slice-index panic at the record slice).
    /// The pure arithmetic test above pins the `frame_end` boundary;
    /// THIS test drives the exact repro bytes through the real FILE
    /// paths both ways: the scan-classify walk, and a full open —
    /// which additionally resolves the inert tail and must complete
    /// (the release-profile panic lived on that path). A refactor back
    /// to unchecked frame arithmetic would pass the arithmetic test
    /// and fail here.
    #[test]
    fn wrap_window_frame_length_is_a_torn_tail_through_scan_and_open() {
        let dir = TestDir::new("wrap-window-length");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        drop(journal);

        // The repro: a frame header whose declared length is u64::MAX
        // (eight 0xFF bytes) followed by 12 bytes of tail garbage —
        // the exact wrap-window input, 20 damaged bytes total.
        let mut bytes = fs::read(&path).unwrap();
        bytes.extend_from_slice(&[0xFF; 8]);
        bytes.extend_from_slice(b"tail-garbage");
        let damaged_len = bytes.len();
        fs::write(&path, &bytes).unwrap();

        // The scan walk classifies the damage as an inert torn tail.
        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(
            scan.committed.len(),
            1,
            "the committed transaction survives"
        );
        assert!(matches!(
            scan.tail,
            TailState::Inert {
                kind: TailKind::TornFrame,
                byte_len: 20,
                ..
            }
        ));

        // The full open resolves the inert tail and completes — this
        // is the path the release-profile panic lived on.
        let reopened = T1Journal::open(&path).unwrap();
        assert_eq!(
            reopened.transactions().len(),
            1,
            "the committed transaction survives the reopen"
        );
        drop(reopened);
        // Tail resolution truncated exactly the 20 damaged bytes.
        let clean = fs::read(&path).unwrap();
        assert_eq!(
            clean.len(),
            damaged_len - 20,
            "the inert wrap-window tail was truncated away"
        );
    }

    // ------------------------------------------- committed corruption

    #[test]
    fn corrupted_committed_capture_fails_closed_with_evidence() {
        let dir = TestDir::new("corrupt-capture");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        drop(journal);
        let original = fs::read(&path).unwrap();

        // Flip a byte inside the first transaction's capture envelope.
        let mut corrupted = original.clone();
        corrupted[header_bytes().len() + 8 + 60] ^= 0xff;
        fs::write(&path, &corrupted).unwrap();

        let error = T1Journal::scan_file(&path).unwrap_err();
        assert!(
            matches!(error, JournalError::CorruptCommitted { .. }),
            "unexpected error: {error:?}"
        );
        // The open fails closed; the evidence is preserved
        // byte-for-byte.
        assert!(T1Journal::open(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), corrupted);
    }

    #[test]
    fn wrong_count_and_digest_fail_closed() {
        let dir = TestDir::new("wrong-count");
        let path = dir.journal();
        // Hand-build: one capture, then a commit claiming two.
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        let header = header_bytes();
        file.write_all(&header).unwrap();
        let chain_prev = hash_object(&header);
        let input = tx_input(1);
        let envelope_bytes = input.envelopes[0].canonical_bytes().unwrap();
        let capture = encode_capture(chain_prev, &envelope_bytes);
        let capture_hash = hash_object(&capture);
        file.write_all(&frame(&capture)).unwrap();
        let ids = sorted_unique_identities(&input.envelopes).unwrap();
        let fields = CommitFields {
            id: derive_transaction_id(&ids, input.classification, &input.plan),
            sequence: 1,
            record_count: 2, // wrong: one capture exists
            digest: hash_object(&capture),
            identities: &ids,
            position: &input.position,
            classification: input.classification,
            dependencies: &[],
            frontier: &input.frontier,
            plan: &input.plan,
        };
        let commit = encode_commit(capture_hash, &fields);
        file.write_all(&frame(&commit)).unwrap();
        drop(file);

        let error = T1Journal::scan_file(&path).unwrap_err();
        assert!(
            matches!(
                error,
                JournalError::CorruptCommitted {
                    rule: "count-mismatch",
                    ..
                }
            ),
            "unexpected error: {error:?}"
        );

        // A wrong digest likewise (correct count this time).
        let mut file = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        file.write_all(&header).unwrap();
        file.write_all(&frame(&capture)).unwrap();
        let fields = CommitFields {
            id: derive_transaction_id(&ids, input.classification, &input.plan),
            sequence: 1,
            record_count: 1,
            digest: hash_object(b"not-the-captures"),
            identities: &ids,
            position: &input.position,
            classification: input.classification,
            dependencies: &[],
            frontier: &input.frontier,
            plan: &input.plan,
        };
        let commit = encode_commit(capture_hash, &fields);
        file.write_all(&frame(&commit)).unwrap();
        drop(file);
        let error = T1Journal::scan_file(&path).unwrap_err();
        assert!(
            matches!(
                error,
                JournalError::CorruptCommitted {
                    rule: "digest-mismatch",
                    ..
                }
            ),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn sequence_gap_fails_closed() {
        let dir = TestDir::new("sequence-gap");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        drop(journal);

        // Hand-append a commit with sequence 3 (a gap at 2).
        let bytes = fs::read(&path).unwrap();
        let chain_prev = hash_object(&bytes[bytes.len() - 8 - commit_record_len(&bytes)..]);
        let input = tx_input(2);
        let envelope_bytes = input.envelopes[0].canonical_bytes().unwrap();
        let capture = encode_capture(chain_prev, &envelope_bytes);
        let capture_hash = hash_object(&capture);
        let ids = sorted_unique_identities(&input.envelopes).unwrap();
        let fields = CommitFields {
            id: derive_transaction_id(&ids, input.classification, &input.plan),
            sequence: 3,
            record_count: 1,
            digest: hash_object(&capture),
            identities: &ids,
            position: &input.position,
            classification: input.classification,
            dependencies: &[],
            frontier: &input.frontier,
            plan: &input.plan,
        };
        let commit = encode_commit(capture_hash, &fields);
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&frame(&capture)).unwrap();
        file.write_all(&frame(&commit)).unwrap();
        drop(file);

        let error = T1Journal::scan_file(&path).unwrap_err();
        assert!(
            matches!(
                error,
                JournalError::CorruptCommitted {
                    rule: "sequence-gap",
                    ..
                }
            ),
            "unexpected error: {error:?}"
        );
    }

    /// The length of the last framed record in `bytes` (for chain
    /// continuation in hand-built fixtures).
    fn commit_record_len(bytes: &[u8]) -> usize {
        let mut offset = header_bytes().len();
        let mut last_record_len = 0;
        while offset < bytes.len() {
            let len = u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap());
            last_record_len = len as usize;
            offset += 8 + len as usize;
        }
        last_record_len
    }

    #[test]
    fn committed_region_tamper_fails_closed() {
        // (a) A flipped byte inside the first commit record's
        // identity field: the carried identity no longer matches the
        // derivation — fail closed, evidence preserved.
        let dir = TestDir::new("tamper-commit-id");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        drop(journal);
        let original = fs::read(&path).unwrap();
        let starts = frame_starts(&original);
        // Record layout: domain (46) + schema (1) + kind (1) = 48,
        // prev hash (8 + 32) = 48..88, identity length (8) =
        // 88..96, identity hash (32) = 96..128 — flip inside the
        // identity hash.
        let mut corrupted = original.clone();
        corrupted[starts[1] + 8 + 99] ^= 0xff;
        fs::write(&path, &corrupted).unwrap();
        let error = T1Journal::scan_file(&path).unwrap_err();
        assert!(
            matches!(
                error,
                JournalError::CorruptCommitted {
                    rule: "identity-derivation",
                    ..
                }
            ),
            "unexpected error: {error:?}"
        );
        assert_eq!(fs::read(&path).unwrap(), corrupted, "evidence preserved");

        // (b) A garbage frame inserted BETWEEN two committed
        // transactions: the second transaction still validates (its
        // own count, digest, and sequence are intact), so the damage
        // demonstrably lies within committed history — the walk
        // continues past damaged frames exactly to find the later
        // anchor.
        let dir = TestDir::new("inserted-garbage");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        drop(journal);
        let original = fs::read(&path).unwrap();
        let starts = frame_starts(&original);
        let insert_at = starts[2]; // the second transaction's first capture
        let mut spliced = Vec::new();
        spliced.extend_from_slice(&original[..insert_at]);
        spliced.extend_from_slice(&frame(b"garbage record"));
        spliced.extend_from_slice(&original[insert_at..]);
        fs::write(&path, &spliced).unwrap();
        let error = T1Journal::scan_file(&path).unwrap_err();
        assert!(
            matches!(
                error,
                JournalError::CorruptCommitted {
                    rule: "damage-within-committed-history",
                    ..
                }
            ),
            "unexpected error: {error:?}"
        );
    }

    /// The byte offsets of every framed record in `bytes`.
    fn frame_starts(bytes: &[u8]) -> Vec<usize> {
        let mut starts = Vec::new();
        let mut offset = header_bytes().len();
        while offset + 8 <= bytes.len() {
            let len =
                u64::from_le_bytes(bytes[offset..offset + 8].try_into().expect("8 bytes")) as usize;
            starts.push(offset);
            offset += 8 + len;
        }
        starts
    }

    #[test]
    fn corrupted_tail_after_last_commit_is_inert() {
        let dir = TestDir::new("corrupt-tail");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        drop(journal);
        let original = fs::read(&path).unwrap();
        // Garbage after the last commit: the trailing region, inert —
        // never a fail-closed reinterpretation of committed history.
        let mut corrupted = original.clone();
        corrupted.extend_from_slice(b"trailing garbage");
        fs::write(&path, &corrupted).unwrap();

        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.committed.len(), 2);
        assert!(matches!(scan.tail, TailState::Inert { .. }));
        let mut journal = T1Journal::open(&path).unwrap();
        assert_eq!(journal.transactions().len(), 2);
        journal.append_transaction(&mut tx_input(3)).unwrap();
        assert_eq!(T1Journal::scan_file(&path).unwrap().committed.len(), 3);
    }

    // ------------------------------------------------- ambiguity + retry

    #[test]
    fn ambiguous_sync_reconciles_committed_without_fabricated_ack() {
        let dir = TestDir::new("ambiguous-sync");
        let path = dir.journal();
        let mut input = tx_input(1);
        let mut journal = faulted(&path, JournalFaultPoint::CommitWritten).unwrap();
        // The commit frame is fully written; the injected failure
        // fires before the sync acknowledgment returns.
        let error = journal.append_transaction(&mut input).unwrap_err();
        assert!(matches!(
            error,
            JournalError::AmbiguousCommit {
                stage: CommitStage::Sync,
                ..
            }
        ));
        let id = input.transaction_id().unwrap();

        // Reconciliation rereads and verifies: the frame is present
        // and valid — committed and actionable, with NO fabricated
        // acknowledgment.
        let outcome = journal.reconcile_write(&input).unwrap();
        let WriteReconciliation::Committed { receipt } = outcome else {
            panic!("expected Committed, got {outcome:?}");
        };
        assert_eq!(receipt.id, id);
        assert_eq!(
            journal.transaction_status(id),
            Some(TransactionDurability::Committed)
        );
        assert!(!journal.acknowledged_this_session(id));
        assert!(journal.is_actionable(id));
    }

    #[test]
    fn bound_ambiguous_commit_reestablishes_durability_before_reconciliation() {
        let dir = TestDir::new("bound-ambiguous");
        let path = dir.journal();
        let founding = hash_object(b"founding");
        let root_id = hash_object(b"journal-root");
        let mut journal = T1Journal::create_bound_generation(&path, &founding, &root_id).unwrap();
        journal.fault = Some(
            JournalFaultControl::new()
                .arm(JournalFaultPoint::CommitWritten, FaultAction::InjectError),
        );
        let mut input = tx_input(1);
        let before = journal.sync_count();
        assert!(matches!(
            journal.append_transaction(&mut input),
            Err(JournalError::AmbiguousCommit {
                stage: CommitStage::Sync,
                ..
            })
        ));
        assert_eq!(journal.sync_count(), before);
        assert!(matches!(
            journal.reconcile_write(&input).unwrap(),
            WriteReconciliation::Committed { .. }
        ));
        assert_eq!(journal.sync_count(), before + 1);
        assert!(!journal.acknowledged_this_session(input.transaction_id().unwrap()));
        journal.fault = None;
        journal.append_transaction(&mut tx_input(2)).unwrap();
        assert_eq!(
            scan_bound_file(&path, &founding, &root_id)
                .unwrap()
                .committed
                .len(),
            2
        );
    }

    #[test]
    fn writer_rejects_out_of_budget_records_before_writing_any_frames() {
        let dir = TestDir::new("append-budget");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let committed = journal.append_transaction(&mut tx_input(1)).unwrap();
        let original = read_journal_bytes(&path).unwrap();
        // Model the last committed boundary of a nearly full generation
        // without allocating a multi-gigabyte fixture.
        journal.state.append_offset = MAX_JOURNAL_FILE_BYTES - 1;
        let assert_limit = |error| {
            assert!(matches!(
                error,
                JournalError::Format(SaveError::Limit {
                    kind: "file-length",
                    ..
                })
            ))
        };
        assert_limit(journal.append_transaction(&mut tx_input(2)).unwrap_err());
        assert_limit(
            journal
                .append_cancellation(committed.id, CancellationReason::CausalSupersession, b"")
                .unwrap_err(),
        );
        assert_eq!(read_journal_bytes(&path).unwrap(), original);
    }

    #[test]
    fn capture_phase_failure_retries_on_the_same_handle() {
        let dir = TestDir::new("capture-retry-live");
        let path = dir.journal();
        let mut input = tx_input(1);
        let mut journal = faulted(&path, JournalFaultPoint::MidCaptureWrite).unwrap();
        assert!(matches!(
            journal.append_transaction(&mut input),
            Err(JournalError::AbortedBeforeCommit { .. })
        ));
        journal.fault = None;
        journal.append_transaction(&mut input).unwrap();
        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.committed.len(), 1);
        assert_eq!(scan.tail, TailState::Clean);
    }

    #[test]
    fn ambiguous_abort_retries_idempotently_without_duplicates() {
        let dir = TestDir::new("abort-retry");
        let path = dir.journal();
        let mut input = tx_input(1);
        let mut journal = faulted(&path, JournalFaultPoint::CapturesWritten).unwrap();
        let error = journal.append_transaction(&mut input).unwrap_err();
        assert!(matches!(error, JournalError::AbortedBeforeCommit { .. }));

        // Reconciliation: no valid commit frame — retry-safe.
        assert_eq!(
            journal.reconcile_write(&input).unwrap(),
            WriteReconciliation::NotCommitted
        );
        drop(journal);
        // (nov29audit PERSIST-10) The retry consumes the input (the
        // successful append moves the batch into the committed
        // state), so the expected identity is derived BEFORE the
        // append — the assertion's strength is unchanged.
        let expected_id = input.transaction_id().unwrap();
        // The retry (a fresh session — the fault does not re-arm)
        // preserves the identity and commits exactly once.
        let mut journal = T1Journal::open(&path).unwrap();
        let receipt = journal.append_transaction(&mut input).unwrap();
        assert_eq!(receipt.id, expected_id);
        assert_eq!(journal.transactions().len(), 1);

        // A duplicate append of the same transactional CONTENT is
        // recognized idempotently — no second frame, no second
        // fsync. (nov29audit PERSIST-10) The retry above CONSUMED
        // the input (the batch moved into the journal's committed
        // state), so the duplicate is a freshly built input with
        // the same content — the idempotent-recognition contract is
        // the content identity, which the re-derivation reproduces.
        let mut duplicate = tx_input(1);
        let file_len = fs::metadata(&path).unwrap().len();
        let syncs = journal.sync_count();
        let recognized = journal.append_transaction(&mut duplicate).unwrap();
        assert_eq!(recognized.id, receipt.id);
        assert_eq!(recognized.sequence, receipt.sequence);
        assert_eq!(fs::metadata(&path).unwrap().len(), file_len);
        assert_eq!(journal.sync_count(), syncs);
        assert_eq!(journal.transactions().len(), 1);
    }

    #[test]
    fn same_id_different_lane_conflicting_payload_fails_closed() {
        // The third re-review's finding: the identity-level
        // `TransactionId` is content-blind — two valid envelopes
        // with the same identity, span, classification, and plan
        // share it while their uniform signal lanes differ (+2
        // pending vs +2 captured). A retry under the same identity
        // with a DIFFERENT consequential payload is a conflicting
        // claim, never an idempotent duplicate: it fails closed and
        // never returns the existing durable receipt.
        let dir = TestDir::new("lane-conflict");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let receipt = journal
            .append_transaction(&mut lane_input(SignalLane::Pending))
            .unwrap();
        let id = receipt.id;
        // The same TransactionId and occurrence coverage, a
        // different valid lane: a conflicting payload.
        let error = journal
            .append_transaction(&mut lane_input(SignalLane::Captured))
            .unwrap_err();
        assert!(
            matches!(error, JournalError::ConflictingPayload { id: conflict } if conflict == id),
            "the lane conflict fails closed: {error}"
        );
        // Never a matching durable receipt — the original stands,
        // exactly one frame.
        assert_eq!(journal.transactions().len(), 1);
        assert!(journal.is_actionable(id));
        // Ambiguous-write reconciliation against the conflicting
        // payload never classifies as the attempted committed
        // transaction.
        assert_eq!(
            journal
                .reconcile_write(&lane_input(SignalLane::Captured))
                .unwrap(),
            WriteReconciliation::ConflictingPayload { id }
        );
        // The identical retry remains idempotently recognized — no
        // second frame, no second fsync.
        let file_len = fs::metadata(&path).unwrap().len();
        let syncs = journal.sync_count();
        let recognized = journal
            .append_transaction(&mut lane_input(SignalLane::Pending))
            .unwrap();
        assert_eq!(recognized.id, id);
        assert_eq!(recognized.sequence, receipt.sequence);
        assert_eq!(fs::metadata(&path).unwrap().len(), file_len);
        assert_eq!(journal.sync_count(), syncs);
        assert_eq!(journal.transactions().len(), 1);
    }

    #[test]
    fn repeated_recovery_cycles_are_stable() {
        let dir = TestDir::new("repeat-recovery");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        for index in 1..=3u64 {
            journal.append_transaction(&mut tx_input(index)).unwrap();
        }
        drop(journal);
        let mut reference = T1Journal::scan_file(&path).unwrap();
        for _ in 0..3 {
            let scan = T1Journal::scan_file(&path).unwrap();
            assert_eq!(scan, reference);
            let reopened = T1Journal::open(&path).unwrap();
            assert_eq!(reopened.transactions(), reference.committed);
            assert_eq!(reopened.next_sequence(), 4);
            reference = scan;
        }
    }

    // ----------------------------------------------------- cancellation

    #[test]
    fn cancellation_suppresses_only_its_target() {
        let dir = TestDir::new("cancel");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let first = journal.append_transaction(&mut tx_input(1)).unwrap();
        let second = journal.append_transaction(&mut tx_input(2)).unwrap();
        let third = journal.append_transaction(&mut tx_input(3)).unwrap();

        // An unrelated later sequence never supersedes the earlier
        // durable transactions.
        assert!(journal.is_actionable(first.id));
        assert!(journal.is_actionable(second.id));

        let sequence = journal
            .append_cancellation(
                second.id,
                CancellationReason::ApplicationPolicy,
                b"policy decision",
            )
            .unwrap();
        assert_eq!(sequence, 4);
        assert!(
            !journal.is_actionable(second.id),
            "only the target is suppressed"
        );
        assert!(journal.is_actionable(first.id));
        assert!(journal.is_actionable(third.id));

        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.cancellations.len(), 1);
        assert_eq!(scan.cancellations[0].target, second.id);
        assert_eq!(
            scan.cancellations[0].reason,
            CancellationReason::ApplicationPolicy
        );
        assert_eq!(scan.committed.len(), 3);
        assert_eq!(journal.sync_count(), 1 + 3 + 1, "one fsync per record");
    }

    #[test]
    fn cancellation_validation_is_pre_write() {
        let dir = TestDir::new("cancel-validate");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let receipt = journal.append_transaction(&mut tx_input(1)).unwrap();
        let file_len = fs::metadata(&path).unwrap().len();

        let unknown = TransactionId(hash_object(b"never-committed"));
        assert!(matches!(
            journal.append_cancellation(unknown, CancellationReason::ApplicationPolicy, b""),
            Err(JournalError::UnknownTarget { .. })
        ));
        journal
            .append_cancellation(receipt.id, CancellationReason::GovernedResolution, b"")
            .unwrap();
        assert!(matches!(
            journal.append_cancellation(receipt.id, CancellationReason::ApplicationPolicy, b""),
            Err(JournalError::AlreadyCanceled { .. })
        ));
        assert!(fs::metadata(&path).unwrap().len() > file_len);
    }

    // ------------------------------------------------------- boundaries

    #[test]
    fn torn_creation_header_reinitializes() {
        let dir = TestDir::new("torn-header");
        let path = dir.journal();
        let header = header_bytes();
        // A 10-byte prefix of the canonical header: a crashed
        // creation — nothing could ever have been journaled.
        fs::write(&path, &header[..10]).unwrap();
        let scan = T1Journal::scan_file(&path).unwrap();
        assert!(matches!(
            scan.tail,
            TailState::Inert {
                kind: TailKind::TornCreation,
                byte_len: 10,
                ..
            }
        ));
        let mut journal = T1Journal::open(&path).unwrap();
        assert_eq!(journal.transactions().len(), 0);
        journal.append_transaction(&mut tx_input(1)).unwrap();
        assert_eq!(T1Journal::scan_file(&path).unwrap().committed.len(), 1);

        // Garbage shorter than the header is not a prefix: fail
        // closed.
        let other = dir.0.join("garbage-header.t1");
        fs::write(&other, b"not-a-header").unwrap();
        assert!(matches!(
            T1Journal::open(&other),
            Err(JournalError::CorruptHeader { .. })
        ));
    }

    #[test]
    fn oversized_inputs_rejected_before_any_write() {
        let dir = TestDir::new("oversized");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let file_len = fs::metadata(&path).unwrap().len();
        let syncs = journal.sync_count();

        let mut oversized = tx_input(1);
        oversized.plan = vec![0u8; (MAX_JOURNAL_PLAN_BYTES + 1) as usize];
        assert!(matches!(
            journal.append_transaction(&mut oversized),
            Err(JournalError::Format(SaveError::Limit { .. }))
        ));
        assert_eq!(fs::metadata(&path).unwrap().len(), file_len);
        assert_eq!(journal.sync_count(), syncs);

        // Duplicate identities inside one transaction are a
        // conflicting reuse — fail closed, nothing written.
        let mut duplicated = tx_input(2);
        duplicated.envelopes.push(duplicated.envelopes[0].clone());
        assert!(matches!(
            journal.append_transaction(&mut duplicated),
            Err(JournalError::Format(SaveError::Integrity(
                "journal/duplicate-identity-in-transaction"
            )))
        ));
        assert_eq!(fs::metadata(&path).unwrap().len(), file_len);

        // A frontier naming one region twice is incoherent.
        let mut bad_frontier = tx_input(3);
        bad_frontier.frontier = vec![
            FrontierEntry {
                region: 2,
                episode: 5,
            },
            FrontierEntry {
                region: 2,
                episode: 9,
            },
        ];
        assert!(matches!(
            journal.append_transaction(&mut bad_frontier),
            Err(JournalError::Format(SaveError::Integrity(
                "journal/frontier-region-order"
            )))
        ));
        assert_eq!(fs::metadata(&path).unwrap().len(), file_len);
    }

    #[test]
    fn dependencies_and_frontier_round_trip() {
        let dir = TestDir::new("deps-frontier");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let first = journal.append_transaction(&mut tx_input(1)).unwrap();
        let mut input = tx_input(2);
        input.dependencies = vec![TransactionId(hash_object(b"unrelated")), first.id];
        input.frontier = vec![
            FrontierEntry {
                region: 1,
                episode: 2,
            },
            FrontierEntry {
                region: 3,
                episode: 7,
            },
        ];
        let receipt = journal.append_transaction(&mut input).unwrap();
        drop(journal);

        let scan = T1Journal::scan_file(&path).unwrap();
        let transaction = scan
            .committed
            .iter()
            .find(|transaction| transaction.id == receipt.id)
            .unwrap();
        let mut expected_dependencies = input.dependencies.clone();
        expected_dependencies.sort_unstable();
        assert_eq!(transaction.dependencies, expected_dependencies);
        assert_eq!(transaction.frontier, input.frontier);
        // The position binding and classification round-trip too.
        assert_eq!(transaction.position, input.position);
        assert_eq!(transaction.classification, input.classification);
    }

    #[test]
    fn multi_envelope_transactions_digest_the_full_set() {
        let dir = TestDir::new("multi-envelope");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let mut input = tx_input(1);
        let second = ConsequenceEnvelope::capture(
            ConsequenceId::new(1, 1, 2),
            vec![ClassifiedSpan {
                span: OccurrenceSpan::new(0, 1).unwrap(),
                class: DurabilityClass::EncounterProvisional,
            }],
            SignalLane::Captured,
            CounterValues::default(),
            SourceBaseline {
                counters: CounterValues::default(),
                award: AwardCheckpoint {
                    durable: Coverage::new(),
                    provisional: Coverage::new(),
                },
            },
            SourcePosition {
                head: None,
                tick: 101,
            },
        )
        .unwrap();
        input.envelopes.push(second);
        // (nov29audit PERSIST-10) The append consumes the input (the
        // batch moves into the committed state), so the expected
        // envelope set is snapshotted BEFORE the append — the
        // assertion's strength is unchanged.
        let expected_envelopes = input.envelopes.clone();
        let receipt = journal.append_transaction(&mut input).unwrap();
        assert_eq!(receipt.record_count, 2);
        drop(journal);

        let scan = T1Journal::scan_file(&path).unwrap();
        assert_eq!(scan.committed.len(), 1);
        assert_eq!(scan.committed[0].envelopes, expected_envelopes);
        assert_eq!(scan.committed[0].record_count, 2);
        assert_eq!(scan.committed[0].receipt(), receipt);
    }

    // ------------------------------------------- (CA-18) the streaming
    // whole-file hash: the same digest and length the whole-file
    // reader produces, through one bounded buffer (the backup's
    // manifest binding — the last whole-file consumer).

    /// Deterministic non-uniform bytes (a tiny LCG — no dependency,
    /// no OS entropy; the content only needs to be non-uniform so a
    /// dropped or doubled chunk can never hash to the same digest).
    fn stream_bytes(len: usize) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(len);
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        while bytes.len() < len {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            bytes.extend_from_slice(&state.to_le_bytes());
        }
        bytes.truncate(len);
        bytes
    }

    fn write_stream_file(dir: &TestDir, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.0.join(name);
        fs::write(&path, bytes).expect("write the measurement file");
        path
    }

    #[test]
    fn streaming_hash_equals_the_whole_file_reader_over_arbitrary_lengths() {
        let dir = TestDir::new("ca18-hash-equality");
        // The chunk boundaries and their off-by-one legs, the
        // megabyte regime, and the multi-chunk regime — the digest
        // must not depend on how the bounded reads tile the file.
        let lengths = [
            0usize,
            1,
            100,
            HASH_STREAM_CHUNK_BYTES - 1,
            HASH_STREAM_CHUNK_BYTES,
            HASH_STREAM_CHUNK_BYTES + 1,
            2 * HASH_STREAM_CHUNK_BYTES + 7,
            1024 * 1024,
            5 * 1024 * 1024,
        ];
        for (index, len) in lengths.iter().enumerate() {
            let bytes = stream_bytes(*len);
            let path = write_stream_file(&dir, &format!("shape-{index}.bin"), &bytes);
            let (streamed, streamed_len) = hash_journal_file(&path).unwrap();
            let whole = read_journal_bytes(&path).unwrap();
            assert_eq!(
                streamed_len,
                whole.len() as u64,
                "the length binding at {len} bytes"
            );
            assert_eq!(streamed, hash_object(&whole), "the digest at {len} bytes");
        }
    }

    #[test]
    fn streaming_hash_equals_the_whole_file_reader_on_journals_and_truncations() {
        let dir = TestDir::new("ca18-hash-journals");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        for index in 1..=12u64 {
            journal.append_transaction(&mut tx_input(index)).unwrap();
        }
        drop(journal);
        let whole = read_journal_bytes(&path).unwrap();
        let (streamed, streamed_len) = hash_journal_file(&path).unwrap();
        assert_eq!(streamed_len, whole.len() as u64);
        assert_eq!(streamed, hash_object(&whole));
        // TRUNCATION BEHAVIOR IDENTICAL: a truncated copy hashes to
        // exactly the bytes present on BOTH paths — the manifest
        // binding catches the mismatch downstream (the coherence
        // check, unchanged). Every truncation offset class: the
        // header region, a frame-boundary neighborhood, mid-file,
        // and the exact-tail legs.
        let length = whole.len();
        for offset in [
            0usize,
            1,
            13,
            101,
            4096.min(length),
            6_500.min(length),
            length / 2,
            length - 1,
            length,
        ] {
            let truncated =
                write_stream_file(&dir, &format!("trunc-{offset}.t1"), &whole[..offset]);
            let (streamed, streamed_len) = hash_journal_file(&truncated).unwrap();
            let reference = read_journal_bytes(&truncated).unwrap();
            assert_eq!(
                streamed_len,
                reference.len() as u64,
                "truncation at {offset}"
            );
            assert_eq!(streamed, hash_object(&reference), "truncation at {offset}");
        }
    }

    #[test]
    fn streaming_hash_refuses_the_over_ceiling_file_identically() {
        let dir = TestDir::new("ca18-hash-ceiling");
        let path = dir.0.join("over-ceiling.t1");
        // A sparse file at the ceiling + 1 (instant on NTFS — no
        // physical bytes): both readers route through the same
        // metadata-first `check_journal_length` refusal before any
        // byte is read (the L5 ceiling-pin shape — a real over-cap
        // artifact is a multi-gigabyte file).
        let file = File::create(&path).unwrap();
        file.set_len(MAX_JOURNAL_FILE_BYTES + 1).unwrap();
        drop(file);
        let streamed = format!("{:?}", hash_journal_file(&path).unwrap_err());
        let whole = format!("{:?}", read_journal_bytes(&path).unwrap_err());
        assert_eq!(
            streamed, whole,
            "the same typed refusal, error bytes included"
        );
    }

    /// (CA-18) THE PEAK-ALLOCATION MEASUREMENT SEAM — the honest RSS
    /// proxy: a `#[global_allocator]` wrapper around
    /// `std::alloc::System` that tracks the CURRENT THREAD's live
    /// allocated bytes (and their peak) while a [`PeakAllocScope`]
    /// guard is alive. The same pattern — and the same SAFETY
    /// argument — as the shell's in-file host counter (audio.rs) and
    /// slice's `tests/common` seam, placed here (inside
    /// `#[cfg(test)]`) so the hash path's allocation law is measured
    /// through the identical code without a new test binary.
    ///
    /// SAFETY (the `unsafe impl GlobalAlloc`): every method delegates
    /// to `std::alloc::System` unchanged, inheriting its guarantees;
    /// the counting state is `thread_local!` `Cell`s updated with no
    /// allocation inside the allocator path (no reentrancy hazard);
    /// `thread_local!` access inside `alloc` is sound for the
    /// pre-initialized const form used here (a `Cell<bool>` fast-path
    /// read without destructors, so no registration/alloc can occur
    /// on first access). The workspace denies `unsafe_code`; this
    /// test-support module needs the one `unsafe impl GlobalAlloc` a
    /// counting allocator IS — the scoped allow keeps the deny
    /// everywhere else (the shipped library code carries none).
    pub(super) mod hash_stream_alloc_seam {
        #![allow(unsafe_code)]

        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static MEASURING: Cell<bool> = const { Cell::new(false) };
            static LIVE: Cell<u64> = const { Cell::new(0) };
            static PEAK: Cell<u64> = const { Cell::new(0) };
        }

        #[global_allocator]
        static HASH_STREAM_ALLOC: HashStreamAlloc = HashStreamAlloc;

        /// Enables peak-live-bytes counting for the current thread
        /// until dropped. The counters start at zero on creation.
        pub struct PeakAllocScope;

        impl PeakAllocScope {
            pub fn new() -> Self {
                LIVE.with(|live| live.set(0));
                PEAK.with(|peak| peak.set(0));
                MEASURING.with(|measuring| measuring.set(true));
                PeakAllocScope
            }

            /// The peak live allocated bytes counted so far in this
            /// scope.
            pub fn peak(&self) -> u64 {
                PEAK.with(|peak| peak.get())
            }
        }

        impl Drop for PeakAllocScope {
            fn drop(&mut self) {
                MEASURING.with(|measuring| measuring.set(false));
            }
        }

        struct HashStreamAlloc;

        impl HashStreamAlloc {
            fn charge(&self, size: usize) {
                MEASURING.with(|measuring| {
                    if measuring.get() {
                        LIVE.with(|live| {
                            let charged = live.get().saturating_add(size as u64);
                            live.set(charged);
                            PEAK.with(|peak| {
                                if charged > peak.get() {
                                    peak.set(charged);
                                }
                            });
                        });
                    }
                });
            }

            fn discharge(&self, size: usize) {
                MEASURING.with(|measuring| {
                    if measuring.get() {
                        LIVE.with(|live| live.set(live.get().saturating_sub(size as u64)));
                    }
                });
            }
        }

        // SAFETY: every method forwards unchanged to
        // `std::alloc::System` (which satisfies the global allocator
        // contract); the counting charge/discharge path is
        // `thread_local!` `Cell` arithmetic that allocates nothing,
        // so no reentrancy hazard. The workspace denies `unsafe_code`
        // — this test-support seam is the one `unsafe impl
        // GlobalAlloc` a counting allocator IS, inside its scoped
        // allow.
        unsafe impl GlobalAlloc for HashStreamAlloc {
            // SAFETY: forwarded unchanged (see the impl header).
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                self.charge(layout.size());
                // SAFETY: forwarded unchanged.
                unsafe { System.alloc(layout) }
            }

            // SAFETY: forwarded unchanged (see the impl header).
            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                self.discharge(layout.size());
                // SAFETY: forwarded unchanged.
                unsafe { System.dealloc(ptr, layout) }
            }

            // SAFETY: forwarded unchanged (see the impl header).
            unsafe fn realloc(&self, ptr: *mut u8, old_layout: Layout, new_size: usize) -> *mut u8 {
                self.discharge(old_layout.size());
                self.charge(new_size);
                // SAFETY: forwarded unchanged.
                unsafe { System.realloc(ptr, old_layout, new_size) }
            }

            // SAFETY: forwarded unchanged (see the impl header).
            unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
                self.charge(layout.size());
                // SAFETY: forwarded unchanged.
                unsafe { System.alloc_zeroed(layout) }
            }
        }
    }

    /// (CA-18) THE MEASUREMENT ROW (pod-observational): the peak
    /// thread-attributed allocated bytes during the journal hash, at
    /// growing file lengths — flat for the streaming hash (one
    /// bounded buffer, which is itself a stack array), O(file) for
    /// the whole-file reader it replaces (the exact-reserved Vec).
    #[test]
    fn streaming_hash_working_set_is_bounded_over_growing_journal_lengths() {
        let dir = TestDir::new("ca18-hash-working-set");
        for len in [1024 * 1024usize, 8 * 1024 * 1024, 32 * 1024 * 1024] {
            let bytes = stream_bytes(len);
            let path = write_stream_file(&dir, &format!("row-{len}.bin"), &bytes);
            let scope = hash_stream_alloc_seam::PeakAllocScope::new();
            let (hash, hashed_len) = hash_journal_file(&path).unwrap();
            let streaming_peak = scope.peak();
            drop(scope);
            assert_eq!(hashed_len, len as u64);
            assert_eq!(hash, hash_object(&bytes));
            // ONE BOUNDED WORKING SET at every length: the 64 KiB
            // read buffer is a stack array, so the heap peak is only
            // std's own path/metadata internals — bounded far below
            // the buffer itself, and flat in the file length.
            assert!(
                streaming_peak < HASH_STREAM_CHUNK_BYTES as u64,
                "the streaming peak {streaming_peak} B must stay bounded at {len} B"
            );
            // The whole-file reader's own row at the same length (the
            // before measurement): the exact-reserved file-sized Vec.
            let scope = hash_stream_alloc_seam::PeakAllocScope::new();
            let whole = read_journal_bytes(&path).unwrap();
            let whole_file_peak = scope.peak();
            drop(scope);
            assert!(
                whole_file_peak >= len as u64,
                "the whole-file reader exact-reserves the file ({whole_file_peak} B at {len} B)"
            );
            drop(whole);
            println!(
                "ca18 measurement row: journal length {len} B — streaming-hash peak \
                 {streaming_peak} B, whole-file-reader peak {whole_file_peak} B"
            );
        }
    }

    // ------------------------------------------- (PERSIST-03) the frontier

    /// The scan-oracle set of a journal path (the pre-PERSIST-03
    /// capture's exact membership source).
    fn scan_set(path: &Path) -> BTreeSet<TransactionId> {
        T1Journal::scan_file(path)
            .unwrap()
            .committed
            .iter()
            .map(|transaction| transaction.id)
            .collect()
    }

    #[test]
    fn frontier_segments_share_and_name_stable_prefixes() {
        let dir = TestDir::new("frontier-prefixes");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let first = journal.append_transaction(&mut tx_input(1)).unwrap();
        let early = journal.committed_frontier().unwrap();
        assert_eq!(early.count(), 1);
        assert_eq!(early.to_set(), scan_set(&path));
        assert!(early.contains(first.id));
        // Further appends never move an outstanding handle's prefix.
        let second = journal.append_transaction(&mut tx_input(2)).unwrap();
        let third = journal.append_transaction(&mut tx_input(3)).unwrap();
        assert_eq!(early.count(), 1, "the early handle's prefix is frozen");
        assert!(!early.contains(second.id));
        assert!(!early.contains(third.id));
        let full = journal.committed_frontier().unwrap();
        assert_eq!(full.count(), 3);
        assert_eq!(full.to_set(), scan_set(&path));
        assert_eq!(
            full.append_order_ids(),
            vec![first.id, second.id, third.id],
            "the segment names journal append order"
        );
        // The two handles share ONE physical segment (the retention
        // estimate's dedup key) and the generation identity is the
        // journal path.
        assert!(full.shares_segment(&journal.committed_frontier().unwrap()));
        assert_eq!(full.journal_path(), path);
        // An idempotent duplicate append adds no second node.
        journal.append_transaction(&mut tx_input(2)).unwrap();
        assert_eq!(journal.committed_frontier().unwrap().count(), 3);
        // A reopened journal builds its own chain over the same
        // generation's records — the same membership, a distinct
        // segment.
        drop(journal);
        let reopened = T1Journal::open(&path).unwrap();
        let recovered = reopened.committed_frontier().unwrap();
        assert_eq!(recovered.to_set(), scan_set(&path));
        assert!(!recovered.shares_segment(&full), "distinct chains");
        assert_eq!(recovered.journal_path(), path);
    }

    #[test]
    fn committed_frontier_keeps_canceled_then_committed_membership() {
        let dir = TestDir::new("frontier-canceled");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        let canceled = journal.append_transaction(&mut tx_input(1)).unwrap();
        journal
            .append_cancellation(
                canceled.id,
                CancellationReason::ApplicationPolicy,
                b"frontier-test",
            )
            .unwrap();
        let surviving = journal.append_transaction(&mut tx_input(2)).unwrap();
        // Membership is the committed set — a durably canceled
        // transaction stays in the frontier, exactly the scan's
        // treatment (the pre-PERSIST-03 capture included it).
        let frontier = journal.committed_frontier().unwrap();
        assert_eq!(frontier.count(), 2);
        assert!(frontier.contains(canceled.id));
        assert!(frontier.contains(surviving.id));
        assert_eq!(frontier.to_set(), scan_set(&path));
    }

    #[test]
    fn committed_frontier_rereads_when_the_file_disagrees() {
        let dir = TestDir::new("frontier-file-disagrees");
        let path = dir.journal();
        let mut journal = T1Journal::open(&path).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        let oracle = scan_set(&path);
        // Foreign bytes past the journal's verified end (the sidecar
        // lock is advisory on Unix — the data file's bytes are never
        // range-locked by design): the file now disagrees with the
        // live state.
        {
            let mut foreign = OpenOptions::new().append(true).open(&path).unwrap();
            foreign.write_all(&[0u8; 32]).unwrap();
        }
        let disagreed_len = fs::metadata(&path).unwrap().len();
        let before = classified_bytes_total();
        let frontier = journal.committed_frontier().unwrap();
        let reread = classified_bytes_total() - before;
        assert!(reread > 0, "the disagreement triggered the reread");
        assert_eq!(
            frontier.to_set(),
            oracle,
            "the reread reproduced the scan's membership (the foreign bytes \
             are an inert tail)"
        );
        // Read-only: the live state is untouched (the tail is NOT
        // truncated, the foreign bytes stay, the membership stands).
        assert_eq!(journal.transactions().len(), 2);
        assert_eq!(
            fs::metadata(&path).unwrap().len(),
            disagreed_len,
            "the reread never mutated the file"
        );
    }

    #[test]
    fn committed_frontier_serves_the_ambiguous_window_like_the_scan() {
        let dir = TestDir::new("frontier-ambiguous");
        let path = dir.journal();
        let mut input = tx_input(1);
        let mut journal = faulted(&path, JournalFaultPoint::CommitWritten).unwrap();
        // The commit frame is fully written; the injected failure
        // fires before the sync acknowledgment returns — the classic
        // ambiguous window with `needs_reconciliation` set.
        assert!(matches!(
            journal.append_transaction(&mut input),
            Err(JournalError::AmbiguousCommit { .. })
        ));
        let id = input.transaction_id().unwrap();
        // The LIVE state excludes the unresolved frame (never a
        // guessed commitment)...
        assert!(!journal.is_committed(id));
        // ...while the frontier's REQUIRED REREAD reports the file's
        // own truth — exactly what the pre-PERSIST-03 scan (and the
        // differential oracle `scan_file`) reads over the same bytes.
        let frontier = journal.committed_frontier().unwrap();
        assert_eq!(frontier.to_set(), scan_set(&path));
        assert!(
            frontier.contains(id),
            "the possibly-present frame is included"
        );
        // Read-only: the reread never adopted the frame into the
        // live state and never fabricated an acknowledgment.
        assert!(!journal.is_committed(id));
        assert!(!journal.acknowledged_this_session(id));
    }
}

/// (P3-L5, B02) THE STREAMING READER'S DIFFERENTIAL ORACLE — the
/// lane's mandatory test shape, in its own file: the corpus
/// generator and the equivalence assertions proving the production
/// streaming scan/open/refresh paths byte-identical to the
/// whole-file reader (preserved in-tree, test-gated, as the
/// reference). See the module's own documentation for the corpus
/// discipline and the in-module placement rationale.
#[cfg(test)]
#[path = "journal_streaming_differential.rs"]
mod journal_streaming_differential;
