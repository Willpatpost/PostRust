use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use engine_core::{Event, EventClass, LodLevel, ReconstructionError, Spine};

use engine_persist::CanonicalMedium;
use engine_persist::reclaim::{
    JournalRootBinding, find_installed_journal_root_binding, journal_root_binding_idempotency_key,
};
use engine_persist::walk_index::WalkIndex;
use engine_persist::{
    AwardState, ConfirmedEvidence, ConsequenceId, CounterValues, Hash, MediumError, OccurrenceSpan,
    PipelineError, RecoveryAnchor, SourcePosition, StoredObject, T1Journal, active_journal_path,
    reconcile_from_parts,
};

use crate::npc::{NPC_COUNT, NpcWorld, REGION_COUNT};
use crate::region::{CaptureStatus, RegionCheckpoint, RegionDirector};
use crate::store::MediumSource;

use super::{CoveringSnapshot, LatestSnapshot, RootPolicy, SessionCrossing, latest_snapshot_from};
use crate::crossing::plan::DeactivationPlan;
use crate::crossing::snapshot::{is_session_object, restore_session, save_session};
use crate::crossing::surface::TransitionError;

#[cfg(test)]
use engine_persist::{ClassifiedSpan, DurabilityClass};

#[cfg(test)]
use crate::region::lod_byte;

impl<S: MediumSource> SessionCrossing<S> {
    /// The provider-aware recovery (PP-B1, source-generalized at
    /// PP-B4 checkpoint 1): the same reconstruction over the explicit
    /// medium source — the same composition, the same contracts, the
    /// same fail-closed behavior. (FA-07X) The ONE indexed open —
    /// the medium's mandatory cold walk carries the session index
    /// the recovery's flat serves consume.
    pub fn recover_at(
        source: &S,
        journal_path: &Path,
        campaign: &str,
    ) -> Result<(Spine<NpcWorld>, RegionDirector, Self), TransitionError> {
        let (medium, index) = source.open_indexed().map_err(PipelineError::Medium)?;
        Self::recover_at_over(source, medium, &index, journal_path, campaign)
    }

    /// (FA-07X) The recovery over an ALREADY-OPENED indexed medium —
    /// the caller that needs a walk-proven fact before the recovery
    /// runs (the runtime open's campaign name) opens ONCE through
    /// [`MediumSource::open_indexed`] and hands both products here;
    /// every step is [`Self::recover_at`]'s, over the same mandatory
    /// walk (never a second one).
    pub fn recover_at_over(
        source: &S,
        medium: S::Medium,
        index: &engine_persist::walk_index::WalkIndex,
        journal_path: &Path,
        campaign: &str,
    ) -> Result<(Spine<NpcWorld>, RegionDirector, Self), TransitionError> {
        Self::recover_over_with_root_policy(
            source,
            medium,
            index,
            journal_path,
            campaign,
            &RootPolicy::AuthoritativeRoot,
        )
    }

    /// (PERSIST-02) THE ISOLATED RESOLVER — the explicit recovery for
    /// an ISOLATED COPY of a bound campaign (the backup
    /// verification's scratch pair, or an explicitly restored set
    /// whose logical root must remain fixed). The ordinary
    /// [`SessionCrossing::recover_at`] deliberately refuses a root the
    /// canonical binding never named (the absolute-location guard —
    /// a foreign or relocated root is a contradictory binding, never
    /// a silent rebind), and that guard is PRESERVED here for every
    /// ordinary caller. This resolver is the audit's second
    /// sanctioned posture: the copy's provenance is validated FIRST
    /// — the `expected_founding` and `expected_root_id` the caller
    /// derived from the set's versioned manifest (itself bound to
    /// the captured database's chain) must equal the copy's own
    /// installed binding — and only then does the recovery proceed
    /// at the supplied path, through the SAME bound identity-checked
    /// journal open, the SAME replay, and the SAME reconcile the
    /// ordinary recovery runs.
    ///
    /// THE CONTRACT (never a rebind): the copy's chain still names
    /// its ORIGINAL logical root — this resolver never installs,
    /// rewrites, or repairs the binding — so a later restart at the
    /// copy's path through the ORDINARY recovery still refuses
    /// ("journal-root/location-mismatch"). The resolver exists for
    /// verification and read/replay of an isolated copy; restoring a
    /// bound campaign to a NEW authoritative root is a rebind this
    /// codebase does not support (the write-once binding contract),
    /// and the backup tool refuses it typed before creating any
    /// output (see `crate::backup`).
    pub fn recover_at_isolated(
        source: &S,
        journal_path: &Path,
        campaign: &str,
        expected_founding: &Hash,
        expected_root_id: &Hash,
    ) -> Result<(Spine<NpcWorld>, RegionDirector, Self), TransitionError> {
        let (medium, index) = source.open_indexed().map_err(PipelineError::Medium)?;
        Self::recover_over_with_root_policy(
            source,
            medium,
            &index,
            journal_path,
            campaign,
            &RootPolicy::IsolatedCopy {
                founding: expected_founding,
                root_id: expected_root_id,
            },
        )
    }

