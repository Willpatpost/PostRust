//! (CA-17, Q08) THE CONFIRMED-IDENTITY RESIDENCY DESIGN RECORD and
//! its bounded first step — the authenticated cold
//! membership/producer retrieval.
//!
//! ## The finding (verified against source before this module
//! existed)
//!
//! The settled-transaction watermark (P3-L6) bounds WORK, not
//! RESIDENCY. Three structures grow monotonically with confirmed
//! history no matter where the watermark sits:
//!
//! * `CommitVerifier::confirmed` — one `BTreeMap` entry per
//!   chain-confirmed identity, for the session's lifetime AND across
//!   sessions (every open's chain walk re-collects every batch entry
//!   the chain still proves). The coverage shed drops only the
//!   `coverage` Vec; the entry itself — the producing transaction,
//!   the effect commitment, the confirming revision, the epoch — is
//!   retained forever ("the dedup membership is NEVER dropped", the
//!   L6 contract).
//! * `CommitVerifier::shed_coverage` — one `HashSet` slot per shed
//!   identity, unbounded in the shed population.
//! * `CommitVerifier::shed_eligible` — bounded (the documented grace
//!   window), the one already-bounded term.
//!
//! The rotation bounds the JOURNAL side (retired transactions
//! re-anchor into a fresh generation) but not this map: the rotation
//! classification itself consults `is_confirmed`, and the confirmed
//! batches must stay chain-reachable because they ARE the dedup
//! authority — delete one and a re-submitted identity would
//! re-confirm (a double install). The map's population is therefore
//! "every confirmed identity whose batch the chain still proves",
//! which is total confirmed history under the current reclaim
//! policy. The session-open walk that rebuilds it is O(chain) — the
//! honest cost the pipeline documents — and the map it builds is the
//! in-session dedup surface every commit consults.
//!
//! ## Why the metadata cannot simply be dropped
//!
//! Three duties ride on the hot map today, and any eviction must
//! preserve them (the audit's preservation list, each with its
//! load-bearing call sites):
//!
//! * **Duplicate detection**: `is_confirmed` (the rotation's
//!   retirement classification, the actionable scan's filter), the
//!   conflicting-reuse refusal in `CommitAuthority::stage`, and the
//!   exact-provenance comparisons in the actionable scan and the
//!   remaining-keys filter (`ConfirmedView::confirmed`).
//! * **Retry identity**: the retained `PendingAttempt`'s re-filter
//!   over the confirmed view — a retry must see which of its keys
//!   another writer confirmed, with the exact provenance.
//! * **Provenance**: `confirmed_evidence` (the recovery composition's
//!   chain-side input) and the receipts' per-key evidence.
//!
//! ## The cold tier that already exists
//!
//! The chain IS the authenticated cold store: hash-verified records
//! (the medium's `read_record`/`read_object` verify content against
//! identity), gap-aware below reclaimed ranges (the checkpoint
//! metadata's skip tables), every batch entry re-derivable exactly
//! (`walk_chain`'s collection). A cold query for one identity is a
//! targeted walk — `probe_confirmed`, this module's primitive:
//! the same descent, the same verified reads, the same
//! conflicting-reuse refusal, answered WITHOUT the in-memory map.
//! It is O(chain) per query — the honest cold cost the measurement
//! rows below characterize (that cost is the DESIGN INPUT for the
//! bounded-retrieval decision, not a defect of the primitive).
//!
//! ## The options considered
//!
//! * **(a) Evict + per-query chain walks**: correct, zero new
//!   machinery — but the commit path's duplicate check would pay
//!   O(chain) per actionable key, regressing the per-commit cost the
//!   watermark just bounded. Rejected as the standing shape;
//!   acceptable as the rare path.
//! * **(b) A rotation-authored confirmed ledger**: a content object
//!   written at each rotation boundary carrying the
//!   confirmed-identity → (producing transaction, revision, epoch)
//!   table (the coverage detail stays in the batches — it is what
//!   the shed already trades), hash-chained into the chain itself.
//!   The cold lookup then reads ONE object plus its chain
//!   verification — bounded per generation, re-authored at each
//!   rotation. This aligns with the P3 design's precedent that
//!   REJECTED on-medium indexes for the journal read path
//!   ("duplicates rotation's job, adds a trust surface"): the ledger
//!   is authored AT the rotation — the existing compaction point —
//!   not maintained as a second index.
//! * **(c) A lossy membership filter per generation** (Bloom-class):
//!   compact, but eviction decisions need exactness and every false
//!   positive pays the full walk anyway. Rejected.
//!
//! **THE RECOMMENDATION (staged, design-first):**
//!
//! * **Stage 1 (THIS LANE, the bounded first step):** the
//!   cold-retrieval primitive itself — `probe_confirmed` — plus
//!   the residency measurement surface
//!   ([`crate::pipeline::RetentionStats::confirmed_residency_bytes`]
//!   and `shed_residency_bytes`) plus the boundary-query proof: an
//!   identity whose coverage the shed dropped answers the COLD path
//!   with its full chain-proven coverage, closing today's honest
//!   in-session refusal gap (`confirmed_coverage` refuses shed
//!   detail; the cold path re-derives it). No eviction, no behavior
//!   change to any existing path — the map stays exactly as today.
//! * **Stage 2 (a future lane, gated on measurement):** the
//!   rotation-authored ledger (option b) and the eviction of
//!   settle-proven identities beyond a documented grace bound —
//!   eligible exactly when the producing transaction is settled
//!   (the shed's eligibility proof) AND subsumed below the anchor
//!   boundary (the rotation's retirement rule) — with the evicted
//!   map provably equal to what a fresh open re-collects (the
//!   equivalence bar this module's tests establish for the probe).
//!   The gate: the measured cold-walk latency vs the ledger-read
//!   cost at the owner-rig scale.
//! * **Stage 3 (coordination):** the reclaim side — what history
//!   the chain retains decides what cold retrieval can prove; the
//!   skip-table discipline already preserves reachability to
//!   retained batches, and the ledger would carry the membership
//!   past batch reclamation.
//!
//! ## The invariants any eviction must preserve (the test bar)
//!
//! Duplicate detection, retry identity, and provenance across BOTH
//! providers (the primitive is generic over
//! [`CanonicalMedium`]; the tests run the local file medium and the
//! SQLite medium); the fresh-open equivalence (the cold answer IS
//! the fresh walk's answer — pinned here); the fail-closed arms
//! (missing history, conflicting reuse — pinned here, error-shape
//! identical to the walk's); wire-invisibility (the residency
//! surfaces are never serialized, never fingerprint inputs — the
//! `RetentionStats` discipline).
//!
//! ## `[ASSUMPTION]` markers (the owner decisions the design defers)
//!
//! * The stage-2 grace bound for ENTRY eviction (mirroring
//!   [`crate::pipeline::SETTLED_COVERAGE_RETAINED`]'s 1,024 and its
//!   own pending owner-rig data point).
//! * The ledger's per-generation size budget (the number of
//!   confirmed identities a rotation generation may retain before
//!   the ledger itself needs tiering).
//! * The eviction eligibility's subsumption arm (the anchor
//!   boundary's per-region episodes — the rotation's rule, applied
//!   to map residency).
//!
//! ## The R07 census (this module's test suite)
//!
//! The Sol re-audit's memory-transaction consolidation investigation
//! (R07) extends the same measurement surface to EVERY
//! transaction-bookkeeping surface — the journal's decoded committed
//! history, the authority's tracked-key map, the staged accrual, and
//! the retained attempt joined the confirmed map and the shed
//! discriminator in [`crate::pipeline::RetentionStats`]. The census
//! row and its design record live here:
//! `r07_bookkeeping_census_grows_linearly_at_fixed_live_obligations`
//! and
//! `docs/engineering-excellence/INVESTIGATION-R07-transaction-consolidation.md`
//! (swept 2026-11-29, recoverable at `8760724`).

use crate::checkpoint::{CHECKPOINT_METADATA_DOMAIN, CheckpointMetadata};
use crate::consequence::ConsequenceId;
use crate::envelope::ClassifiedSpan;
use crate::hash::Hash;
use crate::journal::TransactionId;
use crate::medium::{AppendOutcome, CanonicalMedium, MediumError, StoredObject};
use crate::pipeline::{
    BatchEntry, CONSEQUENCE_BATCH_DOMAIN, ConfirmedEntry, ConsequenceBatch, MAX_BATCH_ENTRIES,
    PipelineError,
};
use crate::record::{AuthorityMode, RevisionRecord};
use engine_core::{Decoder, Encoder, SaveError};

/// The authenticated cold membership/producer retrieval — the
/// chain-side answer for ONE identity, derived without the in-memory
/// confirmed map: the same gap-aware head-down hash-verified descent
/// [`crate::pipeline::CommitVerifier::walk_chain`] runs, targeted at
/// one `ConsequenceId`.
///
/// * **Authenticated by construction**: every record is read through
///   the medium's hash-verifying `read_record`; every consequence
///   batch through the verified `read_object` + strict decode — the
///   probe trusts nothing the walk itself would not trust.
/// * **The same fail-closed arms as the walk**: a missing parent
///   outside a skip table's sanctioned gaps refuses
///   `MissingObject`; a second chain revision claiming the identity
///   refuses `CanonicalIdentityConflict` with the SAME
///   first-is-older/second-is-newer shape the walk's insert check
///   produces (the probe never guesses which claim is
///   authoritative).
/// * **The fresh-open answer**: the entry returned is exactly the
///   entry a freshly opened pipeline's session walk would collect
///   for this identity — the eviction-boundary query surface.
/// * **O(chain) per query** — every batch object on the chain is
///   verified and decoded (the conflict arm requires the full
///   descent). This is the honest cold cost the design record's
///   stage-2 gate measures; the working set stays bounded (one batch
///   object at a time, never the chain materialized).
/// * **Termination is structural, not emergent** (F-30): a
///   visited-set refuses a cyclic medium `cycle`-typed at the first
///   repeated revision — the descent can never loop, whatever the
///   store's shape.
pub(crate) fn probe_confirmed<M: CanonicalMedium>(
    medium: &mut M,
    id: ConsequenceId,
) -> Result<Option<ConfirmedEntry>, PipelineError> {
    let Some(head) = medium.head()? else {
        // An unfounded medium confirms nothing — the walk's own
        // graceful shape.
        return Ok(None);
    };
    // The descent is head-down (newest first), so the FIRST claim
    // met is the NEWEST. The conflict arm reports the walk's shape —
    // first_revision the OLDER claim, second_revision the NEWER —
    // and errors eagerly at the second claim (the walk's insert
    // check fires at the first duplicate; a third can never matter).
    let mut newest_claim: Option<(Hash, u64, BatchEntry)> = None;
    let mut cursor = head;
    // (F-30) The descent's own termination guarantee: a revision
    // already visited refuses `cycle`-typed — the survivor walk's
    // rule, mirrored — so a crafted cyclic medium can never loop
    // here, whatever the store's shape.
    let mut seen: std::collections::BTreeSet<Hash> = std::collections::BTreeSet::new();
    // The compacted-mode skip table (PP-B3): an absent parent is a
    // gap legitimate only under the most recent on-chain MK's skip
    // table — the walk's rule, mirrored exactly (owner/self-skip
    // selection included).
    let mut skip_table: Option<(Hash, CheckpointMetadata)> = None;
    loop {
        if !seen.insert(cursor) {
            return Err(MediumError::Chain { rule: "cycle" }.into());
        }
        let record: RevisionRecord = medium.read_record(&cursor)?;
        let parent = record.parent;
        let current = cursor;
        // The checkpoint-metadata detection runs on the record's
        // FIRST content object (the walk's placement).
        if let Some(object) = record.content_refs.first() {
            let class = medium.classify_object(object)?;
            if class.domain.as_deref() == Some(CHECKPOINT_METADATA_DOMAIN) {
                // (PERSIST-17, the p17 follow-up lane) The walk-core
                // lock-free read: this descent and every other
                // converted object read in this file run as CLIENTS
                // of the medium (no HEAD.lock held across the walk —
                // each public call coordinates itself); the objects
                // are chain-published content under the
                // single-writer discipline.
                let bytes = medium.read_object_unlocked(object)?;
                let metadata = CheckpointMetadata::decode(&bytes).map_err(PipelineError::Format)?;
                skip_table = Some((current, metadata));
            }
        }
        // The batch collection runs over ALL content refs — the
        // store is domain-agnostic; only consequence batches carry
        // keys.
        for content in &record.content_refs {
            let class = medium.classify_object(content)?;
            if class.domain.as_deref() != Some(CONSEQUENCE_BATCH_DOMAIN) {
                continue;
            }
            let bytes = medium.read_object_unlocked(content)?;
            let batch = ConsequenceBatch::decode(&bytes).map_err(PipelineError::Format)?;
            for entry in batch.entries {
                if entry.id != id {
                    continue;
                }
                if let Some((newer_revision, _, _)) = &newest_claim {
                    return Err(PipelineError::CanonicalIdentityConflict {
                        id,
                        // The OLDER claim (this one, met second in
                        // the descent) is the walk's
                        // `first_revision`.
                        first_revision: current,
                        // The NEWER claim (met first) is the walk's
                        // `second_revision`.
                        second_revision: *newer_revision,
                    });
                }
                newest_claim = Some((current, record.epoch, entry));
            }
        }
        match parent {
            Some(parent) => match medium.read_record(&parent) {
                Ok(_) => cursor = parent,
                Err(MediumError::MissingObject { .. }) => {
                    let Some((owner, table)) = skip_table.as_ref() else {
                        return Err(PipelineError::Medium(MediumError::MissingObject {
                            hash: parent,
                        }));
                    };
                    let target = if current == *owner {
                        table
                            .self_skip()
                            .map(|entry| entry.nearest_retained_ancestor)
                    } else {
                        table
                            .skip_for(&current)
                            .map(|entry| entry.nearest_retained_ancestor)
                    };
                    let Some(target) = target else {
                        return Err(PipelineError::Medium(MediumError::MissingObject {
                            hash: parent,
                        }));
                    };
                    cursor = target;
                }
                Err(other) => return Err(other.into()),
            },
            None => break,
        }
    }
    Ok(newest_claim.map(|(revision, epoch, entry)| ConfirmedEntry {
        coverage: entry.coverage,
        transaction: entry.transaction,
        effect: entry.effect,
        revision,
        epoch,
    }))
}

