use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use engine_core::wire::MAX_TAG_LEN;
use engine_core::{Decoder, Spine};

use engine_persist::{
    AppendOutcome, CHECKPOINT_METADATA_DOMAIN, CONSEQUENCE_BATCH_DOMAIN, CanonicalMedium,
    CheckpointMetadata, Hash, MediumError, PipelineError, RECLAMATION_COMPLETE_DOMAIN,
    RECLAMATION_LEDGER_DOMAIN, ReclaimUnit, ReclaimedIndexEntry, ReclamationComplete,
    ReclamationLedger, Reconciliation, RevisionRecord, SkipEntry, T1Journal, active_journal_path,
    chain_range_digest, compute_digest_seed, publish_checkpoint_mk, publish_reclamation_ledger,
    read_journal_generations, retire_journal_generations,
};

use crate::npc::NpcWorld;
use crate::region::RegionDirector;
use crate::store::MediumSource;

use super::SessionCrossing;
use super::latest_snapshot_at;
use crate::crossing::snapshot::is_session_object;
use crate::crossing::surface::{CheckpointReport, ReclamationReport, TransitionError};

#[cfg(feature = "crash-test-seams")]
use super::{
    after_sk_seam, reclaim_after_audit_seam, reclaim_after_medium_seam,
    reclaim_before_completion_seam,
};