    /// (PERSIST-02) The root-policy-aware core of the recovery: the
    /// ordinary [`SessionCrossing::recover_at`] delegates with the
    /// authoritative-root policy; the isolated resolver delegates
    /// with the isolated-copy policy. The policy is consulted at
    /// exactly two gates — the bound-identities probe below and the
    /// bound join inside [`Self::join_and_construct`]; every other
    /// step is the unchanged recovery. (FA-07X) The medium and its
    /// walk index arrive TOGETHER from the caller's ONE
    /// [`MediumSource::open_indexed`] — the recovery never opens a
    /// second medium and never re-derives a fact the walk proved;
    /// the pre-index derivations remain the fail-closed fallback
    /// (the FA-07 anchor's law: the walk is the authority, and the
    /// fallback IS the former behavior for every chain ever
    /// written).
    fn recover_over_with_root_policy(
        source: &S,
        mut medium: S::Medium,
        index: &engine_persist::walk_index::WalkIndex,
        journal_path: &Path,
        campaign: &str,
        root_policy: &RootPolicy<'_>,
    ) -> Result<(Spine<NpcWorld>, RegionDirector, Self), TransitionError> {
        // 1. The snapshot — the newest session object among the
        //    walked content-bearing revisions (the index's walk
        //    order IS the descent's newest-first order; the served
        //    record and object are re-read and hash-verified) — fail
        //    closed on a recognizable-but-invalid newest session
        //    object (corruption of the newest authoritative state is
        //    never walked past).
        let Some((mut spine, mut director, snapshot_content, snapshot_revision)) =
            latest_snapshot_at_indexed(&mut medium, index)?
        else {
            return Err(TransitionError::NoSnapshot);
        };
        // The snapshot-origin materialization evidence, captured
        // BEFORE any recovery application mutates the world: the
        // verified scratch the first post-snapshot capture consumed.
        let scratch_at_snapshot: Vec<u64> = spine.world().pending_signals().to_vec();
        // 2. The single journal decode + the actionability filter: a
        //    durably canceled transaction is never replayed. A legacy
        //    journal file that no longer exists (the historical T1
        //    intents dropped after canonical confirmation — the
        //    accepted B3 coherence case: a confirmed consequence
        //    materialized in a verified snapshot needs no historical
        //    T1) is an EMPTY recovery: the legacy open re-creates the
        //    journal and the chain and the snapshot carry the truth.
        //    THE active-journal resolution (PP-B3): the rotation's
        //    pointer beside the legacy path names the rotated
        //    journal; a missing pointer resolves the legacy itself —
        //    every pre-rotation campaign recovers identically.
        let active_journal = active_journal_path(journal_path).map_err(PipelineError::Journal)?;
        // THE DURABILITY VERIFICATION (the review corrective R5):
        // the recovery never proceeds on a possibly-unsynced
        // pointer — a fresh recovery cannot silently clear an
        // unresolved durability-uncertain condition merely by
        // reading the currently visible pointer; the directory sync
        // is completed here (or the recovery fails closed) before
        // any progression. On platforms where std exposes no
        // directory flush (Windows) this is the ratified no-op.
        engine_persist::reestablish_pointer_durability(journal_path)
            .map_err(PipelineError::Journal)?;
        // A POINTER-RESOLVED BOUND journal that does not exist (or is
        // empty) is missing authoritative evidence — the bound arm
        // below fails closed ("journal-root/missing-journal"), never
        // the empty fallback. The absent-LEGACY case (no binding
        // installed) keeps the accepted B3 coherence semantics: the
        // legacy open re-creates the journal and the chain and the
        // snapshot carry the truth (the no-journal recovery
        // batteries pin it; a dangling legacy pointer behaves the
        // same way — the accepted recovery never treats a missing
        // legacy target as a broken rotation state).
        // (V2-W F4) THE BOUND RECOVERY'S PROBE — BEFORE THE OPEN: a
        // campaign with an installed journal-root binding recovers
        // ONLY through the bound identities — the binding's location
        // must equal the supplied root's normalized location (a
        // foreign or relocated root refuses), and the binding
        // SELECTS THE OPENER: a bound campaign's active journal
        // carries the versioned bound header, which the legacy
        // open refuses (the domain-tag mismatch) — the bound
        // identity-verified open replaces it (the active journal
        // must carry the EXACT founding hash and root ID; a legacy,
        // foreign, or corrupt header refuses; a missing active is
        // MISSING authoritative evidence, fail closed — never the
        // empty fallback). A campaign with NO binding keeps the
        // accepted legacy recovery unchanged (the no-migration
        // rule).
        // (FA-07X) The flat resolution: the founding IS the walk's
        // cursor founding (exactly `founding_identity_medium`'s
        // product over the same walked chain — the identity the
        // walk terminated at, gap-aware, cycle-refused); the
        // binding IS the index's keyed record (the deterministic
        // key of THIS founding — at most one, the walk refuses
        // duplicate keys), re-read and strictly decoded. Any drift
        // or failed re-verification degrades to the find descent —
        // today's exact behavior.
        // (FA-07X review remediation 4) THE FOUNDING DRIFT FALLBACK:
        // the index's founding is valid only under the head the walk
        // verified. A stale-unfounded index over a chain founded
        // SINCE the walk re-derives the founding from the CURRENT
        // chain (the pre-fix probe's own behavior — it derived from
        // the current chain every time) instead of refusing
        // "unfounded".
        let founding = match index.founding {
            Some(founding) if medium.head().map_err(PipelineError::Medium)? == index.head => {
                founding
            }
            _ => engine_persist::reclaim::founding_identity_medium(&mut medium)
                .map_err(PipelineError::Medium)?,
        };
        let installed = installed_binding_at(&mut medium, index, &founding)?;
        let bound_identities = match &installed {
            Some((_id, binding)) => {
                match root_policy {
                    RootPolicy::AuthoritativeRoot => {
                        // (FA-21) THE ONE COMPARISON POLICY: the
                        // supplied root's descriptor derives through
                        // the REPRESENTABLE form — a non-UTF-8 native
                        // root (or an over-bound descriptor) refuses
                        // TYPED here, never a lossy comparison. The
                        // lossy form could FALSELY MATCH a stored
                        // descriptor: two distinct native paths — a
                        // real UTF-8 path containing U+FFFD and a
                        // non-UTF-8 path whose invalid bytes replace
                        // to it — share one lossy string, and the
                        // guard's whole authority rests on the
                        // equality refusing every root the binding
                        // did not name. The comparison rule itself
                        // is unchanged (string equality, no case
                        // folding).
                        let location =
                            engine_persist::reclaim::JournalRootBinding::location_descriptor(
                                journal_path,
                            )
                            .map_err(|error| {
                                TransitionError::InstallIncompatible {
                                    region: 0,
                                    detail: super::unrepresentable_root_detail(&error),
                                }
                            })?;
                        // (FA-20, owner-ruled) The comparison runs
                        // through the verbatim-strip policy — the
                        // ordinary and verbatim spellings of ONE
                        // location verify, distinct locations stay
                        // distinct, and the stored bytes are never
                        // rewritten.
                        if !engine_persist::reclaim::JournalRootBinding::equivalent_location_descriptors(
                            &binding.location,
                            &location,
                        ) {
                            return Err(TransitionError::InstallIncompatible {
                                region: 0,
                                detail: "journal-root/location-mismatch",
                            });
                        }
                    }
                    RootPolicy::IsolatedCopy {
                        founding: expected_founding,
                        root_id: expected_root_id,
                    } => {
                        // (PERSIST-02) THE ISOLATED RESOLVER'S
                        // PROVENANCE GATE: the copy's installed
                        // binding must carry EXACTLY the identities
                        // the caller expected from the set's
                        // manifest — a foreign set's database, or a
                        // mixed-time pairing, refuses here before
                        // any journal is opened. The location
                        // equality is deliberately suspended for
                        // this recovery only (the copy is at a path
                        // the binding never named); the binding is
                        // never rewritten.
                        if binding.founding != **expected_founding
                            || binding.root_id != **expected_root_id
                        {
                            return Err(TransitionError::InstallIncompatible {
                                region: 0,
                                detail: "journal-root/isolated-provenance-mismatch",
                            });
                        }
                    }
                }
                Some((binding.founding, binding.root_id))
            }
            None => {
                if !matches!(root_policy, RootPolicy::AuthoritativeRoot) {
                    // The isolated resolver is a BOUND-copy recovery:
                    // a chain with no installed binding has no
                    // provenance to validate against the manifest —
                    // fail closed (the legacy arm stays the ordinary
                    // recovery's, unchanged).
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "journal-root/isolated-no-binding",
                    });
                }
                None
            }
        };
        // (P3-L4) THE SINGLE DECODE: the journal is opened ONCE and
        // both recovery views — the replay's committed/cancellation
        // set and the reconcile view — are BORROWED from that opened
        // state (the pipeline holds the same decoded graph; no second
        // scan graph is materialized). The decode runs under the
        // opened journal's sidecar lock, so the derived views ARE the
        // pipeline's own state by construction: the former shape read
        // the file twice — a lock-free scan, then the open's
        // under-lock re-read — and replayed from the scan while the
        // pipeline held the open's state, relying on nothing having
        // mutated the file between the two reads. The error surfaces
        // are preserved exactly:
        // - The bound arm's InstallIncompatible details are
        //   reproduced BEFORE the open by a bounded header-prefix
        //   pre-check (the same `read_bound_header` classification
        //   the old full scan ran, over the same prefix the L1
        //   `read_prefix` surface delivers): a MISSING or EMPTY
        //   active journal is "journal-root/missing-journal" (the old
        //   scan's synthesized-NotFound shapes), damaged or foreign
        //   evidence "journal-root/active-corrupt". The open's
        //   committed-history corruption — the one classification
        //   failure the prefix cannot see and the old scan refused
        //   FIRST — keeps the same InstallIncompatible mapping; the
        //   open-stage failures the old shape surfaced only AFTER a
        //   successful scan (the sidecar handoff timeout, the
        //   tail-truncation I/O) keep their PipelineError::Journal
        //   mapping.
        // - The legacy arm mapped EVERY failure — scan and open alike
        //   — to PipelineError::Journal, so the single legacy open's
        //   errors map identically. The old scan's NotFound fallback
        //   arm was already unreachable (scan_file absorbs a missing
        //   file into an empty scan — the documented B3 coherence
        //   rule), and the accepted empty-recovery behavior it fed is
        //   exactly what the legacy open's create-and-initialize
        //   produces.
        let journal = match &bound_identities {
            Some((founding, root_id)) => {
                // The header-evidence pre-check: the old scan's error
                // mapping, on a bounded prefix read (never the whole
                // file).
                let bound_header_len =
                    engine_persist::journal::bound_header_bytes(founding, root_id).len();
                let header_state =
                    engine_persist::journal::read_prefix(&active_journal, bound_header_len)
                        .and_then(|prefix| {
                            engine_persist::journal::read_bound_header(&prefix, founding, root_id)
                        });
                match header_state {
                    Err(engine_persist::JournalError::Io { source, .. })
                        if source.kind() == std::io::ErrorKind::NotFound =>
                    {
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "journal-root/missing-journal",
                        });
                    }
                    Err(_) => {
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "journal-root/active-corrupt",
                        });
                    }
                    Ok(engine_persist::journal::BoundHeaderState::Fresh) => {
                        // An empty active journal is missing
                        // authoritative evidence — the old scan's
                        // synthesized-NotFound refusal, never the
                        // empty fallback.
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "journal-root/missing-journal",
                        });
                    }
                    Ok(engine_persist::journal::BoundHeaderState::TornCreation { .. }) => {
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "journal-root/active-corrupt",
                        });
                    }
                    Ok(engine_persist::journal::BoundHeaderState::Matching { .. }) => {}
                }
                T1Journal::open_bound(&active_journal, founding, root_id).map_err(|error| {
                    match error {
                        // The committed-history corruption the old
                        // full scan refused before the open ever ran:
                        // the same fail-closed InstallIncompatible.
                        engine_persist::JournalError::CorruptCommitted { .. } => {
                            TransitionError::InstallIncompatible {
                                region: 0,
                                detail: "journal-root/active-corrupt",
                            }
                        }
                        // The open-stage failures (the sidecar-lock
                        // handoff timeout, the tail-truncation I/O):
                        // the old shape surfaced these only after a
                        // successful scan, as PipelineError::Journal.
                        error => PipelineError::Journal(error).into(),
                    }
                })?
            }
            None => T1Journal::open(&active_journal).map_err(PipelineError::Journal)?,
        };
        let canceled: HashSet<engine_persist::TransactionId> = journal
            .cancellations()
            .iter()
            .map(|cancellation| cancellation.target)
            .collect();
        // 3. The interleaved crossing restore + plan install — the
        //    actionable, post-snapshot deactivations in
        //    journal-sequence order, over the re-opened crossing.
        //    `restored` tracks each NPC's first post-snapshot claim:
        //    the first subtracts the snapshot's scratch (the
        //    crossings the snapshot already materialized are NEVER
        //    re-applied), every later one claims against zero — the
        //    prior install's capture zeroed the scratch exactly as
        //    the live sequence did.
        //    (FA-07X) The crossing opens over the SAME medium and
        //    walk index — no second open, no re-derived founding or
        //    binding: the join's own re-reads (the founding record,
        //    the bound journal scan) run unchanged, and the
        //    pipeline's verifier collection rides the index under
        //    its head-drift guard.
        //    (FA-07X review remediation 3) THE JOIN-TIME HEAD GUARD:
        //    the pre-fix join re-derived the founding and the
        //    binding AT JOIN TIME (after the journal open); the flat
        //    facts are valid only under the head they were derived
        //    under. Any drift in the journal-open window re-derives
        //    both exactly as the pre-fix join did.
        let (founding, installed) = if medium.head().map_err(PipelineError::Medium)? == index.head {
            (founding, installed)
        } else {
            let founding = engine_persist::reclaim::founding_identity_medium(&mut medium)
                .map_err(PipelineError::Medium)?;
            let installed = find_installed_journal_root_binding(&mut medium, &founding)
                .map_err(PipelineError::Medium)?;
            (founding, installed)
        };
        let mut crossing = Self::join_and_construct(
            source,
            medium,
            journal,
            campaign,
            root_policy,
            super::JoinFacts {
                founding,
                installed,
            },
            Some(index),
        )?;
        // The campaign journal ROOT (the review corrective F1): the
        // pointer's authoritative location — NOT the resolved active
        // journal the pipeline holds. Repeated rotations and the
        // recovery both resolve from this one root.
        crossing.journal_root = journal_path.to_path_buf();
        // THE C1 COVERING TRACK'S RECOVERY SEED: the restored
        // snapshot is an ACCEPTED, validated snapshot of the exact
        // state the recovery begins from — any nonempty plan prepared
        // from the UNMUTATED recovered state (no replay installs) is
        // covered by it. The replay's installs mutate the state, so
        // post-replay preparations serialize differently and publish
        // fresh coverings — the equivalence check decides.
        crossing.covering = Some(CoveringSnapshot {
            content_hash: snapshot_content,
            revision: snapshot_revision,
        });
        let mut restored = vec![false; NPC_COUNT];
        // THE RECOVERED SNAPSHOT'S ALLOCATION FRONTIER (the S6-C4
        // stage 1-A frontier guard's input): the restored spine
        // passed `Spine::restore()`'s dense-allocation gate —
        // `stats.scheduled == next_seq` — so on a RESTORED spine the
        // scheduled count IS the allocation frontier (the
        // equivalence established by the restore's own integrity
        // contract, never assumed elsewhere). Captured ONCE, BEFORE
        // the replay mutates anything: every identity the durable
        // evidence can coherently account for lies strictly below
        // this bound.
        let allocation_frontier = spine.stats().scheduled;
        // (P3-L4) The replay iterates the SINGLE decoded state — the
        // pipeline journal's own committed transactions, re-borrowed
        // per transaction in a scoped block because the replay
        // interleaves crossing mutations (the implicit reactivation
        // below borrows the crossing mutably) that a whole-loop slice
        // borrow cannot outlive. Everything heavy — the envelopes,
        // the plan bytes — stays in the one decoded graph: each
        // iteration takes only the plan's owned restore plus the
        // exact envelope projection the application consumes.
        let committed_len = crossing.pipeline.journal().transactions().len();
        for index in 0..committed_len {
            let (plan, envelope_milestones) = {
                let transaction = &crossing.pipeline.journal().transactions()[index];
                if canceled.contains(&transaction.id) {
                    continue;
                }
                if transaction.plan.is_empty() {
                    // A foreign (plan-less) claim: the application recovery
                    // cannot reconstruct its world effects — the anchor
                    // below surfaces it as unaccounted (the halt), never a
                    // silent partial restore.
                    continue;
                }
                let plan =
                    DeactivationPlan::restore(&transaction.plan).map_err(PipelineError::Format)?;
                // (nov29audit SLICE-01) THE durable-input bound at
                // the projection: the envelope's npc is a raw u32
                // from the journal decode — engine-persist cannot
                // know NPC_COUNT, so THIS is where the application's
                // layout meets the durable bytes. The plan half of
                // the same transaction bounds its own npcs
                // (`DeactivationPlan::restore`'s Integrity refusal);
                // the envelope half mirrors it exactly — a typed
                // refusal, never a panic on the crash-recovery path
                // (the function's stated posture: fail closed, never
                // a silent partial restore).
                let envelope_milestones: Vec<(usize, u64)> = transaction
                    .envelopes
                    .iter()
                    .map(|envelope| {
                        if envelope.id.npc as usize >= NPC_COUNT {
                            return Err(TransitionError::InstallIncompatible {
                                region: plan.region,
                                detail: "recovery/envelope-npc-bound",
                            });
                        }
                        Ok((envelope.id.npc as usize, envelope.delta.milestones))
                    })
                    .collect::<Result<_, _>>()?;
                (plan, envelope_milestones)
            };
            if plan.episode <= director.states()[plan.region].episode {
                // A pre-snapshot deactivation: already materialized in
                // the snapshot's ledger and world — never re-applied.
                continue;
            }
            // THE ALLOCATION-FRONTIER PREFLIGHT (the S6-C4 stage 1-A
            // repeated-recovery blocker's fail-closed guard): the
            // plan's obligation and dependency identities were
            // allocated by the LOST session; the recovered snapshot's
            // allocation frontier bounds every identity the durable
            // snapshot-plus-journal evidence can coherently account
            // for. A plan referencing identities at or beyond that
            // frontier carries obligations whose allocation and
            // execution history was never durably saved —
            // reconstructing them would produce a state the strict
            // save/restore contract refuses on the next reopen (the
            // measured failure: reconstructed obligations at seqs
            // 21380..21786 against a frontier of 1000). Refuse
            // BEFORE any inferred reclassification, reactivation, or
            // install — a typed, distinguishable error; the durable
            // campaign state is untouched; no renumbering, no
            // invented history. This guard is a necessary
            // precondition, not proof that reconstruction is
            // otherwise correct — the final reconstructed-state
            // validation below still runs for everything that passes.
            for obligation in &plan.obligations {
                if obligation.id.seq >= allocation_frontier {
                    return Err(TransitionError::RecoveryInsufficient {
                        region: plan.region,
                        identity: obligation.id.seq,
                        frontier: allocation_frontier,
                    });
                }
                for dep in &obligation.depends_on {
                    if dep.seq >= allocation_frontier {
                        return Err(TransitionError::RecoveryInsufficient {
                            region: plan.region,
                            identity: dep.seq,
                            frontier: allocation_frontier,
                        });
                    }
                }
            }
            // The implicit reactivation between episodes, DERIVED from
            // this plan's own from-level (the durable evidence the
            // region was live at its deactivation): a prior episode's
            // install left the region dormant, so the reactivation —
            // the legacy activation install plus the live application
            // of the prior episode's captures — is part of the honest
            // reconstruction, replayed through the real activation
            // path at the plan's own tick (nothing new journaled; the
            // application is exactly the one the lost session
            // performed).
            if director.levels()[plan.region] == LodLevel::Dormant
                && plan.from_level != LodLevel::Dormant
            {
                crossing.activate(
                    &mut spine,
                    &mut director,
                    plan.region,
                    plan.from_level,
                    plan.tick,
                )?;
            }
            // THE MISSING LIVE-TO-LIVE RECLASSIFICATION (the S6-C4
            // stage 1-A interrupted-run corrective): the snapshot's
            // level for the region is a LIVE level that differs from
            // the plan's journal-verified `from_level` — the lost
            // session reclassified the region between the snapshot
            // and this deactivation through the director's own
            // active-to-active transition, which is deliberately
            // unjournaled and unpublished (only dormant crossings are
            // durable). The plan's `from_level` is the durable
            // evidence of the level AT the deactivation — the same
            // evidence the dormant case above already trusts — so the
            // replay reconstructs the reclassification through the
            // SAME machinery the live session used, BEFORE the
            // install: a level-and-scheduling-lane change only. No
            // activation, checkpoint, capture, ledger entry, or
            // consequence is invented (the region was never dormant;
            // there is nothing to reactivate). The episode
            // relationship is validated FIRST — a plan skipping
            // episodes is genuinely inconsistent state and fails
            // closed HERE, before any inferred mutation; the
            // install's own preconditions (level, episode, ledger
            // keys, scratch) then run unchanged over the releveled
            // state, and the subsequent identity-exact
            // `reconstruct_held` replacement rebuilds the region's
            // obligations from the plan's own data, so the
            // intermediate lane change never alters the reconstructed
            // identities, conservation, or consequence
            // materialization.
            let current_level = director.levels()[plan.region];
            if current_level != LodLevel::Dormant
                && plan.from_level != LodLevel::Dormant
                && current_level != plan.from_level
            {
                if director.states()[plan.region].episode + 1 != plan.episode {
                    return Err(TransitionError::InstallIncompatible {
                        region: plan.region,
                        detail: "episode-advanced",
                    });
                }
                director.transition_region(&mut spine, plan.region, plan.from_level, plan.tick);
            }
            for (npc, milestones) in envelope_milestones {
                let base = if restored[npc] {
                    0
                } else {
                    scratch_at_snapshot[npc]
                };
                let missing = milestones.saturating_sub(base);
                if missing > 0 {
                    spine.world_mut().apply_recovered_crossings(npc, missing);
                }
                restored[npc] = true;
            }
            install_recovered_deactivation(&mut spine, &mut director, &plan)?;
        }
        // 4. The coherence verification — the REAL canonical-chain
        //    confirmation evidence from the re-opened pipeline (never
        //    an empty map), and the anchor built from the LEDGER's
        //    own per-identity state (journal-independent; a compacted
        //    snapshot's summarized coverage reconstructs from the
        //    same chain evidence under the lane boundary's
        //    attestation — PP-B2). (CA-17 stage 2, P5) Under a
        //    rotation-authored cold boundary this export first
        //    RESTORES the full covered history from the ledger — the
        //    recovery's documented one-shot cost, fail-closed on any
        //    cold evidence damage (the restore is fallible: a
        //    damaged cold store refuses the recovery, never a
        //    silently-degraded anchor).
        let confirmed = crossing
            .pipeline
            .confirmed_evidence()
            .map_err(TransitionError::from)?;
        let anchor = build_anchor(&spine, &director, &confirmed)?;
        // (P3-L4) The coherence verification borrows the single
        // decoded journal's own committed transactions and
        // cancellations — the same view the replay consumed, never a
        // second scan graph.
        let outcome = reconcile_from_parts(
            &anchor,
            crossing.pipeline.journal().transactions(),
            crossing.pipeline.journal().cancellations(),
            &confirmed,
        )
        .map_err(TransitionError::Recovery)?;
        if let Some(effect) = outcome.report.applied.first() {
            return Err(TransitionError::InstallIncompatible {
                region: effect.id.region as usize,
                detail: "recovery-unaccounted-claim",
            });
        }
        // The confirmed-recovered effects (the B3 coherence
        // contract's distinctly-reported exactly-once reconstruction
        // from the canonical evidence): in this application they are
        // exactly the PLAN-LESS foreign claims — confirmed
        // consequences with no deactivation plan, no checkpoint, no
        // activation path, and a foreign episode choice outside the
        // director's own frontier arithmetic. The crossing's
        // coherent continuation REQUIRES the monotonic
        // episode/identity frontier (the next ordinary deactivation
        // derives its identities from the director's episode
        // counter), so a restored plan-less capture under such an
        // identity would collide with the next derived identity
        // (the pipeline's ConflictingReuse) and strand the session
        // with a pending reward no activation can reach.
        // Materializing it would require exactly the fabrication the
        // recovery never does — an invented checkpoint, activation,
        // or source execution — so the application REJECTS the
        // unsupported plan-less form explicitly: fail closed, never
        // a successful recovery whose continuation is incoherent.
        if let Some(effect) = outcome.report.confirmed_recovered.first() {
            return Err(TransitionError::InstallIncompatible {
                region: effect.id.region as usize,
                detail: "confirmed-recovered-planless-unsupported",
            });
        }
        // 5a. THE FINAL RECONSTRUCTED-STATE VALIDATION (the
        // repeated-recovery blocker's second guard): the recovered
        // session must satisfy the engine's own strict
        // save/restore contract BEFORE any authoritative progression
        // or canonical publication — a reconstructed state the
        // decoder would refuse after publication is refused HERE,
        // never published, never a misleading successful recovery.
        // The roundtrip uses the existing serialization machinery
        // verbatim (no new canonical representation, no
        // counter-only shortcut, both history forms); a failure is
        // the typed validation error carrying the decoder's own
        // diagnostic — never a normalization, repair, or fabricated
        // history.
        let recovered_bytes = save_session(&spine, &director).map_err(PipelineError::Format)?;
        restore_session(&recovered_bytes).map_err(|error| TransitionError::RecoveryInvalid {
            detail: format!("{error:?}"),
        })?;
        // 5. The recovered session, with the re-opened crossing.
        Ok((spine, director, crossing))
    }
}