// =========================================================================
// (CA-17 stage 2 / D-EE-11 item 3, T13+T14) THE COORDINATED EVICTION
// MECHANISM — the rotation-authored confirmed ledger, the bounded
// resident set, and the cold restage path.
//
// * **The ledger** — a per-generation DELTA of content objects
//   appended at each rotation boundary naming what publication
//   wrote: one directory object (the founding snapshot, the
//   cumulative count, the previous generation's directory hash,
//   the cumulative membership sketch, this generation's segment
//   directory) plus the sorted, byte-bounded segment objects
//   carrying (identity → producing transaction, effect commitment,
//   confirming revision, epoch). The coverage detail deliberately
//   STAYS in the batches (the shed's own trade): the ledger is the
//   membership/provenance index, the chain's batch objects remain
//   the per-key authority the restage re-reads and strictly
//   verifies.
// * **The directory chain** — each generation's directory names the
//   previous generation's directory BY OBJECT IDENTITY (hash), not
//   by record position: the cold lookup follows object reads, so
//   the chain survives record reclamation (the reclaim-side
//   survivor expansion below keeps the objects themselves).
// * **The Bloom sketch** — a FIXED-SIZE cumulative membership
//   filter carried in every directory, rebuilt at each rotation as
//   the union of the previous sketch and this generation's
//   identities (bit-OR union: the parameters are compile-time
//   constants, so every generation's sketch unions exactly). A
//   Bloom NEGATIVE is proof of absence (Bloom filters have no
//   false negatives — the construction inserts every table
//   identity in the same authorship loop, pinned by the battery):
//   the negative answer is what makes the cold miss BOUNDED — no
//   segment is read, no descent runs. A Bloom POSITIVE pays the
//   exact segment lookup (a false positive costs reads, never
//   correctness). The owner's rule holds: a false negative can
//   never permit a duplicate consequence because none can exist.
// * **The bounded resident set** — the open walk stops batch
//   collection at the newest reachable ledger revision (the
//   founding arrives FROM the directory; the medium's own cold
//   walk remains the ancestry verifier below), and the map's
//   population is keyed by UNRESOLVED OBLIGATIONS: every identity
//   the active journal tracks (the scan, the recovery
//   composition, and the promotions all run over it), the retained
//   pending attempt, and the shed grace window — plus a bounded
//   LRU of restaged entries. NOT the lifetime consequence count.
// * **The restage** — on demand, batched: the directory chain
//   walked once per restage, one segment read per intersecting
//   range, bounded scratch (one segment at a time), then the
//   STRICT point verification: the entry's named revision is read
//   back through the medium's hash-verified reads and its batch's
//   claim must match the ledger's (transaction, effect, epoch) —
//   a mismatch is a typed refusal, NEVER a false confirmation. A
//   missing producing revision under a sanctioned reclaim gap
//   trusts the chain-verified ledger with the coverage REFUSED
//   (the shed's own contract shape); any other absence or damage
//   fails closed.
// * **The no-ledger compatibility path** — a chain with no
//   rotation ledger (every pre-eviction save, every never-rotated
//   campaign) behaves byte-identically to before: the full open
//   walk, the probe-descent cold path. The differential battery's
//   no-ledger corpora pin this.
//
// THE HONEST COST STATEMENT (measured in the census rows below):
// the open walk still reads every record and classifies each
// record's first content object below the boundary (skip-table
// detection), and the MEDIUM's own cold walk still hash-verifies
// every object at open (the per-open historical integrity — the
// T29 prefix-summary lane's separately-approved conditional
// business). What this mechanism bounds: the batch PAYLOAD reads
// and decodes below the boundary, and the RESIDENT set itself.
// =========================================================================

/// The confirmed-ledger directory object's versioned domain (the
/// maintenance-authored wire family precedent: the reclamation
/// ledger's `engine-persist/reclamation-ledger/1` naming).
pub const CONFIRMED_LEDGER_DOMAIN: &str = "engine-persist/confirmed-ledger/1";
pub const CONFIRMED_LEDGER_VERSION: u32 = 1;
/// The ledger revision's idempotency-key domain (deterministically
/// derived from the directory's content identity — a retried
/// authorship of the same content carries the same key, so the
/// chain-wide uniqueness makes the retry idempotent).
pub const CONFIRMED_LEDGER_KEY_DOMAIN: &str = "engine-persist/confirmed-ledger-key/1";

/// **[ASSUMPTION: pod-measured, rig calibration pending]** the
/// cumulative membership sketch's FIXED bit capacity. Fixed — not
/// count-derived — so every generation's sketch unions by bit-OR
/// and the resident copy is a constant budget, never a history
/// term. 2^23 bits (1 MiB) holds ~1M identities above 8
/// bits/entry (≈2% false positives); the saturation row REPORTS
/// the load factor past 4 bits/entry, never silently accepting it
/// (a saturated sketch costs segment reads, never correctness).
pub const CONFIRMED_LEDGER_BLOOM_BITS: u64 = 1 << 23;
/// **[ASSUMPTION: pod-measured, rig calibration pending]** the
/// sketch's hash-function count (k=6 at m/n≈8.4 is near-optimal).
pub const CONFIRMED_LEDGER_BLOOM_HASHES: u32 = 6;
/// Historical v1 payload budget. The wire also carries three u64
/// length prefixes per row and the segment header. Changing the cut
/// would change the segment hashes and every downstream record.
pub const CONFIRMED_LEDGER_SEGMENT_BYTES: usize = 1 << 16;
/// Documented maximum for one generation's segment count (bounded
/// decode).
pub const MAX_CONFIRMED_LEDGER_SEGMENTS: u64 = 1 << 16;
/// One ledger entry's payload size (identity 16 + transaction 32
/// + effect 32 + revision 32 + epoch 8).
const CONFIRMED_LEDGER_ENTRY_BYTES: usize = 16 + 32 + 32 + 32 + 8;
const LEDGER_WIRE_ROW: usize = CONFIRMED_LEDGER_ENTRY_BYTES + 3 * 8;
/// The directory-chain walk's bound (the generations a cold lookup
/// descends — the established bounded-walk discipline).
const MAX_LEDGER_DIRECTORY_HOPS: u64 = 1 << 20;

/// The ledger revision's deterministic idempotency key — the
/// SHA-256 over the key domain, the directory's content identity,
/// and the PARENT HEAD the publication appends at (the consequence
/// batch's own discipline: the key IS the content, POSITION-TIED).
///
/// (P5, the adversarial pre-commit review's material finding) THE
/// POSITION-INDEPENDENT KEY'S SPENT-KEY LIVELOCK, closed: a key over
/// the directory content ALONE is position-independent, so a later
/// publication arriving at the same content-derived key AFTER the
/// original ledger record was reclaimed (the ledger RECORDS stay
/// reclaimable — only the directory/segment objects are survivors)
/// could find the key spent in the medium's permanent index (the
/// reclaimed-key rejection, the S1-reuse discipline) with the keyed
/// descent unable to find the gone record — the append refuses
/// `duplicate-idempotency-key` on every retry, a livelock. Tying
/// the key to the parent head closes it: the authorship appends at
/// the CURRENT head, which strictly advances, so a reclaimed
/// publication's (content, parent) pair is unrepresentable at any
/// later authorship — the only key recurrence is the genuine
/// same-cut retry (the same head, the same content), which the
/// keyed descent finds and verifies byte for byte.
pub(crate) fn confirmed_ledger_idempotency_key(directory_hash: &Hash, parent: &Hash) -> Vec<u8> {
    use engine_core::sha256::Sha256;
    let mut hasher = Sha256::new();
    hasher.update(CONFIRMED_LEDGER_KEY_DOMAIN.as_bytes());
    hasher.update(directory_hash.as_bytes());
    hasher.update(parent.as_bytes());
    let digest: [u8; 32] = hasher.finish();
    digest.to_vec()
}

/// One cold-ledger entry — the membership/provenance row naming
/// what publication wrote for one identity: the producing
/// transaction, the effect commitment, the CONFIRMING REVISION (the
/// restage's point-verification target), and its epoch. The
/// coverage detail stays in the batch (the shed's trade).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedLedgerEntry {
    pub id: ConsequenceId,
    pub transaction: TransactionId,
    pub effect: Hash,
    pub revision: Hash,
    pub epoch: u64,
}

impl ConfirmedLedgerEntry {
    fn write(&self, enc: &mut engine_core::Encoder) {
        enc.write_u32(self.id.region);
        enc.write_u64(self.id.episode);
        enc.write_u32(self.id.npc);
        enc.write_bytes(self.transaction.0.as_bytes());
        enc.write_bytes(self.effect.as_bytes());
        enc.write_bytes(self.revision.as_bytes());
        enc.write_u64(self.epoch);
    }

    fn read(dec: &mut engine_core::Decoder<'_>) -> Result<Self, SaveError> {
        let region = dec.read_u32()?;
        let episode = dec.read_u64()?;
        let npc = dec.read_u32()?;
        let transaction = TransactionId(read_hash(dec)?);
        let effect = read_hash(dec)?;
        let revision = read_hash(dec)?;
        let epoch = dec.read_u64()?;
        Ok(ConfirmedLedgerEntry {
            id: ConsequenceId::new(region, episode, npc),
            transaction,
            effect,
            revision,
            epoch,
        })
    }
}

/// One sorted, byte-bounded ledger segment — this generation's
/// delta rows, ascending unique by identity (the batch's own
/// canonical order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedLedgerSegment {
    pub entries: Vec<ConfirmedLedgerEntry>,
}

impl ConfirmedLedgerSegment {
    fn start(count: usize) -> Encoder {
        // Domain length, discriminator, row count, then fixed-size rows.
        let header = 8 + CONFIRMED_LEDGER_DOMAIN.len() + 1 + 8;
        let mut enc = Encoder::with_capacity(header + count * LEDGER_WIRE_ROW);
        enc.write_str(CONFIRMED_LEDGER_DOMAIN);
        enc.write_u8(2);
        enc.write_count(count);
        enc
    }

    /// Canonical bytes (strictly ordered and unique).
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, SaveError> {
        const SECTION: &str = "confirmed-ledger-segment";
        let mut enc = Self::start(self.entries.len());
        let mut prev: Option<&ConsequenceId> = None;
        for entry in &self.entries {
            if let Some(prior) = prev
                && entry.id <= *prior
            {
                return Err(SaveError::Order { section: SECTION });
            }
            prev = Some(&entry.id);
            entry.write(&mut enc);
        }
        Ok(enc.into_bytes())
    }

    /// Strict decode (fail-closed: domain, discriminator, bounded
    /// counts against the remaining bytes, ascending unique
    /// identities, no trailing).
    pub fn decode(bytes: &[u8]) -> Result<Self, SaveError> {
        const SECTION: &str = "confirmed-ledger-segment";
        let mut dec = Decoder::new(bytes);
        dec.read_domain(CONFIRMED_LEDGER_DOMAIN)?;
        let kind = dec.read_u8()?;
        if kind != 2 {
            return Err(SaveError::Version {
                observed: u32::from(kind),
                supported: 2,
            });
        }
        let count = dec.read_count(MAX_BATCH_ENTRIES, SECTION, "entry-count")?;
        let remaining = dec.remaining() as u64;
        if count > remaining / LEDGER_WIRE_ROW as u64 {
            return Err(SaveError::Limit {
                section: SECTION,
                kind: "entry-count",
                value: count,
                max: remaining / LEDGER_WIRE_ROW as u64,
            });
        }
        let mut entries = Vec::with_capacity(count as usize);
        let mut prev: Option<ConsequenceId> = None;
        for _ in 0..count {
            let entry = ConfirmedLedgerEntry::read(&mut dec)?;
            if let Some(prior) = prev
                && entry.id <= prior
            {
                return Err(SaveError::Order { section: SECTION });
            }
            prev = Some(entry.id);
            entries.push(entry);
        }
        dec.finish()?;
        Ok(ConfirmedLedgerSegment { entries })
    }
}

/// The directory's reference to one segment: the object identity,
/// the row count, and the identity RANGE (the sorted-segment
/// discipline makes the range exact — a point lookup outside every
/// range reads nothing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedLedgerSegmentRef {
    pub hash: Hash,
    pub entries: u64,
    pub first: ConsequenceId,
    pub last: ConsequenceId,
}

/// The cumulative membership sketch — a fixed-capacity Bloom filter
/// over EVERY identity the ledger chain covers. Construction
/// completeness: the authorship inserts every segment identity in
/// the same loop that writes the rows (the battery pins that every
/// table identity answers positive); union is bit-OR (the params are
/// the compile-time constants above, enforced at decode); a
/// negative is absence (Bloom filters have no false negatives).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedBloom {
    bits: Vec<u8>,
}

impl ConfirmedBloom {
    /// The empty sketch (the first generation's base).
    pub fn empty() -> Self {
        ConfirmedBloom {
            bits: vec![0u8; CONFIRMED_LEDGER_BLOOM_BITS as usize / 8],
        }
    }

    fn index_pair(id: &ConsequenceId) -> (u64, u64) {
        use engine_core::sha256::Sha256;
        let mut hasher = Sha256::new();
        hasher.update(b"engine-persist/confirmed-ledger-bloom");
        hasher.update(&id.region.to_le_bytes());
        hasher.update(&id.episode.to_le_bytes());
        hasher.update(&id.npc.to_le_bytes());
        let digest: [u8; 32] = hasher.finish();
        (
            u64::from_le_bytes(digest[0..8].try_into().unwrap()),
            u64::from_le_bytes(digest[8..16].try_into().unwrap()),
        )
    }