impl<S: MediumSource> SessionCrossing<S> {
    /// The SK/MK checkpoint publication (PP-B3 — D-PP-4's ratified
    /// two-revision composition): ONE explicit operation composing
    /// the existing disciplines —
    ///
    /// 1. **The session compaction** ([`Self::compact_session`] —
    ///    the F1 preflight inside; the spine takes the
    ///    `spine-history/2` form, the lanes summarize under the
    ///    eligibility rule).
    /// 2. **SK** — the compacted session snapshot publication (the
    ///    existing [`Self::publish_snapshot`] path; SK is a normal
    ///    snapshot, recoverable through the established recovery —
    ///    and if the compound below fails, an ordinary valid
    ///    publication, never a fabricated checkpoint).
    /// 3. **The range walk** — from SK's parent down to the boundary
    ///    (the prior checkpoint's MK, or the founding), classifying
    ///    each record by its content object's domain: the
    ///    session-snapshot publications (this checkpoint's OWN
    ///    reclaimable range), the confirming revisions (retained
    ///    anchors — never reclaimable, D-PP-4a), the checkpoint
    ///    metadata (the prior MK — the permanent boundary). The
    ///    skip table (every retained record standing on a reclaimed
    ///    parent jumps to its nearest retained ancestor, plus the
    ///    non-circular self-retirement entry), the compact
    ///    reclaimed-record index ({key?, hash, epoch} — both
    ///    historical identity classes, D-PP-4b's rejection honored),
    ///    and the digest commitment (the running SHA-256 over the
    ///    range's record bytes, oldest first, seeded from the
    ///    founding — computed while the records are still present:
    ///    the previously-verified commitment).
    /// 4. **MK** — SK's IMMEDIATE child, one content object (the
    ///    permanent metadata), the deterministic checkpoint key. An
    ///    `Unknown` outcome reconciles under the existing lock-held
    ///    discipline; a retry is idempotent; anything unresolved
    ///    fails closed.
    ///
    /// The crash-after-SK-before-MK window (the mandatory PP-B3
    /// regression): SK stands as an ordinary valid snapshot — the
    /// recovery finds it, no checkpoint status is fabricated, no
    /// reclaim eligibility exists (the reclamation requires the
    /// completed MK) — and a retry re-derives and completes MK
    /// safely.
    ///
    /// An empty range refuses (the typed `checkpoint-empty-range`):
    /// an explicit checkpoint that indexes nothing is not a
    /// checkpoint — every published MK is meaningful.
    pub fn publish_checkpoint(
        &mut self,
        spine: &mut Spine<NpcWorld>,
        director: &mut RegionDirector,
        retain_tail: u64,
    ) -> Result<CheckpointReport, TransitionError> {
        self.assert_journal_authority()?;
        // Phase 1 — the session compaction (the preflight discipline
        // inside compact_session).
        let _compaction = self.compact_session(spine, director, retain_tail)?;
        // Phase 2 — SK: the compacted snapshot publication (the
        // existing path).
        let sk = self.publish_snapshot(spine, director)?;
        // The genuine SK-committed/MK-uncommitted crash seam
        // (test-only — see [`ARM_AFTER_SK_EXIT`]): a death here
        // leaves the ordinary snapshot standing with no checkpoint
        // status — the mandatory regression's exact boundary.
        #[cfg(feature = "crash-test-seams")]
        after_sk_seam();
        // Phase 3 — the range walk + the metadata computation (a
        // fresh medium handle; the crossing's established pattern).
        let mut medium = self.source.open_medium()?;
        let sk_record = medium.read_record(&sk).map_err(PipelineError::Medium)?;
        let sk_epoch = sk_record.epoch;
        let Some(sk_parent) = sk_record.parent else {
            return Err(PipelineError::UnfoundedMedium.into());
        };
        let (walked, _boundary, seed) = walk_checkpoint_range(&mut medium, sk_parent)?;
        let mut range = Vec::new();
        let mut index = Vec::new();
        let mut chain_bytes = Vec::new();
        for entry in &walked {
            if matches!(entry.kind, RangeKind::Publication) {
                range.push(entry.record.id());
                index.push(ReclaimedIndexEntry::new(
                    entry.record.idempotency_key.clone(),
                    entry.record.id(),
                    entry.record.epoch,
                ));
                chain_bytes.push(entry.record.canonical_bytes());
            }
        }
        if range.is_empty() {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "checkpoint-empty-range",
            });
        }
        // SK's own retirement entry (the mandatory condition 2): the
        // self-retirement's identity and key join the index — the
        // membership universe preserves both after the whole-revision
        // reclamation (a retired SK's key can never be reused).
        index.push(ReclaimedIndexEntry::new(
            sk_record.idempotency_key.clone(),
            sk,
            sk_epoch,
        ));
        let skips = compute_checkpoint_skips(sk_parent, &walked);
        // The digest: the range's canonical bytes OLDEST first (the
        // reverse of the descent order).
        chain_bytes.reverse();
        let range_digest = chain_range_digest(&seed, &chain_bytes);
        let metadata = CheckpointMetadata::new(sk, sk_parent, skips, index, range_digest, seed);
        // Phase 4 — MK: the immediate child. An Unknown reconciles
        // against the candidate; a NotInstalled reconciles into one
        // idempotent retry (the deterministic key); anything still
        // unresolved fails closed — never a guessed outcome.
        let tick = spine.clock().as_u64();
        let (mk_candidate, outcome) =
            publish_checkpoint_mk(&mut medium, sk, sk_epoch, &metadata, tick)?;
        let mk = match outcome {
            AppendOutcome::Accepted { id, .. } => id,
            AppendOutcome::RejectedStaleParent { .. } => {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-mk-parent-not-sk",
                });
            }
            AppendOutcome::Unknown { .. } => {
                match medium
                    .reconcile_unknown(&mk_candidate)
                    .map_err(PipelineError::Medium)?
                {
                    Reconciliation::Installed { id } => id,
                    Reconciliation::NotInstalled { .. } => {
                        let (_, retry) =
                            publish_checkpoint_mk(&mut medium, sk, sk_epoch, &metadata, tick)?;
                        match retry {
                            AppendOutcome::Accepted { id, .. } => id,
                            _ => {
                                return Err(TransitionError::InstallIncompatible {
                                    region: 0,
                                    detail: "checkpoint-mk-unresolved",
                                });
                            }
                        }
                    }
                    Reconciliation::Unverifiable { .. } => {
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "checkpoint-mk-unverifiable",
                        });
                    }
                }
            }
        };
        Ok(CheckpointReport {
            sk,
            mk,
            range,
            skips: metadata.skips.len() as u64,
            range_digest,
        })
    }

    /// The explicit two-phase reclamation (PP-B3, D-PP-4's
    /// verify-before-reclaim retention protocol — explicit, never
    /// automatic, never a silent threshold; the review correctives
    /// F2/F3/F4 incorporated). PHASE A (the eligibility + the audit
    /// — NO destructive action before the audit is durably
    /// established): THE RETENTION WINDOW IS VALIDATED FIRST (a
    /// positive `generations` — the recovery works from the newest
    /// SK, so a zero-generation window that could eventually delete
    /// every anchor is refused before anything); the compacted walk
    /// validates; THE PRE-DELETION ANCHOR INVARIANT verifies that
    /// the newest checkpoint's SK — never in any reclaim index — is
    /// present and carries a session-snapshot object (a verified,
    /// recoverable anchor remains after the deletion — never a
    /// post-delete check establishing a deletion prerequisite); THE
    /// TARGET SELECTION picks the oldest checkpoint beyond the
    /// window whose range is NOT fully reclaimed (MK records are
    /// permanent, so a completed reclamation is distinguished from
    /// restartable incomplete work — the reclamation progresses
    /// generation by generation, never repeating a completed
    /// range); the completed SK/MK binding verifies and the metadata
    /// decodes; the digest is RECOMPUTED against the still-present
    /// range bytes (the eligibility proof that what the index names
    /// is exactly what was walked and hashed) while THE COMPLETE
    /// DELETION MANIFEST — one unit per indexed record with its
    /// referenced content objects — is collected while the bytes
    /// are present; and the audit revision (a
    /// reclamation-ledger/1 object keyed deterministically by the
    /// reclaimed MK, carrying the manifest) is appended and read
    /// back verified. PHASE B (the deletes — idempotent +
    /// restartable, deleting from the AUDITED manifest, never a
    /// re-read of a possibly-absent record, so an interrupted
    /// unit's orphaned objects are discoverable and the retry
    /// converges): each unit's record object and its content
    /// objects removed together, quarantined copies removed from
    /// the quarantine, and the stale journal generations (each with
    /// its sidecar lock) removed only when the rotation's verified
    /// active journal stands (the survival set). The
    /// post-conditions verify: the compacted walk validates over
    /// the gapped chain (the skip tables cover the gaps), the
    /// membership universe carries the reclaimed identities and
    /// keys, and the newest snapshot (the recovery anchor) remains
    /// discoverable. NEVER the founding, the confirming anchors,
    /// the MK records and their metadata (all permanent), or the
    /// retained window's snapshots; bytes are never rewritten.
    pub fn reclaim_checkpoint(
        &mut self,
        legacy_journal: &Path,
        generations: u64,
    ) -> Result<ReclamationReport, TransitionError> {
        self.assert_journal_authority()?;
        // THE CAMPAIGN-ROOT BINDING (the review corrective R3): the
        // reclamation's journal retirement authority is THIS
        // crossing's campaign journal root — the path the crossing
        // opened or recovered with — never an arbitrary caller path
        // (a shared directory's foreign root must never direct this
        // campaign's deletions).
        if legacy_journal != self.journal_root.as_path() {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "reclaim/journal-root",
            });
        }
        // PHASE A — the eligibility + the audit. THE WINDOW
        // VALIDATION first (the review corrective F2): the retention
        // window must be positive — a zero-generation window could
        // eventually authorize deleting the newest SK, the only
        // recovery anchor. Refused BEFORE anything.
        if generations < 1 {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "reclaim/invalid-window",
            });
        }
        let mut medium = self.source.open_medium().map_err(PipelineError::Medium)?;
        let summary = medium.validate().map_err(PipelineError::Medium)?;
        // The retention window: the recovery works from the newest
        // SK — the `generations` newest checkpoints must remain.
        let Some(newest_mk) = summary.checkpoints.first().copied() else {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "reclaim/no-checkpoint",
            });
        };
        if summary.checkpoints.len() as u64 <= generations {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "reclaim/retention-window",
            });
        }
        // THE PRE-DELETION ANCHOR INVARIANT (the review corrective
        // F2): the newest checkpoint's SK — never in any reclaim
        // index — must be present and carry a session-snapshot
        // object BEFORE anything: a verified, recoverable anchor
        // remains after the deletion.
        {
            let newest_record = medium
                .read_record(&newest_mk)
                .map_err(PipelineError::Medium)?;
            let Some(anchor_sk) = newest_record.parent else {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "reclaim/mk-unfounded",
                });
            };
            let sk_record = medium
                .read_record(&anchor_sk)
                .map_err(PipelineError::Medium)?;
            let Some(anchor_object) = sk_record.content_refs.first() else {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "reclaim/anchor-not-snapshot",
                });
            };
            let anchor_bytes = medium
                .read_object(anchor_object)
                .map_err(PipelineError::Medium)?;
            if !is_session_object(&anchor_bytes) {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "reclaim/anchor-not-snapshot",
                });
            }
        }
        // THE TARGET SELECTION (the review correctives F3 + R1): the
        // oldest checkpoint beyond the window with manifest-authorized
        // work remaining. MK records are permanent — a completed
        // reclamation stays in the summary forever — so the selection
        // distinguishes three states: an UNAUDITED range with present
        // indexed records (the fresh eligibility, proven against the
        // still-present bytes below); an AUDITED range whose manifest
        // is NOT yet satisfied (an interrupted Phase B — resumed,
        // even when every indexed record file is already gone: the
        // referenced objects, the sweep-quarantined copies, or the
        // audited stale journal generations may remain); and an
        // AUDITED range whose manifest IS fully satisfied (completed
        // — skipped, never repeated).
        let mut target: Option<ReclaimTarget> = None;
        // (C1 routing, the 2026-12-04 §4.2 ruling) Whether the
        // SELECTED target's medium side is already fully satisfied
        // (no unit records, no pending objects) — the Phase B
        // around-the-destructive-gate routing flag below.
        let mut medium_complete = false;
        // (R4-L1) A marker whose historical attribution is mid-flight:
        // re-verified at the pass's end (a later retirement's
        // completion within this pass may resolve it).
        let mut historical: Vec<(Hash, Hash)> = Vec::new();
        for candidate in summary.checkpoints[generations as usize..].iter().rev() {
            let mk_record = medium
                .read_record(candidate)
                .map_err(PipelineError::Medium)?;
            let Some(sk) = mk_record.parent else {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "reclaim/mk-unfounded",
                });
            };
            let Some(metadata_object) = mk_record.content_refs.first() else {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "reclaim/mk-no-metadata",
                });
            };
            let metadata_bytes = medium
                .read_object(metadata_object)
                .map_err(PipelineError::Medium)?;
            let metadata =
                CheckpointMetadata::decode(&metadata_bytes).map_err(PipelineError::Format)?;
            if metadata.sk != sk {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "reclaim/metadata-binding",
                });
            }
            match find_installed_reclamation(&mut medium, candidate)? {
                Some((record_id, ledger)) => {
                    // THE AUDIT-COHERENCE verification (fail closed on
                    // invalid bindings — the resume standard): the
                    // bindings AND the manifest must cover exactly the
                    // permanent index's identities.
                    if ledger.sk != sk
                        || ledger.range_digest != metadata.range_digest
                        || ledger.records != metadata.range_records
                    {
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "reclaim/audit-incoherent",
                        });
                    }
                    let index_hashes: BTreeSet<Hash> =
                        metadata.index.iter().map(|entry| entry.hash).collect();
                    let unit_hashes: BTreeSet<Hash> =
                        ledger.units.iter().map(|unit| unit.record).collect();
                    if index_hashes != unit_hashes {
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "reclaim/audit-incoherent",
                        });
                    }
                    // THE WHOLE-MANIFEST COMPLETION CHECK (the review
                    // corrective R1): completion is judged against the
                    // ENTIRE durable audit — the medium's unit bytes
                    // (the record files, the referenced objects, the
                    // sweep-quarantined copies) AND the audited stale
                    // journal generations with their sidecar locks.
                    // Any remaining byte is restartable work; only a
                    // fully satisfied manifest is complete.
                    let journal_dir = legacy_journal.parent().unwrap_or_else(|| Path::new("."));
                    let journals_pending = ledger.journal_files.iter().any(|name| {
                        journal_dir.join(name).is_file()
                            || journal_dir.join(format!("{name}.lock")).is_file()
                    });
                    let objects_pending = medium
                        .reclaim_pending(&engine_persist::ReclaimDirective {
                            audit_record: record_id,
                            units: ledger.units.clone(),
                        })
                        .map_err(PipelineError::Medium)?;
                    // (C1 routing, the 2026-12-04 §4.2 ruling) THE
                    // UNIT-RECORD HALF of the whole-manifest
                    // completion check: the medium side is satisfied
                    // only when NO unit record remains either (the
                    // record files/rows — a deferred-heavy execution
                    // has few or no pending mandatory objects, yet
                    // its present records ARE the remaining work).
                    // This half decides whether Phase B may route
                    // AROUND the destructive execution gate: a
                    // fully satisfied medium manifest needs no
                    // deletion pass, and the SQLite provider's C1 —
                    // the unconditional external-degradation refusal
                    // over ANY absent unit row — must never be
                    // re-entered for the completed state it
                    // correctly names (the completed state is the
                    // MARKER's claim, established through the
                    // admission-controlled completion boundary
                    // below, whose begin authority is verified at
                    // publication).
                    let mut records_pending = false;
                    for unit in &ledger.units {
                        match medium.read_record(&unit.record) {
                            Ok(_) => {
                                records_pending = true;
                                break;
                            }
                            Err(MediumError::MissingObject { .. }) => {}
                            Err(other) => return Err(PipelineError::Medium(other).into()),
                        }
                    }
                    if objects_pending || journals_pending {
                        medium_complete = !objects_pending && !records_pending;
                        target = Some((*candidate, sk, metadata, Some((record_id, ledger))));
                        break;
                    }
                    // Completed — the manifest fully satisfied. P2-F4:
                    // the terminal evidence is ensured BEFORE the
                    // skip — the restart after a completed deletion
                    // but before the marker's installation converges
                    // HERE (the same verified-completion admission,
                    // the state re-verified at publication), and an
                    // ALREADY-installed marker is verified through
                    // the trusted consumer (a marker-shaped object
                    // without completion authority is rejected —
                    // never silently honored).
                    match engine_persist::reclaim::find_installed_completion(&mut medium, candidate)
                        .map_err(PipelineError::Medium)?
                    {
                        Some((marker_id, _marker)) => {
                            if let Err(error) = engine_persist::reclaim::verify_reclamation_complete(
                                &mut medium,
                                &marker_id,
                                candidate,
                            ) {
                                let accounting_class = matches!(
                                    error,
                                    MediumError::Chain {
                                        rule: "reclamation-complete/mandatory-count-mismatch"
                                    } | MediumError::Chain {
                                        rule: "reclamation-complete/deferred-mismatch"
                                    } | MediumError::Chain {
                                        rule: "reclamation-complete/later-marker-incoherent"
                                    }
                                );
                                if !accounting_class {
                                    return Err(PipelineError::Medium(error).into());
                                }
                                // (R4-L1) The historical-attribution
                                // intermediate state: a LATER
                                // retirement's completion — possibly
                                // ensured later in THIS pass — may
                                // resolve this marker's accounting.
                                // Continue the scan; the deferred
                                // re-verification below fails closed
                                // when nothing resolves it. This is
                                // never a silent acceptance.
                                historical.push((marker_id, *candidate));
                            }
                        }
                        None => {
                            engine_persist::reclaim::complete_reclamation(
                                &mut medium,
                                &record_id,
                                candidate,
                            )
                            .map_err(PipelineError::Medium)?;
                        }
                    }
                    // Completed — skip.
                }
                None => {
                    // The fresh-eligibility probe: record presence.
                    let mut any_present = false;
                    for entry in &metadata.index {
                        match medium.read_record(&entry.hash) {
                            Ok(_) => {
                                any_present = true;
                                break;
                            }
                            Err(MediumError::MissingObject { .. }) => {}
                            Err(other) => return Err(PipelineError::Medium(other).into()),
                        }
                    }
                    if any_present {
                        target = Some((*candidate, sk, metadata, None));
                        break;
                    }
                }
            }
        }
        let Some((oldest_mk, sk, metadata, installed)) = target else {
            // (R4-L1) The deferred historical re-verification: a
            // later retirement's marker ensured during THIS pass may
            // have resolved the accounting; a still-failing marker is
            // a genuine fail-closed state (never silently accepted).
            // (R4-L2) EVERY deferred historical certification is
            // revalidated independently; a still-failing marker is a
            // genuine fail-closed state — never a silent acceptance,
            // never a lost obligation.
            for (marker_id, historical_mk) in &historical {
                if let Err(retry) = engine_persist::reclaim::verify_reclamation_complete(
                    &mut medium,
                    marker_id,
                    historical_mk,
                ) {
                    return Err(PipelineError::Medium(retry).into());
                }
            }
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "reclaim/nothing-eligible",
            });
        };
        // THE PRE-SCAN: the installed audit — discovered and
        // coherence-verified by the selection above — means Phase A
        // already durably recorded the eligibility: the re-derivation
        // verifies the installed record, never re-requiring the (now
        // partially deleted) range bytes; no audit means the FULL
        // Phase A below.
        let (ledger_id, ledger) = match installed {
            Some((record_id, ledger)) => (record_id, ledger),
            None => {
                // THE FULL PHASE A: the digest RECOMPUTED against the
                // still-present range bytes — the pre-reclamation
                // verification — AND the complete deletion manifest
                // collected while the bytes are present (the review
                // corrective F4: an interrupted Phase B deletes from
                // the manifest, never a re-read of a possibly-absent
                // record). The digest covers the RANGE PUBLICATIONS
                // oldest-first (epoch order); SK's own retirement
                // entry is an index member but never a digest
                // member.
                let mut indexed: Vec<&ReclaimedIndexEntry> = metadata.index.iter().collect();
                indexed.sort_unstable_by_key(|entry| entry.epoch);
                let mut range_bytes = Vec::with_capacity(indexed.len());
                let mut units: Vec<ReclaimUnit> = Vec::with_capacity(indexed.len());
                // C1's deletion order: the manifest's units run
                // NEWEST-FIRST (descending epoch), while the digest
                // covers the range publications oldest-first. The
                // walk authorizes a gap only under a RETAINED
                // revision's skip entry (never an indexed member) —
                // so deleting from the range's TOP keeps every
                // interrupted-Phase-B prefix walk-validatable: the
                // gap's upper boundary is the MK's self-skip, then a
                // retained record's entry once the range's top falls.
                // Deleting oldest-first would strand a present
                // indexed member above a deleted one — the exact
                // hand-corruption shape the walk must fail closed
                // on — making the mid-unit crash window (the F4
                // convergence contract) unrecoverable.
                for entry in indexed.iter().rev() {
                    let record = medium
                        .read_record(&entry.hash)
                        .map_err(PipelineError::Medium)?;
                    if entry.hash != sk {
                        range_bytes.push(record.canonical_bytes());
                    }
                    units.push(ReclaimUnit {
                        record: entry.hash,
                        objects: record.content_refs.clone(),
                    });
                }
                // The digest's own order: oldest-first over the
                // collected publication bytes (the units above ran
                // newest-first).
                range_bytes.reverse();
                let recomputed = chain_range_digest(&metadata.seed, &range_bytes);
                if recomputed != metadata.range_digest {
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "reclaim/digest-mismatch",
                    });
                }
                // The journal survival evidence: the stale journal
                // generations are removable only after the rotation's
                // verified active journal stands.
                let journal_files = reclaimable_journal_files(legacy_journal)?;
                // THE AUDIT REVISION — appended BEFORE any
                // destructive action, then read back verified.
                let ledger = ReclamationLedger {
                    mk: oldest_mk,
                    sk,
                    range_digest: metadata.range_digest,
                    seed: metadata.seed,
                    records: metadata.range_records,
                    reclaimed_keys: metadata
                        .index
                        .iter()
                        .filter(|entry| entry.key.is_some())
                        .count() as u64,
                    journal_files,
                    units,
                };
                let head = medium.head().map_err(PipelineError::Medium)?;
                let Some(head) = head else {
                    return Err(PipelineError::UnfoundedMedium.into());
                };
                let tick = medium
                    .read_record(&head)
                    .map_err(PipelineError::Medium)?
                    .tick
                    .saturating_add(1);
                let (candidate, outcome) = publish_reclamation_ledger(&mut medium, &ledger, tick)
                    .map_err(PipelineError::Medium)?;
                let ledger_id = match outcome {
                    AppendOutcome::Accepted { id, .. } => id,
                    AppendOutcome::RejectedStaleParent { .. } => {
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "reclaim/audit-stale",
                        });
                    }
                    AppendOutcome::Unknown { .. } => {
                        match medium
                            .reconcile_unknown(&candidate)
                            .map_err(PipelineError::Medium)?
                        {
                            Reconciliation::Installed { id } => id,
                            Reconciliation::NotInstalled { .. } => {
                                let (_, retry) =
                                    publish_reclamation_ledger(&mut medium, &ledger, tick)
                                        .map_err(PipelineError::Medium)?;
                                match retry {
                                    AppendOutcome::Accepted { id, .. } => id,
                                    _ => {
                                        return Err(TransitionError::InstallIncompatible {
                                            region: 0,
                                            detail: "reclaim/audit-unresolved",
                                        });
                                    }
                                }
                            }
                            Reconciliation::Unverifiable { .. } => {
                                return Err(TransitionError::InstallIncompatible {
                                    region: 0,
                                    detail: "reclaim/audit-unverifiable",
                                });
                            }
                        }
                    }
                };
                // THE READ-BACK verification of the fresh audit.
                let audit_record = medium
                    .read_record(&ledger_id)
                    .map_err(PipelineError::Medium)?;
                let Some(audit_object) = audit_record.content_refs.first() else {
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "reclaim/audit-readback",
                    });
                };
                let audit_bytes = medium
                    .read_object(audit_object)
                    .map_err(PipelineError::Medium)?;
                let read_back =
                    ReclamationLedger::decode(&audit_bytes).map_err(PipelineError::Format)?;
                if read_back != ledger {
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "reclaim/audit-readback",
                    });
                }
                (ledger_id, ledger)
            }
        };
        // THE AUDIT-COMMITTED/DELETES-UNCOMMITTED crash seam
        // (test-only — see [`ARM_RECLAIM_AFTER_AUDIT`], the review
        // corrective F4's real-kill evidence): the audit IS durably
        // on the chain; Phase B never runs — the restart resumes
        // from the installed audit and completes to convergence.
        #[cfg(feature = "crash-test-seams")]
        reclaim_after_audit_seam();
        // PHASE B — the deletes: idempotent + restartable, driven by
        // the AUDITED MANIFEST (an interrupted unit's orphaned
        // objects are discoverable from the ledger — including
        // copies the v1.4 sweep quarantined).
        // (OC-C3 CP-2) THE RECLAIM-FIRST ROUTING: the provider's
        // execution gate is the authority — the begin-bound
        // destructive authorization is verified under the provider's
        // own coordination BEFORE any mutation. The DEFINITE
        // canonical begin absence (the exact typed rule) is the ONLY
        // fresh-admission trigger: the accepted OC-C2 trusted
        // admission through CP-1's trait interface (on a freshly
        // valid range it publishes; a degraded no-begin range FAILS
        // CLOSED at the first-execution verifier — the R1 gate).
        // Only a newly acknowledged Accepted publication with the
        // required truthful tier permits ONE bounded retry (the
        // provider-internal gate re-verifies); every other outcome —
        // ReconciledInstalled, DuplicateVerified,
        // ReconciledNotInstalled, a lost reply, an unresolved
        // transport failure — is NOT a newly acknowledged durable
        // publication: the pass fails closed (a subsequent
        // authorized pass rediscovers the installed begin through
        // the provider's own execution gate, independently
        // establishing the grade — never a second begin publication
        // to repair uncertainty; the deterministic MK-bound key is
        // the idempotency boundary). Every other execution refusal
        // (corrupt, mismatched, orphaned, unverifiable,
        // insufficient-tier, commit-uncertain) propagates — STOP.
        let directive = engine_persist::ReclaimDirective {
            audit_record: ledger_id,
            units: ledger.units.clone(),
        };
        // (C1 routing, §4.2) THE COMPLETED-MEDIUM SKIP: when the
        // selection's whole-manifest check found the medium side
        // fully satisfied (no unit records, no pending objects or
        // quarantine residue — only the journal side remaining),
        // Phase B routes AROUND the destructive execution gate:
        // there is nothing for it to delete, and re-entering it
        // would demand a deletion pass over an all-absent unit
        // manifest — on the SQLite provider exactly the C1
        // unconditional refusal (correctly so: the atomic boundary
        // never produces that state itself). The authorization is
        // not bypassed: the completion marker's admission below
        // verifies the begin authority against the live medium,
        // fail-closed.
        let removed_objects = if medium_complete {
            0
        } else {
            match medium.reclaim(&directive) {
                Ok(outcome) => outcome.removed,
                Err(engine_persist::MediumError::Chain {
                    rule: "execution/begin-absent",
                }) => {
                    // The one fresh-admission trigger.
                    let tick = medium
                        .read_record(&ledger_id)
                        .map_err(PipelineError::Medium)?
                        .tick
                        .saturating_add(1);
                    match medium
                        .begin_reclamation(&ledger_id, &oldest_mk, tick)
                        .map_err(PipelineError::Medium)?
                    {
                        engine_persist::reclaim::BeginPublicationOutcome::Accepted {
                            tier, ..
                        } if tier == engine_persist::SyncTier::TransactionalWalFull
                            || tier == engine_persist::SyncTier::FullPosixSequence =>
                        {
                            // The ONE bounded retry — the provider's
                            // execution gate re-verifies the begin under
                            // its own coordination.
                            medium
                                .reclaim(&directive)
                                .map_err(PipelineError::Medium)?
                                .removed
                        }
                        _other => {
                            // A membership-only, duplicate, absent, or
                            // otherwise unacknowledged publication is
                            // never treated as a newly acknowledged
                            // durable one: fail closed for this pass (a
                            // subsequent authorized pass rediscovers the
                            // installed begin through the provider's own
                            // execution gate — never a second
                            // publication).
                            return Err(TransitionError::InstallIncompatible {
                                region: 0,
                                detail: "reclaim/begin-publication-unacknowledged",
                            });
                        }
                    }
                }
                Err(other) => return Err(PipelineError::Medium(other).into()),
            }
        };
        // THE MEDIUM-COMMITTED/JOURNAL-RETIREMENT-UNCOMMITTED crash
        // seam (test-only — see [`ARM_RECLAIM_AFTER_MEDIUM`], the
        // review corrective R1's real-kill evidence): every
        // manifest-authorized medium byte is gone; the audited stale
        // journal generations never retire — the restart resumes
        // from the installed audit and completes the cleanup.
        #[cfg(feature = "crash-test-seams")]
        reclaim_after_medium_seam();
        // The stale journal generations (only those named in the
        // audited ledger — only after the rotation's verified active
        // journal stands), each with its sidecar lock.
        let mut removed_journals = Vec::new();
        for name in &ledger.journal_files {
            let dir = legacy_journal.parent().unwrap_or_else(|| Path::new("."));
            let path = dir.join(name);
            if path.is_file() {
                std::fs::remove_file(&path).map_err(|error| {
                    TransitionError::JournalFailed(PipelineError::Medium(MediumError::Io {
                        op: "reclaim journal file",
                        path: path.display().to_string(),
                        source: error,
                    }))
                })?;
                removed_journals.push(path);
            }
            let lock = dir.join(format!("{name}.lock"));
            if lock.is_file() {
                std::fs::remove_file(&lock).map_err(|error| {
                    TransitionError::JournalFailed(PipelineError::Medium(MediumError::Io {
                        op: "reclaim journal lock",
                        path: lock.display().to_string(),
                        source: error,
                    }))
                })?;
            }
        }
        // The ownership record updated (the review corrective R3):
        // the retired names leave the campaign's lineage (the
        // manifest rewritten atomically — dead entries are inert
        // either way; the record stays honest).
        retire_journal_generations(legacy_journal, &ledger.journal_files)
            .map_err(PipelineError::Journal)?;
        // THE POST-CONDITIONS: the compacted walk validates over the
        // gapped chain (the skip tables cover the gaps), and the
        // newest snapshot — the recovery anchor, the retention
        // window's whole point — remains discoverable.
        let summary = medium.validate().map_err(PipelineError::Medium)?;
        if summary.reclaimed_records < metadata.range_records {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "reclaim/post-walk",
            });
        }
        if latest_snapshot_at(&self.source)?.is_none() {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "reclaim/anchor-lost",
            });
        }
        // P2-F4: THE TRUSTED COMPLETION RECEIPT — the marker
        // installed through the verified-completion admission (the
        // postconditions re-verified against the live medium at
        // publication; the CAS/reconciliation/duplicate handling
        // inside). The terminal evidence maintenance discovery
        // recognizes: a completed v1 retirement never reselects as
        // unfinished work.
        // (test-only — see [`ARM_RECLAIM_BEFORE_COMPLETION`], the
        // R4-L1 real-death evidence): the process dies AFTER the
        // retirement's full destructive work and BEFORE its
        // completion marker — the mid-flight historical state an
        // EARLIER marker's verification must converge through.
        #[cfg(feature = "crash-test-seams")]
        reclaim_before_completion_seam();
        let _completion =
            engine_persist::reclaim::complete_reclamation(&mut medium, &ledger_id, &oldest_mk)
                .map_err(PipelineError::Medium)?;
        // (R4-L2) The maintenance boundary: the deferred obligations
        // survive the early target selection — revalidated after
        // this retirement's completion (its own marker may have
        // resolved them); a still-failing marker fails closed (the
        // report never falsely implies all encountered historical
        // evidence was verified).
        for (marker_id, historical_mk) in &historical {
            if let Err(retry) = engine_persist::reclaim::verify_reclamation_complete(
                &mut medium,
                marker_id,
                historical_mk,
            ) {
                return Err(PipelineError::Medium(retry).into());
            }
        }
        Ok(ReclamationReport {
            ledger: ledger_id,
            mk: oldest_mk,
            sk,
            eligible_records: metadata.range_records,
            removed_objects,
            journal_files: removed_journals,
        })
    }
}