/// (FA-07X) The newest session snapshot's flat selection over the
/// walk index: the walked content-bearing revisions in walk order
/// (the descent's own newest-first order), each candidate's record
/// re-read — its bytes hash-checking at its identity, its first
/// content commitment confirmed against the walk-proven reference —
/// then the object read and hash-verified, the FIRST recognizable
/// session object serving: exactly [`latest_snapshot_at`]'s
/// selection rule over the same newest-first sequence of candidates.
/// The head-drift guard first (the FA-07 anchor's theorem: the flat
/// facts are valid only under the head the walk verified — a foreign
/// or uncertain append moves the head, and the descent re-derives);
/// any failed re-verification likewise degrades to the descent —
/// the pre-index behavior for every chain ever written.
fn latest_snapshot_at_indexed<M: CanonicalMedium>(
    medium: &mut M,
    index: &WalkIndex,
) -> Result<Option<LatestSnapshot>, TransitionError> {
    if medium.head()? != index.head {
        return latest_snapshot_from(medium);
    }
    // (FA-07X review remediation 1) THE GAP LATCH: the pre-index
    // descent follows RAW PARENTS and refuses at a missing parent —
    // a session snapshot at or below an authenticated skip jump is
    // never served flat; the selection falls back to the descent,
    // which refuses exactly where the parent chain refuses.
    let mut crossed_gap = false;
    for revision in &index.revisions {
        if revision.gap_above {
            crossed_gap = true;
        }
        let Some(content) = revision.content_refs.first().copied() else {
            // The founding record carries no content (the only
            // content-less indexed revision); the descent skips it
            // in one cursor step.
            continue;
        };
        // Re-verify the durable bytes the selection consumes. Any
        // failure — a hash mismatch, a moved commitment — degrades
        // to the descent (the walk is the authority; the descent
        // re-reads the same rows and refuses exactly as before).
        let reverified = (|| -> Result<Option<Vec<u8>>, MediumError> {
            let record = medium.read_record(&revision.id)?;
            if record.content_refs.first().copied() != Some(content) {
                return Ok(None);
            }
            Ok(Some(medium.read_object(&content)?))
        })();
        let bytes = match reverified {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return latest_snapshot_from(medium),
            Err(_) => return latest_snapshot_from(medium),
        };
        if !is_session_object(&bytes) {
            continue;
        }
        if crossed_gap {
            // The newest session object sits at or below a gap the
            // walk crossed: the parent descent REFUSES at the
            // missing parent above it — the descent is the authority
            // (its refusal is the pre-index behavior for every chain
            // ever written).
            return latest_snapshot_from(medium);
        }
        // The descent's own completion (verbatim): the object
        // constructs ONCE, hashes, and restores — the content
        // identity is the C1 covering track's recovery seed and the
        // carrying revision its revision. A recognizable-but-invalid
        // newest session object fails CLOSED (never walked past to
        // an older snapshot, which would resurrect stale
        // authoritative state).
        let object = StoredObject::new(bytes)?;
        let content_hash = object.hash();
        return restore_session(object.bytes())
            .map(|pair| Some((pair.0, pair.1, content_hash, revision.id)))
            .map_err(|_| TransitionError::CorruptSnapshot("newest-snapshot-restore-failed"));
    }
    // No session object among the walked content-bearing revisions:
    // the descent's own genesis result (the NoSnapshot refusal the
    // caller maps).
    Ok(None)
}

