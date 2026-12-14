//! (FA-07X) The walk index — the walk-proven facts one verified cold
//! walk established, collected for the crossing recovery's flat
//! serves.
//!
//! The FA-07 locator's trust theorem, applied to the crossing
//! recovery: nothing serves without the walk's proof. The index
//! exists only because a verified cold walk
//! (the crate's `walk_observing` core) completed over the chain —
//! every entry below is a fact that walk read, hash-verified, and
//! strict-decoded. The recovery's consumers (the newest-snapshot
//! selection, the bound-identity probe, the verifier's
//! confirmed-evidence collection) re-read and hash-verify the exact
//! rows they serve, refuse on any head drift, and fall back to their
//! pre-index derivations otherwise — the derivations remain the
//! fail-closed authority for every chain ever written.
//!
//! The index is SESSION MEMORY ONLY (the charter's load-bearing
//! constraint: no persistence format changes — nothing here is
//! persisted, forged, or trusted across processes). Its size is
//! bounded by the campaign's own content-bearing revisions plus the
//! founding record — STRICTLY SMALLER than the whole-chain
//! `Vec<(Hash, RevisionRecord)>` the verifier's own walk already
//! materializes (unrelated, content-less revisions are not indexed),
//! so collecting it IMPROVES bounded residency.
//!
//! Two producers build the SAME index:
//!
//! - [`collect_session_index`] — the provider-neutral builder over
//!   any `CanonicalMedium` (the `MediumSource::open_indexed` default:
//!   one opened medium plus ONE collecting walk; the generic-medium
//!   adapter materializes each verified object once per reference,
//!   the trait's whole-read form — the providers whose opens carry
//!   their own internal cold walk override this with the ride-along
//!   below);
//! - `SqliteMedium::open_existing_with_index` — the SQLite override
//!   riding the open's OWN mandatory cold walk (the collector is the
//!   open's existing observe callback — ZERO additional record
//!   reads; the walk the ten-priority FA-07 ruling sanctioned for
//!   every write-path open is the one walk the recovery pays).

use std::collections::BTreeSet;

use crate::Hash;
use crate::MediumError;
use crate::chain_walk::ChainReads;
use crate::chain_walk::VerifiedPrefix;
use crate::chain_walk::walk_observing;
use crate::medium::CanonicalMedium;
use crate::record::{AuthorityMode, RecordKind, RevisionRecord};

/// One indexed revision: the walk-proven facts of a chain revision
/// the recovery's consumers serve from — its identity, epoch,
/// idempotency key, founding identity (the parentless root's own
/// record), and content commitments, exactly as the verified walk
/// read them.
#[derive(Debug, Clone)]
pub struct IndexedRevision {
    /// The revision's content identity (the hash of its canonical
    /// bytes — `RevisionRecord::id()`).
    pub id: Hash,
    /// The revision's epoch (the chain's strict linkage counter).
    pub epoch: u64,
    /// The revision's idempotency key, when it carries one.
    pub idempotency_key: Option<Vec<u8>>,
    /// The founding identity this record establishes — `Some` ONLY
    /// for the chain's parentless founding record (the authority and
    /// campaign the verifier's collection and the crossing's join
    /// consume; every other revision is `None`).
    pub founding: Option<(AuthorityMode, String)>,
    /// (FA-07X review remediation 1) Whether the walk reached this
    /// record THROUGH a gap — an authenticated skip jump over a
    /// reclaimed (or excluded) range immediately above it. The
    /// pre-index snapshot descent follows RAW PARENTS and REFUSES at
    /// a missing parent: a session snapshot at or below a gap is
    /// never served flat — the selection falls back to the descent,
    /// which refuses exactly where the parent chain refuses.
    pub gap_above: bool,
    /// The revision's content commitments, in record order.
    pub content_refs: Vec<Hash>,
}

/// The walk-proven facts one verified cold walk established. All
/// fields are `None`/empty for an unfounded medium (no head row).
#[derive(Debug, Clone, Default)]
pub struct WalkIndex {
    /// The head the walk started from and verified.
    pub head: Option<Hash>,
    /// The head revision's epoch.
    pub epoch: u64,
    /// The chain's founding identity (the parentless root the walk
    /// terminated at — exactly `founding_identity_medium`'s product
    /// over the same chain).
    pub founding: Option<Hash>,
    /// The founding record's authority mode.
    pub authority: Option<AuthorityMode>,
    /// The founding record's persisted campaign id.
    pub campaign_id: Option<String>,
    /// The content-bearing revisions plus the founding record, in
    /// WALK ORDER (newest first) — the same newest-first order the
    /// recovery's descents visit. Content-less revisions (the
    /// unrelated-history noise) are not indexed: no consumer reads
    /// them, and excluding them is what keeps the index flat in
    /// unrelated history.
    pub revisions: Vec<IndexedRevision>,
}

/// The shared collector: the observe callback one verified walk
/// feeds. Every record the walk reads passes through here — the
/// indexed subset is exactly the records the recovery's consumers
/// re-verify and serve from.
#[derive(Default)]
pub(crate) struct IndexCollector {
    revisions: Vec<IndexedRevision>,
    /// The FIRST observed record's epoch — the head's (the walk
    /// visits newest first).
    head_epoch: Option<u64>,
    /// The previous observed record's parent — the linkage the
    /// gap detection compares against (the walk visits newest
    /// first; consecutive visited records are parent-linked except
    /// across authenticated skip jumps).
    last_parent: Option<Hash>,
    /// Whether a skip jump has been observed (the gap latch): every
    /// indexed record at or below the first gap carries it.
    crossed_gap: bool,
}