// ------- The SK/MK checkpoint's range walk (PP-B3, D-PP-4) -------

/// The session-snapshot domain FAMILY — the checkpoint range-walk's
/// reclaimable-class recognition prefix (any version; the store is
/// domain-agnostic, the classification is this application's
/// policy).
const SESSION_SNAPSHOT_FAMILY: &str = "engine-slice/session-snapshot";

/// The range walk's classification for one walked chain record.
enum RangeKind {
    /// A session-snapshot publication — this checkpoint's own
    /// reclaimable range member.
    Publication,
    /// A confirming revision — a retained anchor (never reclaimable,
    /// D-PP-4a's rejection absolute).
    Anchor,
}

#[cfg(test)]
impl RangeKind {
    fn is_anchor(&self) -> bool {
        matches!(self, RangeKind::Anchor)
    }
}

/// One walked chain record with its classification.
struct WalkedRecord {
    record: RevisionRecord,
    kind: RangeKind,
}

/// Peeks a content object's leading domain tag (the classification
/// input; no payload parsed).
fn peek_object_domain(bytes: &[u8]) -> Option<String> {
    Decoder::new(bytes)
        .read_str(MAX_TAG_LEN, "checkpoint-walk")
        .ok()
        .map(|domain| domain.to_owned())
}

/// Walks the chain from SK's parent down to the range boundary —
/// the prior checkpoint's MK (the permanent boundary; its metadata
/// carries the campaign's founding-derived digest seed) or the
/// founding record (the root; the fresh seed) — classifying each
/// record by its content object's domain. Returns the walked records
/// in DESCENT order (newest first). An unclassifiable record (an
/// unknown content domain, or a regular record carrying no content
/// reference) refuses the checkpoint — the walk never guesses.
fn walk_checkpoint_range(
    medium: &mut dyn CanonicalMedium,
    sk_parent: Hash,
) -> Result<(Vec<WalkedRecord>, Hash, [u8; 32]), TransitionError> {
    let mut walked = Vec::new();
    let mut cursor = sk_parent;
    loop {
        let record = medium.read_record(&cursor).map_err(PipelineError::Medium)?;
        let Some(parent) = record.parent else {
            // The founding — the root boundary; the fresh
            // founding-derived seed.
            let boundary = record.id();
            let seed = compute_digest_seed(&boundary);
            return Ok((walked, boundary, seed));
        };
        let Some(first) = record.content_refs.first().copied() else {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "checkpoint-walk/unclassifiable",
            });
        };
        let bytes = medium.read_object(&first).map_err(PipelineError::Medium)?;
        let Some(domain) = peek_object_domain(&bytes) else {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "checkpoint-walk/unreadable-domain",
            });
        };
        if domain.starts_with(SESSION_SNAPSHOT_FAMILY) {
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Publication,
            });
        } else if domain == CONSEQUENCE_BATCH_DOMAIN {
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == RECLAMATION_LEDGER_DOMAIN {
            // A canonical reclamation audit (the review corrective
            // R2): RETAINED EVIDENCE — the explicit+logged record of
            // a prior reclamation, never a reclaimable snapshot
            // publication. The strict decode is the fail-closed gate
            // (an invalid, missing, or incoherent ledger object
            // refuses the checkpoint — never merely skipped), and
            // the audit's retained position participates in the
            // ancestry and the skip tables exactly like a
            // confirming anchor.
            ReclamationLedger::decode(&bytes).map_err(PipelineError::Format)?;
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == engine_persist::residency::CONFIRMED_LEDGER_DOMAIN {
            // (CA-17 stage 2, D-EE-11 item 3) The rotation-authored
            // confirmed ledger: RETAINED EVIDENCE — the cold
            // membership index a rotation published (a directory or
            // a segment; the record's hash-sorted refs carry either,
            // so the recognition is by content through the ONE
            // shared interpretation). Strict-decoded (an invalid,
            // missing, or incoherent ledger object refuses the
            // checkpoint — never merely skipped); its retained
            // position participates in the ancestry and the skip
            // tables exactly like the reclamation audit arm.
            if engine_persist::residency::is_ledger_directory(&bytes) {
                engine_persist::residency::ConfirmedLedgerDirectory::decode(&bytes)
                    .map_err(PipelineError::Format)?;
            } else {
                engine_persist::residency::ConfirmedLedgerSegment::decode(&bytes)
                    .map_err(PipelineError::Format)?;
            }
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == RECLAMATION_COMPLETE_DOMAIN {
            // The K2-C2B completion marker (P2-F4: the reader arm
            // ships BEFORE any writer — no marker-bearing history
            // can exist until the P2 execution switch): RETAINED
            // EVIDENCE — the terminal-completion record,
            // strict-decoded (an invalid or incoherent marker object
            // refuses the checkpoint — never merely skipped), its
            // retained position participating in the ancestry and
            // the skip tables exactly like the audit arm.
            ReclamationComplete::decode(&bytes).map_err(PipelineError::Format)?;
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == engine_persist::batch_completion::RECLAMATION_COMPLETE_V2_DOMAIN {
            // (C5c, the A1-R discipline: the reader arm ships BEFORE
            // any writer — no V2 marker-bearing history can exist
            // until the future completion publisher) The V2 `/2`
            // Batch completion marker: RETAINED EVIDENCE —
            // strict-decoded with the authorized revision shape (a
            // REGULAR revision with EXACTLY ONE marker content
            // reference) and the deterministic idempotency-key
            // binding derived from the DECODED payload (the MK and
            // the plan-defined batch index). Recognition is NOT
            // completion authority: encountering a Batch marker
            // never licenses reclamation, retirement attribution, or
            // crossing relaxation (the authority checks belong to
            // the later separately authorized checkpoints).
            if !matches!(record.kind, engine_persist::record::RecordKind::Regular)
                || record.content_refs.len() != 1
            {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-walk/completion-shape-mismatch",
                });
            }
            let marker = engine_persist::batch_completion::BatchCompletionMarkerV2::decode(&bytes)
                .map_err(PipelineError::Format)?;
            if record.idempotency_key.as_deref()
                != Some(
                    &engine_persist::batch_completion::reclamation_complete_v2_idempotency_key(
                        &marker.mk,
                        marker.batch_index,
                    )[..],
                )
            {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-walk/completion-key-mismatch",
                });
            }
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == engine_persist::range_completion::RECLAMATION_COMPLETE_V3_DOMAIN {
            // (C5c, the same A1-R discipline) The V2 `/3`
            // Range-terminal marker: RETAINED EVIDENCE — the same
            // shape and key discipline over the terminal payload
            // (the deterministic RANGE key derived from the decoded
            // MK). Recognition is NOT Range-completion authority.
            if !matches!(record.kind, engine_persist::record::RecordKind::Regular)
                || record.content_refs.len() != 1
            {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-walk/completion-shape-mismatch",
                });
            }
            let marker = engine_persist::range_completion::RangeCompletionMarkerV3::decode(&bytes)
                .map_err(PipelineError::Format)?;
            if record.idempotency_key.as_deref()
                != Some(
                    &engine_persist::range_completion::reclamation_complete_v3_range_idempotency_key(
                        &marker.mk,
                    )[..],
                )
            {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-walk/completion-key-mismatch",
                });
            }
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if engine_persist::batch_completion::is_reclamation_complete_family(&domain) {
            // (C5c) A recognized completion-FAMILY domain with an
            // unrecognized version (a future `/4` and beyond):
            // UNSUPPORTED, never ignorable content and never a
            // reclaimable snapshot publication — the typed
            // incompatibility (the A1-R family discipline).
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "checkpoint-walk/completion-unsupported-version",
            });
        } else if engine_persist::reclaim::is_reclamation_begin_family(&domain) {
            // The OC-C1 ratified begin-record reader arm: RETAINED
            // EVIDENCE (the durable execution-authorization record),
            // strict-decoded — an invalid begin object refuses the
            // checkpoint, never merely skipped. A begin-FAMILY
            // domain other than the ratified /1 is UNSUPPORTED, not
            // ignorable content. Reader recognition is NOT execution
            // authorization: encountering a begin never licenses
            // destructive reclamation, completion certification, or
            // historical attribution (the authority checks belong to
            // the later separately authorized checkpoints).
            if domain != engine_persist::reclaim::RECLAMATION_BEGIN_DOMAIN {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-walk/begin-unsupported-version",
                });
            }
            engine_persist::reclaim::ReclamationBegin::decode(&bytes)
                .map_err(PipelineError::Format)?;
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if engine_persist::reclaim::is_reclamation_progress_family(&domain) {
            // (E1P, the 2026-12-04 §4.2 ruling) The per-unit
            // reclamation progress record — the durable point
            // evidence a PASS 1 execution journals before each
            // unit's deletion: RETAINED EVIDENCE (the execution's
            // own accounting record, exactly like the begin arm —
            // it is never a reclaimable snapshot publication),
            // strict-decoded (an invalid progress object refuses
            // the checkpoint, never merely skipped). A
            // progress-FAMILY domain other than the ratified /1 is
            // UNSUPPORTED, not ignorable content. Reader
            // recognition is NOT execution evidence: encountering
            // a progress record never licenses a resume, a
            // completion certification, or attribution (the
            // coverage verification belongs to the provider's
            // execution gate).
            if domain != engine_persist::reclaim::RECLAMATION_PROGRESS_DOMAIN {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-walk/progress-unsupported-version",
                });
            }
            engine_persist::reclaim::ReclamationProgress::decode(&bytes)
                .map_err(PipelineError::Format)?;
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == engine_persist::reclaim::JOURNAL_ROOT_BINDING_DOMAIN {
            // (V2-W F4) The campaign's journal-root binding —
            // PERMANENT CAMPAIGN METADATA (the bound lifecycle's
            // authority record, published at the founding by the
            // trusted bootstrap): RETAINED EVIDENCE, strict-decoded
            // (an invalid binding object refuses the checkpoint —
            // never merely skipped), its retained position
            // participating in the ancestry and the skip tables
            // exactly like the audit, marker, and begin arms. The
            // binding is never a reclaimable snapshot publication.
            engine_persist::reclaim::JournalRootBinding::decode(&bytes)
                .map_err(PipelineError::Format)?;
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == engine_persist::reclaim::RECLAMATION_PLAN_DOMAIN {
            // (V2-W) The trusted reclamation PLAN — the complete
            // membership partition published BEFORE any destructive
            // work (the all-audits-first protocol's authority
            // record): RETAINED EVIDENCE, strict-decoded (an
            // invalid plan object refuses the checkpoint — never
            // merely skipped). The plan is permanent intent
            // metadata, never a reclaimable snapshot publication.
            engine_persist::reclaim::ReclaimPlan::decode(&bytes).map_err(PipelineError::Format)?;
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == engine_persist::reclaim::RECLAMATION_LEDGER_V2_DOMAIN {
            // (V2-W) The v2 batch audit — one per plan-defined
            // batch, the batch's provenance-preserving evidence:
            // RETAINED EVIDENCE, strict-decoded (an invalid audit
            // object refuses the checkpoint — never merely skipped),
            // exactly like the v1 audit arm above.
            engine_persist::reclaim::ReclamationLedgerV2::decode(&bytes)
                .map_err(PipelineError::Format)?;
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if engine_persist::ancestry_witness::is_reclamation_ancestry_witness_family(&domain)
        {
            // (A1-R) The ancestry-witness family — the manifest and
            // the shards, the record-preimage evidence backing the
            // post-deletion ancestry verification: RETAINED
            // EVIDENCE, never a reclaimable snapshot publication;
            // the witness revision AND its referenced content are
            // preserved through every later checkpoint and
            // retirement selection. The recognition is LOCAL to
            // this one revision — its authorized shape, its exact
            // ratified domain and version, its strict A0 decode,
            // and its deterministic idempotency-key binding — and
            // is deliberately NOT a completeness authority: the
            // accepted A1-3 public verifier remains the
            // installed-state authority, and a manifestless shard
            // prefix is an explicitly supported recovery state (one
            // witness revision's recognition never depends on its
            // siblings being installed). No Verified outcome, no
            // new durability tier, and no destructive authority is
            // manufactured here. A family-domain version other
            // than the ratified /1 forms is UNSUPPORTED — the typed
            // incompatibility, never an ignorable unknown record
            // and never a reclaimable snapshot.
            if domain != engine_persist::ancestry_witness::RECLAMATION_WITNESS_MANIFEST_DOMAIN
                && domain != engine_persist::ancestry_witness::RECLAMATION_WITNESS_SHARD_DOMAIN
            {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-walk/witness-unsupported-version",
                });
            }
            // The authorized revision shape: a REGULAR revision
            // with EXACTLY ONE witness content reference (the
            // publisher's own publication shape — anything else is
            // not a witness revision).
            if !matches!(record.kind, engine_persist::record::RecordKind::Regular)
                || record.content_refs.len() != 1
            {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "checkpoint-walk/witness-shape-mismatch",
                });
            }
            if domain == engine_persist::ancestry_witness::RECLAMATION_WITNESS_MANIFEST_DOMAIN {
                let manifest =
                    engine_persist::ancestry_witness::AncestryWitnessManifest::decode(&bytes)
                        .map_err(PipelineError::Format)?;
                if record.idempotency_key.as_deref()
                    != Some(
                        &engine_persist::ancestry_witness::reclamation_witness_manifest_idempotency_key(
                            &manifest.mk,
                        )[..],
                    )
                {
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "checkpoint-walk/witness-key-mismatch",
                    });
                }
            } else {
                let shard = engine_persist::ancestry_witness::AncestryWitnessShard::decode(&bytes)
                    .map_err(PipelineError::Format)?;
                if record.idempotency_key.as_deref()
                    != Some(
                        &engine_persist::ancestry_witness::reclamation_witness_shard_idempotency_key(
                            &shard.mk,
                            shard.shard_index,
                        )[..],
                    )
                {
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "checkpoint-walk/witness-key-mismatch",
                    });
                }
            }
            walked.push(WalkedRecord {
                record,
                kind: RangeKind::Anchor,
            });
        } else if domain == CHECKPOINT_METADATA_DOMAIN {
            // The prior checkpoint's MK — the permanent boundary.
            // Its metadata carries the campaign's founding-derived
            // seed (the same seed every checkpoint of the campaign
            // uses — no re-walk below the boundary required).
            let metadata = CheckpointMetadata::decode(&bytes).map_err(PipelineError::Format)?;
            let boundary = record.id();
            return Ok((walked, boundary, metadata.seed));
        } else {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "checkpoint-walk/unclassifiable",
            });
        }
        cursor = parent;
    }
}