/// (FA-07X) The installed binding's flat resolution over the walk
/// index: the record whose idempotency key IS the deterministic key
/// of THIS walk-proven founding (at most one can exist — the walk
/// refuses duplicate keys), re-read — its bytes hash-checking at its
/// identity — with the binding strictly decoded from its first
/// content object: the same verification
/// [`find_installed_journal_root_binding`] performs on its own match.
/// The head-drift guard first; any failure degrades to the find
/// descent (today's exact behavior over the same rows).
fn installed_binding_at<M: CanonicalMedium>(
    medium: &mut M,
    index: &WalkIndex,
    founding: &Hash,
) -> Result<Option<(Hash, JournalRootBinding)>, PipelineError> {
    if medium.head().map_err(PipelineError::Medium)? != index.head {
        return find_installed_journal_root_binding(medium, founding)
            .map_err(PipelineError::Medium);
    }
    let key = journal_root_binding_idempotency_key(founding);
    for revision in &index.revisions {
        if revision.idempotency_key.as_deref() != Some(key.as_slice()) {
            continue;
        }
        let reverified = (|| -> Result<Option<JournalRootBinding>, MediumError> {
            let record = medium.read_record(&revision.id)?;
            let Some(content) = record.content_refs.first().copied() else {
                return Ok(None);
            };
            let bytes = medium.read_object(&content)?;
            JournalRootBinding::decode(&bytes)
                .map(Some)
                .map_err(MediumError::Format)
        })();
        return match reverified {
            Ok(Some(binding)) => Ok(Some((revision.id, binding))),
            _ => {
                find_installed_journal_root_binding(medium, founding).map_err(PipelineError::Medium)
            }
        };
    }
    // No keyed record in the walked universe: the find's own None
    // over the same chain (the legacy arm).
    Ok(None)
}