    /// Inserts one identity (the authorship loop — every row's
    /// identity passes through here).
    pub fn insert(&mut self, id: &ConsequenceId) {
        let (h1, h2) = Self::index_pair(id);
        for step in 0..CONFIRMED_LEDGER_BLOOM_HASHES as u64 {
            let index = (h1.wrapping_add(step.wrapping_mul(h2))) % CONFIRMED_LEDGER_BLOOM_BITS;
            self.bits[index as usize / 8] |= 1 << (index % 8);
        }
    }

    /// Whether the sketch MAY hold the identity (a negative is
    /// proof of absence).
    pub fn may_contain(&self, id: &ConsequenceId) -> bool {
        let (h1, h2) = Self::index_pair(id);
        for step in 0..CONFIRMED_LEDGER_BLOOM_HASHES as u64 {
            let index = (h1.wrapping_add(step.wrapping_mul(h2))) % CONFIRMED_LEDGER_BLOOM_BITS;
            if self.bits[index as usize / 8] & (1 << (index % 8)) == 0 {
                return false;
            }
        }
        true
    }

    /// The bit-OR union (same fixed parameters — enforced by the
    /// byte length at decode).
    pub fn union(&mut self, other: &ConfirmedBloom) {
        for (own, theirs) in self.bits.iter_mut().zip(other.bits.iter()) {
            *own |= *theirs;
        }
    }

    fn write(&self, enc: &mut Encoder) {
        enc.write_bytes(&self.bits);
    }

    fn read(dec: &mut engine_core::Decoder<'_>) -> Result<Self, SaveError> {
        let bits = dec.read_bytes(CONFIRMED_LEDGER_BLOOM_BITS / 8 + 1, "confirmed-ledger")?;
        if bits.len() != CONFIRMED_LEDGER_BLOOM_BITS as usize / 8 {
            return Err(SaveError::Integrity(
                "confirmed-ledger/bloom-parameter-mismatch",
            ));
        }
        Ok(ConfirmedBloom {
            bits: bits.to_vec(),
        })
    }
}

/// One generation's confirmed-ledger directory — the cold store's
/// root: the founding snapshot (the open walk's stop takes the
/// founding FROM here), the cumulative covered count (the sketch's
/// load-factor report), the previous generation's directory (the
/// object-identity chain that survives record reclamation), the
/// cumulative membership sketch, and this generation's segment
/// directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedLedgerDirectory {
    pub founding: Hash,
    pub authority: AuthorityMode,
    pub campaign_id: String,
    /// The cumulative identities covered by the whole directory
    /// chain (the sketch's load factor; the saturation report's
    /// input).
    pub cumulative: u64,
    /// The previous generation's directory object identity, if any.
    pub previous: Option<Hash>,
    pub bloom: ConfirmedBloom,
    pub segments: Vec<ConfirmedLedgerSegmentRef>,
}

impl ConfirmedLedgerDirectory {
    /// Canonical bytes (strict: bounded, ordered, non-overlapping
    /// segments ascending by identity range).
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, SaveError> {
        const SECTION: &str = "confirmed-ledger";
        if self.segments.len() as u64 > MAX_CONFIRMED_LEDGER_SEGMENTS {
            return Err(SaveError::Limit {
                section: SECTION,
                kind: "segment-count",
                value: self.segments.len() as u64,
                max: MAX_CONFIRMED_LEDGER_SEGMENTS,
            });
        }
        let mut enc = Encoder::new();
        enc.write_str(CONFIRMED_LEDGER_DOMAIN);
        enc.write_u8(1); // the directory discriminator
        enc.write_u32(CONFIRMED_LEDGER_VERSION);
        enc.write_bytes(self.founding.as_bytes());
        enc.write_u8(match self.authority {
            AuthorityMode::Standalone => 0,
            AuthorityMode::Shared => 1,
        });
        enc.write_str(&self.campaign_id);
        enc.write_u64(self.cumulative);
        match self.previous {
            Some(previous) => {
                enc.write_count(1);
                enc.write_bytes(previous.as_bytes());
            }
            None => enc.write_count(0),
        }
        self.bloom.write(&mut enc);
        enc.write_count(self.segments.len());
        let mut prev_last: Option<&ConsequenceId> = None;
        for segment in &self.segments {
            if segment.entries == 0 || segment.first > segment.last {
                return Err(SaveError::Integrity(
                    "confirmed-ledger/segment-range-incoherent",
                ));
            }
            if let Some(prior) = prev_last
                && segment.first <= *prior
            {
                return Err(SaveError::Order { section: SECTION });
            }
            prev_last = Some(&segment.last);
            enc.write_bytes(segment.hash.as_bytes());
            enc.write_u64(segment.entries);
            enc.write_u32(segment.first.region);
            enc.write_u64(segment.first.episode);
            enc.write_u32(segment.first.npc);
            enc.write_u32(segment.last.region);
            enc.write_u64(segment.last.episode);
            enc.write_u32(segment.last.npc);
        }
        Ok(enc.into_bytes())
    }

    /// Strict decode (fail-closed: domain, discriminator, version,
    /// the fixed sketch parameters, bounded counts, coherent
    /// non-overlapping ascending ranges, no trailing).
    pub fn decode(bytes: &[u8]) -> Result<Self, SaveError> {
        const SECTION: &str = "confirmed-ledger";
        let mut dec = Decoder::new(bytes);
        dec.read_domain(CONFIRMED_LEDGER_DOMAIN)?;
        let kind = dec.read_u8()?;
        if kind != 1 {
            return Err(SaveError::Version {
                observed: u32::from(kind),
                supported: 1,
            });
        }
        let version = dec.read_u32()?;
        if version != CONFIRMED_LEDGER_VERSION {
            return Err(SaveError::Version {
                observed: version,
                supported: CONFIRMED_LEDGER_VERSION,
            });
        }
        let founding = read_hash(&mut dec)?;
        let authority = match dec.read_u8()? {
            0 => AuthorityMode::Standalone,
            1 => AuthorityMode::Shared,
            _ => return Err(SaveError::Integrity("confirmed-ledger/authority-mode")),
        };
        let campaign_id = dec
            .read_str(engine_core::wire::MAX_TAG_LEN, SECTION)?
            .to_owned();
        let cumulative = dec.read_u64()?;
        let previous_count = dec.read_count(1, SECTION, "previous-count")?;
        let previous = if previous_count == 1 {
            Some(read_hash(&mut dec)?)
        } else {
            None
        };
        let bloom = ConfirmedBloom::read(&mut dec)?;
        let segment_count =
            dec.read_count(MAX_CONFIRMED_LEDGER_SEGMENTS, SECTION, "segment-count")?;
        let remaining = dec.remaining() as u64;
        // Each segment reference is exactly 32 (hash) + 8 (count) +
        // 2 × 16 (the range) bytes.
        const SEGMENT_REF_BYTES: u64 = 32 + 8 + 32;
        if segment_count > remaining / SEGMENT_REF_BYTES {
            return Err(SaveError::Limit {
                section: SECTION,
                kind: "segment-count",
                value: segment_count,
                max: remaining / SEGMENT_REF_BYTES,
            });
        }
        let mut segments = Vec::with_capacity(segment_count as usize);
        let mut prev_last: Option<ConsequenceId> = None;
        for _ in 0..segment_count {
            let hash = read_hash(&mut dec)?;
            let entries = dec.read_u64()?;
            let first = ConsequenceId::new(dec.read_u32()?, dec.read_u64()?, dec.read_u32()?);
            let last = ConsequenceId::new(dec.read_u32()?, dec.read_u64()?, dec.read_u32()?);
            if entries == 0 || first > last {
                return Err(SaveError::Integrity(
                    "confirmed-ledger/segment-range-incoherent",
                ));
            }
            if let Some(prior) = prev_last
                && first <= prior
            {
                return Err(SaveError::Order { section: SECTION });
            }
            prev_last = Some(last);
            segments.push(ConfirmedLedgerSegmentRef {
                hash,
                entries,
                first,
                last,
            });
        }
        dec.finish()?;
        Ok(ConfirmedLedgerDirectory {
            founding,
            authority,
            campaign_id,
            cumulative,
            previous,
            bloom,
            segments,
        })
    }

    /// Whether the cumulative sketch may hold the identity (a
    /// negative is proof of absence over the whole chain).
    pub fn may_cover(&self, id: &ConsequenceId) -> bool {
        self.bloom.may_contain(id)
    }

    /// The sketch's saturation report (the `[ASSUMPTION]` budget's
    /// honest observability: past 4 bits per covered identity the
    /// false-positive rate degrades — reported, never silently
    /// accepted).
    pub fn sketch_saturated(&self) -> bool {
        self.cumulative.saturating_mul(4) > CONFIRMED_LEDGER_BLOOM_BITS
    }
}

fn read_hash(dec: &mut engine_core::Decoder<'_>) -> Result<Hash, SaveError> {
    let bytes = dec.read_bytes(32, "confirmed-ledger")?;
    Hash::from_bytes(bytes).ok_or(SaveError::Integrity("confirmed-ledger/hash"))
}

/// Whether an object's bytes are a confirmed-ledger DIRECTORY (the
/// domain tag plus the directory discriminator). The ledger
/// revision's content refs are HASH-SORTED (the record builder's
/// canonical order), so NO position in the ref list is meaning: the
/// recognition is by content — the domain and the discriminator
/// byte — exactly where the whole-bytes reader would decode. A
/// segment object (the same domain, discriminator 2) is NOT a
/// directory. Public: the downstream consumers' domain-classifying
/// walks (the checkpoint range walk) recognize the family through
/// this ONE interpretation, never a second decoder.
pub fn is_ledger_directory(bytes: &[u8]) -> bool {
    let mut dec = Decoder::new(bytes);
    let Ok(domain) = dec.read_str(engine_core::wire::MAX_TAG_LEN, "confirmed-ledger-peek") else {
        return false;
    };
    if domain != CONFIRMED_LEDGER_DOMAIN {
        return false;
    }
    matches!(dec.read_u8(), Ok(1))
}

/// One authored ledger publication — the revision the rotation
/// appended, the directory's object identity, and the decoded
/// directory.
#[derive(Debug, Clone)]
pub(crate) struct AuthoredConfirmedLedger {
    pub revision: Hash,
    pub directory_hash: Hash,
    pub directory: ConfirmedLedgerDirectory,
}

