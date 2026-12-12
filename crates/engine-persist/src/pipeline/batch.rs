//! Canonical batch bytes, bounded decoding and ordered coverage spans.
use crate::consequence::ConsequenceId;
use crate::envelope::{ClassifiedSpan, DurabilityClass};
use crate::hash::Hash;
use crate::journal::TransactionId;
use engine_core::{Decoder, Encoder, SaveError};

/// The canonical multi-consequence batch's domain (versioned; the
/// content object referenced via the revision's `content_refs`).
/// **v2 (the third review's effect-equivalence corrective):** each
/// entry additionally carries the producing envelope's EFFECT
/// COMMITMENT — the SHA-256 of its canonical bytes — binding the
/// confirmed consequence to its actual authoritative effects. v1
/// carried only (identity, transaction, coverage), which cannot
/// distinguish two valid payloads sharing the identity-level
/// `TransactionId` and coverage (e.g. +2 pending vs +2 captured
/// under the same identity, span, classification, and plan). v1
/// never shipped in an accepted build (the B3 delivery remained on
/// HOLD), so there is no on-disk compatibility surface: the walk
/// reads v2 only, and this constant is the documented migration
/// boundary.
pub const CONSEQUENCE_BATCH_DOMAIN: &str = "sektor7/engine-persist/consequence-batch/2";
pub const CONSEQUENCE_BATCH_SCHEMA: u8 = 2;

/// Documented maximum for one batch's entries (bounded decode — each
/// entry is at least 16 + 40 + 8 bytes, also bounded by the remaining
/// input).
pub const MAX_BATCH_ENTRIES: u64 = 1 << 16;
/// Documented maximum for one entry's coverage spans.
pub const MAX_BATCH_SPANS: u64 = 1 << 16;
/// One consequence's entry in the canonical batch — the complete
/// per-consequence evidence: the identity, the producing transaction,
/// the occurrence coverage, and the effect commitment. Confirmation
/// validates each entry individually; the aggregate alone is never
/// sufficient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchEntry {
    pub id: ConsequenceId,
    pub transaction: TransactionId,
    /// The class-homogeneous occurrence coverage this consequence
    /// commits (mirrors the envelope's sub-spans).
    pub coverage: Vec<ClassifiedSpan>,
    /// The producing envelope's effect commitment — the SHA-256 of
    /// its canonical bytes — binding this confirmed consequence to
    /// its actual authoritative effects (the uniform signal lane,
    /// the deltas, the classes). The identity-level `TransactionId`
    /// is deliberately content-blind; THIS is the semantic binding
    /// that distinguishes effect equivalence from identity equality.
    pub effect: Hash,
}

/// The versioned canonical batch content object (requirement A —
/// never an opaque batch key). Entries are strictly ascending by
/// identity, unique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsequenceBatch {
    pub entries: Vec<BatchEntry>,
}

impl ConsequenceBatch {
    /// Canonical bytes (strict: only ordered, unique, well-formed
    /// batches serialize).
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, SaveError> {
        const SECTION: &str = "consequence-batch";
        if self.entries.len() as u64 > MAX_BATCH_ENTRIES {
            return Err(SaveError::Limit {
                section: SECTION,
                kind: "entry-count",
                value: self.entries.len() as u64,
                max: MAX_BATCH_ENTRIES,
            });
        }
        let mut enc = Encoder::new();
        enc.write_str(CONSEQUENCE_BATCH_DOMAIN);
        enc.write_u8(CONSEQUENCE_BATCH_SCHEMA);
        enc.write_count(self.entries.len());
        let mut prev: Option<&ConsequenceId> = None;
        for entry in &self.entries {
            if let Some(prior) = prev
                && entry.id <= *prior
            {
                return Err(SaveError::Order { section: SECTION });
            }
            prev = Some(&entry.id);
            enc.write_u32(entry.id.region);
            enc.write_u64(entry.id.episode);
            enc.write_u32(entry.id.npc);
            enc.write_bytes(entry.transaction.0.as_bytes());
            enc.write_bytes(entry.effect.as_bytes());
            write_coverage(&mut enc, &entry.coverage)?;
        }
        Ok(enc.into_bytes())
    }