/// The plan's obligations as spine events (the id-exact
/// reconstruction's input): each under its OWN identity, with the
/// due carried as a logical-time schedule (the held entry's queue
/// priority derives from the due alone; the resumed follow-ups
/// create their own execution-relative schedules).
fn plan_events(plan: &DeactivationPlan) -> Vec<Event> {
    plan.obligations
        .iter()
        .map(|obligation| Event {
            id: obligation.id,
            class: obligation.class,
            schedule: obligation.schedule,
            payload: obligation.payload,
            field: obligation.field,
            depends_on: obligation.depends_on.clone(),
        })
        .collect()
}

/// The recovery's phase-5 installer (§5.5.1 case 6 — the id-exact
/// held reconstruction on the load path): the same staged
/// precondition re-validation as the live install EXCEPT the
/// obligation-presence check — the recovered spine's chains are the
/// SNAPSHOT's, and the plan's ids are the JOURNALED chains (moved by
/// the post-snapshot executions the crash lost) — so the install
/// REPLACES the region's stale chains with the plan's obligation data
/// through [`Spine::reconstruct_held`], never a live suspension.
fn install_recovered_deactivation(
    spine: &mut Spine<NpcWorld>,
    director: &mut RegionDirector,
    plan: &DeactivationPlan,
) -> Result<(), TransitionError> {
    let region = plan.region;
    // PREPARE — the level, episode, ledger, and scratch checks (the
    // same standard; the crossing restore made the scratch match the
    // captured deltas).
    if director.levels()[region] != plan.from_level {
        return Err(TransitionError::InstallIncompatible {
            region,
            detail: "level-moved",
        });
    }
    if director.states()[region].episode + 1 != plan.episode {
        return Err(TransitionError::InstallIncompatible {
            region,
            detail: "episode-advanced",
        });
    }
    for (npc, _) in &plan.captures {
        let id = ConsequenceId::new(region as u32, plan.episode, *npc as u32);
        if !matches!(director.ledger().status(id), CaptureStatus::Unknown) {
            return Err(TransitionError::InstallIncompatible {
                region,
                detail: "ledger-key-exists",
            });
        }
    }
    for (npc, delta) in &plan.captures {
        if spine.world().pending_signals()[*npc] != *delta {
            return Err(TransitionError::InstallIncompatible {
                region,
                detail: "scratch-moved",
            });
        }
    }
    // INSTALL — the id-exact held reconstruction (the stale chains
    // replaced by the plan's), then the same state writes. The typed
    // form (IA-06): an inconsistent plan — a replacement identity
    // colliding with a survivor or a duplicate within the plan —
    // refuses the transition fail-closed with the plan's own evidence,
    // never the loud surface.
    let class = EventClass::new(region as u16);
    spine
        .try_reconstruct_held(|view| view.class == class, plan_events(plan))
        .map_err(|error| TransitionError::InstallIncompatible {
            region,
            detail: match error {
                ReconstructionError::DuplicateReplacement { .. } => {
                    "reconstruction-plan-duplicate-identity"
                }
                ReconstructionError::SurvivingIdentity { .. } => {
                    "reconstruction-plan-surviving-identity"
                }
            },
        })?;
    director.install_captures(region, plan.episode, &plan.captures);
    spine.world_mut().set_region_lod(region, LodLevel::Dormant);
    spine.world_mut().discard_region_routine(region);
    director.install_deactivated(
        region,
        plan.episode,
        RegionCheckpoint {
            dormant_since: plan.tick,
            from_level: plan.from_level,
            entries: plan.entries.clone(),
        },
    );
    Ok(())
}

/// The recovery anchor from the LEDGER's own per-identity state —
/// the snapshot's verified materialization evidence,
/// journal-independent (the accepted B3 coherence case: a confirmed
/// consequence already materialized in a verified snapshot requires
/// NO historical T1 journal). A pending capture's own amount is the
/// coverage; an applied identity's own amount — the persisted v3
/// per-identity evidence, never inferred from aggregate counters —
/// is the credits-lane coverage. The coherence check: the world's
/// credits must equal the sum of the ledger's applied amounts per
/// NPC, composed with the compacted lane summary's carried
/// aggregates (both session-origin — the snapshot's internal
/// coherence; a divergence is the fail-closed halt).
///
/// **The summarized coverage (PP-B2)**: for identities at or below
/// the lane summary's boundary, the anchor's coverage reconstructs
/// from the CHAIN's confirmed evidence under the boundary's
/// materialization attestation (the writer's compaction-time
/// eligibility verification: applied AND confirmed AND unreferenced)
/// — nothing is inferred, because the reconstruction's two inputs
/// are both retained (the boundary in the snapshot, the coverage on
/// the chain). The composition gate proves them equal to the carried
/// aggregates: a below-boundary identity the chain does NOT confirm
/// is an over-claiming summary — fail closed.
/// The anchor's per-identity awarded coverage (SLICE-02, nov29audit):
/// the occurrences `1..=amount` as ONE aggregate durable-lane span
/// `(0, amount]` — set-union identical to the per-occurrence
/// `award_durable` loop it replaced (each occurrence `k` inserts
/// `(k−1, k]`; the touching inserts compose to the same single span,
/// so the coverage, the counters, and every downstream anchor byte
/// are unchanged — the differential oracle in
/// `nov29audit_anchor_tests` pins the identity, including the
/// amount-0 empty award this guard preserves: an empty span is not
/// a coverage member, the same refusal `award_durable`'s own
/// `k == 0` guard makes). One coverage insert instead of `amount`
/// inserts — each of which allocated and re-sorted the span list —
/// removes the soak-scale recovery cost the finding measured
/// (thousands-to-tens-of-thousands of per-occurrence inserts per
/// identity).
fn awarded_through(amount: u64) -> AwardState {
    let mut award = AwardState::new();
    if amount > 0 {
        award.apply_durable_span(OccurrenceSpan { lo: 0, hi: amount });
    }
    award
}

fn build_anchor(
    spine: &Spine<NpcWorld>,
    director: &RegionDirector,
    confirmed: &BTreeMap<ConsequenceId, ConfirmedEvidence>,
) -> Result<RecoveryAnchor, TransitionError> {
    let mut anchor = RecoveryAnchor::new(SourcePosition {
        head: None,
        tick: spine.clock().as_u64(),
    });
    for (id, amount) in director.ledger().pending_entries() {
        let counters = CounterValues {
            milestones: amount,
            pending_signals: 0,
            captured: amount,
            credits: 0,
        };
        anchor = anchor.with_identity(id, counters, awarded_through(amount));
    }
    for (id, amount) in director.ledger().applied_entries() {
        let counters = CounterValues {
            milestones: amount,
            pending_signals: 0,
            captured: 0,
            credits: amount,
        };
        anchor = anchor.with_identity(id, counters, awarded_through(amount));
    }
    // The summarized coverage and its composition gate (PP-B2).
    let carried_totals: Vec<u64> = director
        .ledger()
        .summarized()
        .map(|summary| summary.applied_totals.clone())
        .unwrap_or_else(|| vec![0u64; NPC_COUNT]);
    if let Some(summary) = director.ledger().summarized() {
        let mut synthesized_totals = vec![0u64; NPC_COUNT];
        for (id, evidence) in confirmed {
            // (na1's recorded residual, closed by the 2026-12-01 §2d
            // dispatch) THE typed bounds at the anchor's two indexing
            // sites — the same mirror na1 landed at the
            // envelope_milestones projection: the confirmed
            // identity's region and npc are raw u32s from the journal
            // decode, and a PLAN-LESS confirmed claim skips the
            // replay loop's own envelope bound (the `plan.is_empty()`
            // continue), so THIS is where the application's layout
            // meets the durable bytes on the compacted-lane path —
            // the typed refusal, never the index panic (or the
            // release-mode unchecked read). The npc arm is the
            // reachable one (the plan-less-confirmed shape na1
            // recorded); the region arm is defense-in-depth exactly
            // like na1's rotation mirror — the envelope decode gate
            // refuses region >= REGION_COUNT first.
            if id.region as usize >= REGION_COUNT {
                return Err(TransitionError::InstallIncompatible {
                    region: id.region as usize % REGION_COUNT,
                    detail: "recovery/anchor-region-bound",
                });
            }
            if id.npc as usize >= NPC_COUNT {
                return Err(TransitionError::InstallIncompatible {
                    region: id.npc as usize % REGION_COUNT,
                    detail: "recovery/anchor-npc-bound",
                });
            }
            if id.episode <= summary.boundary[id.region as usize] {
                let amount = evidence
                    .coverage
                    .iter()
                    .map(|classified| classified.span.hi.saturating_sub(classified.span.lo))
                    .sum();
                let counters = CounterValues {
                    milestones: amount,
                    pending_signals: 0,
                    captured: 0,
                    credits: amount,
                };
                anchor = anchor.with_identity(*id, counters, awarded_through(amount));
                synthesized_totals[id.npc as usize] =
                    synthesized_totals[id.npc as usize].saturating_add(amount);
            }
        }
        // The composition gate (fail-closed): the chain-reconstructed
        // coverage must compose EXACTLY to the carried aggregates —
        // an identity the chain does not confirm, or a coverage
        // disagreement, is an over-claiming summary.
        for (npc, total) in synthesized_totals.iter().enumerate() {
            if *total != carried_totals[npc] {
                return Err(TransitionError::InstallIncompatible {
                    region: npc % REGION_COUNT,
                    detail: "lane-summary-composition",
                });
            }
        }
    }
    // The coherence: the world's credits == the retained applied
    // amounts + the carried aggregates, per NPC — both
    // session-origin (the snapshot's internal coherence; a
    // divergence is the halt).
    let mut applied_amounts = vec![0u64; NPC_COUNT];
    for (id, amount) in director.ledger().applied_entries() {
        // SLICE-03 (nov29audit): the conservation input is CHECKED —
        // a per-NPC applied sum that overflows u64 is an
        // unrepresentable ledger, refused typed here in the same
        // fail-closed shape as the halt below, never the plain
        // `+=`'s debug panic (or its release wrap, which presents as
        // a misleading conservation halt — or a saturated sum that
        // forged-matches u64::MAX credits and admits the incoherent
        // lane as coherent). The arm follows the envelope's own
        // conservation precedent (`CounterValues::conservation_holds`
        // is checked; an overflowing side is not conserved). The
        // saturating siblings in the composition block above feed
        // comparison gates and keep their discipline.
        let npc = id.npc as usize;
        applied_amounts[npc] = applied_amounts[npc].checked_add(amount).ok_or({
            TransitionError::InstallIncompatible {
                region: npc % REGION_COUNT,
                detail: "applied-amounts-overflow",
            }
        })?;
    }
    for (npc, amounts) in applied_amounts.iter().enumerate() {
        let total = amounts.saturating_add(carried_totals[npc]);
        if total != spine.world().credits()[npc] {
            return Err(TransitionError::InstallIncompatible {
                region: npc % REGION_COUNT,
                detail: "applied-amounts-conservation",
            });
        }
    }
    Ok(anchor)
}