/// The rotation-authored publication (the D-EE-11 item 3 ruling:
/// the ledger names what publication wrote). Builds this
/// generation's delta from the resident map's non-restaged entries
/// — the walk-collected and in-session-confirmed rows, exactly the
/// identities whose confirming revisions sit above the previous
/// boundary (the completeness input; the eviction's origin
/// discipline excludes the cold-restaged rows, which are already
/// covered below) — unions the previous sketch, splits the rows
/// into byte-bounded sorted segments, and appends ONE revision
/// referencing the directory and every segment through the
/// in-crate admission receipt (the reclamation publications' own
/// path — never the unrestricted generic append).
///
/// **(P5) THE IDEMPOTENT PUBLICATION — deterministic by cut,
/// write-once.** The reverted t13/t14 implementation stamped the
/// ledger revision with a wall-clock tick; the record identity is
/// SHA-256 over the canonical bytes, so two INDEPENDENT executions
/// of the same logical cut (the death-retry child and the clean
/// twin) published different records and every later append
/// inherited the divergence through its parent hash — the
/// kill/resume convergence invariant broke at the reclamation
/// audit's byte-identity assertion. The corrected law, pinned by
/// the differential battery:
///
/// * **Deterministic by cut:** the record's tick is derived from
///   the chain — the head record's own tick + 1 (the reclamation
///   audit's precedent, `crossing.rs`'s
///   `head.tick.saturating_add(1)`) — so the publication's bytes
///   are a pure function of the logical cut and the wall clock
///   never enters them.
/// * **Write-once:** the revision's key is the directory's content
///   identity, so a retried authorship of the same content finds
///   the installed record (the keyed descent below) and verifies it
///   byte for byte — never a double install, never a second
///   boundary.
/// * **The interrupted-authorship retry:** a rotation observing an
///   INSTALLED boundary with an EMPTY delta (the
///   death-between-authorship-and-flip shape: the ledger was
///   appended, the flip never happened, nothing new was confirmed)
///   REUSES the installed publication — the same revision and
///   directory, verified standing — never a second chained
///   directory, never a double-counted cumulative.
/// * **The empty delta over an unbounded store** (a rotation with
///   no confirmed history) publishes NOTHING: the store keeps the
///   no-ledger compatibility shape (every pre-eviction save's
///   form), returned as `None`.
pub(crate) fn author_confirmed_ledger<M: CanonicalMedium>(
    medium: &mut M,
    delta: &std::collections::BTreeMap<ConsequenceId, ConfirmedEntry>,
    cold: Option<&ColdLedger>,
    founding: (Hash, AuthorityMode, &str),
) -> Result<Option<AuthoredConfirmedLedger>, PipelineError> {
    let head = medium.head()?.ok_or(PipelineError::UnfoundedMedium)?;
    let head_record = medium.read_record(&head)?;
    let head_epoch = head_record.epoch;
    head_epoch
        .checked_add(1)
        .ok_or(PipelineError::Medium(MediumError::Chain {
            rule: "epoch-regression",
        }))?;
    // (P5) THE WRITE-ONCE REUSE: an authorship observing an
    // installed boundary with an empty delta IS a retry over the
    // same logical cut (nothing new was confirmed above the
    // boundary) — the installed publication is the result. The
    // boundary record and its directory are read back through the
    // medium's hash-verified reads and the directory's stored bytes
    // must hash to its identity: the reuse verifies the installed
    // publication STANDS, never trusts the walk's cached snapshot.
    if delta.is_empty() {
        return match cold {
            None => Ok(None),
            Some(cold) => {
                let boundary_record = medium.read_record(&cold.boundary)?;
                if !boundary_record.content_refs.contains(&cold.directory_hash) {
                    return Err(PipelineError::Medium(MediumError::Chain {
                        rule: "confirmed-ledger/reuse-directory-absent",
                    }));
                }
                let installed_bytes = medium.read_object_unlocked(&cold.directory_hash)?;
                if crate::hash::hash_object(&installed_bytes) != cold.directory_hash {
                    return Err(PipelineError::Medium(MediumError::Chain {
                        rule: "confirmed-ledger/reuse-directory-mismatch",
                    }));
                }
                Ok(Some(AuthoredConfirmedLedger {
                    revision: cold.boundary,
                    directory_hash: cold.directory_hash,
                    directory: cold.directory.clone(),
                }))
            }
        };
    }
    // (P5) THE DETERMINISTIC TICK — the reclamation audit's own
    // rule: the head record's tick + 1. The publication's bytes are
    // a pure function of the logical cut (the head, the epoch, the
    // directory content); the wall clock never enters them, so two
    // independent executions of the same cut publish byte-identical
    // revisions and every later append converges.
    let tick = head_record.tick.saturating_add(1);
    let previous = cold.map(|cold| &cold.directory);
    // The sketch: the previous generation's cumulative filter union
    // this delta's identities (the same loop that writes the rows).
    let mut bloom = previous
        .map(|dir| dir.bloom.clone())
        .unwrap_or_else(ConfirmedBloom::empty);
    let cumulative = previous
        .map(|dir| dir.cumulative)
        .unwrap_or(0)
        .checked_add(delta.len() as u64)
        .ok_or(PipelineError::Medium(MediumError::Chain {
            rule: "confirmed-ledger/cumulative-overflow",
        }))?;
    let (segment_refs, segment_objects) = confirmed_segments(delta, &mut bloom)?;
    let directory = ConfirmedLedgerDirectory {
        founding: founding.0,
        authority: founding.1,
        campaign_id: founding.2.to_owned(),
        cumulative,
        previous: previous.map(directory_object_hash),
        bloom,
        segments: segment_refs,
    };
    let directory_bytes = directory.canonical_bytes().map_err(PipelineError::Format)?;
    let directory_object = StoredObject::new(directory_bytes)?;
    let directory_hash = directory_object.hash();
    // (P5, the shadow review's Phase B.2 pre-landing finding) THE
    // HEAD-ADJACENCY REUSE — the IN-PROCESS retry after a
    // post-append failure: a rotation that failed AFTER the ledger
    // append (the ownership-record fault clearing, a journal-manifest
    // I/O error, an Unknown outcome that actually installed) leaves
    // the session's own first ledger record at the HEAD while the
    // session's cold-boundary state is still the pre-authorship one
    // — the retried authorship recomputes the SAME directory (the
    // same delta against the same previous), but the position-tied
    // key now derives from the MOVED parent, the keyed descent
    // misses, and a SECOND chained record naming the same directory
    // would append (the double publication the shadow proved
    // empirically). The head record naming the recomputed
    // directory's identity IS this cut's own publication: REUSE it,
    // verified byte for byte. Sound against every other shape: a
    // GENUINE new rotation at a ledger-topped head computes a
    // DIFFERENT directory (its previous is the installed boundary's
    // directory, its rows the new confirmations — a fresh process —
    // or a superset chaining the stale previous — an in-process
    // rotation after new confirms), so the hash equality below is
    // reachable only by the same-cut retry.
    if head_record.content_refs.contains(&directory_hash) {
        let installed_bytes = medium.read_object_unlocked(&directory_hash)?;
        if installed_bytes != directory_object.bytes() {
            return Err(PipelineError::Medium(MediumError::Chain {
                rule: "confirmed-ledger/head-adjacency-mismatch",
            }));
        }
        return Ok(Some(AuthoredConfirmedLedger {
            revision: head,
            directory_hash,
            directory,
        }));
    }
    // The idempotent publication: the keyed descent finds a prior
    // installation of this exact content first.
    // (P5, the p5-shadow's adversarial pre-commit review) THIS ARM
    // IS A DEAD PATH under the single-writer discipline — kept as
    // the belt-and-suspenders backstop, never deleted: the key
    // below is POSITION-TIED, f(key-domain, directory content,
    // parent head), so the descent finds a record only if this
    // same directory content was already published chained onto
    // the CURRENT head. Under single-writer (the crossing holds
    // the serialization boundary; the head only ever advances),
    // any installed record with parent H sits strictly above H,
    // so no later authorship can re-derive a spent (content,
    // parent) pair. The only same-content recurrences — the two
    // retry shapes — are both served BEFORE this point by
    // dedicated arms: the fresh-process retry over an installed
    // boundary (the empty-delta write-once reuse above) and the
    // in-process post-append-failure retry (the head-adjacency
    // reuse above; the shadow's double-publication probe
    // empirically confirmed the descent MISSES in exactly that
    // window). Hence the `.first()` read below is
    // position-brittle yet UNREACHABLE today: with_content_refs
    // hash-SORTS the refs, so `.first()` names the minimum hash,
    // not necessarily the directory (the crossing.rs arms
    // recognize ledger objects by content for exactly this
    // reason). If a multi-writer discipline ever makes this arm
    // live, adopt the by-content find first.
    let key = confirmed_ledger_idempotency_key(&directory_hash, &head);
    if let Some((revision, record)) = find_record_by_key(medium, &key)? {
        let installed =
            record
                .content_refs
                .first()
                .ok_or(PipelineError::Medium(MediumError::Chain {
                    rule: "confirmed-ledger/installed-directory-absent",
                }))?;
        let installed_bytes = medium.read_object_unlocked(installed)?;
        if installed_bytes != directory_object.bytes() {
            return Err(PipelineError::Medium(MediumError::Chain {
                rule: "confirmed-ledger/idempotence-mismatch",
            }));
        }
        return Ok(Some(AuthoredConfirmedLedger {
            revision,
            directory_hash: *installed,
            directory,
        }));
    }
    let mut content_refs = Vec::with_capacity(1 + segment_objects.len());
    content_refs.push(directory_hash);
    content_refs.extend(directory.segments.iter().map(|segment| segment.hash));
    let mut objects = Vec::with_capacity(1 + segment_objects.len());
    objects.push(directory_object);
    objects.extend(segment_objects);
    let record = RevisionRecord::regular(head, head_epoch, tick)
        .with_idempotency_key(key)
        .with_content_refs(content_refs);
    let admitted = crate::medium::AdmittedAppend::generic(&record, &objects);
    match medium.append_admitted(admitted, Some(head))? {
        AppendOutcome::Accepted { id, .. } => Ok(Some(AuthoredConfirmedLedger {
            revision: id,
            directory_hash,
            directory,
        })),
        // Another writer advanced the chain between the head read
        // and the append — the single-writer discipline makes this
        // unreachable through the rotation driver (the crossing
        // holds the serialization boundary); fail closed, never
        // rebase (the ledger names one exact chain position).
        AppendOutcome::RejectedStaleParent { .. } => {
            Err(PipelineError::Medium(MediumError::Chain {
                rule: "confirmed-ledger/stale-parent",
            }))
        }
        // An uncertain publication outcome is never converted into
        // a success: the rotation fails closed, and the RETRY is
        // idempotent through the keyed descent's pre-check (an
        // installed ledger is found and verified byte for byte).
        AppendOutcome::Unknown { .. } => Err(PipelineError::Medium(MediumError::Chain {
            rule: "confirmed-ledger/append-unknown",
        })),
    }
}

fn confirmed_segments(
    delta: &std::collections::BTreeMap<ConsequenceId, ConfirmedEntry>,
    bloom: &mut ConfirmedBloom,
) -> Result<(Vec<ConfirmedLedgerSegmentRef>, Vec<StoredObject>), PipelineError> {
    const ROWS: usize = CONFIRMED_LEDGER_SEGMENT_BYTES / CONFIRMED_LEDGER_ENTRY_BYTES;
    let count = delta.len().div_ceil(ROWS);
    if count as u64 > MAX_CONFIRMED_LEDGER_SEGMENTS {
        return Err(PipelineError::Medium(MediumError::Chain {
            rule: "confirmed-ledger/segment-budget",
        }));
    }
    let mut refs = Vec::with_capacity(count);
    let mut objects = Vec::with_capacity(count);
    // The BTreeMap establishes strict ordering and uniqueness. Stream
    // directly into each final object. Preserve v1's 546-row split.
    let mut rows = delta.iter().peekable();
    while let Some(&(&first, _)) = rows.peek() {
        let entries = rows.len().min(ROWS);
        let mut encoder = ConfirmedLedgerSegment::start(entries);
        let mut last = first;
        for (&id, entry) in rows.by_ref().take(entries) {
            bloom.insert(&id);
            last = id;
            ConfirmedLedgerEntry {
                id,
                transaction: entry.transaction,
                effect: entry.effect,
                revision: entry.revision,
                epoch: entry.epoch,
            }
            .write(&mut encoder);
        }
        let object = StoredObject::new(encoder.into_bytes())?;
        refs.push(ConfirmedLedgerSegmentRef {
            hash: object.hash(),
            entries: entries as u64,
            first,
            last,
        });
        objects.push(object);
    }
    Ok((refs, objects))
}

/// The previous directory's OBJECT identity — the canonical
/// re-encode is deterministic and hash-equal to the stored object
/// (the strict codec's own round-trip property, pinned by the
/// battery); re-encoding avoids a redundant read.
fn directory_object_hash(directory: &ConfirmedLedgerDirectory) -> Hash {
    let bytes = directory
        .canonical_bytes()
        .expect("the decoded directory re-encodes");
    crate::hash::hash_object(&bytes)
}

/// The keyed descent (the `find_on_chain` discipline, local form):
/// head-down, hash-verified, skip-table aware, bounded — finds the
/// record carrying one idempotency key.
pub(crate) fn find_record_by_key<M: CanonicalMedium>(
    medium: &mut M,
    key: &[u8],
) -> Result<Option<(Hash, RevisionRecord)>, PipelineError> {
    const MAX_DESCENT: u64 = 1 << 20;
    let Some(head) = medium.head()? else {
        return Ok(None);
    };
    let mut cursor = head;
    let mut skip_table: Option<(Hash, CheckpointMetadata)> = None;
    for _ in 0..MAX_DESCENT {
        let record = medium.read_record(&cursor)?;
        if record.idempotency_key.as_deref() == Some(key) {
            return Ok(Some((cursor, record)));
        }
        let parent = record.parent;
        let current = cursor;
        if let Some(object) = record.content_refs.first() {
            let class = medium.classify_object(object)?;
            if class.domain.as_deref() == Some(CHECKPOINT_METADATA_DOMAIN) {
                let bytes = medium.read_object_unlocked(object)?;
                let metadata = CheckpointMetadata::decode(&bytes).map_err(PipelineError::Format)?;
                skip_table = Some((current, metadata));
            }
        }
        match parent {
            Some(parent) => match medium.read_record(&parent) {
                Ok(_) => cursor = parent,
                Err(MediumError::MissingObject { .. }) => {
                    let Some((owner, table)) = skip_table.as_ref() else {
                        return Err(PipelineError::Medium(MediumError::MissingObject {
                            hash: parent,
                        }));
                    };
                    let target = if current == *owner {
                        table.self_skip().map(|e| e.nearest_retained_ancestor)
                    } else {
                        table
                            .skip_for(&current)
                            .map(|e| e.nearest_retained_ancestor)
                    };
                    let Some(target) = target else {
                        return Err(PipelineError::Medium(MediumError::MissingObject {
                            hash: parent,
                        }));
                    };
                    cursor = target;
                }
                Err(other) => return Err(other.into()),
            },
            None => return Ok(None),
        }
    }
    Err(PipelineError::Medium(MediumError::Chain {
        rule: "confirmed-ledger/descent-bound",
    }))
}

/// The verifier's resident cold-store state — the newest reachable
/// ledger boundary (set by the open walk, advanced by each rotation
/// authorship), with the decoded directory (the fixed-size sketch
/// plus this generation's segment refs held in RAM — the bounded
/// cold index).
#[derive(Debug, Clone)]
pub(crate) struct ColdLedger {
    /// The ledger revision — the walk's collection boundary.
    pub boundary: Hash,
    /// The directory's object identity (the cold lookups' root).
    pub directory_hash: Hash,
    pub directory: ConfirmedLedgerDirectory,
}

/// One cold exact-lookup outcome: the entry plus whether its
/// coverage was recovered from the batch (the full form) or refused
/// under a sanctioned reclaim gap (the membership stands on the
/// chain-verified ledger; the coverage detail re-derives only from
/// a readable batch — the shed's own contract shape).
pub(crate) struct ColdAnswer {
    pub entry: ConfirmedEntry,
    pub coverage_from_batch: bool,
}