/// Computes the checkpoint's skip table: the non-circular
/// self-retirement entry, plus one entry for every RETAINED record
/// standing on a reclaimable parent — every confirming anchor whose
/// parent is a range member — each jumping to its NEAREST RETAINED
/// ancestor (the first non-publication record below the reclaimed
/// run; the walk's boundary when the run ends there). The
/// self-retirement entry targets SK's nearest retained ancestor:
/// sk_parent itself while sk_parent is retained (an anchor or a
/// prior boundary), or the bottom of SK's reclaim run when sk_parent
/// is itself a range publication — MK's parent SK is reclaimed
/// together with its range, so MK jumps past the whole run. A skip
/// standing on SK itself is never emitted: dead by construction
/// (nothing retained references a retired SK but MK, whose traversal
/// IS the self entry).
fn compute_checkpoint_skips(sk_parent: Hash, walked: &[WalkedRecord]) -> Vec<SkipEntry> {
    let position: HashMap<Hash, usize> = walked
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.record.id(), index))
        .collect();
    let is_publication = |hash: &Hash| {
        position
            .get(hash)
            .is_some_and(|&index| matches!(walked[index].kind, RangeKind::Publication))
    };

    let self_target = if is_publication(&sk_parent) {
        nearest_retained_ancestor(sk_parent, walked, &position)
    } else {
        sk_parent
    };
    let mut skips = vec![SkipEntry::self_skip(self_target)];
    // Every confirming anchor standing on a publication parent.
    for entry in walked {
        if matches!(entry.kind, RangeKind::Anchor)
            && let Some(parent) = entry.record.parent
            && is_publication(&parent)
        {
            let target = nearest_retained_ancestor(parent, walked, &position);
            skips.push(SkipEntry::new(entry.record.id(), target));
        }
    }
    skips
}

/// The nearest retained ancestor below a reclaimed parent: descend
/// through the contiguous publication run; the first
/// non-publication record (an anchor, or the walk's boundary below
/// the last publication) is the target.
fn nearest_retained_ancestor(
    mut cursor: Hash,
    walked: &[WalkedRecord],
    position: &HashMap<Hash, usize>,
) -> Hash {
    while let Some(&index) = position.get(&cursor)
        && matches!(walked[index].kind, RangeKind::Publication)
        && let Some(parent) = walked[index].record.parent
    {
        cursor = parent;
    }
    cursor
}

/// The reclamation selection's target: the checkpoint's MK, its SK,
/// its decoded metadata, and the installed audit when one exists
/// (the review corrective R1 — the selection carries the discovered
/// ledger so the pre-scan never re-derives it).
type ReclaimTarget = (
    Hash,
    Hash,
    CheckpointMetadata,
    Option<(Hash, ReclamationLedger)>,
);

/// Finds the installed reclamation audit for a checkpoint (the
/// selection's re-derivation): the bounded descent from the head
/// down TO the target MK — the audit always sits above its
/// checkpoint. THE COMPACTED MODE (the review corrective R1): the
/// per-candidate discovery now descends past candidates whose
/// audits sit below later-reclaimed ranges — an absent parent is a
/// gap, legitimate only under the most recent on-chain MK's skip
/// table (the record's first content object carrying the
/// checkpoint-metadata domain, the established gap-aware descent);
/// anything else is hard corruption, fail closed — never a
/// legitimate gap reinterpreted as corruption. A
/// reclamation-ledger/1 first content object decodes and binds by
/// its mk.
fn find_installed_reclamation(
    medium: &mut dyn CanonicalMedium,
    target_mk: &Hash,
) -> Result<Option<(Hash, ReclamationLedger)>, TransitionError> {
    let Some(mut current) = medium.head().map_err(PipelineError::Medium)? else {
        return Ok(None);
    };
    let mut skip_table: Option<(Hash, CheckpointMetadata)> = None;
    loop {
        if current == *target_mk {
            // The target checkpoint itself: its object is the
            // checkpoint metadata, never an audit — the bounded
            // descent ends here.
            return Ok(None);
        }
        let record = medium
            .read_record(&current)
            .map_err(PipelineError::Medium)?;
        let parent = record.parent;
        if let Some(object) = record.content_refs.first() {
            let bytes = medium.read_object(object).map_err(PipelineError::Medium)?;
            if let Some(domain) = peek_object_domain(&bytes).as_deref() {
                if domain == RECLAMATION_LEDGER_DOMAIN {
                    let ledger =
                        ReclamationLedger::decode(&bytes).map_err(PipelineError::Format)?;
                    if &ledger.mk == target_mk {
                        return Ok(Some((current, ledger)));
                    }
                } else if domain == engine_persist::residency::CONFIRMED_LEDGER_DOMAIN {
                    // (CA-17 stage 2, D-EE-11 item 3) The
                    // rotation-authored confirmed ledger on the
                    // audit-target descent: retained evidence, never
                    // an audit — strict-decoded so a damaged ledger
                    // object refuses the descent, then skipped (the
                    // descent continues through the parents exactly
                    // as past any other retained evidence; the
                    // record's hash-sorted refs carry a directory or
                    // a segment, so the recognition is by content
                    // through the ONE shared interpretation).
                    if engine_persist::residency::is_ledger_directory(&bytes) {
                        engine_persist::residency::ConfirmedLedgerDirectory::decode(&bytes)
                            .map_err(PipelineError::Format)?;
                    } else {
                        engine_persist::residency::ConfirmedLedgerSegment::decode(&bytes)
                            .map_err(PipelineError::Format)?;
                    }
                } else if domain == CHECKPOINT_METADATA_DOMAIN {
                    let metadata =
                        CheckpointMetadata::decode(&bytes).map_err(PipelineError::Format)?;
                    skip_table = Some((current, metadata));
                }
            }
        }
        let Some(parent) = parent else {
            return Ok(None);
        };
        match medium.read_record(&parent) {
            Ok(_) => current = parent,
            Err(MediumError::MissingObject { .. }) => {
                let Some((owner, table)) = skip_table.as_ref() else {
                    return Err(
                        PipelineError::Medium(MediumError::MissingObject { hash: parent }).into(),
                    );
                };
                let jump = if current == *owner {
                    table
                        .self_skip()
                        .map(|entry| entry.nearest_retained_ancestor)
                } else {
                    table
                        .skip_for(&current)
                        .map(|entry| entry.nearest_retained_ancestor)
                };
                let Some(jump) = jump else {
                    return Err(
                        PipelineError::Medium(MediumError::MissingObject { hash: parent }).into(),
                    );
                };
                current = jump;
            }
            Err(other) => return Err(PipelineError::Medium(other).into()),
        }
    }
}