impl IndexCollector {
    /// Observes one walk-verified record.
    pub(crate) fn observe(&mut self, record: &RevisionRecord) {
        if self.head_epoch.is_none() {
            self.head_epoch = Some(record.epoch);
        }
        // (FA-07X review remediation 1) THE GAP DETECTION: the walk
        // visits newest first and every visited record's parent is
        // the next visit EXCEPT across a skip jump (a missing parent
        // crossed under an authenticated skip table). A mismatch
        // between the previous record's parent and this record's
        // identity is exactly the jump — the gap above this record —
        // and every indexed record at or below it latches the flag
        // (the pre-index descent refuses at the missing parent, so a
        // snapshot at or below the gap is never served flat).
        if self.last_parent.is_some_and(|parent| record.id() != parent) {
            self.crossed_gap = true;
        }
        self.last_parent = record.parent;
        let founding = match &record.kind {
            RecordKind::Founding {
                authority,
                campaign_id,
            } => Some((*authority, campaign_id.clone())),
            RecordKind::Regular => None,
        };
        if record.content_refs.is_empty() && founding.is_none() {
            // The content-less regular revision: no recovery consumer
            // reads it (the descents skip it in one cursor step); not
            // indexing it is what keeps the index flat in unrelated
            // history.
            return;
        }
        self.revisions.push(IndexedRevision {
            id: record.id(),
            epoch: record.epoch,
            idempotency_key: record.idempotency_key.clone(),
            founding,
            gap_above: self.crossed_gap,
            content_refs: record.content_refs.clone(),
        });
    }

    /// The collected revisions, in walk order (newest first).
    pub(crate) fn into_revisions(self) -> Vec<IndexedRevision> {
        self.revisions
    }

    /// The head revision's epoch (the first observed record's).
    pub(crate) fn head_epoch(&self) -> u64 {
        self.head_epoch.unwrap_or(0)
    }
}

/// The generic-medium `ChainReads` adapter: one `&mut dyn
/// CanonicalMedium` backing the walk's every read through the
/// trait's HASH-VERIFYING forms (the `BeginReads` law: the bytes
/// returned for an identity are the stored bytes AT that identity).
/// The generic medium exposes no streaming read, so the streaming
/// verified read is the trait's whole verified read — every byte
/// read and hash-checked, the prefix carried whole. This adapter
/// serves the provider-neutral index builder (and any future
/// reader-generic walk over a bare medium handle); the providers'
/// own opens keep their INTERNAL readers, never this one.
struct TraitReads<'a> {
    medium: &'a mut dyn CanonicalMedium,
}

impl ChainReads for TraitReads<'_> {
    fn read_record_bytes(&mut self, id: &Hash) -> Result<Vec<u8>, MediumError> {
        Ok(self.medium.read_record(id)?.canonical_bytes())
    }

    fn read_object_bytes(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
        self.medium.read_object(hash)
    }

    fn record_present(&mut self, id: &Hash) -> Result<bool, MediumError> {
        match self.medium.read_record(id) {
            Ok(_) => Ok(true),
            Err(MediumError::MissingObject { .. }) => Ok(false),
            Err(other) => Err(other),
        }
    }

    fn read_object_prefix(&mut self, hash: &Hash, len: usize) -> Result<Vec<u8>, MediumError> {
        Ok(self
            .medium
            .read_object(hash)?
            .into_iter()
            .take(len)
            .collect())
    }

    fn verify_object_streaming(&mut self, hash: &Hash) -> Result<VerifiedPrefix, MediumError> {
        let bytes = self.medium.read_object(hash)?;
        let total_len = bytes.len() as u64;
        Ok(VerifiedPrefix { bytes, total_len })
    }
}

/// Builds the session index over one opened medium: ONE verified
/// cold walk from the medium's head through the parents to the
/// founding (the same gap-aware, epoch-checked, duplicate-key-refusing
/// walk every cold open runs), with the collector observing every
/// record. The provider-neutral form — the `MediumSource`
/// default; providers whose opens carry their own internal cold
/// walk override it with the ride-along (zero additional reads).
pub fn collect_session_index(medium: &mut dyn CanonicalMedium) -> Result<WalkIndex, MediumError> {
    let Some(head) = medium.head()? else {
        return Ok(WalkIndex::default());
    };
    let mut collector = IndexCollector::default();
    let walked = walk_observing(
        &mut TraitReads { medium },
        head,
        &BTreeSet::new(),
        &mut |record| collector.observe(record),
    )?;
    Ok(WalkIndex {
        head: Some(head),
        // The walk visits newest first: the first observed record IS
        // the head (the cursor's own epoch).
        epoch: collector.head_epoch(),
        founding: Some(walked.cursor.founding),
        authority: Some(walked.cursor.authority),
        campaign_id: Some(walked.cursor.campaign_id),
        revisions: collector.into_revisions(),
    })
}