/// (P3-L4) The recovery single-decode discriminating tests: the
/// recovered crossing's own journal state — the ONE decode the
/// recovery performs — equals the read-only scan's view of the same
/// file (the view the former two-decode shape consumed as its
/// separate first pass), proving the unified replay/reconcile derive
/// from exactly the evidence the scan would have reported, with no
/// behavioral drift.
#[cfg(test)]
mod recovery_single_decode_tests {
    use super::*;
    use crate::npc::{NpcConfig, NpcWorld, install_initial_schedules};
    use crate::region::{RegionConfig, RegionDirector};
    use engine_core::{LodLevel, PresenceSample, Spine};
    use engine_persist::T1Journal;

    /// A temporary campaign directory (the B3 test pattern, local to
    /// this suite): a unique child of the system temp dir, removed on
    /// drop.
    struct TestDir(std::path::PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "s7-p3l4-single-decode-{name}-{}-{}",
                std::process::id(),
                crate::test_roots::next_seq()
            ));
            std::fs::create_dir_all(&path).unwrap();
            TestDir(path)
        }

        fn store(&self) -> std::path::PathBuf {
            self.0.join("store")
        }

        fn journal(&self) -> std::path::PathBuf {
            self.0.join("journal.t1")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn near_region_4() -> PresenceSample {
        PresenceSample {
            position: (-100.0, 0.0),
            velocity: (0.0, 0.0),
        }
    }

    fn far_from_everything() -> PresenceSample {
        PresenceSample {
            position: (2000.0, 2000.0),
            velocity: (0.0, 0.0),
        }
    }

    /// The real pair (the crossing battery's own shape): the Lod-mode
    /// spine plus the director, driven through the per-tick sequence.
    fn scenario_pair(ticks: u64, presence: &PresenceSample) -> (Spine<NpcWorld>, RegionDirector) {
        let config = NpcConfig {
            region_lods_enabled: true,
            ..NpcConfig::default()
        };
        let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
        install_initial_schedules(&mut spine, &config);
        let mut director = RegionDirector::new(RegionConfig::default()).unwrap();
        for _ in 0..ticks {
            director.apply(&mut spine, std::slice::from_ref(presence));
            spine.run_tick();
        }
        (spine, director)
    }

    /// The durable boundary (the crossing battery's own shape): every
    /// region whose target under the presence differs routes through
    /// the durable deactivation.
    fn durable_boundary(
        crossing: &mut SessionCrossing,
        spine: &mut Spine<NpcWorld>,
        director: &mut RegionDirector,
        presence: &PresenceSample,
    ) {
        let now = spine.clock();
        for region in 0..REGION_COUNT {
            let current = director.levels()[region];
            let next = director.target_level(region, std::slice::from_ref(presence));
            if next == current {
                continue;
            }
            if next == LodLevel::Dormant {
                let _journaled = crossing
                    .deactivate(spine, director, region, now)
                    .expect("the deactivation commits");
            } else if current == LodLevel::Dormant {
                crossing
                    .activate(spine, director, region, next, now)
                    .expect("the activation installs");
            } else {
                director.transition_region(spine, region, next, now);
            }
        }
    }

    #[test]
    fn the_recovered_journal_state_equals_the_read_only_scan() {
        // The crash-recovery fixture (the crossing battery's W2
        // window): the snapshot at the accrual peak, the durable far
        // boundary (journal + install), the session lost. The
        // recovery runs the SINGLE-DECODE path; the recovered
        // crossing's pipeline journal — the one decoded state the
        // replay and the reconcile both borrowed — must equal the
        // read-only scan of the same file (the former first-decode
        // view) in committed transactions AND cancellations, and the
        // journal must be untouched by the replay (the reactivation
        // and install paths journal nothing — the recovery's own
        // documented contract).
        let near = near_region_4();
        let far = far_from_everything();
        let (mut spine, mut director) = scenario_pair(150, &near);
        let dir = TestDir::new("equality");
        let journal = T1Journal::open(dir.journal()).unwrap();
        let mut crossing =
            SessionCrossing::open(&dir.store(), journal, "single-decode-campaign").unwrap();
        crossing.publish_snapshot(&spine, &director).unwrap();
        durable_boundary(&mut crossing, &mut spine, &mut director, &far);
        assert!(
            director.levels()[4] == LodLevel::Dormant,
            "the boundary deactivated region 4"
        );
        drop(crossing);
        // The OLD view: the lock-free read-only classification the
        // former two-decode shape consumed as its first pass.
        let scan = T1Journal::scan_file(dir.journal()).unwrap();
        assert!(
            !scan.committed.is_empty(),
            "the boundary journaled real deactivations"
        );
        // THE SINGLE-DECODE RECOVERY (the reactivation replay runs
        // inside — the crossing mutations the scoped borrows exist to
        // interleave with).
        let (recovered_spine, recovered_director, recovered) =
            SessionCrossing::recover(&dir.store(), &dir.journal(), "single-decode-campaign")
                .expect("the recovery reconstructs the session");
        assert_eq!(recovered_director.levels()[4], LodLevel::Dormant);
        let _ = recovered_spine;
        // THE EQUALITY: the recovered crossing's own journal state —
        // identities, envelopes, plans, sequences — is exactly the
        // read-only scan's view; the unified path replayed and
        // reconciled from precisely the evidence the scan reports.
        let recovered_journal = recovered.pipeline.journal();
        assert_eq!(
            recovered_journal.transactions(),
            scan.committed,
            "the single decode's committed set equals the read-only scan's"
        );
        assert_eq!(
            recovered_journal.cancellations(),
            scan.cancellations,
            "the single decode's cancellation set equals the read-only scan's"
        );
    }

    #[test]
    fn the_bound_recovery_fails_closed_on_committed_history_corruption() {
        // (P3-L4) The single-decode bound arm's committed-history
        // corruption mapping: a MATCHING bound header over a
        // corrupted committed interior (a capture frame's envelope
        // bytes damaged in place — the first transaction's own commit
        // then fails its count/digest checks) must fail the recovery
        // with the SAME InstallIncompatible detail the old
        // scan-first shape produced — the read-only scan refuses the
        // identical bytes with CorruptCommitted, which the old
        // crossing mapped to "journal-root/active-corrupt" — never a
        // pipeline error from the open, and the damaged evidence
        // stands untouched (no repair, no truncation).
        let near = near_region_4();
        let far = far_from_everything();
        let (mut spine, mut director) = scenario_pair(150, &near);
        let dir = TestDir::new("corrupt-committed");
        let journal_root = dir.journal();
        let mut crossing = SessionCrossing::open_bound_bootstrap(
            &crate::store::StoreLocation::Directory(dir.store()),
            &journal_root,
            "single-decode-corrupt-campaign",
        )
        .expect("the bootstrap completes");
        crossing.publish_snapshot(&spine, &director).unwrap();
        durable_boundary(&mut crossing, &mut spine, &mut director, &far);
        assert_eq!(director.levels()[4], LodLevel::Dormant);
        drop(crossing);
        // Corrupt the committed interior: a byte deep inside the
        // first capture frame's record (past the bound header and the
        // frame's length prefix, inside the envelope payload).
        let intact = std::fs::read(&journal_root).unwrap();
        let founding = {
            let mut medium = engine_persist::local::LocalFileMedium::open(dir.store()).unwrap();
            engine_persist::reclaim::founding_identity_medium(&mut medium).unwrap()
        };
        let root_id = engine_persist::reclaim::journal_root_id(
            &founding,
            &engine_persist::reclaim::JournalRootBinding::normalize_location(&journal_root),
        );
        let header_len = engine_persist::journal::bound_header_bytes(&founding, &root_id).len();
        let damage_at = header_len + 8 + 48;
        assert!(
            damage_at + 1 < intact.len(),
            "the journal carries committed frames past the damage point"
        );
        let mut damaged = intact.clone();
        damaged[damage_at] ^= 0xff;
        std::fs::write(&journal_root, &damaged).unwrap();
        // The HEAD-equivalence premise, verified on the real bytes:
        // the read-only scan (the old first decode) refuses the
        // damaged journal with committed-history corruption.
        match engine_persist::journal::scan_bound_file(&journal_root, &founding, &root_id) {
            Err(engine_persist::JournalError::CorruptCommitted { .. }) => {}
            other => panic!("the read-only scan refuses the damaged history: {other:?}"),
        }
        // THE SINGLE-DECODE RECOVERY: the same refusal, the same
        // InstallIncompatible detail the old scan-first mapping
        // produced (the prefix pre-check passes — the header is
        // intact — so the open's CorruptCommitted must be remapped,
        // never surfaced as a pipeline error).
        let error = match SessionCrossing::recover(
            &dir.store(),
            &journal_root,
            "single-decode-corrupt-campaign",
        ) {
            Err(error) => error,
            Ok(_recovered) => panic!("the corrupted committed history never recovers"),
        };
        assert!(
            matches!(
                &error,
                TransitionError::InstallIncompatible { detail, .. }
                    if *detail == "journal-root/active-corrupt"
            ),
            "the committed-history corruption keeps the scan-first refusal: {error:?}"
        );
        // The damaged evidence stands untouched.
        assert_eq!(std::fs::read(&journal_root).unwrap(), damaged);
    }
}