/// The stale journal generations removable alongside the range
/// (PP-B3's Phase B, the review correctives F1 + R3): only after
/// the rotation's verified active journal stands — no pointer means
/// no rotation, and the campaign root journal IS the active one
/// (never touched). THE OWNERSHIP RECORD (R3): the eligible stale
/// generations are the CAMPAIGN'S OWN recorded lineage — the
/// generations manifest the rotation maintains beside the root —
/// NEVER a directory-wide filename pattern (in a shared directory a
/// foreign campaign's files match the journal-*.t1 predicate; only
/// the campaign's own rotation lineage is deletion authority). A
/// missing record (a pre-rotation campaign, or a generation
/// unrecorded by a crash between the flip and the record's write)
/// means the unlisted generations are NOT eligible — ownership
/// conservatively unproven, the files retained.
fn reclaimable_journal_files(root: &Path) -> Result<Vec<String>, TransitionError> {
    let active = active_journal_path(root).map_err(PipelineError::Journal)?;
    if active == root {
        return Ok(Vec::new());
    }
    // The active journal must scan green before any stale generation
    // is removable (the survival set stands).
    let active_name = active
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned);
    T1Journal::scan_file(active).map_err(PipelineError::Journal)?;
    let names = read_journal_generations(root).map_err(PipelineError::Journal)?;
    let mut stale = Vec::new();
    for name in names {
        if active_name.as_deref() == Some(name.as_str()) {
            continue;
        }
        stale.push(name);
    }
    stale.sort();
    Ok(stale)
}

#[cfg(test)]
mod oc_c1_reader_tests {
    use super::*;
    use engine_persist::local::LocalFileMedium;
    use engine_persist::medium::CanonicalMedium;
    use engine_persist::reclaim::{
        RECLAMATION_BEGIN_DOMAIN, ReclamationBegin, test_only_install_begin_record,
    };
    use engine_persist::record::{AuthorityMode, RevisionRecord};
    use engine_persist::{Hash, StoredObject};

    fn temp_store(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "s7-occ1-reader-{name}-{}-{}",
            std::process::id(),
            crate::test_roots::next_seq()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn concurrent_same_label_temp_roots_are_distinct() {
        // (dec2 flake corrective, 2026-12-04) The minting-discipline
        // invariant, this binary's twin of the persist witness: N
        // threads minting the SAME label concurrently receive N
        // DISTINCT roots (run 47370583031's same-nanosecond
        // collision class, retired by the shared counter — one
        // process-wide counter cannot return twice; the pid keeps
        // the cross-process namespace disjoint).
        let (tx, rx) = std::sync::mpsc::channel();
        let mut joins = Vec::new();
        for _ in 0..16 {
            let tx = tx.clone();
            joins.push(std::thread::spawn(move || {
                tx.send(temp_store("concurrent-mint")).unwrap();
            }));
        }
        drop(tx);
        let mut roots = Vec::new();
        while let Ok(root) = rx.recv() {
            roots.push(root);
        }
        for join in joins {
            join.join().unwrap();
        }
        assert_eq!(roots.len(), 16, "every minting thread reported a root");
        let distinct: std::collections::HashSet<_> = roots.iter().collect();
        assert_eq!(
            distinct.len(),
            16,
            "same-label concurrent mints are pairwise distinct — the collision class is structurally impossible"
        );
    }

    #[test]
    fn the_begin_record_reads_as_retained_evidence() {
        // (OC-C1-C) A valid begin record installed through the
        // compile-time-isolated test-only facility is classified as
        // RETAINED EVIDENCE (the anchor kind) — it participates in
        // the ancestry without entering the retiring-publication
        // set, and the walk completes to the founding. Reader
        // recognition grants NO execution authority (the authority
        // checks belong to the later checkpoints).
        let root = temp_store("retained");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let plain = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "occ1r", 0)
            .with_content_refs(vec![plain.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&plain), None)
            .unwrap();
        let begin = ReclamationBegin {
            mk: founding.id(),
            source: founding.id(),
            range_digest: [0x03; 32],
            seed: [0x04; 32],
        };
        let begin_id = test_only_install_begin_record(&mut medium, &begin, 9).unwrap();
        // The walk starting AT the begin record: it is walked as an
        // Anchor, then the descent reaches the founding.
        let (walked, boundary, _seed) = walk_checkpoint_range(&mut medium, begin_id).unwrap();
        assert_eq!(boundary, founding.id());
        let begin_entry = walked
            .iter()
            .find(|entry| entry.record.id() == begin_id)
            .expect("the begin record is walked");
        assert!(
            matches!(begin_entry.kind, RangeKind::Anchor),
            "the begin is retained evidence, never a retiring publication"
        );
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_unsupported_begin_family_version_refuses_the_walk() {
        // (OC-C1-C) A begin-FAMILY domain other than the ratified /1
        // is UNSUPPORTED, not ignorable content: the walk refuses
        // typed. The fixture hand-writes the object and record files
        // (the local store's content-addressed layout) — the generic
        // append's family gate makes on-chain publication impossible,
        // so the only construction is the direct file write.
        let root = temp_store("unsupported");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let plain = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "occ1u", 0)
            .with_content_refs(vec![plain.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&plain), None)
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let unsupported = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("engine-persist/reclamation-begin/2");
            enc.write_u32(1);
            enc.write_bytes(&[0x01; 32]);
            enc.write_bytes(&[0x02; 32]);
            enc.write_bytes(&[0x03; 32]);
            enc.write_bytes(&[0x04; 32]);
            enc.into_bytes()
        })
        .unwrap();
        let record =
            RevisionRecord::regular(head, epoch, 9).with_content_refs(vec![unsupported.hash()]);
        // The direct file write (the test-only construction; no
        // production publication path exists for the family).
        std::fs::write(
            medium.object_path_pub(&unsupported.hash()),
            unsupported.bytes(),
        )
        .unwrap();
        std::fs::write(
            medium.object_path_pub(&record.id()),
            record.canonical_bytes(),
        )
        .unwrap();
        let detail = match walk_checkpoint_range(&mut medium, record.id()) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the unsupported version refuses, got {other:?}"),
            Ok(_) => panic!("the unsupported version never walks"),
        };
        assert_eq!(detail, "checkpoint-walk/begin-unsupported-version");
        let _ = RECLAMATION_BEGIN_DOMAIN;
        let _ = Hash::ZERO;
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_malformed_begin_refuses_the_walk() {
        // (OC-C1-C) A begin-family record whose object fails the
        // strict decode (here: a truncated canonical form) refuses
        // the walk typed — never merely skipped.
        let root = temp_store("malformed");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let plain = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "occ1m", 0)
            .with_content_refs(vec![plain.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&plain), None)
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let begin = ReclamationBegin {
            mk: founding.id(),
            source: founding.id(),
            range_digest: [0x03; 32],
            seed: [0x04; 32],
        };
        let truncated = &begin.canonical_bytes()[..100];
        let malformed_object = StoredObject::new(truncated.to_vec()).unwrap();
        let record = RevisionRecord::regular(head, epoch, 9)
            .with_content_refs(vec![malformed_object.hash()]);
        std::fs::write(
            medium.object_path_pub(&malformed_object.hash()),
            malformed_object.bytes(),
        )
        .unwrap();
        std::fs::write(
            medium.object_path_pub(&record.id()),
            record.canonical_bytes(),
        )
        .unwrap();
        assert!(walk_checkpoint_range(&mut medium, record.id()).is_err());
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }
}

// -------------------------------------------------------------
// (V2X-CP3-A1-R) THE WITNESS-FAMILY RECOGNITION REGRESSIONS —
// the manifest and shard revisions read as RETAINED EVIDENCE,
// excluded from the retirement membership and digest, skipped
// correctly over retiring snapshots, recognized manifestless,
// and refusing every unsupported or malformed form. The
// recognition grants NO completeness authority: the A1-3 public
// verifier remains the installed-state authority.
// -------------------------------------------------------------

#[cfg(test)]
mod a1r_reader_tests {
    use super::*;
    use engine_persist::ancestry_witness::{
        WitnessEntry, construct_witness, publish_ancestry_witness,
        reclamation_witness_manifest_idempotency_key, reclamation_witness_shard_idempotency_key,
    };
    use engine_persist::local::LocalFileMedium;
    use engine_persist::medium::CanonicalMedium;
    use engine_persist::record::{AuthorityMode, RevisionRecord};
    use engine_persist::{Hash, StoredObject};