    /// Strict decode (fail-closed: domain, schema, ascending unique
    /// identities, per-span validity and canonical order, bounded
    /// counts, no trailing).
    pub fn decode(bytes: &[u8]) -> Result<Self, SaveError> {
        const SECTION: &str = "consequence-batch";
        let mut dec = Decoder::new(bytes);
        dec.read_domain(CONSEQUENCE_BATCH_DOMAIN)?;
        let schema = dec.read_u8()?;
        if schema != CONSEQUENCE_BATCH_SCHEMA {
            return Err(SaveError::Version {
                observed: u32::from(schema),
                supported: u32::from(CONSEQUENCE_BATCH_SCHEMA),
            });
        }
        let count = dec.read_count(MAX_BATCH_ENTRIES, SECTION, "entry-count")?;
        // Each entry is at least 16 (identity) + 40 (transaction) +
        // 32 (effect commitment) + 8 (coverage count) bytes.
        let remaining = dec.remaining() as u64;
        if count > remaining / 96 {
            return Err(SaveError::Limit {
                section: SECTION,
                kind: "entry-count",
                value: count,
                max: remaining / 96,
            });
        }
        let mut entries: Vec<BatchEntry> = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let id = ConsequenceId {
                region: dec.read_u32()?,
                episode: dec.read_u64()?,
                npc: dec.read_u32()?,
            };
            if let Some(prior) = entries.last()
                && id <= prior.id
            {
                return Err(SaveError::Order { section: SECTION });
            }
            let transaction_bytes = dec.read_bytes(Hash::WIDTH, SECTION)?;
            let transaction = TransactionId(
                Hash::from_bytes(transaction_bytes)
                    .ok_or(SaveError::Integrity("consequence-batch/hash-width"))?,
            );
            let effect_bytes = dec.read_bytes(Hash::WIDTH, SECTION)?;
            let effect = Hash::from_bytes(effect_bytes)
                .ok_or(SaveError::Integrity("consequence-batch/hash-width"))?;
            let coverage = read_coverage(&mut dec)?;
            entries.push(BatchEntry {
                id,
                transaction,
                coverage,
                effect,
            });
        }
        dec.finish()?;
        Ok(ConsequenceBatch { entries })
    }
}

fn class_discriminant(class: DurabilityClass) -> u8 {
    match class {
        DurabilityClass::DurableEligible => 0,
        DurabilityClass::EncounterProvisional => 1,
    }
}

fn read_class(dec: &mut Decoder<'_>) -> Result<DurabilityClass, SaveError> {
    match dec.read_u8()? {
        0 => Ok(DurabilityClass::DurableEligible),
        1 => Ok(DurabilityClass::EncounterProvisional),
        discriminant => Err(SaveError::Enum {
            section: "consequence-batch",
            discriminant: u64::from(discriminant),
        }),
    }
}

/// One coverage list's canonical form: per-span validity, sorted,
/// non-overlapping; same-class touching spans would have composed
/// (non-canonical); **different-class adjacency is the legitimate
/// class-homogeneous partition boundary** — a mixed aggregate's
/// sub-spans meet exactly there (envelope/1's rule, carried into the
/// canonical batch).
fn validate_coverage(coverage: &[ClassifiedSpan]) -> Result<(), SaveError> {
    for classified in coverage {
        if classified.span.lo >= classified.span.hi {
            return Err(SaveError::Integrity(
                "consequence-batch/coverage-span-inverted",
            ));
        }
    }
    for pair in coverage.windows(2) {
        let (prior, next) = (&pair[0], &pair[1]);
        if next.span.lo < prior.span.hi {
            return Err(SaveError::Integrity(
                "consequence-batch/coverage-span-overlap",
            ));
        }
        if next.span.lo == prior.span.hi && prior.class == next.class {
            return Err(SaveError::Integrity(
                "consequence-batch/coverage-span-noncanonical",
            ));
        }
    }
    Ok(())
}

fn write_coverage(enc: &mut Encoder, coverage: &[ClassifiedSpan]) -> Result<(), SaveError> {
    const SECTION: &str = "consequence-batch";
    if coverage.len() as u64 > MAX_BATCH_SPANS {
        return Err(SaveError::Limit {
            section: SECTION,
            kind: "coverage-span-count",
            value: coverage.len() as u64,
            max: MAX_BATCH_SPANS,
        });
    }
    validate_coverage(coverage)?;
    enc.write_count(coverage.len());
    for classified in coverage {
        enc.write_u64(classified.span.lo);
        enc.write_u64(classified.span.hi);
        enc.write_u8(class_discriminant(classified.class));
    }
    Ok(())
}

fn read_coverage(dec: &mut Decoder<'_>) -> Result<Vec<ClassifiedSpan>, SaveError> {
    const SECTION: &str = "consequence-batch";
    let count = dec.read_count(MAX_BATCH_SPANS, SECTION, "coverage-span-count")?;
    let remaining = dec.remaining() as u64;
    if count > remaining / 17 {
        return Err(SaveError::Limit {
            section: SECTION,
            kind: "coverage-span-count",
            value: count,
            max: remaining / 17,
        });
    }
    let mut coverage: Vec<ClassifiedSpan> = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let lo = dec.read_u64()?;
        let hi = dec.read_u64()?;
        let class = read_class(dec)?;
        coverage.push(ClassifiedSpan {
            span: crate::consequence::OccurrenceSpan { lo, hi },
            class,
        });
    }
    validate_coverage(&coverage)?;
    Ok(coverage)
}