/// THE COLD LOOKUP — the authoritative answer for ONE identity
/// derived without a full chain descent when a rotation ledger
/// bounds the store: the resident claim first (the newest possible
/// evidence, with the conflict arm against a ledger claim), then
/// the sketch (a negative is PROOF of absence — the bounded miss),
/// then the exact segment lookup down the directory chain with the
/// strict point verification. A chain with NO ledger (every
/// pre-eviction save) takes the probe descent — the compatibility
/// path, byte-identical to before. A resident entry whose coverage
/// detail was SHED re-derives here (the cold path's own payoff: the
/// same strict point verification the restage runs, over the
/// entry's own confirming revision).
pub(crate) fn cold_lookup<M: CanonicalMedium>(
    medium: &mut M,
    cold: Option<&ColdLedger>,
    resident: &std::collections::BTreeMap<ConsequenceId, ConfirmedEntry>,
    shed: &std::collections::HashSet<ConsequenceId>,
    id: ConsequenceId,
) -> Result<Option<ColdAnswer>, PipelineError> {
    // The freshness discipline (T14): the head read revalidates the
    // trusted cursor under the medium's coordination — a divergent
    // or damaged chain refuses HERE, before any cold answer.
    medium.head()?;
    if let Some(entry) = resident.get(&id) {
        // The resident claim is the NEWEST possible evidence. A
        // ledger claim for the same identity is a second chain
        // revision claiming it — the conflict arm, exactly the
        // probe's shape (the older ledger claim first, the newer
        // resident claim second) — but only when the claims DIFFER:
        // the authorship legitimately indexed the same confirmation
        // the map holds (the delta's rows ARE the above-boundary
        // entries), and one confirmation indexed twice is not a
        // conflict. A sketch negative proves no ledger claim exists:
        // the resident entry is the answer.
        if let Some(ledger) = cold
            && ledger.directory.may_cover(&id)
            && let Some(row) =
                exact_ledger_lookup(medium, &ledger.directory, id, MAX_LEDGER_DIRECTORY_HOPS)?
        {
            if row.revision == entry.revision
                && row.transaction == entry.transaction
                && row.effect == entry.effect
            {
                // The same confirmation, indexed twice — the
                // resident entry is the answer.
            } else {
                return Err(PipelineError::CanonicalIdentityConflict {
                    id,
                    first_revision: row.revision,
                    second_revision: entry.revision,
                });
            }
        }
        // THE SHED RECOVERY (the stage-1 payoff, preserved): a shed
        // identity's coverage detail re-derives from its own
        // confirming revision — the same strict point verification
        // the restage runs (the batch's claim must match the
        // entry's transaction and effect; a reclaimed revision
        // degrades to the refused-coverage form).
        if shed.contains(&id) {
            let row = ConfirmedLedgerEntry {
                id,
                transaction: entry.transaction,
                effect: entry.effect,
                revision: entry.revision,
                epoch: entry.epoch,
            };
            return Ok(Some(restage_verified(medium, row)?));
        }
        return Ok(Some(ColdAnswer {
            entry: entry.clone(),
            coverage_from_batch: true,
        }));
    }
    let Some(ledger) = cold else {
        // The compatibility path: no ledger bounds the store — the
        // full probe descent, unchanged.
        return Ok(probe_confirmed(medium, id)?.map(|entry| ColdAnswer {
            entry,
            coverage_from_batch: true,
        }));
    };
    // The bounded miss: a sketch negative is proof of absence over
    // the whole directory chain (the fixed-parameter union).
    if !ledger.directory.may_cover(&id) {
        return Ok(None);
    }
    match exact_ledger_lookup(medium, &ledger.directory, id, MAX_LEDGER_DIRECTORY_HOPS)? {
        Some(row) => Ok(Some(restage_verified(medium, row)?)),
        None => Ok(None),
    }
}

/// The exact lookup down the directory chain: one segment read per
/// intersecting identity range, per generation — bounded scratch
/// (one segment at a time), the object-identity chain followed by
/// hash-verified reads (it survives record reclamation by
/// construction).
fn exact_ledger_lookup<M: CanonicalMedium>(
    medium: &mut M,
    directory: &ConfirmedLedgerDirectory,
    id: ConsequenceId,
    budget: u64,
) -> Result<Option<ConfirmedLedgerEntry>, PipelineError> {
    if budget == 0 {
        return Err(PipelineError::Medium(MediumError::Chain {
            rule: "confirmed-ledger/directory-hop-bound",
        }));
    }
    for segment in &directory.segments {
        if id < segment.first || id > segment.last {
            continue;
        }
        let bytes = medium.read_object_unlocked(&segment.hash)?;
        let decoded = ConfirmedLedgerSegment::decode(&bytes).map_err(PipelineError::Format)?;
        if let Some(row) = decoded.entries.iter().find(|row| row.id == id) {
            return Ok(Some(row.clone()));
        }
    }
    match directory.previous {
        Some(previous) => {
            let bytes = medium.read_object_unlocked(&previous)?;
            let dir = ConfirmedLedgerDirectory::decode(&bytes).map_err(PipelineError::Format)?;
            exact_ledger_lookup(medium, &dir, id, budget - 1)
        }
        None => Ok(None),
    }
}

/// THE STRICT POINT VERIFICATION — the false-confirmation defense:
/// the ledger's row names the confirming revision; the revision is
/// read back through the medium's hash-verified reads and its
/// batch's claim must match the row EXACTLY (the producing
/// transaction, the effect commitment, the epoch). A readable
/// revision that does not claim the identity, or claims it
/// differently, is a typed refusal — a hand-crafted or damaged
/// ledger can never fabricate a confirmation. A revision absent
/// under a SANCTIONED reclaim gap (the only absence the medium's
/// open validation tolerates on this chain) trusts the
/// chain-verified ledger with the coverage REFUSED. Any other
/// failure propagates — fail closed, never a silent None.
///
/// This is the SINGLE-IDENTITY form (the cold lookup's exact path,
/// the shed recovery included); the batched pre-restage runs the
/// same checks grouped by confirming revision —
/// [`restage_verified_grouped`], the recovery restore's shape.
fn restage_verified<M: CanonicalMedium>(
    medium: &mut M,
    row: ConfirmedLedgerEntry,
) -> Result<ColdAnswer, PipelineError> {
    match medium.read_record(&row.revision) {
        Ok(record) => {
            if record.epoch != row.epoch {
                return Err(PipelineError::ColdEvidenceMismatch {
                    id: row.id,
                    detail: "the named revision's epoch disagrees with the ledger row".into(),
                });
            }
            for content in &record.content_refs {
                let bytes = medium.read_object_unlocked(content)?;
                let batch = ConsequenceBatch::decode(&bytes).map_err(PipelineError::Format)?;
                for entry in &batch.entries {
                    if entry.id != row.id {
                        continue;
                    }
                    if entry.transaction != row.transaction || entry.effect != row.effect {
                        return Err(PipelineError::ColdEvidenceMismatch {
                            id: row.id,
                            detail: "the named revision's batch claim disagrees with the \
                                     ledger row"
                                .into(),
                        });
                    }
                    return Ok(ColdAnswer {
                        entry: ConfirmedEntry {
                            coverage: entry.coverage.clone(),
                            transaction: row.transaction,
                            effect: row.effect,
                            revision: row.revision,
                            epoch: row.epoch,
                        },
                        coverage_from_batch: true,
                    });
                }
            }
            Err(PipelineError::ColdEvidenceMismatch {
                id: row.id,
                detail: "the named revision's batches do not claim the identity".into(),
            })
        }
        // The sanctioned-gap policy: the medium's own open
        // validation (the trusted cursor) has proven that every
        // record absence on this chain is a sanctioned reclaim gap —
        // an unsanctioned absence refused the open. The membership
        // stands on the chain-verified ledger; the coverage detail
        // re-derives only from a readable batch (refused here, the
        // shed's own contract shape).
        Err(MediumError::MissingObject { .. }) => Ok(ColdAnswer {
            entry: ConfirmedEntry {
                coverage: Vec::new(),
                transaction: row.transaction,
                effect: row.effect,
                revision: row.revision,
                epoch: row.epoch,
            },
            coverage_from_batch: false,
        }),
        Err(other) => Err(other.into()),
    }
}

/// One restaged row with its identity (the caller's map insert).
pub(crate) struct ColdAnswerWithId {
    pub id: ConsequenceId,
    pub answer: ColdAnswer,
}

/// THE BATCHED RESTAGE — the pre-restage path's one-pass form: the
/// directory chain walked ONCE for the whole requested set, one
/// segment read per intersecting range, the found rows then strictly
/// point-verified GROUPED BY CONFIRMING REVISION — one record read
/// and one batch-decode pass per distinct revision (the recovery
/// restore's own cost shape, `restore_covered_for_recovery`; the
/// nov29audit PERSIST-02 narrow fix: identities confirmed by the
/// same revision — the normal shape, one revision batches many keys
/// — pay the read/decode cost once per revision, never once per
/// identity). The requested identities NOT found are sketch
/// false positives or absent — the caller treats them as
/// unconfirmed (the map's completeness below the boundary is the
/// sketch's own discipline).
pub(crate) fn restage_from_cold<M: CanonicalMedium>(
    medium: &mut M,
    cold: Option<&ColdLedger>,
    requested: &[ConsequenceId],
) -> Result<Vec<ColdAnswerWithId>, PipelineError> {
    let _ = medium.head()?;
    let Some(ledger) = cold else {
        // No ledger bounds the store: the resident map is already
        // complete (nothing was ever evicted) — nothing to restage.
        return Ok(Vec::new());
    };
    let mut wanted: std::collections::BTreeSet<ConsequenceId> = requested
        .iter()
        .copied()
        .filter(|id| ledger.directory.may_cover(id))
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    // The found rows, in walk order — the emission order the
    // restaged LRU consumes; the strict point verification runs
    // grouped by confirming revision over the whole found set.
    let mut found: Vec<ConfirmedLedgerEntry> = Vec::new();
    restage_generation(
        medium,
        &ledger.directory,
        &mut wanted,
        &mut found,
        MAX_LEDGER_DIRECTORY_HOPS,
    )?;
    restage_verified_grouped(medium, found)
}

/// One generation's restage collection pass (the recursive
/// directory-chain walk — the recursion depth is the generation
/// count, bounded by the hop budget). The found rows COLLECT here in
/// walk order; the strict point verification runs grouped by
/// confirming revision over the whole found set (the caller).
fn restage_generation<M: CanonicalMedium>(
    medium: &mut M,
    directory: &ConfirmedLedgerDirectory,
    wanted: &mut std::collections::BTreeSet<ConsequenceId>,
    found: &mut Vec<ConfirmedLedgerEntry>,
    budget: u64,
) -> Result<(), PipelineError> {
    if budget == 0 || wanted.is_empty() {
        return Ok(());
    }
    for segment in &directory.segments {
        // The identities inside this segment's range (both sets
        // sorted — the scan is bounded by the smaller side).
        if !wanted.range(segment.first..=segment.last).next().is_some() {
            continue;
        }
        let bytes = medium.read_object_unlocked(&segment.hash)?;
        let decoded = ConfirmedLedgerSegment::decode(&bytes).map_err(PipelineError::Format)?;
        for row in decoded.entries {
            if !wanted.remove(&row.id) {
                continue;
            }
            found.push(row);
            if wanted.is_empty() {
                return Ok(());
            }
        }
    }
    match directory.previous {
        Some(previous) => {
            let bytes = medium.read_object_unlocked(&previous)?;
            let dir = ConfirmedLedgerDirectory::decode(&bytes).map_err(PipelineError::Format)?;
            restage_generation(medium, &dir, wanted, found, budget - 1)
        }
        None => Ok(()),
    }
}

/// THE REVISION-GROUPED POINT VERIFICATION — the recovery restore's
/// shape (`restore_covered_for_recovery`) mirrored onto the
/// pre-restage: the found rows grouped by confirming revision, ONE
/// record read and ONE batch-decode pass per distinct revision (a
/// window of K keys confirmed by R revisions costs R×, never K×),
/// with the recovery's own verification order and error surfaces —
/// the epoch check against the group's first row, the per-id claim
/// index over the revision's decoded batches, the per-row
/// missing-claim and claim-mismatch refusals, and the
/// sanctioned-gap coverage refusal. The answers emit in WALK ORDER
/// (the restaged LRU's input): the grouping moves reads, never the
/// emission.
fn restage_verified_grouped<M: CanonicalMedium>(
    medium: &mut M,
    found: Vec<ConfirmedLedgerEntry>,
) -> Result<Vec<ColdAnswerWithId>, PipelineError> {
    // Group the found rows by confirming revision — the per-revision
    // verification reads each record and batch exactly once.
    let mut by_revision: std::collections::BTreeMap<Hash, Vec<ConfirmedLedgerEntry>> =
        std::collections::BTreeMap::new();
    for row in &found {
        by_revision
            .entry(row.revision)
            .or_default()
            .push(row.clone());
    }
    let mut verified: std::collections::BTreeMap<ConsequenceId, ColdAnswer> =
        std::collections::BTreeMap::new();
    for (revision, rows) in by_revision {
        match medium.read_record(&revision) {
            Ok(record) => {
                if let Some(row) = rows.first()
                    && row.epoch != record.epoch
                {
                    return Err(PipelineError::ColdEvidenceMismatch {
                        id: row.id,
                        detail: "the named revision's epoch disagrees with the ledger row".into(),
                    });
                }
                // One decode pass over the revision's content
                // objects: the per-id claim index.
                let mut claims: std::collections::BTreeMap<
                    ConsequenceId,
                    (TransactionId, Hash, Vec<ClassifiedSpan>),
                > = std::collections::BTreeMap::new();
                for content in &record.content_refs {
                    let bytes = medium.read_object_unlocked(content)?;
                    let batch = ConsequenceBatch::decode(&bytes).map_err(PipelineError::Format)?;
                    for entry in batch.entries {
                        claims.insert(entry.id, (entry.transaction, entry.effect, entry.coverage));
                    }
                }
                for row in rows {
                    let Some((transaction, effect, coverage)) = claims.remove(&row.id) else {
                        return Err(PipelineError::ColdEvidenceMismatch {
                            id: row.id,
                            detail: "the named revision's batches do not claim the identity".into(),
                        });
                    };
                    if transaction != row.transaction || effect != row.effect {
                        return Err(PipelineError::ColdEvidenceMismatch {
                            id: row.id,
                            detail: "the named revision's batch claim disagrees with the \
                                     ledger row"
                                .into(),
                        });
                    }
                    verified.insert(
                        row.id,
                        ColdAnswer {
                            entry: ConfirmedEntry {
                                coverage,
                                transaction: row.transaction,
                                effect: row.effect,
                                revision: row.revision,
                                epoch: row.epoch,
                            },
                            coverage_from_batch: true,
                        },
                    );
                }
            }
            // The sanctioned-gap policy (the restage verification's
            // own): the membership stands on the chain-verified
            // ledger, the coverage is refused.
            Err(MediumError::MissingObject { .. }) => {
                for row in rows {
                    verified.insert(
                        row.id,
                        ColdAnswer {
                            entry: ConfirmedEntry {
                                coverage: Vec::new(),
                                transaction: row.transaction,
                                effect: row.effect,
                                revision: row.revision,
                                epoch: row.epoch,
                            },
                            coverage_from_batch: false,
                        },
                    );
                }
            }
            Err(other) => return Err(other.into()),
        }
    }
    // The walk-order emission (the grouping is read-order only). The
    // else-arm is unreachable by construction — the group pass
    // answers every found row or refuses the whole restage — and
    // fails closed typed, never a silent partial emission.
    let mut restaged = Vec::with_capacity(found.len());
    for row in found {
        let Some(answer) = verified.remove(&row.id) else {
            return Err(PipelineError::Medium(MediumError::Chain {
                rule: "restage/group-coverage-invariant",
            }));
        };
        restaged.push(ColdAnswerWithId { id: row.id, answer });
    }
    Ok(restaged)
}