    fn temp_store(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "s7-a1r-reader-{name}-{}-{}",
            std::process::id(),
            crate::test_roots::next_seq()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn temp_journal(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "s7-a1r-journal-{name}-{}-{}",
            std::process::id(),
            crate::test_roots::next_seq()
        ))
    }

    /// An ordinary legacy session-snapshot object — the walk's
    /// Publication classification and the generic append's allowed
    /// /1 form.
    fn snapshot_object(payload: &[u8]) -> StoredObject {
        StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("engine-slice/session-snapshot/1");
            enc.write_bytes(payload);
            enc.into_bytes()
        })
        .unwrap()
    }

    /// Appends one ordinary session-snapshot publication (the
    /// reclaimable range member).
    fn append_snapshot(medium: &mut dyn CanonicalMedium, payload: &[u8], tick: u64) -> Hash {
        let object = snapshot_object(payload);
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record =
            RevisionRecord::regular(head, epoch, tick).with_content_refs(vec![object.hash()]);
        medium
            .append(&record, std::slice::from_ref(&object), Some(head))
            .unwrap();
        record.id()
    }

    /// The direct file-write record installation (the established
    /// test-only construction for gated families — the generic
    /// append's family gates make on-chain publication impossible,
    /// so the record and object files are written directly into the
    /// local store's content-addressed layout; the WALK follows the
    /// parent chain from a given start, so the medium's HEAD
    /// pointer is irrelevant to the walked range).
    fn write_record_with_object(
        medium: &mut LocalFileMedium,
        parent: Hash,
        key: Option<Vec<u8>>,
        object: &StoredObject,
        tick: u64,
    ) -> Hash {
        let parent_epoch = medium.read_record(&parent).unwrap().epoch;
        let record = RevisionRecord::regular(parent, parent_epoch, tick)
            .with_content_refs(vec![object.hash()]);
        let record = match key {
            Some(key) => record.with_idempotency_key(key),
            None => record,
        };
        std::fs::write(medium.object_path_pub(&object.hash()), object.bytes()).unwrap();
        std::fs::write(
            medium.object_path_pub(&record.id()),
            record.canonical_bytes(),
        )
        .unwrap();
        record.id()
    }

    /// The epoch of the current top record (for the direct-write
    /// parent chaining).
    fn top_epoch(medium: &mut LocalFileMedium, top: Hash) -> u64 {
        medium.read_record(&top).unwrap().epoch
    }

    /// The genuine CP2 campaign plus the accepted test-gated A1-2
    /// witness publication: the founding, the bound journal, p1,
    /// two retiring members, SK, the checkpoint metadata and MK,
    /// the plan, every audit, the V2 begin, and the publisher's
    /// shard + manifest above it. Returns (mk, manifest_record,
    /// shard_record) — the campaign's checkpoint boundary and the
    /// two witness revisions.
    #[allow(clippy::type_complexity)]
    fn genuine_witness_publication(
        medium: &mut dyn CanonicalMedium,
        label: &str,
        journal_root: &std::path::Path,
    ) -> (Hash, Hash, Hash) {
        let shared = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"a1r-shared-payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, label, 0)
            .with_content_refs(vec![shared.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&shared), None)
            .unwrap();
        let founding_id = founding.id();
        // (FA-21) The fixture derives its location through the SAME
        // representable-descriptor policy the production bootstrap
        // enforces (the one comparison/encoding policy at every
        // creation writer; the fixture roots are UTF-8, so the
        // derivation cannot refuse).
        let location =
            engine_persist::reclaim::JournalRootBinding::location_descriptor(journal_root)
                .expect("the fixture's journal root is representable");
        let root_id = engine_persist::reclaim::journal_root_id(&founding_id, &location);
        drop(
            engine_persist::reclaim::create_campaign_bound_journal(
                medium,
                journal_root,
                &founding_id,
            )
            .unwrap(),
        );
        let (_binding, outcome) = engine_persist::reclaim::publish_journal_root_binding(
            medium,
            &founding_id,
            &root_id,
            &location,
            1,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            engine_persist::reclaim::JournalRootBindingOutcome::Accepted { .. }
        ));
        let step = |medium: &mut dyn CanonicalMedium, tick: u64| -> Hash {
            let head = medium.head().unwrap().unwrap();
            let epoch = medium.read_record(&head).unwrap().epoch;
            let record =
                RevisionRecord::regular(head, epoch, tick).with_content_refs(vec![shared.hash()]);
            medium
                .append(&record, std::slice::from_ref(&shared), Some(head))
                .unwrap();
            record.id()
        };
        let p1_id = step(medium, 2);
        let mut member_ids = Vec::new();
        for index in 0..2u32 {
            let object = StoredObject::new({
                let mut enc = engine_core::Encoder::new();
                enc.write_str("sektor7/save/1");
                enc.write_bytes(format!("a1r-{label}-member-{index}").as_bytes());
                enc.into_bytes()
            })
            .unwrap();
            let key = format!("a1r-{label}-member-key-{index}").into_bytes();
            let head = medium.head().unwrap().unwrap();
            let epoch = medium.read_record(&head).unwrap().epoch;
            let record = RevisionRecord::regular(head, epoch, 3)
                .with_idempotency_key(key)
                .with_content_refs(vec![object.hash()]);
            medium
                .append(&record, std::slice::from_ref(&object), Some(head))
                .unwrap();
            member_ids.push(record.id());
        }
        let sk_id = step(medium, 4);
        let seed = engine_persist::checkpoint::compute_digest_seed(&founding_id);
        let mut digest = seed;
        let mut index = Vec::with_capacity(3);
        for id in &member_ids {
            let record = medium.read_record(id).unwrap();
            digest = engine_persist::checkpoint::chain_range_digest_step(
                &digest,
                &record.canonical_bytes(),
            );
            index.push(engine_persist::checkpoint::ReclaimedIndexEntry::new(
                record.idempotency_key.clone(),
                *id,
                record.epoch,
            ));
        }
        let sk_record = medium.read_record(&sk_id).unwrap();
        index.push(engine_persist::checkpoint::ReclaimedIndexEntry::new(
            sk_record.idempotency_key.clone(),
            sk_id,
            sk_record.epoch,
        ));
        let metadata = engine_persist::checkpoint::CheckpointMetadata::new(
            sk_id,
            member_ids[0],
            vec![engine_persist::checkpoint::SkipEntry::new(
                Hash::ZERO,
                p1_id,
            )],
            index,
            digest,
            seed,
        );
        let metadata_object = StoredObject::new(metadata.canonical_bytes()).unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let mk =
            RevisionRecord::regular(head, epoch, 5).with_content_refs(vec![metadata_object.hash()]);
        medium
            .append(&mk, std::slice::from_ref(&metadata_object), Some(head))
            .unwrap();
        let mk_id = mk.id();
        engine_persist::reclaim::publish_reclamation_plan(medium, &mk_id, 10_000, journal_root, 6)
            .unwrap();
        let (_plan_id, plan) = engine_persist::reclaim::find_installed_plan(medium, &mk_id)
            .unwrap()
            .unwrap();
        for batch in &plan.batches {
            engine_persist::reclaim::publish_reclamation_ledger_v2(medium, &mk_id, batch.index, 7)
                .unwrap();
        }
        medium.begin_reclamation_v2(&mk_id, 8).unwrap();
        let publication = publish_ancestry_witness(medium, &mk_id, 9).unwrap();
        let shard_record = match publication.shard_outcomes[0] {
            engine_persist::ancestry_witness::WitnessPublicationOutcome::Accepted {
                record,
                ..
            } => record,
            other => panic!("the genuine shard publishes: {other:?}"),
        };
        (mk_id, publication.manifest_record, shard_record)
    }

    /// (R1) The genuine ratified publication through the accepted
    /// test-gated A1-2 mechanisms: both the manifest and the shard
    /// revisions are recognized as RETAINED EVIDENCE (the anchor
    /// kind), never as reclaimable publications, and the walk
    /// terminates at the campaign's own MK checkpoint boundary.
    /// Unix-gated: the genuine route's begin admission refuses the
    /// Windows LocalFile ProcessCrashOnly tier — the Windows
    /// coverage is the SQLite twin below (the transactional begin).
    #[cfg(unix)]
    #[test]
    fn the_witness_manifest_and_shard_read_as_retained_evidence() {
        let root = temp_store("retained");
        let journal = temp_journal("retained");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let (mk, manifest_record, shard_record) =
            genuine_witness_publication(&mut medium, "retained", &journal);
        let (walked, boundary, _seed) =
            walk_checkpoint_range(&mut medium, manifest_record).unwrap();
        assert_eq!(boundary, mk, "the walk terminates at the campaign MK");
        for record_id in [manifest_record, shard_record] {
            let entry = walked
                .iter()
                .find(|entry| entry.record.id() == record_id)
                .expect("the witness revision is walked");
            assert!(
                matches!(entry.kind, RangeKind::Anchor),
                "the witness revision {record_id} is retained evidence, never a retiring publication"
            );
        }
        assert!(
            !walked
                .iter()
                .any(|entry| matches!(entry.kind, RangeKind::Publication)),
            "the genuine campaign's witness range contains no reclaimable snapshot"
        );
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&journal);
    }

    /// (R7) The SQLite twin: the genuine publication and the
    /// recognition on the transactional provider.
    #[test]
    fn the_witness_sqlite_twin_reads_as_retained_evidence() {
        let path = std::env::temp_dir().join(format!(
            "s7-a1r-sqlite-{}-{}.db",
            std::process::id(),
            crate::test_roots::next_seq()
        ));
        let journal = temp_journal("sqlite");
        let mut medium = engine_persist::sqlite::SqliteMedium::open(&path).unwrap();
        let (mk, manifest_record, shard_record) =
            genuine_witness_publication(&mut medium, "sqlite", &journal);
        let (walked, boundary, _seed) =
            walk_checkpoint_range(&mut medium, manifest_record).unwrap();
        assert_eq!(boundary, mk);
        for record_id in [manifest_record, shard_record] {
            let entry = walked
                .iter()
                .find(|entry| entry.record.id() == record_id)
                .expect("the witness revision is walked");
            assert!(matches!(entry.kind, RangeKind::Anchor));
        }
        drop(medium);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
        let _ = std::fs::remove_dir_all(&journal);
    }

    /// (R2) The checkpoint range separation: ordinary reclaimable
    /// snapshot publications interleaved with retained witness
    /// revisions — the retirement index (the caller's own
    /// construction over the walked Publication kinds) contains
    /// exactly the eligible snapshots and excludes every witness
    /// revision, and the range digest folds over exactly the
    /// snapshot-only membership.
    #[test]
    fn the_witness_exclusions_from_the_retirement_index_and_digest() {
        let root = temp_store("separation");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let plain = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"a1r-separation-payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "separation", 0)
            .with_content_refs(vec![plain.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&plain), None)
            .unwrap();
        let founding_id = founding.id();
        let snap1 = append_snapshot(&mut medium, b"a1r-snap-1", 10);
        let snap1_bytes = medium.read_record(&snap1).unwrap().canonical_bytes();
        // The interleaved chain above the appended snapshot: the
        // witness shard, an ordinary snapshot record, and the
        // witness manifest — the witness records direct-written
        // (the generic append's family gates refuse the witness
        // objects; the walk follows the parent chain from the
        // given start, so the HEAD pointer is irrelevant).
        let witness_mk = engine_persist::hash::hash_object(b"a1r-separation-witness-mk");
        let witness_plan = engine_persist::hash::hash_object(b"a1r-separation-witness-plan");
        let witness_begin = engine_persist::hash::hash_object(b"a1r-separation-witness-begin");
        let witness_metadata =
            engine_persist::hash::hash_object(b"a1r-separation-witness-metadata");
        let (manifest, shards) = construct_witness(
            &witness_mk,
            &witness_plan,
            &witness_begin,
            &witness_metadata,
            vec![WitnessEntry {
                member: snap1,
                preimage: snap1_bytes.clone(),
            }],
        )
        .unwrap();
        let shard_object = StoredObject::new(shards[0].canonical_bytes()).unwrap();
        let manifest_object = StoredObject::new(manifest.canonical_bytes()).unwrap();
        let shard_record = write_record_with_object(
            &mut medium,
            snap1,
            Some(reclamation_witness_shard_idempotency_key(&witness_mk, 0)),
            &shard_object,
            11,
        );
        let snap2 = write_record_with_object(
            &mut medium,
            shard_record,
            None,
            &snapshot_object(b"a1r-snap-2"),
            12,
        );
        let snap2_bytes = medium.read_record(&snap2).unwrap().canonical_bytes();
        let manifest_record = write_record_with_object(
            &mut medium,
            snap2,
            Some(reclamation_witness_manifest_idempotency_key(&witness_mk)),
            &manifest_object,
            13,
        );
        let (walked, boundary, seed) = walk_checkpoint_range(&mut medium, manifest_record).unwrap();
        assert_eq!(boundary, founding_id);
        // The classifications: the witness revisions are anchors
        // and the ordinary snapshots are publications — interleaved
        // in the walked range.
        let is_anchor = |id: Hash| {
            walked
                .iter()
                .find(|entry| entry.record.id() == id)
                .expect("the record is walked")
                .kind
                .is_anchor()
        };
        assert!(is_anchor(manifest_record));
        assert!(is_anchor(shard_record));
        assert!(!is_anchor(snap2));
        assert!(!is_anchor(snap1));
        // The caller's own retirement-index construction over the
        // walked Publication kinds: exactly the eligible snapshots,
        // every witness revision excluded.
        let mut range = Vec::new();
        let mut index = Vec::new();
        let mut chain_bytes = Vec::new();
        for entry in &walked {
            if matches!(entry.kind, RangeKind::Publication) {
                range.push(entry.record.id());
                index.push(engine_persist::checkpoint::ReclaimedIndexEntry::new(
                    entry.record.idempotency_key.clone(),
                    entry.record.id(),
                    entry.record.epoch,
                ));
                chain_bytes.push(entry.record.canonical_bytes());
            }
        }
        assert_eq!(range, vec![snap2, snap1], "the descent order");
        assert!(!index.iter().any(|entry| entry.hash == manifest_record));
        assert!(!index.iter().any(|entry| entry.hash == shard_record));
        // The digest: the snapshot-only membership, oldest first —
        // equal to the independently computed fold over exactly
        // [snap1, snap2] (the witness bytes never enter it).
        chain_bytes.reverse();
        let range_digest = chain_range_digest(&seed, &chain_bytes);
        let expected = chain_range_digest(&seed, &[snap1_bytes, snap2_bytes.clone()]);
        assert_eq!(range_digest, expected);
        let _ = manifest_record;
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// (R3) The retained-ancestry and skip-table integrity: a
    /// retained witness revision standing immediately above a
    /// reclaimable snapshot receives the correct
    /// nearest-retained-ancestor skip when its parent would be
    /// retired, and a witness revision standing on another anchor
    /// receives none — checked through the walk and the skip
    /// computation, without executing any destructive retirement.
    #[test]
    fn the_witness_above_a_retiring_snapshot_receives_the_skip() {
        let root = temp_store("skip");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let plain = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"a1r-skip-payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "skip", 0)
            .with_content_refs(vec![plain.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&plain), None)
            .unwrap();
        let founding_id = founding.id();
        let snap1 = append_snapshot(&mut medium, b"a1r-skip-snap-1", 10);
        let snap1_bytes = medium.read_record(&snap1).unwrap().canonical_bytes();
        let snap2 = append_snapshot(&mut medium, b"a1r-skip-snap-2", 11);
        let witness_mk = engine_persist::hash::hash_object(b"a1r-skip-witness-mk");
        let witness_plan = engine_persist::hash::hash_object(b"a1r-skip-witness-plan");
        let witness_begin = engine_persist::hash::hash_object(b"a1r-skip-witness-begin");
        let witness_metadata = engine_persist::hash::hash_object(b"a1r-skip-witness-metadata");
        let (_manifest, shards) = construct_witness(
            &witness_mk,
            &witness_plan,
            &witness_begin,
            &witness_metadata,
            vec![WitnessEntry {
                member: snap1,
                preimage: snap1_bytes,
            }],
        )
        .unwrap();
        let shard_object = StoredObject::new(shards[0].canonical_bytes()).unwrap();
        // The witness shard directly above the reclaimable snap2:
        // its parent WOULD be retired, so it must receive the skip
        // to its nearest retained ancestor (the founding, past the
        // whole reclaim run).
        let shard_record = write_record_with_object(
            &mut medium,
            snap2,
            Some(reclamation_witness_shard_idempotency_key(&witness_mk, 0)),
            &shard_object,
            12,
        );
        let (walked, boundary, _seed) = walk_checkpoint_range(&mut medium, shard_record).unwrap();
        assert_eq!(boundary, founding_id);
        let skips = compute_checkpoint_skips(shard_record, &walked);
        // The standing skip for the witness shard on the retiring
        // snapshot: the target is the founding (the first
        // non-publication record below the contiguous reclaim run
        // snap2 → snap1).
        assert!(skips.contains(&SkipEntry::new(shard_record, founding_id)));
        // The self-entry targets the walk's start (an anchor, not a
        // publication — SK's own parent is retained).
        assert!(skips.contains(&SkipEntry::self_skip(shard_record)));
        // A witness revision standing on another ANCHOR receives no
        // standing skip: the begin anchor (appended through the
        // accepted test-only facility) above the snapshot, with the
        // shard above the begin.
        let begin = engine_persist::reclaim::ReclamationBegin {
            mk: founding_id,
            source: founding_id,
            range_digest: [0x03; 32],
            seed: [0x04; 32],
        };
        let begin_id =
            engine_persist::reclaim::test_only_install_begin_record(&mut medium, &begin, 13)
                .unwrap();
        let shard_on_anchor = write_record_with_object(
            &mut medium,
            begin_id,
            Some(reclamation_witness_shard_idempotency_key(&witness_mk, 0)),
            &shard_object,
            14,
        );
        let (walked, boundary, _seed) =
            walk_checkpoint_range(&mut medium, shard_on_anchor).unwrap();
        assert_eq!(boundary, founding_id);
        let skips = compute_checkpoint_skips(shard_on_anchor, &walked);
        // The begin anchor standing on the retiring snapshot gets
        // ITS skip; the witness shard standing on the begin gets
        // NO standing skip (its parent is retained — the self
        // entry's retained field is the zero marker, never the
        // shard's identity).
        assert!(skips.contains(&SkipEntry::new(begin_id, founding_id)));
        assert!(
            !skips.iter().any(|entry| entry.retained == shard_on_anchor),
            "a witness standing on a retained anchor receives no standing skip"
        );
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// (R4) The manifestless prefix: a valid installed shard without
    /// any manifest is still classified as retained evidence — the
    /// recognition requires no manifest and never claims
    /// installation completeness.
    #[test]
    fn the_manifestless_shard_prefix_reads_as_retained_evidence() {
        let root = temp_store("manifestless");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let plain = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"a1r-manifestless-payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "manifestless", 0)
            .with_content_refs(vec![plain.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&plain), None)
            .unwrap();
        let founding_id = founding.id();
        let snap1 = append_snapshot(&mut medium, b"a1r-manifestless-snap", 10);
        let snap1_bytes = medium.read_record(&snap1).unwrap().canonical_bytes();
        let witness_mk = engine_persist::hash::hash_object(b"a1r-manifestless-witness-mk");
        let witness_plan = engine_persist::hash::hash_object(b"a1r-manifestless-witness-plan");
        let witness_begin = engine_persist::hash::hash_object(b"a1r-manifestless-witness-begin");
        let witness_metadata =
            engine_persist::hash::hash_object(b"a1r-manifestless-witness-metadata");
        let (_manifest, shards) = construct_witness(
            &witness_mk,
            &witness_plan,
            &witness_begin,
            &witness_metadata,
            vec![WitnessEntry {
                member: snap1,
                preimage: snap1_bytes,
            }],
        )
        .unwrap();
        let shard_object = StoredObject::new(shards[0].canonical_bytes()).unwrap();
        // The manifestless shard prefix: no manifest record
        // anywhere on the chain.
        let shard_record = write_record_with_object(
            &mut medium,
            snap1,
            Some(reclamation_witness_shard_idempotency_key(&witness_mk, 0)),
            &shard_object,
            11,
        );
        let (walked, boundary, _seed) = walk_checkpoint_range(&mut medium, shard_record).unwrap();
        assert_eq!(boundary, founding_id);
        let entry = walked
            .iter()
            .find(|entry| entry.record.id() == shard_record)
            .expect("the manifestless shard is walked");
        assert!(
            matches!(entry.kind, RangeKind::Anchor),
            "the manifestless shard prefix is retained evidence without any manifest"
        );
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// (R5) The unsupported versions and malformed evidence: every
    /// invalid witness-family state refuses the walk — never a
    /// reclaimable publication, never an ignorable unknown record.
    #[test]
    fn the_witness_family_refuses_unsupported_versions_and_malformed_evidence() {
        // The shared arm base: the founding plus one ordinary
        // snapshot (the walk's start parent).
        let arm_base = |label: &str| -> (std::path::PathBuf, LocalFileMedium, Hash, Hash, Vec<u8>) {
            let root = temp_store(label);
            let mut medium = LocalFileMedium::open(&root).unwrap();
            let plain = StoredObject::new({
                let mut enc = engine_core::Encoder::new();
                enc.write_str("sektor7/save/1");
                enc.write_bytes(b"a1r-arm-payload");
                enc.into_bytes()
            })
            .unwrap();
            let founding = RevisionRecord::founding(AuthorityMode::Standalone, label, 0)
                .with_content_refs(vec![plain.hash()]);
            medium
                .append(&founding, std::slice::from_ref(&plain), None)
                .unwrap();
            let snap1 = append_snapshot(&mut medium, b"a1r-arm-snap", 10);
            let snap1_bytes = medium.read_record(&snap1).unwrap().canonical_bytes();
            (root, medium, founding.id(), snap1, snap1_bytes)
        };
        // The shared valid witness objects over the arm's snapshot
        // member.
        let arm_witness = |snap1: Hash, snap1_bytes: &[u8]| -> (Hash, StoredObject, StoredObject) {
            let witness_mk = engine_persist::hash::hash_object(b"a1r-arm-witness-mk");
            let witness_plan = engine_persist::hash::hash_object(b"a1r-arm-witness-plan");
            let witness_begin = engine_persist::hash::hash_object(b"a1r-arm-witness-begin");
            let witness_metadata = engine_persist::hash::hash_object(b"a1r-arm-witness-metadata");
            let (manifest, shards) = construct_witness(
                &witness_mk,
                &witness_plan,
                &witness_begin,
                &witness_metadata,
                vec![WitnessEntry {
                    member: snap1,
                    preimage: snap1_bytes.to_vec(),
                }],
            )
            .unwrap();
            (
                witness_mk,
                StoredObject::new(manifest.canonical_bytes()).unwrap(),
                StoredObject::new(shards[0].canonical_bytes()).unwrap(),
            )
        };
        // (a) THE UNSUPPORTED MANIFEST VERSION: a family-prefixed
        // domain other than the ratified /1 refuses typed.
        let (root, mut medium, _founding, snap1, _snap1_bytes) = arm_base("unsupported-manifest");
        let unsupported = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("engine-persist/reclamation-ancestry-witness/2");
            enc.write_u32(1);
            enc.write_bytes(&[0x01; 32]);
            enc.into_bytes()
        })
        .unwrap();
        let record = write_record_with_object(&mut medium, snap1, None, &unsupported, 20);
        let detail = match walk_checkpoint_range(&mut medium, record) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the unsupported manifest version refuses, got {other:?}"),
            Ok(_) => panic!("the unsupported manifest version never walks"),
        };
        assert_eq!(detail, "checkpoint-walk/witness-unsupported-version");
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        // (b) THE UNSUPPORTED SHARD VERSION.
        let (root, mut medium, _founding, snap1, _) = arm_base("unsupported-shard");
        let unsupported = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("engine-persist/reclamation-ancestry-witness-shard/2");
            enc.write_u32(1);
            enc.write_bytes(&[0x01; 32]);
            enc.into_bytes()
        })
        .unwrap();
        let record = write_record_with_object(&mut medium, snap1, None, &unsupported, 20);
        let detail = match walk_checkpoint_range(&mut medium, record) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the unsupported shard version refuses, got {other:?}"),
            Ok(_) => panic!("the unsupported shard version never walks"),
        };
        assert_eq!(detail, "checkpoint-walk/witness-unsupported-version");
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        // (c) THE TRUNCATED MANIFEST: the strict decode refuses.
        let (root, mut medium, _founding, snap1, snap1_bytes) = arm_base("truncated-manifest");
        let (_mk, manifest_object, _shard_object) = arm_witness(snap1, &snap1_bytes);
        let truncated = StoredObject::new(manifest_object.bytes()[..100].to_vec()).unwrap();
        let record = write_record_with_object(&mut medium, snap1, None, &truncated, 20);
        assert!(walk_checkpoint_range(&mut medium, record).is_err());
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        // (d) THE MALFORMED SHARD: a shard-domain payload that fails
        // the strict decode.
        let (root, mut medium, _founding, snap1, _) = arm_base("malformed-shard");
        let malformed = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("engine-persist/reclamation-ancestry-witness-shard/1");
            enc.write_u32(9);
            enc.into_bytes()
        })
        .unwrap();
        let record = write_record_with_object(&mut medium, snap1, None, &malformed, 20);
        assert!(walk_checkpoint_range(&mut medium, record).is_err());
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        // (e) THE WRONG MANIFEST KEY: a valid manifest object under
        // a record whose idempotency key is not the deterministic
        // MK-bound form.
        let (root, mut medium, _founding, snap1, snap1_bytes) = arm_base("wrong-manifest-key");
        let (_mk, manifest_object, _shard_object) = arm_witness(snap1, &snap1_bytes);
        let record = write_record_with_object(
            &mut medium,
            snap1,
            Some(b"a1r-wrong-manifest-key".to_vec()),
            &manifest_object,
            20,
        );
        let detail = match walk_checkpoint_range(&mut medium, record) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the wrong manifest key refuses, got {other:?}"),
            Ok(_) => panic!("the wrong manifest key never walks"),
        };
        assert_eq!(detail, "checkpoint-walk/witness-key-mismatch");
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        // (f) THE WRONG SHARD KEY: the deterministic key of the
        // WRONG shard index.
        let (root, mut medium, _founding, snap1, snap1_bytes) = arm_base("wrong-shard-key");
        let (witness_mk, _manifest_object, shard_object) = arm_witness(snap1, &snap1_bytes);
        let record = write_record_with_object(
            &mut medium,
            snap1,
            Some(reclamation_witness_shard_idempotency_key(&witness_mk, 1)),
            &shard_object,
            20,
        );
        let detail = match walk_checkpoint_range(&mut medium, record) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the wrong shard key refuses, got {other:?}"),
            Ok(_) => panic!("the wrong shard key never walks"),
        };
        assert_eq!(detail, "checkpoint-walk/witness-key-mismatch");
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        // (g) THE INCORRECT REVISION SHAPE: a regular record with
        // TWO content references (the manifest object plus a second
        // payload chosen to sort after it, so the walk's first
        // reference is the witness object).
        let (root, mut medium, _founding, snap1, snap1_bytes) = arm_base("two-refs");
        let (_mk, manifest_object, _shard_object) = arm_witness(snap1, &snap1_bytes);
        let mut counter = 0u32;
        let second = loop {
            let candidate = StoredObject::new({
                let mut enc = engine_core::Encoder::new();
                enc.write_str("sektor7/save/1");
                enc.write_bytes(format!("a1r-two-refs-{counter}").as_bytes());
                enc.into_bytes()
            })
            .unwrap();
            if candidate.hash() > manifest_object.hash() {
                break candidate;
            }
            counter += 1;
        };
        let head = snap1;
        let epoch = top_epoch(&mut medium, head);
        let record = RevisionRecord::regular(head, epoch, 20)
            .with_content_refs(vec![manifest_object.hash(), second.hash()]);
        std::fs::write(
            medium.object_path_pub(&manifest_object.hash()),
            manifest_object.bytes(),
        )
        .unwrap();
        std::fs::write(medium.object_path_pub(&second.hash()), second.bytes()).unwrap();
        std::fs::write(
            medium.object_path_pub(&record.id()),
            record.canonical_bytes(),
        )
        .unwrap();
        let detail = match walk_checkpoint_range(&mut medium, record.id()) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            Err(other) => panic!("the two-reference shape refuses, got {other:?}"),
            Ok(_) => panic!("the two-reference shape never walks"),
        };
        assert_eq!(detail, "checkpoint-walk/witness-shape-mismatch");
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        // (h) THE MISSING CONTENT: the record references an object
        // identity that was never stored.
        let (root, mut medium, _founding, snap1, _) = arm_base("missing-content");
        let fabricated = engine_persist::hash::hash_object(b"a1r-never-stored-object");
        let epoch = top_epoch(&mut medium, snap1);
        let record = RevisionRecord::regular(snap1, epoch, 20).with_content_refs(vec![fabricated]);
        std::fs::write(
            medium.object_path_pub(&record.id()),
            record.canonical_bytes(),
        )
        .unwrap();
        assert!(walk_checkpoint_range(&mut medium, record.id()).is_err());
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        // (i) THE CORRUPTED CONTENT: different bytes written at the
        // valid manifest object's content-addressed path.
        let (root, mut medium, _founding, snap1, snap1_bytes) = arm_base("corrupted-content");
        let (_mk, manifest_object, _shard_object) = arm_witness(snap1, &snap1_bytes);
        let record = write_record_with_object(&mut medium, snap1, None, &manifest_object, 20);
        std::fs::write(
            medium.object_path_pub(&manifest_object.hash()),
            b"a1r-corrupted-witness-content",
        )
        .unwrap();
        assert!(walk_checkpoint_range(&mut medium, record).is_err());
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }
}