/// The nov29audit SLICE-02/03 anchor battery: the `build_anchor`
/// construction's identity pin and its conservation input's edge
/// guard. Both witnesses craft the director's ledger DIRECTLY
/// through the section codec (`RegionDirector::restore` over
/// hand-written bytes, the writer's own form) because the shapes
/// under test are unreachable through the real capture flow — the
/// award identity is a pure set claim at any amount, and the
/// overflowing applied lane cannot pass the world's own credits
/// arithmetic first (the activation's `apply_captured_signal` would
/// halt the flow long before the anchor's conservation input — the
/// hand-crafted ledger is exactly the input the finding names). The
/// codec is the one seam that accepts arbitrary lane amounts
/// fail-closed-typed, the same read the recovery path gives a
/// snapshot's ledger section.
#[cfg(test)]
mod nov29audit_anchor_tests {
    use super::*;
    use crate::npc::{NpcConfig, install_initial_schedules};
    use crate::region::RegionConfig;
    use engine_core::{Decoder, Encoder};
    use engine_persist::journal::TransactionId;

    /// The pre-SLICE-02 construction, VERBATIM (the oracle's
    /// reference side): kept as the exact loop the production code
    /// carried, so the swap is witnessed against the arithmetic it
    /// replaces — never a re-derivation.
    fn legacy_award(amount: u64) -> AwardState {
        let mut award = AwardState::new();
        for occurrence in 1..=amount {
            award.award_durable(occurrence);
        }
        award
    }

    /// The oracle's spine (the crossing battery's own Lod-mode shape,
    /// at tick 0): `build_anchor` reads only the clock and the
    /// world's credits, and the credits are set per shape below
    /// through the world's own application mutator.
    fn oracle_spine() -> Spine<NpcWorld> {
        let config = NpcConfig {
            region_lods_enabled: true,
            ..NpcConfig::default()
        };
        let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
        install_initial_schedules(&mut spine, &config);
        spine
    }

    /// A hand-crafted director (the section codec's exact writer
    /// form): the default configuration, empty per-region states at
    /// `state_episode`, and the ledger's lanes as given — ascending
    /// `(region, episode, npc)` order per lane, the amounts
    /// unconstrained (the shapes the real capture flow cannot
    /// produce). `summary` writes the v4 compacted-lane section
    /// (per-region boundary + per-NPC conservation totals) when
    /// present, v3 otherwise.
    fn crafted_director(
        state_episode: u64,
        pending: &[(u32, u64, u32, u64)],
        applied: &[(u32, u64, u32, u64)],
        summary: Option<(&[u64], &[u64; NPC_COUNT])>,
    ) -> RegionDirector {
        let config = RegionConfig::default();
        let mut enc = Encoder::new();
        enc.write_count(REGION_COUNT);
        for (x, y) in &config.centers {
            enc.write_u64(x.to_bits());
            enc.write_u64(y.to_bits());
        }
        let lod = &config.lod;
        for value in [
            lod.full_enter,
            lod.full_exit,
            lod.simplified_enter,
            lod.simplified_exit,
            lod.event_enter,
            lod.event_exit,
            lod.lookahead,
        ] {
            enc.write_u64(value.to_bits());
        }
        enc.write_u64(config.adaptive_threshold);
        enc.write_count(REGION_COUNT);
        for _ in 0..REGION_COUNT {
            enc.write_u8(lod_byte(LodLevel::Full));
            enc.write_u64(state_episode);
            enc.write_u8(0);
            enc.write_u8(0);
            enc.write_u64(0);
            enc.write_u64(0);
        }
        enc.write_u8(if summary.is_some() { 4 } else { 3 });
        enc.write_count(pending.len());
        for (region, episode, npc, amount) in pending {
            enc.write_u32(*region);
            enc.write_u64(*episode);
            enc.write_u32(*npc);
            enc.write_u64(*amount);
        }
        enc.write_count(applied.len());
        for (region, episode, npc, amount) in applied {
            enc.write_u32(*region);
            enc.write_u64(*episode);
            enc.write_u32(*npc);
            enc.write_u64(*amount);
        }
        if let Some((boundary, totals)) = summary {
            assert_eq!(boundary.len(), REGION_COUNT, "the per-region boundary");
            for bound in boundary {
                enc.write_u64(*bound);
            }
            enc.write_count(totals.len());
            for total in totals {
                enc.write_u64(*total);
            }
        }
        let bytes = enc.into_bytes();
        RegionDirector::restore(&mut Decoder::new(&bytes)).unwrap()
    }

    /// (SLICE-02, the identity pin) The aggregate span award and the
    /// per-occurrence loop it replaces produce the SAME `AwardState`
    /// — the exact interval set, never a scalar summary — across the
    /// shape board: fresh states (the anchor's per-identity
    /// construction) at amount 0 (the empty award: an empty span is
    /// not a coverage member), 1, the small and power-of-two edges,
    /// and the soak scales; pre-covered prefixes (the idempotent
    /// re-award); and hole-bearing lanes (a rolled-back provisional
    /// occurrence — the exact-interval discipline's own documented
    /// shape). This witness stays green through the production swap,
    /// proving the call-site change moved nothing.
    #[test]
    fn the_aggregate_span_award_is_bit_identical_to_the_per_occurrence_award() {
        for amount in [
            0u64, 1, 2, 3, 4, 5, 8, 16, 17, 31, 32, 33, 63, 64, 100, 127, 128, 255, 256, 1000,
            4096, 16384,
        ] {
            let mut spanned = AwardState::new();
            if amount > 0 {
                spanned.apply_durable_span(OccurrenceSpan { lo: 0, hi: amount });
            }
            assert_eq!(legacy_award(amount), spanned, "amount {amount}");
        }
        // Pre-existing coverage (built through the per-occurrence API
        // alone — the reference constructs its own inputs): the span
        // insert extends a prefix, idempotently re-awards below it,
        // stops inside a hole's left edge, and bridges a hole exactly
        // as the per-occurrence run does.
        for (pre, amount) in [
            (vec![1, 2], 5u64),
            (vec![1, 2, 5, 6], 6),
            (vec![1, 2, 5, 6], 3),
            (vec![1, 2, 5, 6], 4),
            (vec![1, 2], 1),
        ] {
            let mut legacy = AwardState::new();
            let mut spanned = AwardState::new();
            for occurrence in &pre {
                legacy.award_durable(*occurrence);
                spanned.award_durable(*occurrence);
            }
            for occurrence in 1..=amount {
                legacy.award_durable(occurrence);
            }
            if amount > 0 {
                spanned.apply_durable_span(OccurrenceSpan { lo: 0, hi: amount });
            }
            assert_eq!(legacy, spanned, "pre {pre:?} amount {amount}");
        }
    }