/// THE RECOVERY RESTORE'S ROW COLLECTION — every row on the whole
/// directory chain (the recovery composition's input): one segment
/// read per generation range, bounded scratch per segment, all rows
/// collected (the O(covered-history) transient the recovery's own
/// discipline documents — the pre-eviction open's equivalent cost,
/// paid once per recovery, not per session).
pub(crate) fn collect_covered_rows<M: CanonicalMedium>(
    medium: &mut M,
    cold: Option<&ColdLedger>,
) -> Result<Vec<ConfirmedLedgerEntry>, PipelineError> {
    let mut rows = Vec::new();
    let Some(ledger) = cold else {
        return Ok(rows);
    };
    collect_generation_rows(
        medium,
        &ledger.directory,
        &mut rows,
        MAX_LEDGER_DIRECTORY_HOPS,
    )?;
    Ok(rows)
}

/// One generation's row collection (the recursive directory-chain
/// walk, bounded by the hop budget).
fn collect_generation_rows<M: CanonicalMedium>(
    medium: &mut M,
    directory: &ConfirmedLedgerDirectory,
    rows: &mut Vec<ConfirmedLedgerEntry>,
    budget: u64,
) -> Result<(), PipelineError> {
    if budget == 0 {
        return Err(PipelineError::Medium(MediumError::Chain {
            rule: "confirmed-ledger/directory-hop-bound",
        }));
    }
    for segment in &directory.segments {
        let bytes = medium.read_object_unlocked(&segment.hash)?;
        let decoded = ConfirmedLedgerSegment::decode(&bytes).map_err(PipelineError::Format)?;
        rows.extend(decoded.entries);
    }
    match directory.previous {
        Some(previous) => {
            let bytes = medium.read_object_unlocked(&previous)?;
            let dir = ConfirmedLedgerDirectory::decode(&bytes).map_err(PipelineError::Format)?;
            collect_generation_rows(medium, &dir, rows, budget - 1)
        }
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consequence::{AwardCheckpoint, Coverage, OccurrenceSpan};
    use crate::envelope::{
        ClassifiedSpan, ConsequenceEnvelope, CounterValues, DurabilityClass, SignalLane,
        SourceBaseline, SourcePosition,
    };
    use crate::journal::{FrontierEntry, T1Journal, TransactionId};
    use crate::local::{LocalFileMedium, OBJECTS_DIR};
    use crate::medium::{AppendOutcome, CanonicalMedium, StoredObject};
    use crate::pipeline::{
        CommitOutcome, CommitPipeline, PipelineError, SETTLED_COVERAGE_RETAINED,
    };
    use crate::record::{AuthorityMode, RevisionRecord};
    #[cfg(feature = "sqlite")]
    use crate::sqlite::SqliteMedium;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Instant;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let seq = SEQ.fetch_add(1, Ordering::SeqCst);
            let path =
                std::env::temp_dir().join(format!("s7-ca17-{}-{label}-{seq}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create test root");
            TestDir(path)
        }

        fn store(&self) -> PathBuf {
            self.0.join("store")
        }

        /// (D-EE-10 item 4) The SQLite pipeline helper's path —
        /// exists only under the `sqlite` feature.
        #[cfg(feature = "sqlite")]
        fn db(&self) -> PathBuf {
            self.0.join("store.db")
        }

        fn journal(&self) -> PathBuf {
            self.0.join("journal.t1")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// One staged envelope for the bulk fixtures — the pipeline
    /// tests' shape, parameterized for unique identities.
    fn bulk_envelope(episode: u64, npc: u64) -> ConsequenceEnvelope {
        ConsequenceEnvelope::capture(
            ConsequenceId::new(1, episode, npc as u32),
            vec![ClassifiedSpan {
                span: OccurrenceSpan::new(2 * (npc - 1), 2 * npc).unwrap(),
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
                tick: 100 + episode,
            },
        )
        .unwrap()
    }

    /// The capture boundary for a bulk batch (the pipeline tests'
    /// boundary shape).
    fn bulk_boundary(
        episode: u64,
    ) -> (
        SourcePosition,
        DurabilityClass,
        Vec<TransactionId>,
        Vec<FrontierEntry>,
        Vec<u8>,
    ) {
        (
            SourcePosition {
                head: None,
                tick: 100 + episode,
            },
            DurabilityClass::DurableEligible,
            Vec::new(),
            vec![FrontierEntry { region: 1, episode }],
            format!("plan-{episode}").into_bytes(),
        )
    }

    /// Commits one transaction of `per_batch` identities at `episode`
    /// — the growing-history primitive both providers drive.
    fn commit_batch<M: CanonicalMedium>(
        pipeline: &mut CommitPipeline<M>,
        episode: u64,
        per_batch: u64,
    ) {
        for npc in 1..=per_batch {
            pipeline.stage(bulk_envelope(episode, npc)).unwrap();
        }
        let (position, classification, dependencies, frontier, plan) = bulk_boundary(episode);
        pipeline
            .capture(position, classification, dependencies, frontier, plan)
            .unwrap();
        let CommitOutcome::Confirmed(receipt) = pipeline.commit_canonical().unwrap() else {
            panic!("the bulk batch {episode} must confirm");
        };
        assert_eq!(receipt.keys.len(), per_batch as usize);
    }

    /// Stages-but-does-not-commit one live unsettled batch (the fixed
    /// live obligation: journaled, never confirmed this session).
    fn stage_live_unsettled<M: CanonicalMedium>(pipeline: &mut CommitPipeline<M>, episode: u64) {
        pipeline.stage(bulk_envelope(episode, 1)).unwrap();
        let (position, classification, dependencies, frontier, plan) = bulk_boundary(episode);
        pipeline
            .capture(position, classification, dependencies, frontier, plan)
            .unwrap();
    }

    fn local_pipeline(dir: &TestDir) -> CommitPipeline<LocalFileMedium> {
        let mut medium = LocalFileMedium::open(dir.store()).unwrap();
        if medium.head().unwrap().is_none() {
            let founding = RevisionRecord::founding(AuthorityMode::Standalone, "ca17-campaign", 0);
            match medium.append(&founding, &[], None).unwrap() {
                AppendOutcome::Accepted { .. } => {}
                other => panic!("the founding must accept: {other:?}"),
            }
        }
        drop(medium);
        let journal = T1Journal::open(dir.journal()).unwrap();
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal).unwrap()
    }

    #[cfg(feature = "sqlite")]
    fn sqlite_pipeline(dir: &TestDir) -> CommitPipeline<SqliteMedium> {
        let mut medium = SqliteMedium::open(dir.db()).unwrap();
        if medium.head().unwrap().is_none() {
            let founding = RevisionRecord::founding(AuthorityMode::Standalone, "ca17-campaign", 0);
            match medium.append(&founding, &[], None).unwrap() {
                AppendOutcome::Accepted { .. } => {}
                other => panic!("the founding must accept: {other:?}"),
            }
        }
        drop(medium);
        let journal = T1Journal::open(dir.journal()).unwrap();
        CommitPipeline::open(SqliteMedium::open(dir.db()).unwrap(), journal).unwrap()
    }

    /// The equivalence assertion: the cold probe's answer equals the
    /// hot map's answer (and therefore the fresh walk's — the hot map
    /// IS the fresh walk's collection within a session that has
    /// confirmed nothing foreign).
    fn assert_cold_equals_hot<M: CanonicalMedium>(
        pipeline: &mut CommitPipeline<M>,
        id: ConsequenceId,
    ) {
        let cold = pipeline.cold_confirmed(id).unwrap();
        let hot = pipeline
            .confirmed_evidence()
            .unwrap()
            .into_iter()
            .find(|(evidence_id, _)| *evidence_id == id)
            .map(|(_, evidence)| (evidence.coverage, evidence.transaction, evidence.effect));
        match (cold, hot) {
            (None, None) => {}
            (Some(cold), Some((coverage, transaction, effect))) => {
                assert_eq!(cold.coverage, coverage, "the coverage agrees for {id:?}");
                assert_eq!(
                    cold.transaction, transaction,
                    "the producer agrees for {id:?}"
                );
                assert_eq!(
                    cold.effect, effect,
                    "the effect commitment agrees for {id:?}"
                );
            }
            (cold, hot) => panic!("the cold/hot disagreement for {id:?}: {cold:?} vs {hot:?}"),
        }
    }

    /// (CA-17, test 1) THE EQUIVALENCE BATTERY, BOTH PROVIDERS: over
    /// a growing history, the cold probe answers exactly what the hot
    /// map holds — coverage, producing transaction, effect
    /// commitment — and an absent identity answers None on both
    /// paths. The local file medium and the SQLite medium run the
    /// same battery (the "both providers" preservation duty).
    /// (D-EE-10 item 4) The both-providers form requires the SQLite
    /// provider — feature-gated; the local half of the battery is
    /// covered by the provider-parameterized tests below, which run
    /// in BOTH configurations.
    #[cfg(feature = "sqlite")]
    #[test]
    fn cold_probe_agrees_with_the_hot_map_on_both_providers() {
        let dir = TestDir::new("equivalence-local");
        let mut pipeline = local_pipeline(&dir);
        for episode in 1..=3u64 {
            commit_batch(&mut pipeline, episode, 40);
        }
        for episode in 1..=3u64 {
            for npc in [1u64, 20, 40] {
                assert_cold_equals_hot(&mut pipeline, ConsequenceId::new(1, episode, npc as u32));
            }
        }
        assert_cold_equals_hot(&mut pipeline, ConsequenceId::new(1, 99, 1));
        drop(pipeline);

        let dir = TestDir::new("equivalence-sqlite");
        let mut pipeline = sqlite_pipeline(&dir);
        for episode in 1..=3u64 {
            commit_batch(&mut pipeline, episode, 40);
        }
        for episode in 1..=3u64 {
            for npc in [1u64, 20, 40] {
                assert_cold_equals_hot(&mut pipeline, ConsequenceId::new(1, episode, npc as u32));
            }
        }
        assert_cold_equals_hot(&mut pipeline, ConsequenceId::new(1, 99, 1));
    }

    /// Differential against the materialized v1 layout at both cut
    /// edges. Pin the actual wire width including each byte prefix.
    fn check_ledger_segments() {
        use crate::hash::hash_object;
        use crate::journal::PeakAllocScope;

        let make = |n: u32| {
            (0..n)
                .rev()
                .map(|i| {
                    let hash = hash_object(&i.to_le_bytes());
                    (
                        ConsequenceId::new(1, 2, i),
                        ConfirmedEntry {
                            coverage: Vec::new(),
                            transaction: TransactionId(hash),
                            effect: hash_object(&[3]),
                            revision: hash_object(&[4]),
                            epoch: u64::from(i),
                        },
                    )
                })
                .collect::<std::collections::BTreeMap<_, _>>()
        };

        for count in [0, 1, 545, 546, 547, 1092, 1093] {
            let delta = make(count);
            let mut bloom = ConfirmedBloom::empty();
            let (refs, objects) = confirmed_segments(&delta, &mut bloom).unwrap();
            let rows: Vec<_> = delta
                .iter()
                .map(|(&id, entry)| ConfirmedLedgerEntry {
                    id,
                    transaction: entry.transaction,
                    effect: entry.effect,
                    revision: entry.revision,
                    epoch: entry.epoch,
                })
                .collect();
            let mut oracle = ConfirmedBloom::empty();
            for row in &rows {
                oracle.insert(&row.id);
            }
            assert_eq!(bloom, oracle);
            assert_eq!(refs.len(), rows.len().div_ceil(546));
            assert_eq!(objects.len(), refs.len());
            for ((reference, object), slice) in refs.iter().zip(&objects).zip(rows.chunks(546)) {
                let original = ConfirmedLedgerSegment {
                    entries: slice.to_vec(),
                };
                let bytes = original.canonical_bytes().unwrap();
                assert_eq!(object.bytes(), bytes);
                assert_eq!(
                    bytes.len(),
                    17 + CONFIRMED_LEDGER_DOMAIN.len() + 144 * slice.len()
                );
                assert_eq!(reference.hash, hash_object(&bytes));
                assert_eq!(reference.first, slice[0].id);
                assert_eq!(reference.last, slice.last().unwrap().id);
                assert_eq!(reference.entries, slice.len() as u64);
                assert_eq!(ConfirmedLedgerSegment::decode(&bytes).unwrap(), original);
                assert!(
                    matches!(
                        ConfirmedLedgerSegment::decode(&bytes[..bytes.len() - 1]),
                        Err(SaveError::Limit {
                            kind: "entry-count",
                            ..
                        })
                    ),
                    "reject short rows before reserving the table"
                );
            }
        }

        if std::env::var_os("POSTRUST_LEDGER_MEASURE").is_some() {
            let delta = make(100_000);
            let mut bloom = ConfirmedBloom::empty();
            let scope = PeakAllocScope::new();
            let (_, objects) = confirmed_segments(&delta, &mut bloom).unwrap();
            let peak = scope.peak();
            drop(scope);
            let bytes: usize = objects.iter().map(|object| object.bytes().len()).sum();
            let mut samples = [0u128; 101];
            for ns in &mut samples {
                let mut fresh = ConfirmedBloom::empty();
                let start = std::time::Instant::now();
                let (_, actual) = confirmed_segments(&delta, &mut fresh).unwrap();
                *ns = start.elapsed().as_nanos();
                assert!(actual == objects && fresh == bloom);
            }
            samples.sort_unstable();
            eprintln!(
                "ledger rows=100000 segments={} bytes={bytes} peak={peak} median_ns={} p99_ns={}",
                objects.len(),
                samples[50],
                samples[99]
            );
        }
    }

    /// (CA-17, test 2) PARTIAL SETTLEMENT: a history with confirmed
    /// transactions AND a live unsettled one — the probe answers the
    /// confirmed identities and refuses the journaled-only identity
    /// (None, matching the hot map: the journal is not the chain).
    #[test]
    fn cold_probe_over_partial_settlement() {
        check_ledger_segments();
        let dir = TestDir::new("partial-settlement");
        let mut pipeline = local_pipeline(&dir);
        commit_batch(&mut pipeline, 1, 30);
        commit_batch(&mut pipeline, 2, 30);
        stage_live_unsettled(&mut pipeline, 3);
        let confirmed = ConsequenceId::new(1, 1, 1);
        let unsettled = ConsequenceId::new(1, 3, 1);
        assert!(pipeline.cold_confirmed(confirmed).unwrap().is_some());
        assert!(pipeline.cold_confirmed(unsettled).unwrap().is_none());
        assert!(pipeline.is_confirmed(confirmed));
        assert!(!pipeline.is_confirmed(unsettled));
        assert_cold_equals_hot(&mut pipeline, confirmed);
        assert_cold_equals_hot(&mut pipeline, unsettled);
    }

    /// (CA-17, test 3) CRASH/REOPEN: the probe's answer survives the
    /// session boundary — the reopened pipeline (a fresh walk, the
    /// crash-recovery shape) probes identically to the pre-drop
    /// session, and the hot map agrees on both sides.
    #[test]
    fn cold_probe_survives_crash_and_reopen() {
        let dir = TestDir::new("crash-reopen");
        let mut pipeline = local_pipeline(&dir);
        commit_batch(&mut pipeline, 1, 25);
        commit_batch(&mut pipeline, 2, 25);
        let before = pipeline
            .cold_confirmed(ConsequenceId::new(1, 2, 7))
            .unwrap();
        drop(pipeline);
        let mut reopened = local_pipeline(&dir);
        let after = reopened
            .cold_confirmed(ConsequenceId::new(1, 2, 7))
            .unwrap();
        assert_eq!(
            before, after,
            "the cold answer is session-independent (the chain is the authority)"
        );
        assert_cold_equals_hot(&mut reopened, ConsequenceId::new(1, 2, 7));
    }

    /// (CA-17, test 4) MISSING HISTORY, FAIL-CLOSED: an identity the
    /// chain never confirmed answers None; an unfounded medium
    /// answers None gracefully; a chain whose founding record was
    /// destroyed refuses typed — the walk's own fail-closed arm,
    /// never a silent None over corrupt history.
    #[test]
    fn cold_probe_on_missing_history_fails_closed() {
        let dir = TestDir::new("missing-history");
        let mut pipeline = local_pipeline(&dir);
        commit_batch(&mut pipeline, 1, 20);
        assert!(
            pipeline
                .cold_confirmed(ConsequenceId::new(1, 50, 1))
                .unwrap()
                .is_none()
        );
        drop(pipeline);
        // An unfounded medium confirms nothing.
        let fresh = TestDir::new("unfounded");
        let mut unfounded = local_pipeline(&fresh);
        assert!(
            unfounded
                .cold_confirmed(ConsequenceId::new(1, 1, 1))
                .unwrap()
                .is_none()
        );
        drop(unfounded);
        // A destroyed founding record: the descent cannot reach the
        // root and refuses (never a silent None over a broken
        // chain).
        let broken = TestDir::new("broken-chain");
        let mut broken_pipeline = local_pipeline(&broken);
        commit_batch(&mut broken_pipeline, 1, 20);
        drop(broken_pipeline);
        {
            let mut medium = LocalFileMedium::open(broken.store()).unwrap();
            // Walk to the founding record and destroy its object
            // file (the corruption class the walks fail closed on).
            let mut cursor = medium.head().unwrap().unwrap();
            loop {
                let record = medium.read_record(&cursor).unwrap();
                match record.parent {
                    Some(parent) => cursor = parent,
                    None => break,
                }
            }
            let founding_object = broken.store().join(OBJECTS_DIR).join(cursor.hex());
            std::fs::remove_file(&founding_object).unwrap();
            // (A pipeline OPEN over this medium refuses at the walk
            // for the same reason — the corruption class fails every
            // descent. The probe is driven on the medium handle
            // directly: the shape a cold-tier consumer holds.)
            assert!(
                matches!(
                    probe_confirmed(&mut medium, ConsequenceId::new(1, 1, 1)),
                    Err(PipelineError::Medium(MediumError::MissingObject { .. }))
                        | Err(PipelineError::Medium(
                            MediumError::ReferencedObjectCorrupt { .. }
                        ))
                ),
                "the destroyed founding refuses typed, never a silent None"
            );
        }
    }

    /// (CA-17, test 5) THE QUERY ACROSS THE EVICTION BOUNDARY — the
    /// payoff: past the coverage shed's documented bound, an
    /// in-session `confirmed_coverage` query REFUSES the shed detail
    /// (today's honest contract — it re-derives only at the next
    /// open), while the COLD path answers it NOW with the full
    /// chain-proven coverage. The L6 shed fixture's shape (1,400
    /// settled identities against the 1,024 bound).
    #[test]
    fn cold_probe_answers_across_the_shed_eviction_boundary() {
        let dir = TestDir::new("shed-boundary");
        let mut pipeline = local_pipeline(&dir);
        const PER_TRANSACTION: u64 = 140;
        const TRANSACTIONS: u64 = 10;
        const TOTAL: u64 = PER_TRANSACTION * TRANSACTIONS;
        for episode in 1..=TRANSACTIONS {
            commit_batch(&mut pipeline, episode, PER_TRANSACTION);
        }
        // The last transaction settles at the next scan.
        assert_eq!(
            pipeline.commit_canonical().unwrap(),
            CommitOutcome::NothingPending
        );
        let stats = pipeline.retention_stats();
        assert_eq!(stats.confirmed_keys, TOTAL);
        assert_eq!(
            stats.shed_coverage_entries,
            TOTAL - SETTLED_COVERAGE_RETAINED as u64,
            "the L6 bound drove the shed (376 identities)"
        );
        // A SHED identity (transaction 1's batch — the FIFO's front):
        // in-session coverage refuses, the cold path re-derives the
        // full chain-proven entry.
        let shed_id = ConsequenceId::new(1, 1, 1);
        assert!(pipeline.is_confirmed(shed_id), "the membership never drops");
        assert_eq!(
            pipeline.confirmed_coverage(shed_id),
            None,
            "the shed detail refuses in-session (the L6 contract)"
        );
        let cold = pipeline
            .cold_confirmed(shed_id)
            .expect("the cold probe walks clean")
            .expect("the shed identity is chain-confirmed");
        assert_eq!(
            cold.coverage,
            vec![ClassifiedSpan {
                span: OccurrenceSpan::new(0, 2).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            "the cold path returns the FULL coverage across the boundary"
        );
        // The measurement surface reports both growth terms.
        let stats = pipeline.retention_stats();
        assert!(stats.confirmed_residency_bytes > 0);
        assert!(stats.shed_residency_bytes > 0);
        // A RETAINED identity (the newest settlement): hot and cold
        // agree with full coverage.
        let retained_id = ConsequenceId::new(1, TRANSACTIONS, 1);
        assert!(pipeline.confirmed_coverage(retained_id).is_some());
        assert_cold_equals_hot(&mut pipeline, retained_id);
    }

    /// (CA-17, test 6) THE CONFLICT ARM, ERROR-SHAPE EQUIVALENT: a
    /// chain carrying two revisions claiming one identity —
    /// hand-appended past the pipeline (the medium cannot refuse it:
    /// the record idempotency key differs) — refuses the cold probe
    /// with EXACTLY the error a fresh pipeline open's walk produces
    /// (the same variant, the same older-is-first/ newer-is-second
    /// revision pair).
    #[test]
    fn cold_probe_refuses_the_conflicting_reuse_exactly_as_the_walk() {
        let dir = TestDir::new("conflicting-reuse");
        let mut pipeline = local_pipeline(&dir);
        commit_batch(&mut pipeline, 1, 20);
        drop(pipeline);
        // The foreign conflicting revision: a hand-built batch
        // claiming an already-confirmed identity, appended directly
        // to the medium under a fresh idempotency key.
        let target = ConsequenceId::new(1, 1, 1);
        let foreign = ConsequenceBatch {
            entries: vec![BatchEntry {
                id: target,
                transaction: TransactionId(crate::hash::hash_object(b"foreign-producer")),
                coverage: vec![ClassifiedSpan {
                    span: OccurrenceSpan::new(0, 2).unwrap(),
                    class: DurabilityClass::DurableEligible,
                }],
                effect: crate::hash::hash_object(b"foreign-effect"),
            }],
        };
        let object = StoredObject::new(foreign.canonical_bytes().unwrap()).unwrap();
        let mut medium = LocalFileMedium::open(dir.store()).unwrap();
        let parent = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&parent).unwrap().epoch;
        let record = RevisionRecord::regular(parent, parent_epoch, 999)
            .with_idempotency_key(b"ca17-foreign-conflict".to_vec())
            .with_content_refs(vec![object.hash()]);
        let foreign_revision = match medium
            .append(&record, std::slice::from_ref(&object), Some(parent))
            .unwrap()
        {
            AppendOutcome::Accepted { id, .. } => id,
            other => panic!("the foreign revision must accept: {other:?}"),
        };
        // (A pipeline OPEN over this medium refuses at the walk — the
        // conflict arm below pins that; the probe is driven on the
        // medium handle directly.)
        let conflict =
            probe_confirmed(&mut medium, target).expect_err("the conflicting chain refuses");
        let PipelineError::CanonicalIdentityConflict {
            first_revision,
            second_revision,
            ..
        } = conflict
        else {
            panic!("the conflict must be CanonicalIdentityConflict, got {conflict:?}")
        };
        // The OLDER (original, legitimate) claim is first: the same
        // revision that confirms the target's sibling identity.
        let older = probe_confirmed(&mut medium, ConsequenceId::new(1, 1, 2))
            .unwrap()
            .map(|entry| entry.revision);
        assert_eq!(Some(first_revision), older);
        // The hand-appended NEWER claim is second — the walk's
        // ordering.
        assert_eq!(second_revision, foreign_revision);
        drop(medium);
        // The fresh open's walk refuses the SAME chain the same way
        // (the equivalence of the fail-closed arms) — reopening over
        // the corrupted chain cannot even construct.
        let journal = T1Journal::open(dir.journal()).unwrap();
        let walk = CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal);
        match walk {
            Err(PipelineError::CanonicalIdentityConflict { .. }) => {}
            _ => panic!("the fresh walk must refuse the conflicting chain"),
        }
    }

    /// (CA-17, test 7) THE MEASUREMENT ROW (pod-observational): the
    /// resident-bytes estimate at FIXED live obligations (eight
    /// staged-unsettled envelopes live at every scale) over growing
    /// confirmed histories — linear in the history (the finding's
    /// measured shape), with the cold-lookup and hot-lookup latencies
    /// printed as the design record's stage-2 gate input.
    #[test]
    fn residency_grows_linearly_with_history_at_fixed_live_obligations() {
        let mut rows: Vec<(u64, u64, u64)> = Vec::new();
        for history in [512u64, 2048, 8192] {
            let dir = TestDir::new(format!("residency-{history}").as_str());
            let mut pipeline = local_pipeline(&dir);
            const PER_BATCH: u64 = 256;
            let batches = history / PER_BATCH;
            for episode in 1..=batches {
                commit_batch(&mut pipeline, episode, PER_BATCH);
            }
            // The fixed live obligation: eight staged, journaled,
            // never-confirmed envelopes held at every scale.
            for live in 0..8u64 {
                pipeline.stage(bulk_envelope(10_000 + live, 1)).unwrap();
            }
            let (position, classification, dependencies, frontier, plan) = bulk_boundary(10_000);
            pipeline
                .capture(position, classification, dependencies, frontier, plan)
                .unwrap();
            let stats = pipeline.retention_stats();
            assert_eq!(stats.confirmed_keys, history);
            rows.push((
                history,
                stats.confirmed_residency_bytes,
                stats.unsettled_transactions,
            ));
            // The latency pair (printed, never pinned — the
            // pod-observational discipline): one cold probe against
            // one thousand hot lookups at this scale.
            let target = ConsequenceId::new(1, batches, 128);
            let cold_start = Instant::now();
            let cold_answer = pipeline.cold_confirmed(target).unwrap();
            let cold_elapsed = cold_start.elapsed();
            assert!(cold_answer.is_some());
            let hot_start = Instant::now();
            let mut hits = 0;
            for _ in 0..1_000 {
                if pipeline.is_confirmed(target) {
                    hits += 1;
                }
            }
            let hot_elapsed = hot_start.elapsed();
            assert_eq!(hits, 1_000);
            println!(
                "ca17 measurement row: history {history} confirmed identities, 8 live \
                 unsettled — residency {} B (~{} B/identity), cold lookup {:?}, 1000 hot \
                 lookups {:?}",
                stats.confirmed_residency_bytes,
                stats.confirmed_residency_bytes / history,
                cold_elapsed,
                hot_elapsed
            );
        }
        // THE FIXED LIVE OBLIGATION: the unsettled window (the staged
        // live batch plus at most the last committed transaction
        // awaiting its next scan) is IDENTICAL at every scale — the
        // growth measured below is the history term alone.
        assert_eq!(
            rows[0].2, rows[1].2,
            "the live window is fixed across scales"
        );
        assert_eq!(
            rows[1].2, rows[2].2,
            "the live window is fixed across scales"
        );
        // THE STRUCTURAL CLAIM: linear growth in history at fixed
        // live obligations (the 4x history steps must scale the
        // residency within the estimate's documented variance — no
        // superlinear term, no fixed term dominating).
        let (_, b1, _) = rows[0];
        let (h2, b2, _) = rows[1];
        let (_, b3, _) = rows[2];
        let ratio12 = b2 as f64 / b1 as f64;
        let ratio23 = b3 as f64 / b2 as f64;
        // The history steps are 4x by construction (512 → 2048 →
        // 8192).
        let history_ratio = h2 as f64 / rows[0].0 as f64;
        assert!(
            ratio12 > history_ratio * 0.8 && ratio12 < history_ratio * 1.4,
            "the 512→2048 residency ratio {ratio12:.2} must track the history ratio \
             {history_ratio:.2} (linear)"
        );
        assert!(
            ratio23 > history_ratio * 0.8 && ratio23 < history_ratio * 1.4,
            "the 2048→8192 residency ratio {ratio23:.2} must track the history ratio \
             {history_ratio:.2} (linear)"
        );
    }

    /// (R07) THE TRANSACTION-BOOKKEEPING CENSUS — the consolidation
    /// investigation's measurement row (pod-observational, printed
    /// never pinned): at FIXED live obligations (eight
    /// staged-then-journaled, never-confirmed envelopes live at every
    /// scale) over growing confirmed histories, the estimated
    /// residency of EVERY bookkeeping surface — the journal's decoded
    /// committed history, the authority's tracked-key map, the
    /// verifier's confirmed map (the CA-17 row), the shed
    /// discriminator, the staged accrual, and the retained attempt.
    /// The structural claims the census exists to measure: the
    /// HISTORY-bearing surfaces (journal, tracked, confirmed, shed)
    /// grow linearly in the confirmed history at fixed live
    /// obligations; the BOUNDARY-scoped surface (staged — drained by
    /// the capture) and the ATTEMPT-scoped surface (pending — nothing
    /// retained on the clean path) stay at their fixed values at
    /// every scale. The design record:
    /// `docs/engineering-excellence/INVESTIGATION-R07-transaction-consolidation.md`
    /// (swept 2026-11-29, recoverable at `8760724`).
    #[test]
    fn r07_bookkeeping_census_grows_linearly_at_fixed_live_obligations() {
        let mut rows: Vec<(u64, u64, u64, u64)> = Vec::new();
        for history in [512u64, 2048, 8192] {
            let dir = TestDir::new(format!("r07-census-{history}").as_str());
            let mut pipeline = local_pipeline(&dir);
            const PER_BATCH: u64 = 256;
            let batches = history / PER_BATCH;
            for episode in 1..=batches {
                commit_batch(&mut pipeline, episode, PER_BATCH);
            }
            // The fixed live obligation: eight staged, journaled,
            // never-confirmed envelopes held at every scale.
            for live in 0..8u64 {
                pipeline.stage(bulk_envelope(10_000 + live, 1)).unwrap();
            }
            let (position, classification, dependencies, frontier, plan) = bulk_boundary(10_000);
            pipeline
                .capture(position, classification, dependencies, frontier, plan)
                .unwrap();
            let stats = pipeline.retention_stats();
            assert_eq!(stats.confirmed_keys, history);
            rows.push((
                history,
                stats.journal_residency_bytes,
                stats.tracked_residency_bytes,
                stats.shed_residency_bytes,
            ));
            println!(
                "r07 census row: history {history} confirmed identities, 8 live unsettled — \
                 journal {} B (~{} B/identity), tracked {} B (~{} B/identity), confirmed {} B \
                 (~{} B/identity), shed {} B, staged {} B, pending {} B",
                stats.journal_residency_bytes,
                stats.journal_residency_bytes / (history + 8),
                stats.tracked_residency_bytes,
                stats.tracked_residency_bytes / (history + 8),
                stats.confirmed_residency_bytes,
                stats.confirmed_residency_bytes / history,
                stats.shed_residency_bytes,
                stats.staged_residency_bytes,
                stats.pending_residency_bytes,
            );
            // THE BOUNDARY-SCOPED SURFACE: the capture drained the
            // staged accrual — zero at every scale (never a history
            // term; a crash loses it honestly, P0-5).
            assert_eq!(
                stats.staged_residency_bytes, 0,
                "the staged accrual is boundary-scoped (drained by the capture)"
            );
            // THE ATTEMPT-SCOPED SURFACE: the clean path retains no
            // unresolved attempt — zero at every scale (the pending
            // slot holds at most one live attempt, written only at
            // uncertainty-or-acceptance).
            assert_eq!(
                stats.pending_residency_bytes, 0,
                "no retained attempt exists on the clean path"
            );
        }
        // THE HISTORY TERMS: the journal's decoded history and the
        // tracked-key map grow linearly in the confirmed history (the
        // 4x history steps must scale both surfaces within the
        // estimate's documented variance — the same band the CA-17
        // row pins the confirmed map with).
        let (h1, j1, t1, _) = rows[0];
        let (h2, j2, t2, _) = rows[1];
        let (_, j3, t3, _) = rows[2];
        let history_ratio = h2 as f64 / h1 as f64;
        for (name, small, large) in [
            ("journal", j1, j2),
            ("journal", j2, j3),
            ("tracked", t1, t2),
            ("tracked", t2, t3),
        ] {
            let ratio = large as f64 / small as f64;
            assert!(
                ratio > history_ratio * 0.8 && ratio < history_ratio * 1.4,
                "the {name} residency ratio {ratio:.2} must track the history ratio \
                 {history_ratio:.2} (linear)"
            );
        }
        // THE SHED TERM: silent below the documented retention bound
        // (the 512 row), fired past it (the 8,192 row) — both honest,
        // reported in the stats, never silent.
        assert_eq!(rows[0].3, 0, "no shed below the retention bound at 512");
        assert!(rows[2].3 > 0, "the shed fired past the bound at 8,192");
    }

    /// (PERSIST-02, nov29audit order 6) The K-vs-R cost witness's
    /// counting medium — a test-only wrapper over the REAL local
    /// provider that counts revision-record reads (the restage's
    /// per-revision cost unit) and content-object reads (the decode
    /// pass's unit). The `epoch_audit_media` wrapper precedent: no
    /// production seam exists or is added — the counter lives and
    /// dies with this battery.
    struct CountingMedium {
        inner: LocalFileMedium,
        record_reads: u64,
        object_reads: u64,
    }

    impl CountingMedium {
        fn over(inner: LocalFileMedium) -> Self {
            Self {
                inner,
                record_reads: 0,
                object_reads: 0,
            }
        }
    }

    impl CanonicalMedium for CountingMedium {
        fn head(&mut self) -> Result<Option<Hash>, MediumError> {
            self.inner.head()
        }

        fn append_admitted(
            &mut self,
            admitted: crate::medium::AdmittedAppend,
            expected_parent: Option<Hash>,
        ) -> Result<AppendOutcome, MediumError> {
            self.inner.append_admitted(admitted, expected_parent)
        }

        fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
            self.record_reads += 1;
            self.inner.read_record(id)
        }

        fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
            self.object_reads += 1;
            self.inner.read_object(hash)
        }

        fn validate(&mut self) -> Result<crate::medium::ChainSummary, MediumError> {
            self.inner.validate()
        }

        fn reconcile_unknown(
            &mut self,
            candidate: &Hash,
        ) -> Result<crate::medium::Reconciliation, MediumError> {
            self.inner.reconcile_unknown(candidate)
        }

        fn durability_tier(&self) -> crate::medium::SyncTier {
            self.inner.durability_tier()
        }

        fn reclaim(
            &mut self,
            directive: &crate::reclaim::ReclaimDirective,
        ) -> Result<crate::reclaim::ReclaimOutcome, MediumError> {
            self.inner.reclaim(directive)
        }

        fn reclaim_pending(
            &mut self,
            directive: &crate::reclaim::ReclaimDirective,
        ) -> Result<bool, MediumError> {
            self.inner.reclaim_pending(directive)
        }

        fn begin_reclamation(
            &mut self,
            audit: &Hash,
            mk: &Hash,
            tick: u64,
        ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
            self.inner.begin_reclamation(audit, mk, tick)
        }

        fn verify_begin_authority(
            &mut self,
            audit: &Hash,
            mk: &Hash,
        ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
            self.inner.verify_begin_authority(audit, mk)
        }

        fn begin_reclamation_v2(
            &mut self,
            mk: &Hash,
            tick: u64,
        ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
            self.inner.begin_reclamation_v2(mk, tick)
        }

        fn verify_begin_authority_v2(
            &mut self,
            mk: &Hash,
        ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
            self.inner.verify_begin_authority_v2(mk)
        }

        fn observe_range_terminal_under_coordination(
            &mut self,
            expected: &crate::range_completion::RangeCompletionContext,
            limits: &crate::range_installation::RangeInstallationLimits,
        ) -> Result<crate::range_installation::CoordinatedObservation, MediumError> {
            self.inner
                .observe_range_terminal_under_coordination(expected, limits)
        }
    }

    /// (PERSIST-02, nov29audit order 6) THE K-vs-R RESTAGE COST
    /// WITNESS — the pre-restage's revision-grouping observable: a
    /// window of K identities confirmed by R < K revisions performs
    /// exactly R revision-record reads (one per DISTINCT confirming
    /// revision — the recovery restore's own grouping,
    /// `restore_covered_for_recovery`), never K (the per-identity
    /// shape the audit found: identities confirmed by the same
    /// revision — the normal shape, one revision batches many keys —
    /// paying the full read/decode cost once per identity). The
    /// corpus: R confirmed transactions of K/R identities each, the
    /// production rotation authoring the ledger over them, the whole
    /// settled set requested in one window (the pre-restage's own
    /// `commit_canonical` shape). Authored RED at the pre-fix base
    /// (the K× reads are the red) — the grouping fix turns it green
    /// without touching a single restaged byte (the
    /// `residency_cold_differential` battery pins that side).
    #[test]
    fn restage_reads_one_revision_pass_per_distinct_confirming_revision() {
        let dir = TestDir::new("k-vs-r");
        let mut pipeline = local_pipeline(&dir);
        // The audit's normal shape: R distinct confirming revisions,
        // many identities batched by each.
        const REVISIONS: u64 = 4;
        const PER_REVISION: u64 = 40;
        const WINDOW: u64 = REVISIONS * PER_REVISION;
        for episode in 1..=REVISIONS {
            commit_batch(&mut pipeline, episode, PER_REVISION);
        }
        assert_eq!(
            pipeline.commit_canonical().unwrap(),
            CommitOutcome::NothingPending
        );
        // The production rotation (the cold-path differential driver's
        // shape): author the ledger over the settled history, flip the
        // journal, reseed, absorb the boundary.
        let founding = pipeline.founding_snapshot().unwrap();
        let cold = pipeline.cold_ledger().cloned();
        let delta = pipeline.ledger_delta();
        let authored = author_confirmed_ledger(
            pipeline.medium_mut(),
            &delta,
            cold.as_ref(),
            (founding.0, founding.1, founding.2.as_str()),
        )
        .unwrap()
        .expect("the non-empty delta publishes");
        let settled: Vec<crate::journal::CommittedTransaction> =
            pipeline.journal().transactions().to_vec();
        let retired: Vec<TransactionId> = settled.iter().map(|t| t.id).collect();
        crate::rotation::rotate_journal_with(&dir.journal(), Vec::new(), &[], &retired, None)
            .unwrap();
        pipeline.reseed_retained(&[]);
        pipeline.walk_chain_for_rotation().unwrap();
        let cold = pipeline
            .cold_ledger()
            .cloned()
            .expect("the walk absorbed the ledger");
        assert_eq!(cold.boundary, authored.revision);
        drop(pipeline);
        // The pre-restage window: every settled identity, all below
        // the boundary (K keys over R confirming revisions).
        let requested: Vec<ConsequenceId> = (1..=REVISIONS)
            .flat_map(|episode| {
                (1..=PER_REVISION).map(move |npc| ConsequenceId::new(1, episode, npc as u32))
            })
            .collect();
        assert_eq!(requested.len() as u64, WINDOW);
        let mut counting = CountingMedium::over(LocalFileMedium::open(dir.store()).unwrap());
        let restaged = restage_from_cold(&mut counting, Some(&cold), &requested).unwrap();
        // The sanity arms (true at the pre-fix base too — the witness
        // is red on the COST, never on the answers): the whole window
        // restages, with the full batch-verified coverage.
        assert_eq!(
            restaged.len() as u64,
            WINDOW,
            "every window identity restages"
        );
        let restaged_ids: std::collections::BTreeSet<ConsequenceId> =
            restaged.iter().map(|row| row.id).collect();
        assert_eq!(
            restaged_ids,
            requested.iter().copied().collect(),
            "the restaged identities are exactly the requested window"
        );
        assert!(
            restaged
                .iter()
                .all(|row| row.answer.coverage_from_batch && !row.answer.entry.coverage.is_empty()),
            "every answer carries the full batch-verified coverage"
        );
        // THE COST WITNESS: exactly one revision-record read per
        // DISTINCT confirming revision (R), never one per identity
        // (K) — the recovery's own grouping.
        println!(
            "k-vs-r witness: K {WINDOW} identities over R {REVISIONS} revisions — {} record \
             reads, {} object reads",
            counting.record_reads, counting.object_reads
        );
        assert_eq!(
            counting.record_reads, REVISIONS,
            "exactly R revision reads (one per distinct confirming revision), not K"
        );
    }
}

/// (CA-17 stage 2 / D-EE-11 item 3, T13+T14) THE COLD-PATH
/// DIFFERENTIAL BATTERY — the coordinated lane's mandatory
/// battery-first test shape, in its own file (the
/// `journal_streaming_differential.rs` precedent): the oracle
/// triangle (the production cold path, the permanent reference
/// probe, the resident form) over the corpus families and the T14
/// fault matrix — authored RED at the pre-mechanism base `8760724`
/// (compile-RED by symbol absence, by design: the file cannot
/// compile where the mechanism's surfaces do not yet exist) and
/// proven green at the mechanism commit `2e11f61`, re-proven
/// through the stage-2 arms. See the module's own documentation
/// for the corpus discipline and the in-module placement
/// rationale.
#[cfg(test)]
#[path = "residency_cold_differential.rs"]
mod residency_cold_differential;