// ============================================================== the C5c tests
//
// (C5c) The completion-family crossing recognition: the /2 Batch
// marker and the /3 Range-terminal marker as RETAINED Anchors (the
// A1-R discipline — the reader arms before any writer, the shape +
// strict-decode + key-binding checks, the unsupported-version family
// refusal, and the retained-evidence exclusions from the reclaimable
// publications).

#[cfg(test)]
mod c5c_reader_tests {
    use super::*;
    use engine_persist::batch_completion::{
        BatchCompletionContext, BatchCompletionMarkerV2, ClassificationCounters,
        ClassificationEntry, EntryClassification, commit_classification,
        reclamation_complete_v2_idempotency_key,
    };
    use engine_persist::local::LocalFileMedium;
    use engine_persist::medium::CanonicalMedium;
    use engine_persist::range_completion::{
        RangeCompletionContext, RangeCompletionMarkerV3, RangeCoverageObservation,
        commit_journal_obligations, commit_range_coverage,
        reclamation_complete_v3_range_idempotency_key,
    };
    use engine_persist::record::{AuthorityMode, RevisionRecord};
    use engine_persist::{Hash, StoredObject};

    fn temp_store(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "s7-c5c-reader-{name}-{}-{}",
            std::process::id(),
            crate::test_roots::next_seq()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn snapshot_object(payload: &[u8]) -> StoredObject {
        StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("engine-slice/session-snapshot/1");
            enc.write_bytes(payload);
            enc.into_bytes()
        })
        .unwrap()
    }

    fn append_snapshot(medium: &mut dyn CanonicalMedium, payload: &[u8], tick: u64) -> Hash {
        let object = snapshot_object(payload);
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record =
            RevisionRecord::regular(head, epoch, tick).with_content_refs(vec![object.hash()]);
        medium
            .append(&record, std::slice::from_ref(&object), Some(head))
            .unwrap();
        record.id()
    }

    /// Founds the store (the adversary tests' prerequisite —
    /// `append_snapshot` requires a live HEAD).
    fn found_store(medium: &mut dyn CanonicalMedium, label: &str) -> Hash {
        let shared = snapshot_object(b"c5c-founding");
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, label, 0)
            .with_content_refs(vec![shared.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&shared), None)
            .unwrap();
        founding.id()
    }

    /// The direct file-write record installation (the established
    /// test-only construction for gated families — the generic
    /// append's completion-family fence makes on-chain publication
    /// impossible, so the record and object files are written
    /// directly into the local store's content-addressed layout).
    fn write_record_with_object(
        medium: &mut LocalFileMedium,
        parent: Hash,
        key: Option<Vec<u8>>,
        object: &StoredObject,
        tick: u64,
    ) -> Hash {
        let parent_epoch = medium.read_record(&parent).unwrap().epoch;
        let record = RevisionRecord::regular(parent, parent_epoch, tick)
            .with_content_refs(vec![object.hash()]);
        let record = match key {
            Some(key) => record.with_idempotency_key(key),
            None => record,
        };
        std::fs::write(medium.object_path_pub(&object.hash()), object.bytes()).unwrap();
        std::fs::write(
            medium.object_path_pub(&record.id()),
            record.canonical_bytes(),
        )
        .unwrap();
        record.id()
    }

    fn a_hash(label: &[u8]) -> Hash {
        engine_persist::hash::hash_object(label)
    }

    /// A genuine V2 `/2` Batch completion marker object (a real C1
    /// classification commitment — never a fabricated domain
    /// string).
    fn v2_marker_object() -> StoredObject {
        let context = BatchCompletionContext {
            mk: a_hash(b"c5c-mk"),
            plan: a_hash(b"c5c-plan"),
            batch_index: 0,
            audit: a_hash(b"c5c-audit"),
            begin: a_hash(b"c5c-begin"),
        };
        let entries = vec![
            ClassificationEntry {
                identity: a_hash(b"c5c-sk0"),
                role: engine_persist::ancestry_accounting::StorageRole::Record,
                classification: EntryClassification::Mandatory,
                conditional_on_prior_batch: false,
            },
            ClassificationEntry {
                identity: a_hash(b"c5c-m0a"),
                role: engine_persist::ancestry_accounting::StorageRole::Record,
                classification: EntryClassification::Mandatory,
                conditional_on_prior_batch: false,
            },
            ClassificationEntry {
                identity: a_hash(b"c5c-o0a"),
                role: engine_persist::ancestry_accounting::StorageRole::Object,
                classification: EntryClassification::Deferred,
                conditional_on_prior_batch: false,
            },
        ];
        let commitment = commit_classification(&context, entries).unwrap();
        let marker = BatchCompletionMarkerV2 {
            mk: context.mk,
            plan: context.plan,
            batch_index: context.batch_index,
            audit: context.audit,
            begin: context.begin,
            commitment: commitment.digest,
            counters: commitment.counters,
        };
        StoredObject::new(marker.canonical_bytes()).unwrap()
    }

    /// A genuine V3 `/3` Range-terminal marker object (the real C3
    /// commitments over the supplied batch observation).
    fn v3_terminal_object(
        context: &RangeCompletionContext,
        marker_record: Hash,
        counters: ClassificationCounters,
    ) -> StoredObject {
        let observations = vec![RangeCoverageObservation {
            batch_index: 0,
            marker_record,
            counters,
        }];
        let coverage = commit_range_coverage(context, &observations).unwrap();
        let journal = commit_journal_obligations(context, &["journal.t1.0".to_owned()]).unwrap();
        let marker = RangeCompletionMarkerV3 {
            mk: context.mk,
            plan: context.plan,
            begin: context.begin,
            coverage: coverage.digest,
            journal,
            batch_count: 1,
            journal_count: 1,
            counters: coverage.aggregate,
        };
        StoredObject::new(marker.canonical_bytes()).unwrap()
    }

    /// The founded two-snapshot chain with the genuine /2 and /3
    /// markers direct-written above it: founding → snap1 → snap2 →
    /// the /2 Batch marker (correctly keyed) → the /3 Range
    /// terminal (correctly keyed). Returns (the walked-range start
    /// = the terminal, the founding identity, the two snapshots,
    /// the observation counters).
    fn marker_chain(
        medium: &mut LocalFileMedium,
    ) -> (Hash, Hash, Hash, Hash, ClassificationCounters) {
        let shared = snapshot_object(b"c5c-founding");
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "c5c-reader", 0)
            .with_content_refs(vec![shared.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&shared), None)
            .unwrap();
        let founding_id = founding.id();
        let snap1 = append_snapshot(medium, b"c5c-snap-1", 2);
        let snap2 = append_snapshot(medium, b"c5c-snap-2", 3);
        // The genuine /2 marker, correctly keyed.
        let marker_object = v2_marker_object();
        let marker_key = reclamation_complete_v2_idempotency_key(&a_hash(b"c5c-mk"), 0);
        let marker2_id =
            write_record_with_object(medium, snap2, Some(marker_key), &marker_object, 4);
        // The genuine /3 terminal over the /2 observation, correctly
        // keyed.
        let context = RangeCompletionContext {
            mk: a_hash(b"c5c-mk"),
            plan: a_hash(b"c5c-plan"),
            begin: a_hash(b"c5c-begin"),
        };
        let counters = {
            let batch_context = BatchCompletionContext {
                mk: a_hash(b"c5c-mk"),
                plan: a_hash(b"c5c-plan"),
                batch_index: 0,
                audit: a_hash(b"c5c-audit"),
                begin: a_hash(b"c5c-begin"),
            };
            let _ = batch_context;
            // The /2 marker's own counters (the fixture's committed
            // classification: 2 mandatory records, 1 deferred object).
            ClassificationCounters {
                mandatory_records: 2,
                deferred_records: 0,
                mandatory_objects: 0,
                deferred_objects: 1,
            }
        };
        let terminal_object = v3_terminal_object(&context, marker2_id, counters);
        let terminal_key = reclamation_complete_v3_range_idempotency_key(&a_hash(b"c5c-mk"));
        let terminal_id =
            write_record_with_object(medium, marker2_id, Some(terminal_key), &terminal_object, 5);
        (terminal_id, founding_id, snap1, snap2, counters)
    }

    #[test]
    fn the_genuine_v2_and_v3_markers_read_as_retained_anchors() {
        let root = temp_store("anchors");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let (terminal_id, founding_id, snap1, snap2, _) = marker_chain(&mut medium);
        let (walked, boundary, _seed) = walk_checkpoint_range(&mut medium, terminal_id).unwrap();
        // Both markers are RETAINED Anchors — never reclaimable
        // publications, never ignorable unknowns. The walked list
        // carries the four in-range records (the founding is the
        // boundary, returned separately, never pushed).
        assert_eq!(walked.len(), 4);
        let mut anchors = Vec::new();
        let mut publications = Vec::new();
        for entry in &walked {
            match entry.kind {
                RangeKind::Anchor => anchors.push(entry.record.id()),
                RangeKind::Publication => publications.push(entry.record.id()),
            }
        }
        assert_eq!(anchors.len(), 2, "the /2 and /3 markers are the anchors");
        assert!(
            anchors.contains(&walked[0].record.id()) && anchors.contains(&walked[1].record.id()),
            "the two walked anchors are the /3 terminal and the /2 marker"
        );
        // The caller's index construction over the Publication kinds
        // = EXACTLY the two snapshots (the retained-evidence
        // exclusion — the markers never enter the reclaimable
        // membership).
        assert_eq!(publications, vec![snap2, snap1]);
        // The boundary is the founding (the walk stops there).
        assert_eq!(boundary, founding_id);
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_markers_receive_the_standing_skips() {
        // The skip-table participation (the A1-R shape verbatim):
        // the Anchor standing on a walked Publication (the /2 marker
        // on snap2) receives the standing skip entry jumping to its
        // NEAREST RETAINED ancestor (the founding, past the whole
        // reclaim run); the walk's start (the /3 terminal, a
        // retained anchor) receives the SELF skip; and no STANDING
        // skip exists for an Anchor standing on another Anchor (the
        // /3 terminal on the /2 marker).
        let root = temp_store("skips");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        let (terminal_id, founding_id, _snap1, _snap2, _) = marker_chain(&mut medium);
        let (walked, boundary, _seed) = walk_checkpoint_range(&mut medium, terminal_id).unwrap();
        assert_eq!(boundary, founding_id);
        let skips = compute_checkpoint_skips(terminal_id, &walked);
        // Walked (newest first): /3 (Anchor), /2 (Anchor), snap2
        // (Pub), snap1 (Pub).
        let marker2_id = walked[1].record.id();
        // The standing skip for the /2 marker on the retiring
        // snapshot: the target is the founding (the first
        // non-publication record below the contiguous reclaim run).
        assert!(skips.contains(&SkipEntry::new(marker2_id, founding_id)));
        // The self-entry targets the walk's start (an anchor, not a
        // publication — retained).
        assert!(skips.contains(&SkipEntry::self_skip(terminal_id)));
        // No STANDING skip for the /3 terminal (its parent is the
        // /2 marker — an anchor, not a publication; the self entry
        // carries the ZERO retained marker and is excluded by this
        // check by construction).
        assert!(
            !skips
                .iter()
                .any(|entry| entry.retained == terminal_id && !entry.is_self())
        );
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_unsupported_family_variant_refuses() {
        let root = temp_store("unsupported");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        found_store(&mut medium, "c5c-unsupported");
        let snap = append_snapshot(&mut medium, b"c5c-unsupported-snap", 2);
        let future_object = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("engine-persist/reclamation-complete/4");
            enc.write_bytes(b"c5c-future-payload");
            enc.into_bytes()
        })
        .unwrap();
        let record = write_record_with_object(
            &mut medium,
            snap,
            Some(b"c5c-future-key".to_vec()),
            &future_object,
            3,
        );
        let detail = match walk_checkpoint_range(&mut medium, record) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            _ => panic!("the future variant must refuse (a non-refusal result)"),
        };
        assert_eq!(detail, "checkpoint-walk/completion-unsupported-version");
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_malformed_marker_refuses() {
        let root = temp_store("malformed");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        found_store(&mut medium, "c5c-malformed");
        let snap = append_snapshot(&mut medium, b"c5c-malformed-snap", 2);
        // The genuine /2 marker bytes, truncated (the leading domain
        // tag survives intact — the walk classifies by the domain,
        // then the strict decode refuses the truncated payload).
        let full = v2_marker_object();
        let bytes = full.bytes();
        let truncated = StoredObject::new(bytes[..bytes.len() - 10].to_vec()).unwrap();
        let key = reclamation_complete_v2_idempotency_key(&a_hash(b"c5c-mk"), 0);
        let record = write_record_with_object(&mut medium, snap, Some(key), &truncated, 3);
        assert!(walk_checkpoint_range(&mut medium, record).is_err());
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_wrong_key_refuses() {
        let root = temp_store("wrongkey");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        found_store(&mut medium, "c5c-wrongkey");
        let snap = append_snapshot(&mut medium, b"c5c-wrongkey-snap", 2);
        // The GENUINE /2 marker object under a WRONG deterministic
        // key (the record keyed for a different batch): the strict
        // decode succeeds, the key binding refuses.
        let marker_object = v2_marker_object();
        let wrong_key = reclamation_complete_v2_idempotency_key(&a_hash(b"c5c-mk"), 7);
        let record =
            write_record_with_object(&mut medium, snap, Some(wrong_key), &marker_object, 3);
        let detail = match walk_checkpoint_range(&mut medium, record) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            _ => panic!("the wrong key must refuse (a non-refusal result)"),
        };
        assert_eq!(detail, "checkpoint-walk/completion-key-mismatch");
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_wrong_shape_refuses() {
        let root = temp_store("wrongshape");
        let mut medium = LocalFileMedium::open(&root).unwrap();
        found_store(&mut medium, "c5c-shape");
        let snap = append_snapshot(&mut medium, b"c5c-shape-snap", 2);
        // A REGULAR record with TWO content references (the /2
        // marker object first, a distinct second object whose hash
        // sorts above it) — the authorized shape is exactly one
        // marker content reference.
        let marker_object = v2_marker_object();
        let mut second = snapshot_object(b"c5c-shape-second");
        let mut attempt = 0u32;
        while second.hash() < marker_object.hash() {
            attempt += 1;
            second = snapshot_object(format!("c5c-shape-second-{attempt}").as_bytes());
        }
        let parent_epoch = medium.read_record(&snap).unwrap().epoch;
        let key = reclamation_complete_v2_idempotency_key(&a_hash(b"c5c-mk"), 0);
        let record = RevisionRecord::regular(snap, parent_epoch, 3)
            .with_idempotency_key(key)
            .with_content_refs(vec![marker_object.hash(), second.hash()]);
        std::fs::write(
            medium.object_path_pub(&marker_object.hash()),
            marker_object.bytes(),
        )
        .unwrap();
        std::fs::write(medium.object_path_pub(&second.hash()), second.bytes()).unwrap();
        std::fs::write(
            medium.object_path_pub(&record.id()),
            record.canonical_bytes(),
        )
        .unwrap();
        let detail = match walk_checkpoint_range(&mut medium, record.id()) {
            Err(TransitionError::InstallIncompatible { detail, .. }) => detail,
            _ => panic!("the wrong shape must refuse (a non-refusal result)"),
        };
        assert_eq!(detail, "checkpoint-walk/completion-shape-mismatch");
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
    }
}