    /// (SLICE-02, the end-to-end identity pin) The anchor
    /// `build_anchor` builds over a hand-crafted ledger — the
    /// pending and applied lanes at the shape board (repeated
    /// amounts, the amount-0 edge, the same NPC's multi-episode run,
    /// the soak-scale amount), then the compacted lane with its
    /// chain-side confirmed evidence below the boundary (and one
    /// above it, which must never enter the anchor) — is
    /// BIT-IDENTICAL to the reference anchor built through the
    /// pre-SLICE-02 per-occurrence award: the coverage, the
    /// counters, and every downstream anchor byte. The credits are
    /// set to each lane's conservation value so the anchor BUILDS
    /// (the coherence gate is not this witness's concern — the
    /// SLICE-03 witness drives the gate itself).
    #[test]
    fn the_anchor_over_a_crafted_ledger_is_bit_identical_to_the_per_occurrence_reference() {
        // The uncompacted session (v3): loops one and two.
        let pending = [
            (0u32, 2u64, 0u32, 5u64), // the repeated amount
            (0, 2, 1, 5),
            (1, 1, 4, 0),    // the amount-0 edge: the empty award
            (1, 2, 4, 3),    // the same NPC's next episode
            (2, 1, 6, 4096), // the soak-scale amount
        ];
        let applied = [
            (0u32, 2u64, 0u32, 7u64), // the same NPC's two-episode run
            (0, 3, 0, 9),
            (2, 1, 6, 4096),
            (3, 1, 7, 1),
        ];
        let director = crafted_director(0, &pending, &applied, None);
        let mut spine = oracle_spine();
        spine.world_mut().apply_captured_signal(0, 7 + 9);
        spine.world_mut().apply_captured_signal(6, 4096);
        spine.world_mut().apply_captured_signal(7, 1);
        let anchor = build_anchor(&spine, &director, &BTreeMap::new()).unwrap();
        let mut reference = RecoveryAnchor::new(SourcePosition {
            head: None,
            tick: spine.clock().as_u64(),
        });
        for (region, episode, npc, amount) in pending {
            reference = reference.with_identity(
                ConsequenceId::new(region, episode, npc),
                CounterValues {
                    milestones: amount,
                    pending_signals: 0,
                    captured: amount,
                    credits: 0,
                },
                legacy_award(amount),
            );
        }
        for (region, episode, npc, amount) in applied {
            reference = reference.with_identity(
                ConsequenceId::new(region, episode, npc),
                CounterValues {
                    milestones: amount,
                    pending_signals: 0,
                    captured: 0,
                    credits: amount,
                },
                legacy_award(amount),
            );
        }
        assert_eq!(anchor, reference, "the uncompacted lane board");

        // The compacted session (v4): the third award site and the
        // composition gate. The boundary's confirmed evidence
        // reconstructs through the per-occurrence reference too; an
        // identity ABOVE the boundary never enters the anchor.
        let mut boundary = [0u64; REGION_COUNT];
        boundary[0] = 1;
        let mut totals = [0u64; NPC_COUNT];
        totals[0] = 3;
        let pending = [(0u32, 2u64, 0u32, 5u64), (1, 1, 4, 1)];
        let applied = [(0u32, 2u64, 0u32, 7u64), (3, 1, 7, 2)];
        let director = crafted_director(2, &pending, &applied, Some((&boundary, &totals)));
        let mut spine = oracle_spine();
        spine.world_mut().apply_captured_signal(0, 7 + 3);
        spine.world_mut().apply_captured_signal(7, 2);
        let evidence = Hash::from_bytes(&[0x11; 32]).unwrap();
        let mut confirmed = BTreeMap::new();
        confirmed.insert(
            ConsequenceId::new(0, 1, 0),
            ConfirmedEvidence {
                coverage: vec![ClassifiedSpan::new(
                    OccurrenceSpan { lo: 0, hi: 3 },
                    DurabilityClass::DurableEligible,
                )],
                transaction: TransactionId(evidence),
                effect: evidence,
            },
        );
        confirmed.insert(
            ConsequenceId::new(0, 5, 1),
            ConfirmedEvidence {
                coverage: vec![ClassifiedSpan::new(
                    OccurrenceSpan { lo: 0, hi: 2 },
                    DurabilityClass::EncounterProvisional,
                )],
                transaction: TransactionId(evidence),
                effect: evidence,
            },
        );
        let anchor = build_anchor(&spine, &director, &confirmed).unwrap();
        let mut reference = RecoveryAnchor::new(SourcePosition {
            head: None,
            tick: spine.clock().as_u64(),
        });
        for (region, episode, npc, amount) in pending {
            reference = reference.with_identity(
                ConsequenceId::new(region, episode, npc),
                CounterValues {
                    milestones: amount,
                    pending_signals: 0,
                    captured: amount,
                    credits: 0,
                },
                legacy_award(amount),
            );
        }
        for (region, episode, npc, amount) in applied {
            reference = reference.with_identity(
                ConsequenceId::new(region, episode, npc),
                CounterValues {
                    milestones: amount,
                    pending_signals: 0,
                    captured: 0,
                    credits: amount,
                },
                legacy_award(amount),
            );
        }
        reference = reference.with_identity(
            ConsequenceId::new(0, 1, 0),
            CounterValues {
                milestones: 3,
                pending_signals: 0,
                captured: 0,
                credits: 3,
            },
            legacy_award(3),
        );
        assert_eq!(anchor, reference, "the compacted lane board");
    }

    /// (SLICE-03, the edge guard) The conservation input's per-NPC
    /// applied sum is CHECKED: a hand-crafted ledger whose applied
    /// lane carries u64-saturating amounts for one NPC (two
    /// half-range-plus-one entries — unreachable through the real
    /// capture flow, which bounds amounts by the world's own
    /// counters, and exactly the hand-crafted input the finding
    /// names) REFUSES the anchor typed at the conservation input,
    /// never the debug panic the plain `+=` carried (or the
    /// release-mode wrap, which would present as a misleading
    /// conservation halt downstream — or worse, a saturated sum that
    /// forged-matches a u64::MAX credits value and admits the
    /// incoherent ledger as coherent). The checked arm follows the
    /// envelope's own conservation precedent
    /// (`CounterValues::conservation_holds` — checked arithmetic,
    /// an overflowing side is not conserved); the saturating
    /// siblings in the composition block feed comparison gates and
    /// keep their discipline.
    #[test]
    fn an_overflowing_applied_lane_refuses_the_anchor_typed() {
        let half = u64::MAX / 2 + 1;
        let director = crafted_director(0, &[], &[(0, 1, 0, half), (0, 2, 0, half)], None);
        let spine = oracle_spine();
        let error = build_anchor(&spine, &director, &BTreeMap::new()).unwrap_err();
        assert!(
            matches!(
                &error,
                TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "applied-amounts-overflow"
                }
            ),
            "the unrepresentable applied lane refuses typed: {error:?}"
        );
    }

    /// (na1's recorded residual — the 2026-12-01 §2d dispatch) THE
    /// build_anchor identity bound's witness: a confirmed identity
    /// whose region or npc lies outside the application's layout —
    /// exactly the hand-crafted input the real capture flow cannot
    /// produce, and the durable shape na1 recorded as reachable
    /// through a PLAN-LESS confirmed claim riding a compacted lane
    /// summary (the replay loop's own envelope bound skips it at
    /// the `plan.is_empty()` continue; the envelope decode gate
    /// bounds the region but never the npc). At the defect base
    /// this PANICS at the indexing sites — the npc arm at
    /// `synthesized_totals[npc]` (index 1000 into the len-1000
    /// lane, or the raw u32::MAX), the region arm at
    /// `summary.boundary[region]` (index 8 into the len-8
    /// boundary) — the red this test pins; at the tip the typed
    /// `InstallIncompatible` refusal surfaces, never a silent
    /// clamp: the anchor refuses, the recovery halts fail-closed.
    #[test]
    fn an_out_of_domain_confirmed_identity_refuses_the_anchor_typed() {
        for (region, npc) in [
            (4, NPC_COUNT as u32),
            (4, u32::MAX),
            (REGION_COUNT as u32, 0),
            (u32::MAX, 0),
        ] {
            let boundary = [0u64; REGION_COUNT];
            let totals = [0u64; NPC_COUNT];
            let director = crafted_director(0, &[], &[], Some((&boundary, &totals)));
            let spine = oracle_spine();
            let evidence = Hash::from_bytes(&[0x11; 32]).unwrap();
            let mut confirmed = BTreeMap::new();
            confirmed.insert(
                ConsequenceId::new(region, 0, npc),
                ConfirmedEvidence {
                    coverage: vec![ClassifiedSpan::new(
                        OccurrenceSpan { lo: 0, hi: 2 },
                        DurabilityClass::DurableEligible,
                    )],
                    transaction: TransactionId(evidence),
                    effect: evidence,
                },
            );
            let error = build_anchor(&spine, &director, &confirmed).unwrap_err();
            let detail = match &error {
                TransitionError::InstallIncompatible { detail, .. } => *detail,
                other => panic!("the out-of-domain identity must refuse typed: {other:?}"),
            };
            assert!(
                detail == "recovery/anchor-npc-bound" || detail == "recovery/anchor-region-bound",
                "the refusal names the bound it fired ({region}/{npc}): {detail}"
            );
        }
    }
}
