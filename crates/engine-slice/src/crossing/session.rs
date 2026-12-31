use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use engine_core::{CompactionError, EventClass, LodLevel, SaveError, Spine, Tick};

use engine_persist::journal::JournalFrontier;
use engine_persist::reclaim::JournalRootBinding;
use engine_persist::{
    AppendOutcome, AuthorityMode, AwardCheckpoint, CanonicalMedium, CaptureReceipt, ClassifiedSpan,
    CommitOutcome, CommitPipeline, ConsequenceEnvelope, ConsequenceId, CounterValues, Coverage,
    DurabilityClass, FrontierEntry, Hash, JournalRotation, KeyPhase, MediumError, OccurrenceSpan,
    PipelineError, PointerDurability, ReconcileOutcome, Reconciliation, RevisionRecord, SignalLane,
    SourceBaseline, SourcePosition, StoredObject, T1Journal, TailState, active_journal_path,
    rotate_session_journal,
};

use crate::npc::{NpcWorld, REGION_COUNT};
use crate::region::{CaptureStatus, LaneSummaryError, RegionCheckpoint, RegionDirector};
use crate::store::{MediumSource, StoreLocation};

use super::plan::DeactivationPlan;
use super::snapshot::{is_session_object, restore_session, save_session};
use super::surface::{SessionCompaction, TransitionError};

mod readers;
mod recovery;
#[cfg(all(test, feature = "sqlite"))]
mod recovery_slope;

/// The deactivation's capture envelope — the award form (§5.4.1): a
/// fresh identity's first consequential record, uniform `Captured`
/// units over the identity's occurrence span `(0, delta]` — the
/// crossings this boundary claims — with the expected prior and
/// baseline at the identity's empty base and the boundary's source
/// position.
fn capture_envelope(
    region: usize,
    episode: u64,
    npc: usize,
    delta: u64,
    now: Tick,
) -> Result<ConsequenceEnvelope, SaveError> {
    ConsequenceEnvelope::capture(
        ConsequenceId::new(region as u32, episode, npc as u32),
        vec![ClassifiedSpan {
            span: OccurrenceSpan::new(0, delta)
                .map_err(|_| SaveError::Integrity("crossing/capture-span"))?,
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
            tick: now.as_u64(),
        },
    )
}

/// The six-phase durable crossing session: the real Stage 4 simulation
/// bound to a campaign's canonical medium and T1 journal through the
/// Batch 3 pipeline. One instance owns the pipeline for the session;
/// the pipeline-free Stage 4 path never constructs one, so its
/// behavior and every frozen fingerprint are mechanically untouched.
pub struct SessionCrossing<S: MediumSource = StoreLocation> {
    pipeline: CommitPipeline<S::Medium>,
    /// The campaign's canonical-medium SOURCE (PP-B4 checkpoint 1's
    /// ownership seam): fresh medium handles for the snapshot
    /// publications, the maintenance walks, and the lifecycle
    /// checkpoint (each handle's coordination is per-operation, so
    /// additional handles serialize safely alongside the pipeline's
    /// own). The legacy instantiation is the store location itself —
    /// fresh direct provider handles, exactly the accepted behavior;
    /// a future orchestrated instantiation supplies the single
    /// I/O worker's proxy source so every in-session canonical
    /// access routes through the one injected medium.
    source: S,
    /// The campaign's journal ROOT — the single authoritative
    /// active-path location (the review corrective F1): every
    /// rotation publishes its pointer at `<root>.active`, and the
    /// recovery and the backup resolve the active journal from that
    /// one root, across any number of successive rotations. Distinct
    /// from the pipeline's ACTIVE journal path after a rotation (the
    /// pipeline holds the rotated generation; the root never moves).
    journal_root: PathBuf,
    /// THE AUTHORITY GUARD (the review correctives R4 + R5): the
    /// crossing's usability for authoritative progression. `Lost`
    /// (R4): a rotation failed after the pointer changed — the
    /// in-memory pipeline holds a journal the root no longer
    /// selects; only a fresh recovery repairs it.
    /// `DurabilityUnresolved` (R5): the pointer flipped but its
    /// power-loss durability is unresolved — the pre-rotation
    /// journal is a superset only of the evidence at rotation time,
    /// never of future writes to the new journal, so NO further
    /// authoritative T1 write may proceed until the durability is
    /// re-established (the repair method) or a verified recovery
    /// repairs it.
    journal_authority: JournalAuthority,
    /// The capture-validity generation (PP-B4 checkpoint 3, the F1
    /// preflight): the journal-pointer flip count. Incremented ONLY by
    /// a successful pointer flip (the rotation mechanism's Ok) —
    /// BEFORE the R5 durability gate, so a flip followed by an
    /// unresolved durability or a failed rebuild still invalidates
    /// every earlier capture (the R5 repair never un-flips the
    /// pointer). Private mutation; the read-only accessor is
    /// [`Self::journal_flip_count`].
    journal_flips: u64,
    /// THE C1 COVERING TRACK (the recovery-coverage checkpoint): the
    /// last covering snapshot THIS crossing established — the exact
    /// content identity of the authoritative state it captured, and
    /// the accepted revision that carries it. The equivalence check
    /// (a previously accepted snapshot satisfies a later plan's
    /// prerequisite ONLY when the current state serializes to the
    /// SAME content identity) consults this track; every
    /// authority-side mutation produces different bytes and requires
    /// a fresh covering. Private to the prerequisite machinery.
    covering: Option<CoveringSnapshot>,
}

/// The C1 covering track's entry: the exact-state binding (the
/// content identity of the captured authoritative state) and the
/// accepted revision that published it (the diagnostic identity —
/// which revision carries the covering, retained for introspection).
struct CoveringSnapshot {
    content_hash: Hash,
    revision: Hash,
}

/// The crossing's journal-authority state (the review correctives
/// R4 + R5).
enum JournalAuthority {
    /// Healthy: authoritative progression permitted.
    Healthy,
    /// R4 (extended by PERSIST-01): the pointer changed but the rebind
    /// — the provider probe or the pipeline rebuild — failed;
    /// unrecoverable in-process; only a fresh recovery repairs it.
    Lost,
    /// R5: the pointer flipped but its power-loss durability is
    /// unresolved — repairable in-process via the durability
    /// re-establishment.
    DurabilityUnresolved,
}

/// (PERSIST-02) The root policy a bound join or recovery runs under:
/// (FA-21) The typed detail for a native root that cannot be
/// represented as the binding's location descriptor — the one
/// refusal vocabulary every descriptor-deriving site in the
/// crossing shares (the bootstrap's creation refusal and the
/// recovery's comparison refusal): the non-UTF-8 native spelling
/// and the over-bound descriptor are distinct, actionable causes,
/// never one opaque "unrepresentable".
pub(crate) fn unrepresentable_root_detail(error: &SaveError) -> &'static str {
    match error {
        SaveError::Utf8 => "journal-root/location-not-utf8",
        SaveError::Limit { .. } => "journal-root/location-overlong",
        _ => "journal-root/location-unrepresentable",
    }
}

/// which journal root a bound campaign's copy may be recovered from.
/// The policy exists because the canonical journal-root binding is
/// WRITE-ONCE per founding with an ABSOLUTE location descriptor — a
/// relocated copy of a bound campaign can never silently rebind — so
/// there are exactly two legitimate recovery postures:
///
/// * [`RootPolicy::AuthoritativeRoot`] — the ordinary guard (the
///   unchanged behavior): the supplied root's normalized location
///   must EQUAL the installed binding's; a foreign or relocated root
///   refuses typed.
/// * [`RootPolicy::IsolatedCopy`] — the isolated resolver (the
///   project-review PERSIST-02 contract): the supplied root is an
///   ISOLATED COPY at a path the binding never named — a backup
///   verification's scratch, or an explicitly restored set whose
///   logical root must remain fixed. The location equality is
///   suspended for that recovery ONLY, and ONLY behind a provenance
///   gate: the caller supplies the copy's EXPECTED founding and root
///   identity (derived from the set's versioned manifest, itself
///   bound to the captured database's chain), and the copy's
///   installed binding must carry exactly those identities. The
///   binding is never rewritten — an ordinary recovery at the copy's
///   path still refuses.
enum RootPolicy<'a> {
    /// The ordinary guard: the supplied root must BE the bound root
    /// (the normalized-location equality the binding's absolute
    /// descriptor demands).
    AuthoritativeRoot,
    /// The isolated copy: recover at the supplied path against the
    /// EXPECTED provenance — never a rebind.
    IsolatedCopy {
        founding: &'a Hash,
        root_id: &'a Hash,
    },
}

/// The legacy directory conveniences, pinned to the store-location
/// instantiation (PP-B4 checkpoint 1): every other constructor and
/// method is source-generic — these two exist so the accepted
/// directory-based call sites compile unchanged.
impl SessionCrossing<StoreLocation> {
    /// Opens (or joins) the campaign store: the file medium over
    /// `store_dir` — founded with a standalone authority record on
    /// first open, so every confirmation carries the honest
    /// `T3-local (standalone)` label — joined with the caller's
    /// journal in one pipeline. The caller constructs the journal (a
    /// plain open, or a fault-injected open for the failure matrix).
    /// The existing directory-based constructor — behaviorally
    /// identical to the accepted implementation.
    pub fn open(
        store_dir: &Path,
        journal: T1Journal,
        campaign: &str,
    ) -> Result<Self, PipelineError> {
        Self::open_at(
            &StoreLocation::Directory(store_dir.to_path_buf()),
            journal,
            campaign,
        )
    }

    /// The crash recovery: reconstruct the session from the durable
    /// state alone — the latest chain snapshot plus the journal — and
    /// re-open the crossing for the continuation (the pending T1
    /// re-drive available through [`Self::commit_canonical`]).
    ///
    /// The composition (§5.4/§5.5.2):
    /// 1. **The snapshot** — the latest chain-reachable session
    ///    snapshot, restored through both codecs' gates. A
    ///    recognizable-but-invalid NEWEST session object fails closed
    ///    (corruption of the newest authoritative state — never a
    ///    silent fallback to an older snapshot, which would resurrect
    ///    stale state).
    /// 2. **The journal scan + the actionability filter** — a durably
    ///    CANCELED transaction is never replayed: its plan never
    ///    installs, its captures never restore.
    /// 3. **The interleaved crossing restore + plan install** — per
    ///    ACTIONABLE transaction in journal-sequence order, only the
    ///    deactivations that POSTDATE the snapshot (the plan's episode
    ///    above the SNAPSHOT's director episode — the snapshot-origin
    ///    discriminator, never a journal-constructed counter): the
    ///    claimed crossings the snapshot had NOT already materialized
    ///    (the claimed delta minus the snapshot's scratch for each
    ///    NPC's first post-snapshot capture, the full delta after —
    ///    the prior install's capture zeroed the scratch exactly as
    ///    the live sequence did) restore into the world, then the plan
    ///    installs through the standard phase-5 bundle; an IMPLICIT
    ///    reactivation between episodes is derived from the next
    ///    plan's own from-level (the durable evidence the region was
    ///    live) and replayed through the real activation path — the
    ///    legacy install plus the live application of the prior
    ///    episode's captures, nothing new journaled. A PRE-snapshot
    ///    deactivation is already materialized in the snapshot's
    ///    ledger and world — never re-applied.
    /// 4. **The coherence verification** — the B3 reconcile with the
    ///    REAL canonical-chain confirmation evidence (the re-opened
    ///    pipeline's chain walk, never an empty map) over the anchor
    ///    built from the RECOVERED SESSION STATE (the ledger's own
    ///    captured amounts; the applied claims admitted only under the
    ///    per-NPC credits conservation): every actionable journal
    ///    envelope suppressed by the session's materialization or the
    ///    canonical evidence — anything else is a claim the verified
    ///    state cannot account for, the halt.
    /// 5. **The re-opened crossing** — a fresh pipeline over the same
    ///    journal (the captured keys seeded from the journal).
    pub fn recover(
        store_dir: &Path,
        journal_path: &Path,
        campaign: &str,
    ) -> Result<(Spine<NpcWorld>, RegionDirector, Self), TransitionError> {
        Self::recover_at(
            &StoreLocation::Directory(store_dir.to_path_buf()),
            journal_path,
            campaign,
        )
    }
}

/// (FA-07X) The join's derived inputs: the founding identity and the
/// installed binding — the two facts BOTH crossing opens resolve
/// (each through its own trusted derivation) before the join
/// consumes them.
struct JoinFacts {
    founding: Hash,
    installed: Option<(Hash, JournalRootBinding)>,
}

impl<S: MediumSource> SessionCrossing<S> {
    /// The provider-aware constructor (PP-B1's integration seam,
    /// source-generalized at PP-B4 checkpoint 1): the same
    /// founding-and-joining semantics over the explicit medium
    /// source — the legacy store location (the file root or the
    /// SQLite campaign database) or a future injected source.
    /// **No silent selection ever occurs**: a database at a
    /// fresh path is unfounded until the founding append runs (the
    /// same first-open semantics as the file medium); an existing
    /// campaign at the location is joined, never re-founded.
    /// (F4 §6) THE ENTRY-POINT CLOSURE: an already-BOUND canonical
    /// campaign joins only through its bound journal — the supplied
    /// journal must be the binding's pointer-resolved ACTIVE
    /// generation with the exact bound identities (a foreign,
    /// legacy, stale, or incorrect-root journal refuses before any
    /// authoritative progression or rotation), the crossing's
    /// journal root is the BINDING's authoritative root, and a
    /// supplied campaign name must agree with the existing
    /// founding's persisted identity. A legacy (unbound) campaign
    /// keeps the accepted behavior; the trusted bound
    /// bootstrap/recovery remains the authorized path for bound
    /// campaigns.
    pub fn open_at(source: &S, journal: T1Journal, campaign: &str) -> Result<Self, PipelineError> {
        Self::open_at_with_root_policy(source, journal, campaign, &RootPolicy::AuthoritativeRoot)
    }

    /// (PERSIST-02) The root-policy-aware core of [`Self::open_at`]:
    /// the ordinary entry delegates with the authoritative-root
    /// policy (the preserved guard); the isolated resolver's recovery
    /// delegates with the isolated-copy policy. Everything else is
    /// the unchanged join semantics.
    fn open_at_with_root_policy(
        source: &S,
        journal: T1Journal,
        campaign: &str,
        root_policy: &RootPolicy<'_>,
    ) -> Result<Self, PipelineError> {
        let mut medium = source.open_medium()?;
        if medium.head()?.is_none() {
            // The founding record is the application's setup act; on a
            // fresh single-writer session the append must accept —
            // anything else surfaces typed for investigation.
            let founding = RevisionRecord::founding(AuthorityMode::Standalone, campaign, 0);
            match medium.append(&founding, &[], None)? {
                AppendOutcome::Accepted { .. } => {}
                _ => return Err(PipelineError::UnfoundedMedium),
            }
        }
        // (F4 §6) THE ENTRY-POINT CLOSURE: the campaign's canonical
        // founding and installed binding are verified BEFORE the
        // pipeline joins the caller's journal — the supplied campaign
        // name must agree with the existing founding's persisted
        // identity, and a bound campaign accepts only its own bound
        // active journal.
        let founding = engine_persist::reclaim::founding_identity_medium(&mut medium)?;
        let installed =
            engine_persist::reclaim::find_installed_journal_root_binding(&mut medium, &founding)?;
        Self::join_and_construct(
            source,
            medium,
            journal,
            campaign,
            root_policy,
            JoinFacts {
                founding,
                installed,
            },
            None,
        )
    }

    /// (FA-07X) The join core both crossing opens share: the
    /// founding record's re-read and campaign check, the installed
    /// binding's root-policy guards and bound scan, and the pipeline
    /// assembly. `index` names the walk-proven facts the RECOVERY's
    /// open supplies (the flat path — the pipeline's verifier
    /// collection rides the index under its head-drift guard);
    /// `None` keeps the verifier's own session-open walk (the
    /// ordinary constructor's shape).
    fn join_and_construct(
        source: &S,
        mut medium: S::Medium,
        journal: T1Journal,
        campaign: &str,
        root_policy: &RootPolicy<'_>,
        facts: JoinFacts,
        index: Option<&engine_persist::walk_index::WalkIndex>,
    ) -> Result<Self, PipelineError> {
        let founding_record = medium.read_record(&facts.founding)?;
        match &founding_record.kind {
            engine_persist::record::RecordKind::Founding { campaign_id, .. }
                if campaign_id == campaign => {}
            engine_persist::record::RecordKind::Founding { .. } => {
                return Err(PipelineError::Medium(MediumError::Chain {
                    rule: "journal-root/campaign-mismatch",
                }));
            }
            _ => {
                return Err(PipelineError::Medium(MediumError::Chain {
                    rule: "journal-root/founding-not-root",
                }));
            }
        }
        let journal_root = match facts.installed {
            Some((_id, binding)) => match root_policy {
                RootPolicy::AuthoritativeRoot => {
                    // THE BOUND JOIN: the supplied journal must be the
                    // binding's pointer-resolved ACTIVE generation, its
                    // bound identities verified — never a foreign,
                    // legacy, or stale journal. (FA-20) The resolved
                    // active path may carry the BINDING's stored
                    // spelling while the supplied journal carries the
                    // caller's — the two spellings of ONE location
                    // compare through the descriptor equivalence, and
                    // a genuinely foreign journal (a different file,
                    // whatever spelling) still refuses: the pointer's
                    // resolved target and the supplied path must be
                    // equivalent descriptors, not merely both
                    // well-formed.
                    let root = std::path::PathBuf::from(binding.location.clone());
                    let active = active_journal_path(&root)?;
                    // (The re-review's lossy-join corrective) The
                    // spelling equivalence derives through the
                    // REPRESENTABLE descriptors — a LOSSY comparison
                    // here would admit the FA-21 collision class at
                    // this site (a non-UTF-8 twin of a U+FFFD-bearing
                    // active path compares equal, yet the join scans
                    // the ACTIVE path and opens the SUPPLIED journal
                    // — a legacy journal at the twin would join a
                    // bound campaign). A non-UTF-8 native path
                    // refuses TYPED at the derivation, never
                    // compares.
                    let supplied_descriptor =
                        JournalRootBinding::location_descriptor(journal.path()).map_err(|_| {
                            MediumError::Chain {
                                rule: "journal-root/location-not-representable",
                            }
                        })?;
                    let active_descriptor = JournalRootBinding::location_descriptor(&active)
                        .map_err(|_| MediumError::Chain {
                            rule: "journal-root/location-not-representable",
                        })?;
                    if journal.path() != active
                        && !JournalRootBinding::equivalent_location_descriptors(
                            &supplied_descriptor,
                            &active_descriptor,
                        )
                    {
                        return Err(PipelineError::Medium(MediumError::Chain {
                            rule: "journal-root/foreign-journal",
                        }));
                    }
                    engine_persist::journal::scan_bound_file(
                        &active,
                        &binding.founding,
                        &binding.root_id,
                    )
                    .map_err(PipelineError::Journal)?;
                    // The crossing's journal root is the BINDING's
                    // authoritative root — the single location the
                    // rotation pointer and the recovery resolve from.
                    root
                }
                RootPolicy::IsolatedCopy {
                    founding: expected_founding,
                    root_id: expected_root_id,
                } => {
                    // (PERSIST-02) THE ISOLATED-COPY JOIN: the supplied
                    // journal is a COPY at a path the binding never
                    // named (a backup verification's scratch, or an
                    // explicitly restored set) — the location-equality
                    // guard is suspended for this join ONLY, and
                    // exactly because the caller supplied the copy's
                    // EXPECTED PROVENANCE first: the installed
                    // binding's founding and root identity must equal
                    // it (a foreign or mixed-time copy refuses), and
                    // the journal still passes the SAME
                    // identity-checked bound scan (a legacy, foreign,
                    // or corrupt header refuses). The binding is NEVER
                    // rewritten here — the copy's chain keeps naming
                    // its logical root, so a restart at the copy's
                    // path through the ORDINARY recovery still
                    // refuses (the location-mismatch guard below);
                    // this join recovers, it never rebinds.
                    if binding.founding != **expected_founding
                        || binding.root_id != **expected_root_id
                    {
                        return Err(PipelineError::Medium(MediumError::Chain {
                            rule: "journal-root/isolated-provenance-mismatch",
                        }));
                    }
                    engine_persist::journal::scan_bound_file(
                        journal.path(),
                        &binding.founding,
                        &binding.root_id,
                    )
                    .map_err(PipelineError::Journal)?;
                    journal.path().to_path_buf()
                }
            },
            None => {
                if !matches!(root_policy, RootPolicy::AuthoritativeRoot) {
                    // The isolated resolver is a BOUND-copy recovery:
                    // a chain with no installed binding has no
                    // provenance to validate — fail closed (the
                    // legacy arm stays the ordinary recovery's).
                    return Err(PipelineError::Medium(MediumError::Chain {
                        rule: "journal-root/isolated-no-binding",
                    }));
                }
                journal.path().to_path_buf()
            }
        };
        // (FA-07X) The pipeline: the recovery's open supplies the
        // walk index (the verifier's collection rides it under its
        // head-drift guard); the ordinary constructor keeps the
        // verifier's own session-open walk.
        let pipeline = match index {
            Some(index) => CommitPipeline::open_indexed(medium, journal, index)?,
            None => CommitPipeline::open(medium, journal)?,
        };
        Ok(Self {
            pipeline,
            source: source.clone(),
            journal_root,
            journal_authority: JournalAuthority::Healthy,
            journal_flips: 0,
            covering: None,
        })
    }

    /// (V2-W F4) THE TRUSTED BOUND BOOTSTRAP — the one operation
    /// that may establish a campaign's journal-root binding. THE
    /// JOURNAL-FIRST RECOVERABLE ORDERING (F4-R8/§7): (0) the
    /// founding identity — deterministic in the campaign name for a
    /// truly fresh campaign, discovered from the chain for an
    /// existing one; (1) the stable root ID, deterministically
    /// derived from the founding and the normalized location; (2)
    /// the durable bound-journal creation (or strict reuse) at the
    /// selected root BEFORE the founding append and any transaction
    /// — under the F4-R11 creation authority (the verified
    /// binding-absence capability; once a binding is installed no
    /// public path can create or repair the journal), adopting an
    /// existing complete residue only when it is EMPTY (F4-R12: the
    /// trusted ordering journals nothing before the binding, so
    /// committed transactions, cancellations, or an unresolved
    /// non-creation tail are foreign history, refused with the
    /// bytes preserved). Empty files, torn prefixes, legacy, foreign
    /// and conflicting headers are preserved and refused; (3) the
    /// canonical founding append (the truly fresh campaign only);
    /// (4) the canonical
    /// binding publication through the trusted in-crate admission
    /// (the CAS, the exact-duplicate recognition, the
    /// conflicting-root refusal, the Unknown reconciliation — never
    /// a false completion; the first-binding fresh-shape gate, the
    /// root-ID derivation check, the durable journal-bootstrap
    /// evidence verification, and the canonical location descriptor
    /// check, F4-R8/R13); (5) the installed agreement verified; (6)
    /// only then the authoritative pipeline. THE CRASH STATES: a
    /// re-entry with the binding ALREADY installed is the
    /// completed-bootstrap resume — the journal must EXIST and carry
    /// a COMPLETE matching bound header (a missing journal is
    /// MISSING authoritative evidence, a torn or corrupt header is
    /// DAMAGED evidence — both fail closed, never repaired, never
    /// recreated); a re-entry after the journal creation but before
    /// the founding append (the truly fresh medium) reuses the
    /// journal and proceeds; a re-entry after the founding append
    /// but before the binding publication reuses the journal and
    /// republishes (the exact-duplicate convergence). (F4-R5/§7) A
    /// LEGACY CAMPAIGN — an existing unbound chain with history
    /// beyond the founding, a founding identity disagreeing with the
    /// supplied campaign name, or a founding-only chain with NO
    /// pre-existing bound journal at the root (the state
    /// indistinguishable from a legacy campaign whose historical
    /// journal lives elsewhere) — refuses typed; nothing is
    /// migrated, no history discarded (the owner-level migration
    /// contract owns that case).
    pub fn open_bound_bootstrap(
        source: &S,
        journal_path: &Path,
        campaign: &str,
    ) -> Result<Self, TransitionError> {
        // (FA-21) THE REPRESENTABLE-ROOT REFUSAL — the FIRST thing
        // the bootstrap does, before ANY mutation (the medium is
        // not even opened): a native journal root that cannot be
        // represented as the binding's location descriptor (a
        // non-UTF-8 native spelling, or a descriptor over the
        // binding's own wire bound) refuses TYPED here. The pre-fix
        // shape created the journal and appended the founding at
        // the native path first, then the binding publication read
        // its bootstrap evidence at the LOSSY descriptor and
        // failed — a refusal after mutation, and a lossy
        // normalization that could false-match a DIFFERENT root's
        // stored descriptor (two distinct native paths sharing one
        // lossy string). One policy: the descriptor the bootstrap
        // stores is the descriptor the binding's decode round-trips.
        let location = JournalRootBinding::location_descriptor(journal_path).map_err(|error| {
            TransitionError::InstallIncompatible {
                region: 0,
                detail: unrepresentable_root_detail(&error),
            }
        })?;
        let mut medium = source.open_medium().map_err(PipelineError::Medium)?;
        let initial_head = medium.head()?;
        let fresh_campaign = initial_head.is_none();
        // (F4-R8/§7) THE JOURNAL-FIRST ORDERING: the founding record's
        // identity is DETERMINISTIC in the campaign name (the
        // standalone founding at epoch 0, no content), so the durable
        // bound journal is created (or reused) BEFORE the founding
        // append. Every crash state of the trusted bootstrap therefore
        // leaves the journal as its distinguishing durable evidence —
        // and a campaign that was NOT truly fresh at entry (an
        // existing chain) may bind only onto that PRE-EXISTING
        // evidence, never a fresh creation: the founding-only chain
        // with no journal at the root could be a legacy campaign (its
        // historical journal elsewhere, its unconfirmed work real) and
        // is refused rather than silently migrated.
        let founding = if fresh_campaign {
            RevisionRecord::founding(AuthorityMode::Standalone, campaign, 0).id()
        } else {
            let founding = engine_persist::reclaim::founding_identity_medium(&mut medium)
                .map_err(PipelineError::Medium)?;
            // (F4-R5) THE CAMPAIGN-IDENTITY AGREEMENT: the supplied
            // campaign name must agree with the canonical founding's
            // persisted campaign identity — a mismatched name never
            // opens another campaign's bound session.
            let founding_record = medium
                .read_record(&founding)
                .map_err(PipelineError::Medium)?;
            match &founding_record.kind {
                engine_persist::record::RecordKind::Founding { campaign_id, .. }
                    if campaign_id == campaign => {}
                engine_persist::record::RecordKind::Founding { .. } => {
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "journal-root/campaign-mismatch",
                    });
                }
                _ => {
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "journal-root/founding-not-root",
                    });
                }
            }
            founding
        };
        let root_id = engine_persist::reclaim::journal_root_id(&founding, &location);
        let installed_binding = if fresh_campaign {
            None
        } else {
            engine_persist::reclaim::find_installed_journal_root_binding(&mut medium, &founding)
                .map_err(PipelineError::Medium)?
        };
        if let Some((_id, installed)) = &installed_binding {
            // THE BINDING-FIRST RE-ENTRY: an already-bound campaign
            // resumes only on the EXACT bound root with the journal
            // present and COMPLETE (a torn or corrupt header is
            // damaged evidence, never repaired here — F4-R9).
            // (FA-20 backward compatibility, the re-review's fix) A
            // pre-equivalence Windows binding may store the VERBATIM
            // spelling's location AND the root id derived from it —
            // the location equivalence above accepts the spelling,
            // and the session then ADOPTS the INSTALLED root id (the
            // write-once binding is the authority for its own
            // identities, exactly as the recovery does), with the
            // re-derivation kept as the conflict check: the stored
            // id must equal the id derived from EITHER equivalent
            // spelling, never an arbitrary value.
            let verbatim_root_id =
                engine_persist::reclaim::journal_root_id(&founding, &installed.location);
            if (installed.root_id != root_id && installed.root_id != verbatim_root_id)
                || !JournalRootBinding::equivalent_location_descriptors(
                    &installed.location,
                    &location,
                )
            {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "journal-root/binding-conflict",
                });
            }
            let bound_root_id = installed.root_id;
            let active = engine_persist::active_journal_path(journal_path)
                .map_err(PipelineError::Journal)?;
            engine_persist::journal::scan_bound_file(&active, &founding, &bound_root_id).map_err(
                |error| TransitionError::InstallIncompatible {
                    region: 0,
                    detail: match &error {
                        engine_persist::JournalError::Io { source, .. }
                            if source.kind() == std::io::ErrorKind::NotFound =>
                        {
                            "journal-root/missing-journal"
                        }
                        _ => "journal-root/active-corrupt",
                    },
                },
            )?;
            let journal = T1Journal::open_bound(&active, &founding, &bound_root_id)
                .map_err(PipelineError::Journal)?;
            return Self::finish_bound_open(source, medium, journal, journal_path);
        }
        // (F4-R5) THE LEGACY-UNBOUND REFUSAL: an existing campaign
        // with history beyond the founding — a legacy lineage, its
        // historical journal real — never acquires a bound journal
        // through this path (the no-automatic-migration rule; the
        // historical journal is preserved and untouched). The
        // founding-head shape proceeds to the §7 evidence rule below.
        if !fresh_campaign && medium.head()? != Some(founding) {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "journal-root/legacy-unbound",
            });
        }
        // (§7) THE NON-FRESH REUSE-ONLY RULE: a campaign that was not
        // truly fresh at entry may bind ONLY onto the interrupted
        // bootstrap's durable residue — the bound journal already
        // existing at the root. A fresh creation over an existing
        // founding-only chain could be a legacy campaign being
        // silently re-rooted (its unconfirmed historical journal
        // discarded); the owner-level migration contract owns that
        // case, never this path.
        if !fresh_campaign && !journal_path.exists() {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "journal-root/missing-bootstrap-evidence",
            });
        }
        // (F4-R12) THE RESIDUE CLASSIFICATION — BEFORE the
        // founding append and the journal-root binding publication:
        // an existing journal at the root is adoptable as
        // interrupted-bootstrap residue ONLY when it matches the
        // expected identities and carries NO authoritative history —
        // the trusted bootstrap's ordering journals nothing before
        // the binding, so committed transactions, cancellations, or
        // an unresolved non-creation tail are FOREIGN history,
        // refused with the bytes preserved (never silently adopted
        // as a fresh campaign's authoritative root, never
        // truncated). A legacy, foreign, or corrupt header refuses
        // the same way; and (Option B) an existing empty file or a
        // torn creation prefix is PRESERVED and refused (the
        // conservative ambiguous-recovery policy — the automatic
        // repair is prohibited).
        if journal_path.exists() {
            // A live creator holds the sidecar from before file creation
            // through header and binding publication. Only lock an existing
            // root here: creating a sidecar for an absent file would itself
            // look like prior journal life. Release before the creation call,
            // which takes the gate and revalidates admission under its lock.
            let _guard = engine_persist::journal::hold_publication_lock(journal_path)
                .map_err(PipelineError::Journal)?;
            if medium.head()? != initial_head {
                return Err(MediumError::Contention {
                    detail: "campaign advanced during bootstrap, retry with the current binding"
                        .into(),
                }
                .into());
            }
            // Read only the bound header prefix; the full journal is not needed
            // for the header check (the scan below is a separate full read).
            let bound_header_len =
                engine_persist::journal::bound_header_bytes(&founding, &root_id).len();
            let residue_bytes =
                engine_persist::journal::read_prefix(journal_path, bound_header_len).map_err(
                    |_error| TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "journal-root/residue-unreadable",
                    },
                )?;
            match engine_persist::journal::read_bound_header(&residue_bytes, &founding, &root_id) {
                Err(_error) => {
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "journal-root/residue-invalid",
                    });
                }
                Ok(engine_persist::journal::BoundHeaderState::Matching { .. }) => {
                    let scan =
                        engine_persist::journal::scan_bound_file(journal_path, &founding, &root_id)
                            .map_err(|_error| TransitionError::InstallIncompatible {
                                region: 0,
                                detail: "journal-root/residue-invalid",
                            })?;
                    if !scan.committed.is_empty()
                        || !scan.cancellations.is_empty()
                        || scan.tail != TailState::Clean
                    {
                        return Err(TransitionError::InstallIncompatible {
                            region: 0,
                            detail: "journal-root/residue-history",
                        });
                    }
                }
                Ok(engine_persist::journal::BoundHeaderState::Fresh) => {
                    // (Option B) An existing zero-byte file is
                    // preserved — never treated as a fresh creation.
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "journal-root/residue-empty",
                    });
                }
                Ok(engine_persist::journal::BoundHeaderState::TornCreation { .. }) => {
                    // (Option B) THE CONSERVATIVE AMBIGUOUS-RECOVERY
                    // POLICY (the owner's selection): the automatic
                    // repair of a torn creation prefix is prohibited —
                    // the evidence is preserved and the bootstrap
                    // refuses (a separately authorized recovery
                    // operation applies; not implemented in this
                    // checkpoint).
                    return Err(TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "journal-root/residue-torn",
                    });
                }
            }
        }
        // (F4-R11/R11-A) THE SINGLE CREATION OPERATION: the current
        // canonical lifecycle verification (the authenticated
        // binding absence, at this moment, against THIS campaign's
        // own medium — failures propagate; an installed binding
        // refuses) and the creation/repair happen indivisibly in one
        // call. No detachable authority exists anywhere in the API;
        // the authorized root location and root ID are derived
        // within the operation from this call's founding and journal
        // root; and a missing journal is created only at a root
        // showing no prior journal life (the unrelated-empty-medium
        // aim at an established root refuses).
        let journal = engine_persist::reclaim::create_campaign_bound_journal(
            &mut medium,
            journal_path,
            &founding,
        )
        .map_err(|error| match error {
            engine_persist::reclaim::BoundCreationError::Medium(error) => {
                PipelineError::Medium(error).into()
            }
            engine_persist::reclaim::BoundCreationError::Journal(error) => {
                PipelineError::Journal(error).into()
            }
            // (BLOCKER 3b) The unrepresentable root surfaces as the
            // binding-incompatibility refusal the crossing's
            // vocabulary carries for exactly this class (the
            // bootstrap's own descriptor check normally precedes it;
            // this arm keeps the direct creation API honest on its
            // own).
            engine_persist::reclaim::BoundCreationError::UnrepresentableRoot { .. } => {
                TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "journal-root/location-unrepresentable",
                }
            }
        })?;
        // (1) The canonical founding append — the truly fresh
        // campaign only (an existing chain already carries it).
        if fresh_campaign {
            let founding_record = RevisionRecord::founding(AuthorityMode::Standalone, campaign, 0);
            match medium.append(&founding_record, &[], None)? {
                AppendOutcome::Accepted { .. } => {}
                _ => return Err(PipelineError::UnfoundedMedium.into()),
            }
        }
        // (4) The canonical binding publication (the trusted
        // admission's own CAS/duplicate/conflict/Unknown discipline,
        // the fresh-shape gate, the root-ID derivation check, and the
        // durable journal-bootstrap evidence verification (F4-R8);
        // the re-entry after a crash-between converges through the
        // exact-duplicate recognition).
        let tick = medium
            .head()?
            .and_then(|head| medium.read_record(&head).ok())
            .map(|record| record.tick.saturating_add(1))
            .unwrap_or(1);
        let (_binding_id, outcome) = engine_persist::reclaim::publish_journal_root_binding(
            &mut medium,
            &founding,
            &root_id,
            &location,
            tick,
        )
        .map_err(PipelineError::Medium)?;
        // (5) The installed agreement verified (the admission's
        // outcome is the acknowledgment; the discovery re-reads the
        // canonical installation).
        let (verified_id, verified) =
            engine_persist::reclaim::find_installed_journal_root_binding(&mut medium, &founding)
                .map_err(PipelineError::Medium)?
                .ok_or(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "journal-root/bootstrap-unresolved",
                })?;
        if verified.root_id != root_id
            || verified.location != location
            || !matches!(
                outcome,
                engine_persist::reclaim::JournalRootBindingOutcome::Accepted { id } if id == verified_id
            ) && !matches!(
                outcome,
                engine_persist::reclaim::JournalRootBindingOutcome::DuplicateVerified { id } if id == verified_id
            ) && !matches!(
                outcome,
                engine_persist::reclaim::JournalRootBindingOutcome::ReconciledInstalled { id } if id == verified_id
            )
        {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "journal-root/bootstrap-unresolved",
            });
        }
        // (6) Only now the authoritative pipeline.
        Self::finish_bound_open(source, medium, journal, journal_path)
    }

    /// (F4-R2/R3/R7) THE TRUSTED CROSSING-SCOPED V2 PLAN PUBLICATION —
    /// the production route. Requires the healthy journal and
    /// worker authority; verifies the exact installed canonical
    /// campaign/root binding (the capability issuance); and holds
    /// the correct serialization boundary across the obligation
    /// collection and the canonical plan append, PROVEN by the
    /// nonforgeable lifetime-bound publication permit: the
    /// crossing's OWN active-journal handle already holds the
    /// root's exclusive sidecar lock when the active IS the root
    /// (the permit borrows that held lock — no reacquisition, no
    /// same-process deadlock), and an explicitly acquired root lock
    /// (the permit issued from it) when the active is a rotated
    /// generation (the rotation holds the same lock across its
    /// flip — the publication cannot race the rotation interval).
    /// All the F1-F5, W2, and W3A gates, the duplicate-content
    /// verification, and the installed-plan immutability are inside
    /// the authorized core. NON-DESTRUCTIVE.
    pub fn publish_reclamation_plan_bound(
        &mut self,
        mk: &engine_persist::Hash,
        ledger_byte_limit: u64,
        tick: u64,
    ) -> Result<
        (
            engine_persist::Hash,
            engine_persist::reclaim::PlanPublicationOutcome,
        ),
        TransitionError,
    > {
        self.assert_journal_authority()?;
        let mut medium = self.source.open_medium().map_err(PipelineError::Medium)?;
        let authority = engine_persist::reclaim::verify_bound_journal_authority(
            &mut medium,
            &self.journal_root,
        )
        .map_err(PipelineError::Medium)?;
        let active = active_journal_path(&self.journal_root).map_err(PipelineError::Journal)?;
        if active == self.journal_root {
            // THE UNROTATED NO-REACQUISITION PATH: the crossing's own
            // active-journal handle IS the root's lock holder — the
            // permit borrows it (the core verifies the path
            // agreement; a same-process second acquire would
            // deadlock, and none happens).
            let permit = self.pipeline.journal().publication_permit();
            engine_persist::reclaim::publish_reclamation_plan_authorized(
                &mut medium,
                mk,
                ledger_byte_limit,
                &authority,
                &permit,
                &self.journal_root,
                tick,
            )
        } else {
            // THE ROTATED PATH: the crossing holds only the active
            // generation's lock — the root's exclusive sidecar lock
            // is acquired explicitly across the collection and the
            // canonical append (the same boundary a concurrent
            // rotation honors).
            let guard = engine_persist::journal::hold_publication_lock(&self.journal_root)
                .map_err(PipelineError::Journal)?;
            engine_persist::reclaim::publish_reclamation_plan_authorized(
                &mut medium,
                mk,
                ledger_byte_limit,
                &authority,
                &guard.permit(),
                &self.journal_root,
                tick,
            )
        }
        .map_err(|error| TransitionError::JournalFailed(PipelineError::Medium(error)))
    }

    /// The bound opening's shared tail: the pipeline over the bound
    /// journal handle, the crossing bound to the campaign root.
    fn finish_bound_open(
        source: &S,
        medium: S::Medium,
        journal: T1Journal,
        journal_path: &Path,
    ) -> Result<Self, TransitionError> {
        let journal_root = journal_path.to_path_buf();
        let pipeline = CommitPipeline::open(medium, journal)?;
        Ok(Self {
            pipeline,
            source: source.clone(),
            journal_root,
            journal_authority: JournalAuthority::Healthy,
            journal_flips: 0,
            covering: None,
        })
    }

    /// THE AUTHORITY GUARD (the review correctives R4 + R5, composed
    /// with PP-B4 checkpoint 2's worker gate): a crossing whose
    /// rotation failed after the authoritative pointer changed — or
    /// whose pointer flip's power-loss durability remains unresolved
    /// — is explicitly unusable for further authoritative
    /// progression: no T1 write may silently continue through a
    /// journal the campaign root no longer selects, and none may
    /// precede a durably established pointer (the pre-rotation
    /// journal is a superset only of the evidence at rotation time,
    /// never of future writes to the new journal). Every mutation
    /// refuses until the durability is re-established (the R5
    /// repair) or a fresh recovery re-derives the crossing from the
    /// pointer. The medium-level `checkpoint` boundary stays usable
    /// (it never writes through the journal). And a dead or poisoned
    /// canonical-medium source (the worker instantiation's health
    /// cell, PP-B4 checkpoint 2) refuses everything closed — never a
    /// silent continuation against an uncertain canonical state.
    fn assert_journal_authority(&self) -> Result<(), TransitionError> {
        match self.journal_authority {
            JournalAuthority::Healthy => {}
            JournalAuthority::Lost => {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "rotation/authority-lost",
                });
            }
            JournalAuthority::DurabilityUnresolved => {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "rotation/pointer-durability",
                });
            }
        }
        // THE WORKER POISON GATE (PP-B4 checkpoint 2): a dead or
        // poisoned canonical-medium worker fails every authoritative
        // operation closed — journal-only deactivations included. The
        // legacy store-location instantiation is always alive (the
        // default), so its behavior is unchanged.
        if !self.source.alive() {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "worker/unavailable",
            });
        }
        Ok(())
    }

    /// The journal-pointer flip count — the capture-validity
    /// generation (PP-B4 checkpoint 3): read-only, the mutation
    /// authority is the rotation's own (private). A snapshot capture
    /// recording this value is admissible only while the crossing
    /// still reports the same value.
    pub fn journal_flip_count(&self) -> u64 {
        self.journal_flips
    }

    /// (PERSIST-03) The validated live-journal committed-identity
    /// frontier — the snapshot capture's frontier source, replacing
    /// the pre-PERSIST-03 per-capture whole-file scan.
    /// **THE EXPLICIT VALIDATION BOUNDARY** (four gates, in order):
    ///
    /// 1. **The composed authority gate** — a `Lost` (PERSIST-01's
    ///    rebind suspension) or `DurabilityUnresolved` (R5) crossing
    ///    never publishes frontier evidence: only the AUTHENTICATED
    ///    live journal is a witness source (the generation-lifetime
    ///    agreement with the rotation authority).
    /// 2. **The pointer resolution** — the campaign ROOT stays the
    ///    pointer's authoritative location (never replaced by the
    ///    resolved generation); a missing pointer resolves the root
    ///    itself (the pre-rotation behavior), and a present-but-
    ///    corrupt or missing-journal pointer fails closed exactly as
    ///    the scan did.
    /// 3. **The generation agreement** — the pipeline's live journal
    ///    must BE the pointer-selected active generation. An
    ///    externally moved pointer (a foreign rotation under a live
    ///    crossing) is a file-change this boundary REFUSES: the
    ///    pre-PERSIST-03 scan silently adopted the foreign file's
    ///    membership while the session kept writing the retired
    ///    generation — the typed refusal names the disagreement.
    /// 4. **The journal's own file-agreement check** —
    ///    [`T1Journal::committed_frontier`] serves the live state
    ///    only when the file's length equals the verified end and no
    ///    ambiguous write is outstanding; otherwise its read-only
    ///    reread reproduces the scan's truth (the required reread,
    ///    preserved and now explicit).
    ///
    /// The returned handle SHARES the generation's append-only
    /// identity segment and names a prefix — O(1) retention per
    /// capture, the full-history membership view materialized on
    /// demand.
    pub fn committed_frontier(&self) -> Result<JournalFrontier, TransitionError> {
        self.assert_authoritative()?;
        let active = active_journal_path(&self.journal_root).map_err(PipelineError::Journal)?;
        if self.pipeline.journal().path() != active.as_path() {
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "capture/generation-mismatch",
            });
        }
        self.pipeline
            .journal()
            .committed_frontier()
            .map_err(PipelineError::Journal)
            .map_err(TransitionError::JournalFailed)
    }

    /// The C1 covering track's accepted revision — the diagnostic
    /// identity of the revision carrying the current covering (None
    /// before any covering is established). Read-only, the mutation
    /// authority is the covering prerequisite's own (private); the
    /// test and introspection surface.
    #[doc(hidden)]
    pub fn covering_revision(&self) -> Option<Hash> {
        self.covering.as_ref().map(|covering| covering.revision)
    }

    /// Sets the campaign journal ROOT (crate-trusted — the
    /// orchestrated session's recovery path re-derives the crossing
    /// over the pointer-resolved ACTIVE journal, then restores the
    /// root so future rotations publish the pointer at the one
    /// authoritative location).
    pub(crate) fn set_journal_root(&mut self, root: PathBuf) {
        self.journal_root = root;
    }

    /// Seeds the C1 covering track from an ACCEPTED session-snapshot
    /// publication of the exact state `content_hash` (crate-trusted —
    /// the orchestrated session's publication completions and the
    /// snapshot publications' own accepted appends call this): the
    /// durable snapshot covers any nonempty plan prepared from that
    /// same state, and the equivalence check consults the track
    /// instead of colliding on the chain-unique content-hash
    /// idempotency key. **MONOTONIC:** a candidate qualifies only
    /// when it is chain-NEWER than the current entry — the accepted
    /// records' EPOCHS, the trustworthy chain-sequencing evidence,
    /// never a content-hash comparison — so a delayed older
    /// completion never regresses a newer accepted covering, while a
    /// genuinely newer accepted snapshot updates the entry. The first
    /// entry seeds unconditionally; unreadable ordering evidence
    /// conservatively retains the current entry (never a guessed
    /// promotion); the same record is idempotent.
    pub(crate) fn seed_covering(&mut self, content_hash: Hash, revision: Hash) {
        if let Some(current) = &self.covering {
            if current.revision == revision {
                return;
            }
            let Ok(mut medium) = self.source.open_medium() else {
                return;
            };
            let (Ok(current_epoch), Ok(candidate_epoch)) = (
                medium
                    .read_record(&current.revision)
                    .map(|record| record.epoch),
                medium.read_record(&revision).map(|record| record.epoch),
            ) else {
                return;
            };
            if candidate_epoch < current_epoch {
                return;
            }
        }
        self.covering = Some(CoveringSnapshot {
            content_hash,
            revision,
        });
    }

    /// The C1 covering track's current binding, if any (crate-trusted
    /// — the orchestrated recovery transfers the restored snapshot's
    /// covering identity onto its fresh worker-backed crossing, the
    /// same track the plain recovery's own crossing carries).
    pub(crate) fn covering_snapshot(&self) -> Option<(Hash, Hash)> {
        self.covering
            .as_ref()
            .map(|covering| (covering.content_hash, covering.revision))
    }

    /// The composed authority gate, exposed for the orchestrated
    /// session (PP-B4 checkpoint 3): the R4/R5 journal-authority
    /// states AND the worker-health admission — exactly the check
    /// every authoritative crossing operation performs.
    pub fn assert_authoritative(&self) -> Result<(), TransitionError> {
        self.assert_journal_authority()
    }

    /// The graceful lifecycle boundary (PP-B1): the ratified `TRUNCATE`
    /// checkpoint for the SQLite provider — a no-op for the file
    /// medium (its every publication already fsyncs through the
    /// nine-step contract). Typed failures, never swallowed.
    pub fn checkpoint(&mut self) -> Result<(), MediumError> {
        self.source.open_medium()?.checkpoint()
    }

    /// Reconciles the retained pending canonical attempt (PP-B4
    /// checkpoint 4's maintenance gate): an uncertain REQUIRED
    /// confirmation — a possibly-committed consequence batch whose
    /// reply was lost — resolves against the canonical chain BEFORE
    /// any maintenance compound. Installed confirms through the
    /// verified receipt (the slot clears only after it);
    /// NotInstalled leaves the retained attempt for the coherent
    /// retry; Unverifiable retains the uncertainty — never a guessed
    /// confirmation. The pipeline's own exception-safe lifecycle,
    /// exposed for the orchestrated session's maintenance path.
    pub fn reconcile_pending(&mut self) -> Result<ReconcileOutcome, TransitionError> {
        self.assert_journal_authority()?;
        self.pipeline
            .reconcile_pending()
            .map_err(TransitionError::JournalFailed)
    }

    /// Retries the retained pending canonical attempt (PP-B4
    /// checkpoint 4's close settlement, C4-F3): after a verified
    /// NotInstalled — or a stale parent — the accepted
    /// exception-safe retry path re-walks the chain (determining
    /// keys another writer may have confirmed — never re-submitted),
    /// then re-submits the remaining per-key identities at the
    /// verified head — no duplicate consequential identity. The
    /// pipeline's own lifecycle, exposed for the orchestrated
    /// session's graceful close.
    pub fn retry_pending(&mut self) -> Result<CommitOutcome, TransitionError> {
        self.assert_journal_authority()?;
        self.pipeline
            .retry_pending()
            .map_err(TransitionError::JournalFailed)
    }

    /// The six-phase transactional deactivation (§5.5.1/§5.5.2), over
    /// the real simulation state:
    ///
    /// 1. **Validate** — the region is live (a Dormant target from a
    ///    live level; the caller's presence decision).
    /// 2. **Determine** — the [`DeactivationPlan`] from read-only
    ///    sources only.
    /// 3. **Persist T1** — ONE journal transaction when crossings
    ///    were captured: the capture envelopes (one per captured NPC
    ///    — the award form, uniform `Captured` units) plus the
    ///    complete plan as the plan blob. An empty-scratch
    ///    deactivation journals nothing (the return is `None`) — the
    ///    LOD transition is purely re-derivable from the presence, so
    ///    only the crossings need durable-before-discard protection.
    /// 4. **Verify** — the receipt exists only after the journal's
    ///    fsync (the B3 contract); an ambiguous write was reconciled
    ///    by reread+verify inside the capture.
    /// 5. **Install** — the staged prepare/install bundle
    ///    (`install_deactivation`) at the same tick boundary.
    ///
    /// A pre-durable failure (phases 3–4) is a retryable soft abort —
    /// the pre-transition state stands. A phase-5 defensive failure is
    /// the fail-closed halt signal. The return is the journaled
    /// transaction's receipt, or `None` when nothing was captured.
    pub fn deactivate(
        &mut self,
        spine: &mut Spine<NpcWorld>,
        director: &mut RegionDirector,
        region: usize,
        now: Tick,
    ) -> Result<Option<CaptureReceipt>, TransitionError> {
        self.transition(spine, director, region, now, |_, _| {})
    }

    /// The durable reactivation: the captured consequences commit to
    /// credits as the LIVE APPLICATION of the already-durable
    /// captures — the B3 per-key lattice's `JournaledT1 →
    /// AppliedToLivePending` promotion, reported through
    /// `mark_applied` — followed by the legacy activation's install
    /// (exactly-once application, labeled reconstruction, resume with
    /// original identity, reclassify, promote).
    ///
    /// Nothing NEW is journaled: the captures are already durable
    /// (the deactivation's transaction), and the captured→credits
    /// transfer is re-derivable from the ledger plus this activation
    /// — the B3 pipeline's per-key model is ONE identity, ONE
    /// envelope, ONE lifecycle, so a second (movement) envelope under
    /// the capture's identity would be a conflicting reuse; the
    /// recovery instead re-drives the pending captures and a later
    /// activation re-applies them. A coherent activation refusal is
    /// the LEGACY retry semantics — nothing new was journaled, the
    /// captures stay pending and actionable in the ledger, the region
    /// safely dormant — never a durable-intent abandonment.
    pub fn activate(
        &mut self,
        spine: &mut Spine<NpcWorld>,
        director: &mut RegionDirector,
        region: usize,
        to: LodLevel,
        now: Tick,
    ) -> Result<(), TransitionError> {
        self.assert_journal_authority()?;
        // Phase 1 — validate: dormant with a checkpoint, and the
        // ledger statuses coherent (the legacy phase-0 standard — an
        // unknown key the checkpoint claims is incoherent recovery
        // state: the halt, never a silent promotion).
        if director.levels()[region] != LodLevel::Dormant {
            return Err(TransitionError::InstallIncompatible {
                region,
                detail: "activate-of-live",
            });
        }
        let state = &director.states()[region];
        let Some(checkpoint) = &state.checkpoint else {
            return Err(TransitionError::InstallIncompatible {
                region,
                detail: "checkpoint-absent",
            });
        };
        let episode = state.episode;
        let mut pending: Vec<ConsequenceId> = Vec::new();
        for entry in checkpoint.entries.iter().filter(|entry| entry.has_signal) {
            let id = ConsequenceId::new(region as u32, episode, entry.npc as u32);
            match director.ledger().status(id) {
                CaptureStatus::Pending(_) => pending.push(id),
                CaptureStatus::Applied => {}
                CaptureStatus::Unknown => {
                    return Err(TransitionError::InstallIncompatible {
                        region,
                        detail: "ledger-key-unknown",
                    });
                }
            }
        }
        // Phase 5 — install: the legacy activation (validation,
        // exactly-once application, reconstruction, resume, promote).
        // A refusal is the legacy coherent retry — the captures stay
        // pending, the region dormant.
        if director.transition_region(spine, region, to, now) && !pending.is_empty() {
            // Report the live application (the per-key promotion —
            // the pending-vs-confirmed distinction, never conflated
            // with durability; journaled keys only, after the
            // application actually happened).
            self.pipeline.mark_applied(&pending)?;
        }
        Ok(())
    }

    /// The per-key pipeline phase for one identity (the durable
    /// status surface — the gating demonstration's input).
    pub fn key_phase(&self, id: ConsequenceId) -> Option<KeyPhase> {
        self.pipeline.status(id).map(|status| status.phase)
    }

    /// Test-only (the failure matrix's seam): the six phases with the
    /// caller's gap inserted between durability (phase 4) and the
    /// install (phase 5) — the injection point for the
    /// defensive-failure regressions. Engine code never calls this.
    #[doc(hidden)]
    pub fn debug_deactivate_around_install(
        &mut self,
        spine: &mut Spine<NpcWorld>,
        director: &mut RegionDirector,
        region: usize,
        now: Tick,
        gap: impl FnOnce(&mut Spine<NpcWorld>, &mut RegionDirector),
    ) -> Result<Option<CaptureReceipt>, TransitionError> {
        self.transition(spine, director, region, now, gap)
    }

    /// The shared six-phase driver (the gap is the test seam — a
    /// no-op in production).
    fn transition(
        &mut self,
        spine: &mut Spine<NpcWorld>,
        director: &mut RegionDirector,
        region: usize,
        now: Tick,
        gap: impl FnOnce(&mut Spine<NpcWorld>, &mut RegionDirector),
    ) -> Result<Option<CaptureReceipt>, TransitionError> {
        self.assert_journal_authority()?;
        // Phase 1 — validate.
        let from = director.levels()[region];
        if from == LodLevel::Dormant {
            return Err(TransitionError::InstallIncompatible {
                region,
                detail: "deactivate-of-dormant",
            });
        }
        // Phase 2 — determine (read-only). SIM-04: the crossing
        // warms the lazily maintained class index ONCE at this
        // explicit preparation boundary — the session's first
        // crossing pays the one-time adoption (wire-invisible,
        // idempotent), and every class-keyed phase after it (the
        // plan's preparation enumeration here, the install's
        // membership validation, the staged exact-ID suspension)
        // runs through the warmed membership and the keyed lanes,
        // touching only the region's own obligations — never the
        // unrelated queues the audit's repeated enumerations and
        // sort-and-rebuild suspensions traversed.
        spine.warm_class_index();
        let class = EventClass::new(region as u16);
        let episode = director.states()[region].episode + 1;
        let collected = spine.collect_class(class);
        let plan = DeactivationPlan::prepare(region, from, episode, now, spine.world(), &collected);
        // Phase 2.5 — THE C1 COVERING PREREQUISITE (the
        // recovery-coverage checkpoint): a NONEMPTY consequential
        // plan may not journal its T1 transaction until an ACCEPTED,
        // validated session snapshot of the EXACT authoritative state
        // that plan was prepared from is durable on the chain (the
        // empty-scratch deactivation journals nothing non-re-derivable
        // and needs no covering). The plan's preparation (phase 2)
        // and the snapshot's serialization read the SAME state with
        // no authority-side mutation between — the phases are
        // single-threaded and the prerequisite is I/O-only — so the
        // binding is exact, never a frontier or tick heuristic. See
        // [`Self::establish_covering`] for the full contract.
        if !plan.captures.is_empty() {
            self.establish_covering(spine, director)?;
        }
        // The C1 crash-window seam (test-only): the hard exit AFTER
        // the covering's acceptance and BEFORE the T1 capture.
        #[cfg(feature = "crash-test-seams")]
        after_covering_seam();
        // Phases 3–4 — persist + verify: ONE journal transaction —
        // the capture envelopes plus the plan blob — SKIPPED when
        // nothing was captured: an empty-scratch deactivation has no
        // non-re-derivable content to protect (the LOD transition is
        // a pure function of the presence, so a post-crash boundary
        // re-derives it against the snapshot); only the crossings
        // are real-execution history the journal must make durable.
        // The envelopes stage in ConsequenceId-sorted order (one
        // transaction covers one region and episode, so npc order IS
        // the identity order — the journal's canonical discipline:
        // capture records land in input order and the commit's
        // identity list is written sorted, validated equal at every
        // scan).
        let receipt = if plan.captures.is_empty() {
            None
        } else {
            let plan_bytes = plan.canonical_bytes().map_err(PipelineError::Format)?;
            let mut captures = plan.captures.clone();
            captures.sort_by_key(|(npc, _)| *npc);
            for (npc, delta) in &captures {
                let envelope = capture_envelope(region, episode, *npc, *delta, now)
                    .map_err(PipelineError::Format)?;
                self.pipeline.stage(envelope)?;
            }
            Some(self.pipeline.capture(
                SourcePosition {
                    head: None,
                    tick: now.as_u64(),
                },
                DurabilityClass::DurableEligible,
                Vec::new(),
                vec![FrontierEntry {
                    region: region as u32,
                    episode,
                }],
                plan_bytes,
            )?)
        };
        // Phase 4 — verify: the receipt is post-fsync by contract.
        gap(spine, director);
        // Phase 5 — install (the staged bundle).
        install_deactivation(spine, director, &plan)?;
        Ok(receipt)
    }

    /// THE C1 COVERING PREREQUISITE (the recovery-coverage
    /// checkpoint's conservative rule): before a nonempty
    /// consequential deactivation plan journals its T1 transaction,
    /// an ACCEPTED, validated session snapshot of the EXACT
    /// authoritative state that plan was prepared from must be
    /// durable on the chain. The procedure:
    ///
    /// 1. **Serialize** the current authoritative state (the same
    ///    `save_session` machinery every publication uses).
    /// 2. **The exact-state equivalence check**: a previously
    ///    accepted covering snapshot satisfies this prerequisite only
    ///    when the current state serializes to the SAME content
    ///    identity — byte-exact, never a frontier or tick heuristic
    ///    (any mutation since — an install, a compaction, a
    ///    reclassification — produces different bytes and requires a
    ///    fresh covering).
    /// 3. **The strict roundtrip validation**: the serialized bytes
    ///    must pass `restore_session` — the same integrity contract
    ///    the recovery's final validation enforces — BEFORE
    ///    publication.
    /// 4. **Publish** through the existing canonical source (the
    ///    single I/O worker in the orchestrated instantiation; a
    ///    fresh provider handle per operation in the legacy form) —
    ///    the same CAS append every snapshot publication uses, with
    ///    the same content-hash idempotency key.
    /// 5. **Settle**: the `Accepted` outcome (the append executed,
    ///    the CAS won, the chain rules passed, the provider's actual
    ///    durability tier carried) establishes the covering; a
    ///    stale parent retries ONCE against the observed head (the
    ///    same validated bytes — the equivalence binding is the
    ///    CONTENT, not the parent); an `Unknown` outcome reconciles
    ///    under the lock — `Installed` establishes the covering,
    ///    anything else REFUSES the crossing BEFORE the T1 capture
    ///    and the destructive install, the uncertain candidate's
    ///    identity preserved in the typed refusal for the existing
    ///    reconciliation contract (the recovery's
    ///    `reconcile_unknown`, the maintenance harvest). No
    ///    unverified append is ever treated as accepted.
    ///
    /// **The state-freeze guarantee:** between the plan's
    /// preparation (phase 2) and the T1 capture (phase 3) the
    /// crossing performs only this I/O-only prerequisite — no
    /// simulation tick, no scheduling, no rotation, no maintenance
    /// can interleave (the authority thread is inside the crossing;
    /// the journal-authority guard already refuses the closed
    /// states) — so the prepared plan's preconditions remain
    /// exactly the snapshot's state. Complete event identities,
    /// allocation statistics, execution history, dependencies,
    /// region state, and consequence-ledger evidence are all inside
    /// the captured state; nothing is renumbered, fabricated, or
    /// relaxed.
    fn establish_covering(
        &mut self,
        spine: &Spine<NpcWorld>,
        director: &RegionDirector,
    ) -> Result<(), TransitionError> {
        let bytes = save_session(spine, director).map_err(PipelineError::Format)?;
        let object = StoredObject::new(bytes)?;
        let content_hash = object.hash();
        if let Some(covering) = &self.covering
            && covering.content_hash == content_hash
        {
            // The exact-state equivalence: the previously accepted
            // covering snapshot captured THIS state — the plan is
            // covered (the refused-crossing retry and the
            // shared-state cases).
            return Ok(());
        }
        // The strict roundtrip validation, BEFORE publication.
        restore_session(object.bytes()).map_err(|error| TransitionError::CoveringRefused {
            detail: format!("covering/roundtrip-validation: {error:?}"),
            candidate: None,
        })?;
        let mut medium = self.source.open_medium()?;
        let parent = medium.head()?.ok_or(PipelineError::UnfoundedMedium)?;
        let mut attempt =
            covering_append(&mut medium, &object, content_hash, parent, spine.clock())?;
        let mut candidate = attempt.candidate;
        let mut outcome = match attempt.outcome {
            Ok(outcome) => outcome,
            Err(error) => {
                return self.resolve_covering_append_error(
                    &mut medium,
                    error,
                    candidate,
                    content_hash,
                );
            }
        };
        if let AppendOutcome::RejectedStaleParent {
            observed: Some(observed),
        } = outcome
        {
            // ONE retry against the observed head — the same
            // validated bytes (the equivalence binding is the
            // content, not the parent). The retried attempt's own
            // candidate identity replaces the first's: the uncertain
            // window's reconciliation must name exactly the record
            // the retry built (the observed parent, not the stale
            // one).
            attempt = covering_append(&mut medium, &object, content_hash, observed, spine.clock())?;
            candidate = attempt.candidate;
            outcome = match attempt.outcome {
                Ok(outcome) => outcome,
                Err(error) => {
                    return self.resolve_covering_append_error(
                        &mut medium,
                        error,
                        candidate,
                        content_hash,
                    );
                }
            };
        }
        let revision = match outcome {
            AppendOutcome::Accepted { id, .. } => id,
            AppendOutcome::RejectedStaleParent { .. } => {
                return Err(TransitionError::CoveringRefused {
                    detail: "covering/stale-parent".into(),
                    candidate: None,
                });
            }
            AppendOutcome::Unknown { .. } => {
                // The uncertain append: reconcile under the lock —
                // Installed establishes the covering (the candidate
                // accepted); anything else refuses the crossing with
                // the candidate's identity preserved for the existing
                // reconciliation contract. The candidate is exactly
                // the identity the append built — the same bytes, the
                // same parent — so an installed covering is never
                // misclassified as absent. A reconciliation that
                // ITSELF fails (the transport, the lock) is never
                // converted into a success or a raw escape: the
                // crossing refuses with the candidate preserved.
                let reconciliation = medium.reconcile_unknown(&candidate).map_err(|error| {
                    TransitionError::CoveringRefused {
                        detail: format!("covering/reconcile-unavailable: {error:?}"),
                        candidate: Some(candidate),
                    }
                })?;
                return match reconciliation {
                    Reconciliation::Installed { .. } => {
                        self.covering = Some(CoveringSnapshot {
                            content_hash,
                            revision: candidate,
                        });
                        Ok(())
                    }
                    Reconciliation::NotInstalled { .. } => Err(TransitionError::CoveringRefused {
                        detail: "covering/unknown-not-installed".into(),
                        candidate: Some(candidate),
                    }),
                    Reconciliation::Unverifiable { reason } => {
                        Err(TransitionError::CoveringRefused {
                            detail: format!("covering/unknown-unverifiable: {reason}"),
                            candidate: Some(candidate),
                        })
                    }
                };
            }
        };
        self.covering = Some(CoveringSnapshot {
            content_hash,
            revision,
        });
        Ok(())
    }

    /// Resolves a covering-append ERROR (never an outcome): the
    /// duplicate-idempotency-key rejection means a record keyed by
    /// THIS content may already be durable — an accepted publication
    /// of the exact state whose completion was never consumed (the
    /// unpolled optional submission). The rejection alone is never
    /// acceptance: the record is resolved against the chain — its
    /// idempotency key, its single content reference, and the strict
    /// session roundtrip over the referenced bytes — and only a
    /// fully verified record satisfies the prerequisite (the track
    /// binds to it; no second append of the same content). Any other
    /// append error propagates typed, exactly as before.
    fn resolve_covering_append_error(
        &mut self,
        medium: &mut dyn CanonicalMedium,
        error: MediumError,
        candidate: Hash,
        content_hash: Hash,
    ) -> Result<(), TransitionError> {
        if !matches!(
            &error,
            MediumError::Chain {
                rule: "duplicate-idempotency-key"
            }
        ) {
            return Err(error.into());
        }
        let refusal = |detail: String| TransitionError::CoveringRefused {
            detail,
            candidate: Some(candidate),
        };
        let mut cursor = medium
            .head()
            .map_err(|error| refusal(format!("covering/duplicate-resolution: {error:?}")))?;
        while let Some(id) = cursor {
            let record = medium
                .read_record(&id)
                .map_err(|error| refusal(format!("covering/duplicate-resolution: {error:?}")))?;
            // The EXACT admissible shape: the required covering
            // publication is a canonical SINGLE-snapshot-object record
            // — precisely one content reference, and it IS the
            // expected snapshot. A key-matched record carrying extra
            // references (a legitimate multi-object publication) is a
            // different record shape and never covering evidence,
            // however valid its objects.
            let matches = record.idempotency_key.as_deref() == Some(content_hash.as_bytes())
                && record.content_refs.len() == 1
                && record.content_refs.first() == Some(&content_hash);
            if matches {
                // The strict session roundtrip over the referenced
                // bytes: an invalid or unreadable snapshot never
                // qualifies as a covering through identity alone.
                let bytes = medium.read_object(&content_hash).map_err(|error| {
                    refusal(format!("covering/duplicate-content-unverified: {error:?}"))
                })?;
                restore_session(&bytes).map_err(|error| {
                    refusal(format!("covering/duplicate-invalid-session: {error:?}"))
                })?;
                self.covering = Some(CoveringSnapshot {
                    content_hash,
                    revision: id,
                });
                return Ok(());
            }
            cursor = record.parent;
        }
        Err(refusal("covering/duplicate-unresolved".into()))
    }

    /// Publishes the session snapshot as ONE verified content object
    /// on the campaign chain (the B2 nine-step append — atomic,
    /// chain-reachable, content-verified): a regular revision whose
    /// single content reference is the snapshot object and whose
    /// idempotency key is the snapshot's content hash. Returns the
    /// revision's identity.
    pub fn publish_snapshot(
        &mut self,
        spine: &Spine<NpcWorld>,
        director: &RegionDirector,
    ) -> Result<Hash, TransitionError> {
        self.assert_journal_authority()?;
        let bytes = save_session(spine, director).map_err(PipelineError::Format)?;
        let object = StoredObject::new(bytes)?;
        let snapshot_hash = object.hash();
        // The C1 validation provenance: this publication seeds the
        // covering track — an accepted snapshot of the exact state
        // covers any nonempty plan prepared from it — so the bytes
        // must pass the SAME strict session roundtrip the covering
        // prerequisite demands, BEFORE publication (an invalid
        // serialization never becomes covering evidence).
        restore_session(object.bytes()).map_err(|error| TransitionError::CoveringRefused {
            detail: format!("covering/publication-validation: {error:?}"),
            candidate: None,
        })?;
        // A fresh medium handle (each provider's coordination is
        // per-operation; the pipeline's own handle is idle between its
        // operations).
        let mut medium = self.source.open_medium()?;
        let head = medium.head()?.ok_or(PipelineError::UnfoundedMedium)?;
        let parent_epoch = medium.read_record(&head)?.epoch;
        // (F-14, A's routed residual — the construction-boundary
        // guard): the parent epoch is provider-read — an epoch at
        // u64::MAX has no representable successor, and the typed
        // refusal precedes the constructor (the medium's append-side
        // checked linkage is the second layer).
        parent_epoch
            .checked_add(1)
            .ok_or(PipelineError::Medium(MediumError::Chain {
                rule: "epoch-regression",
            }))?;
        let record = RevisionRecord::regular(head, parent_epoch, spine.clock().as_u64())
            .with_idempotency_key(snapshot_hash.as_bytes().to_vec())
            .with_content_refs(vec![snapshot_hash]);
        match medium.append(&record, std::slice::from_ref(&object), Some(head))? {
            AppendOutcome::Accepted { id, .. } => {
                // The publication seeds the C1 covering track: an
                // accepted snapshot of THIS exact state covers any
                // nonempty plan prepared from it (the equivalence
                // check consults the track) — through the MONOTONIC
                // seed (the accepted record is the chain's new head,
                // so the ordering check passes by construction).
                self.seed_covering(snapshot_hash, id);
                Ok(id)
            }
            _ => Err(PipelineError::UnfoundedMedium.into()),
        }
    }

    /// The explicit, versioned session compaction (PP-B2 — the GO's
    /// §2/§3 composition): the consequence-lane summarization under
    /// the ratified eligibility rule, plus the spine-history cut, as
    /// ONE explicit operation — never a silent default, never
    /// automatic on the existing paths (the pipeline-free and
    /// crossing lifecycles publish full fidelity unless the operator
    /// compacts). The subsequent [`Self::publish_snapshot`] takes the
    /// `spine-history/2` form through the spine's own save dispatch.
    ///
    /// **The lane eligibility** (per region, the contiguous ascending
    /// episode prefix): an episode is summarizable iff NONE of its
    /// identities is pending (pending captures are referenced — the
    /// dormant region's outstanding held obligations and the T1
    /// intent) and EVERY applied identity of it is canonically
    /// confirmed (the chain's per-key evidence — `is_confirmed`).
    /// Identities fully materialized and confirmed are unreferenced
    /// by definition; the retained lanes keep everything an
    /// outstanding reference can reach. The boundary is monotonic
    /// across successive compactions.
    ///
    /// **The spine cut**: `retain_tail` ledger records stay verbatim;
    /// the prefix is summarized into the authenticated SHA-256 chain
    /// (see [`Spine::compact`]).
    ///
    /// **The failure atomicity** (the review corrective): a REJECTED
    /// compound compaction leaves both session components unchanged.
    /// The spine-window preflight (phase 0) decides the compound's own
    /// typed refusals read-only, BEFORE the lane summarization can
    /// mutate anything; the lane summarization itself is
    /// all-or-nothing (its coherence refusals precede every mutation,
    /// and its arithmetic refusals fire on local state only); and
    /// after the preflight passes, the spine cut cannot refuse — so
    /// no error path observes a partially compacted session.
    pub fn compact_session(
        &mut self,
        spine: &mut Spine<NpcWorld>,
        director: &mut RegionDirector,
        retain_tail: u64,
    ) -> Result<SessionCompaction, TransitionError> {
        self.assert_journal_authority()?;
        // Phase 0 — the spine-window preflight: the compound's typed
        // refusals for a degenerate window are decided BEFORE any
        // session component mutates (the lane summarization must
        // never run only for a rejected spine cut to strand a
        // half-compacted session). The check is read-only (the
        // ledger length), its conditions are exactly [`Spine::compact`]'s
        // own, and after it passes the phase-3 cut cannot refuse —
        // nothing between here and there touches the spine.
        let ledger_len = spine.ledger_retained().len() as u64;
        if retain_tail > ledger_len {
            return Err(TransitionError::Compaction(
                CompactionError::RetainExceedsLedger {
                    ledger_len,
                    retain: retain_tail,
                },
            ));
        }
        if ledger_len - retain_tail == 0 {
            return Err(TransitionError::Compaction(
                CompactionError::NothingToSummarize {
                    ledger_len,
                    retain: retain_tail,
                },
            ));
        }
        // Phase 1 — the lane eligibility walk.
        let mut boundary = director
            .ledger()
            .summarized()
            .map(|summary| summary.boundary)
            .unwrap_or([0; REGION_COUNT]);
        for (region, slot) in boundary.iter_mut().enumerate() {
            let mut pending_episodes: BTreeSet<u64> = BTreeSet::new();
            let mut applied_by_episode: BTreeMap<u64, Vec<ConsequenceId>> = BTreeMap::new();
            for (id, _) in director.ledger().pending_entries() {
                if id.region as usize == region {
                    pending_episodes.insert(id.episode);
                }
            }
            for (id, _) in director.ledger().applied_entries() {
                if id.region as usize == region && id.episode > *slot {
                    applied_by_episode.entry(id.episode).or_default().push(id);
                }
            }
            for (episode, ids) in applied_by_episode {
                if pending_episodes.contains(&episode) {
                    break;
                }
                if ids.iter().all(|id| self.pipeline.is_confirmed(*id)) {
                    *slot = episode;
                } else {
                    break;
                }
            }
        }
        // Phase 2 — the lane summarization (the prunes into the
        // conservation aggregates; the typed refusals are the
        // state-incompatibility class — the eligibility verification
        // above makes them unreachable in coherent states, and a
        // refusal here is the fail-closed signal, never a silent
        // strand).
        let (summarized_identities, summarized_amount) = director
            .summarize_lanes(boundary)
            .map_err(|error| match error {
                LaneSummaryError::BoundaryRegression { region, .. } => {
                    TransitionError::InstallIncompatible {
                        region,
                        detail: "lane-boundary-regression",
                    }
                }
                LaneSummaryError::RetainedBelowBoundary { id } => {
                    TransitionError::InstallIncompatible {
                        region: id.region as usize,
                        detail: "lane-retained-below-boundary",
                    }
                }
                LaneSummaryError::TotalsOverflow => TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "lane-totals-overflow",
                },
            })?;
        // Phase 3 — the spine history cut (the explicit versioned
        // operation; typed refusals for a degenerate window).
        let history = spine
            .compact(retain_tail)
            .map_err(TransitionError::Compaction)?;
        Ok(SessionCompaction {
            history,
            lane_boundary: boundary,
            summarized_identities,
            summarized_amount,
        })
    }

    /// The explicit T1 journal rotation (PP-B3, D-PP-4's §4.4
    /// survival rules, the conservative form) over the live
    /// single-writer session: each committed transaction is
    /// classified against the CHAIN-VERIFIED anchor — the newest
    /// session snapshot's lane-summary boundary (never the caller's
    /// unpublished in-memory state) — and the chain-derived
    /// confirmed set. A transaction retires only when it is canceled
    /// (inert by construction) or when EVERY one of its consequential
    /// identities is canonically confirmed AND subsumed below the
    /// verified anchor's lane boundary (materialized-and-confirmed-
    /// subsumed, the §4.4 retirement rule); everything else survives
    /// — the outstanding unconfirmed work, the plans, and the
    /// confirmed-but-unmaterialized captures (their episodes sit
    /// above the boundary until the reactivation materializes them).
    /// The surviving set is written to a fresh re-anchored journal
    /// (the mechanism's own scan verification and atomic pointer
    /// flip), and this crossing's pipeline reopens over the new
    /// journal (the keys reseeded from it, the confirmed set
    /// re-derived from the chain; the staged in-memory accrual is
    /// honestly lost, P0-5). The legacy journal is retained on disk,
    /// untouched, until the reclamation boundary. The synchronous
    /// single-writer discipline closes the swap/flip window — no
    /// append can interleave.
    pub fn rotate_journal(&mut self) -> Result<JournalRotation, TransitionError> {
        self.assert_journal_authority()?;
        // (THE AUTHENTICATED RETENTION) The rotation's subsumption
        // boundary is derived IN-CRATE by the session-bound entry —
        // from the newest canonical session snapshot (the same
        // HEAD-descent selection rule as the recovery), hash-verified,
        // version-checked, and strictly decoded through the shared
        // session-anchor module. No boundary is computed or supplied
        // here; the crossing and the entry share ONE retirement
        // algorithm.
        // (F4-R11-B) THE SESSION-BOUND ROTATION ENTRY: the bound
        // identities are PROBED in-crate through the pipeline's own
        // medium (never caller-supplied — a bound root can never
        // take the legacy arm, a legacy root never the bound arm),
        // and the retention classification is DERIVED from the
        // pipeline's own journal (the live active-journal handle —
        // the lock ownership covers the transition) and confirmed
        // set (§4.4: retire iff canceled, or actionable with every
        // identity confirmed AND subsumed below the verified
        // anchor's boundary — the boundary is the trusted session's
        // chain-verified claim). No caller-invented retention
        // evidence exists anywhere in the API; the raw wrappers are
        // crate-private.
        let rotation =
            rotate_session_journal(&mut self.pipeline, &self.journal_root).map_err(|error| {
                match error {
                    engine_persist::SessionRotationError::Medium(error)
                    | engine_persist::SessionRotationError::Anchor(
                        engine_persist::session_anchor::AnchorError::Medium(error),
                    ) => PipelineError::Medium(error).into(),
                    engine_persist::SessionRotationError::Journal(error) => {
                        PipelineError::Journal(error).into()
                    }
                    engine_persist::SessionRotationError::Anchor(
                        engine_persist::session_anchor::AnchorError::NoAnchor,
                    ) => TransitionError::InstallIncompatible {
                        region: 0,
                        detail: "journal-rotation/no-anchor",
                    },
                    engine_persist::SessionRotationError::Anchor(
                        engine_persist::session_anchor::AnchorError::UnsupportedSnapshotVersion,
                    ) => TransitionError::CorruptSnapshot("snapshot-version-unsupported"),
                    engine_persist::SessionRotationError::Anchor(
                        engine_persist::session_anchor::AnchorError::CorruptSnapshot,
                    ) => TransitionError::CorruptSnapshot("anchor-decode-failed"),
                }
            })?;
        // THE CAPTURE-VALIDITY GENERATION (PP-B4 checkpoint 3, the F1
        // preflight): the mechanism returned Ok — the pointer FLIPPED —
        // so every snapshot capture taken before this instant is
        // invalidated, EVEN IF the durability is unresolved or the
        // rebuild fails (the R5 repair never un-flips the pointer; a
        // pre-flip capture must never become admissible again). A
        // pre-flip mechanism failure leaves the counter untouched (the
        // pointer never moved; earlier captures remain valid).
        self.journal_flips += 1;
        // THE DURABILITY GATE (the review corrective R5): the
        // pointer flip succeeded (the live authority IS the new
        // journal), but an UNRESOLVED durability is never a durably
        // completed transition — the crossing fails closed (no
        // further authoritative T1 writes: the pre-rotation journal
        // is a superset only of the evidence existing at rotation
        // time, never of future writes to the new journal) until
        // the durability is re-established (the R5 repair) or a
        // verified recovery repairs it.
        if let PointerDurability::Unresolved { .. } = rotation.pointer_durability {
            self.journal_authority = JournalAuthority::DurabilityUnresolved;
            return Err(TransitionError::InstallIncompatible {
                region: 0,
                detail: "rotation/pointer-durability",
            });
        }
        // (PERSIST-01) THE REBIND SUSPENSION: the flip is durably
        // established — the live authority IS the new journal — but
        // this crossing still holds the RETIRED generation's pipeline
        // and journal handle. From this instant until the ENTIRE
        // provider probe and pipeline replacement succeed, the
        // crossing refuses writes: a transient reopen or read failure
        // anywhere in the rebind must never return a healthy writer
        // over a generation the campaign root no longer selects (the
        // mutation gate would admit work future recovery skips).
        // Healthy authority is restored in exactly ONE place — the
        // success branch after the full probe AND the replacement —
        // and every failure between leaves the R4-lost state (only a
        // fresh recovery repairs it), exactly like the swap failure.
        self.journal_authority = JournalAuthority::Lost;
        // (F4-R1) THE REBUILD'S BOUND IDENTITIES: the crossing's own
        // post-flip probe (the same chain-verified pair the
        // session-bound entry used for the arm selection — the
        // rebuild opens the successor through the bound form when
        // the campaign is bound). The authority is already suspended:
        // every `?` below returns with the fail-closed state in
        // force — never a healthy writer on the retired journal.
        let bound_identities = {
            if rebind_probe_fault(1) {
                return Err(TransitionError::JournalFailed(PipelineError::Medium(
                    MediumError::Io {
                        op: "rotation rebind reopen (injected fault)",
                        path: self.journal_root.display().to_string(),
                        source: std::io::Error::other("injected rebind reopen failure"),
                    },
                )));
            }
            let mut probe = self.source.open_medium().map_err(PipelineError::Medium)?;
            if rebind_probe_fault(2) {
                return Err(TransitionError::JournalFailed(PipelineError::Medium(
                    MediumError::Io {
                        op: "rotation rebind founding (injected fault)",
                        path: self.journal_root.display().to_string(),
                        source: std::io::Error::other("injected rebind founding failure"),
                    },
                )));
            }
            let founding = engine_persist::reclaim::founding_identity_medium(&mut probe)
                .map_err(PipelineError::Medium)?;
            if rebind_probe_fault(3) {
                return Err(TransitionError::JournalFailed(PipelineError::Medium(
                    MediumError::Io {
                        op: "rotation rebind binding (injected fault)",
                        path: self.journal_root.display().to_string(),
                        source: std::io::Error::other("injected rebind binding failure"),
                    },
                )));
            }
            engine_persist::reclaim::find_installed_journal_root_binding(&mut probe, &founding)
                .map_err(PipelineError::Medium)?
                .map(|(_id, binding)| (binding.founding, binding.root_id))
        };
        // THE SWAP: this crossing's pipeline reopens over the new
        // journal — the keys reseeded from it, the confirmed set
        // re-derived from the chain. THE POST-FLIP FAILURE RULE
        // (the review corrective R4, extended by PERSIST-01 over the
        // rebind probes): the pointer now names the new journal, so
        // a failure anywhere between the flip and the completed
        // replacement must NEVER return control to an operational
        // stale-journal writer — the crossing is explicitly unusable
        // for further authoritative progression (every mutation
        // refuses) until a fresh recovery re-derives it from the
        // pointer. The suspension is already in force; a failure
        // here simply keeps it.
        self.rebuild_pipeline_after_rotation(
            &rotation.new_path,
            bound_identities.as_ref().map(|(f, r)| (f, r)),
        )?;
        // (PERSIST-01) THE SINGLE RESTORE: the ENTIRE provider probe
        // and the pipeline replacement succeeded — the crossing again
        // holds exactly the journal the campaign root selects, and
        // authoritative progression reopens.
        self.journal_authority = JournalAuthority::Healthy;
        Ok(rotation)
    }

    /// THE R5 REPAIR: re-establish the pointer's power-loss
    /// durability (the directory sync) and, with it proven, rebuild
    /// this crossing's pipeline over the pointer-resolved
    /// authoritative journal — the crossing reopens for
    /// authoritative progression. Valid only in the
    /// durability-unresolved state (idempotent when healthy; the
    /// R4-lost state is unrecoverable in-process); a re-sync failure
    /// leaves the fail-closed state intact; a rebuild failure
    /// escalates to the R4 authority-lost state.
    pub fn reestablish_pointer_durability(&mut self) -> Result<(), TransitionError> {
        match self.journal_authority {
            JournalAuthority::Healthy => return Ok(()),
            JournalAuthority::Lost => {
                return Err(TransitionError::InstallIncompatible {
                    region: 0,
                    detail: "rotation/authority-lost",
                });
            }
            JournalAuthority::DurabilityUnresolved => {}
        }
        engine_persist::reestablish_pointer_durability(&self.journal_root)
            .map_err(PipelineError::Journal)?;
        let active = active_journal_path(&self.journal_root).map_err(PipelineError::Journal)?;
        // (F4-R10) THE AUTHORITY PROBE — ERRORS PROPAGATE, NEVER THE
        // LEGACY DOWNGRADE: the founding discovery and the installed
        // binding's read/verification failures are FAILURES, not the
        // authenticated absence of a binding. A failed probe must
        // never select the legacy journal open (`T1Journal::open`)
        // as a fallback — a bound campaign reopens through the bound
        // journal path or the repair refuses (the crossing stays in
        // its fail-closed state; `JournalAuthority::Healthy` is
        // restored only by a fully verified successful repair).
        let repair_bound = {
            let mut probe = self.source.open_medium().map_err(PipelineError::Medium)?;
            let founding = engine_persist::reclaim::founding_identity_medium(&mut probe)
                .map_err(PipelineError::Medium)?;
            engine_persist::reclaim::find_installed_journal_root_binding(&mut probe, &founding)
                .map_err(PipelineError::Medium)?
                .map(|(_id, binding)| (binding.founding, binding.root_id))
        };
        if let Err(error) = self
            .rebuild_pipeline_after_rotation(&active, repair_bound.as_ref().map(|(f, r)| (f, r)))
        {
            self.journal_authority = JournalAuthority::Lost;
            return Err(error);
        }
        self.journal_authority = JournalAuthority::Healthy;
        Ok(())
    }

    /// THE POST-FLIP SWAP (the review corrective R4): rebuild this
    /// crossing's pipeline over the rotation's new journal — called
    /// only after the authoritative pointer names it. A failure
    /// poisons the crossing (see [`SessionCrossing::rotate_journal`]).
    fn rebuild_pipeline_after_rotation(
        &mut self,
        new_path: &Path,
        bound: Option<(&engine_persist::Hash, &engine_persist::Hash)>,
    ) -> Result<(), TransitionError> {
        if ROTATION_SWAP_FAULT.load(Ordering::Relaxed) {
            return Err(TransitionError::JournalFailed(PipelineError::Medium(
                MediumError::Io {
                    op: "rotation swap (injected fault)",
                    path: new_path.display().to_string(),
                    source: std::io::Error::other("injected pipeline-rebuild failure"),
                },
            )));
        }
        let journal = match bound {
            Some((founding, root_id)) => T1Journal::open_bound(new_path, founding, root_id)
                .map_err(PipelineError::Journal)?,
            None => T1Journal::open(new_path).map_err(PipelineError::Journal)?,
        };
        let medium = self.source.open_medium().map_err(PipelineError::Medium)?;
        self.pipeline = CommitPipeline::open(medium, journal)?;
        Ok(())
    }

    /// The journal this crossing's pipeline holds (diagnostics — the
    /// rotation's swap and the recovery's pointer resolution are
    /// observable here).
    pub fn pipeline_journal_path(&self) -> &Path {
        self.pipeline.journal().path()
    }

    /// (F4 §6) The campaign's journal ROOT this crossing resolves
    /// rotations and publications from — the binding's authoritative
    /// location for a bound campaign, the supplied journal's path for
    /// a legacy one.
    pub fn journal_root_path(&self) -> &Path {
        &self.journal_root
    }

    /// The canonical re-drive: batches the actionable unconfirmed
    /// journal keys into a consequence-batch/2 revision on the chain
    /// (the pending-T1 → confirmed-canonical transition — the gating
    /// demonstration's other side).
    pub fn commit_canonical(&mut self) -> Result<CommitOutcome, TransitionError> {
        self.assert_journal_authority()?;
        Ok(self.pipeline.commit_canonical()?)
    }
}

/// Test-only (the genuine mid-install crash seam): when armed, the
/// live install hard-exits BETWEEN the spine suspension and the
/// ledger capture — some install mutations applied, the rest never
/// run — the exact §5.5.2 mid-install termination window the
/// process-kill regression drives from a real child process (exit 7;
/// the pre-install gap's convention is 6). Engine code never arms
/// this; the static is process-local, so only the child that armed
/// it dies. COMPILE-TIME ISOLATED (the RMD-03 corrective, the T2-B
/// pattern): the seam exists ONLY under the crash-test-seams
/// feature — the production build carries neither the arm nor the
/// process-exit behavior (the CI's feature-disabled artifact check
/// enforces the absence).
#[cfg(feature = "crash-test-seams")]
#[doc(hidden)]
pub static ARM_MID_INSTALL_EXIT: AtomicBool = AtomicBool::new(false);

/// The mid-install seam's exit point (see [`ARM_MID_INSTALL_EXIT`]).
#[cfg(feature = "crash-test-seams")]
fn mid_install_seam() {
    if ARM_MID_INSTALL_EXIT.load(Ordering::Relaxed) {
        std::process::exit(7);
    }
}

/// Test-only (the C1 covering-committed/T1-uncommitted crash seam,
/// the recovery-coverage checkpoint's mandatory window): when armed,
/// the crossing hard-exits AFTER the covering snapshot's acceptance
/// and BEFORE the T1 capture — the exact "after covering acceptance,
/// before T1 commit" window (exit 10, distinct from the mid-install
/// 7, the after-SK 8, and the abort seam's 9). A process death here
/// leaves the covering snapshot standing with NO journaled plan —
/// the recovery carries the pre-deactivation state through the
/// snapshot, the deactivation never happened durably. Engine code
/// never arms this; the static is process-local, so only the child
/// that armed it dies. COMPILE-TIME ISOLATED (the RMD-03
/// corrective, the T2-B pattern): the seam exists ONLY under the
/// crash-test-seams feature — the production build carries neither
/// the arm nor the process-exit behavior (the CI's
/// feature-disabled artifact check enforces the absence).
#[cfg(feature = "crash-test-seams")]
#[doc(hidden)]
pub static ARM_AFTER_COVERING_EXIT: AtomicBool = AtomicBool::new(false);

/// The after-covering seam's exit point (see
/// [`ARM_AFTER_COVERING_EXIT`]).
#[cfg(feature = "crash-test-seams")]
fn after_covering_seam() {
    if ARM_AFTER_COVERING_EXIT.load(Ordering::Relaxed) {
        std::process::exit(10);
    }
}

/// One covering-append attempt: the attempted record's identity (the
/// uncertain window's reconciliation anchor — preserved across the
/// append's own outcome OR error) and the append's result. The error
/// form carries the typed medium failure (the duplicate-idempotency
/// key rejection the prerequisite resolves against the chain — see
/// [`SessionCrossing::resolve_covering_append_error`]); the identity
/// must survive it, never be reconstructed.
struct CoveringAttempt {
    candidate: Hash,
    outcome: Result<AppendOutcome, MediumError>,
}

/// The C1 covering's single CAS append (see
/// [`SessionCrossing::establish_covering`]): the validated snapshot
/// object against the named parent — the same record construction
/// every snapshot publication uses (the content hash as the
/// idempotency key, the single content reference, the campaign
/// clock). Returns the attempted record's identity alongside the
/// outcome: the uncertain (`Unknown`) window's reconciliation is
/// BY IDENTITY, so the caller must reconcile exactly the record
/// this call built — never a reconstruction (an epoch or parent
/// mismatch would misclassify an installed covering as absent).
fn covering_append(
    medium: &mut dyn CanonicalMedium,
    object: &StoredObject,
    content_hash: Hash,
    parent: Hash,
    clock: Tick,
) -> Result<CoveringAttempt, PipelineError> {
    let parent_epoch = medium.read_record(&parent)?.epoch;
    // (F-14, A's routed residual — the construction-boundary guard):
    // the parent epoch is provider-read — an epoch at u64::MAX has
    // no representable successor, and the typed refusal precedes the
    // constructor (the medium's append-side checked linkage is the
    // second layer).
    parent_epoch
        .checked_add(1)
        .ok_or(PipelineError::Medium(MediumError::Chain {
            rule: "epoch-regression",
        }))?;
    let record = RevisionRecord::regular(parent, parent_epoch, clock.as_u64())
        .with_idempotency_key(content_hash.as_bytes().to_vec())
        .with_content_refs(vec![content_hash]);
    let candidate = record.id();
    Ok(CoveringAttempt {
        candidate,
        outcome: medium.append(&record, std::slice::from_ref(object), Some(parent)),
    })
}

/// Test-only (the genuine SK-committed/MK-uncommitted crash seam,
/// PP-B3's mandatory regression): when armed, the checkpoint
/// publication hard-exits AFTER SK commits but BEFORE MK — the exact
/// two-revision-composition boundary (exit 8, distinct from the
/// mid-install convention's 7). A process death here leaves the
/// ordinary compacted snapshot standing with NO checkpoint status
/// and NO reclaim eligibility — the recovery must find SK as an
/// ordinary publication. Engine code never arms this; the static is
/// process-local, so only the child that armed it dies.
/// COMPILE-TIME ISOLATED (the RMD-03 corrective, the T2-B pattern):
/// the seam exists ONLY under the crash-test-seams feature — the
/// production build carries neither the arm nor the process-exit
/// behavior (the CI's feature-disabled artifact check enforces the
/// absence).
#[cfg(feature = "crash-test-seams")]
#[doc(hidden)]
pub static ARM_AFTER_SK_EXIT: AtomicBool = AtomicBool::new(false);

/// The after-SK seam's exit point (see [`ARM_AFTER_SK_EXIT`]).
#[cfg(feature = "crash-test-seams")]
fn after_sk_seam() {
    if ARM_AFTER_SK_EXIT.load(Ordering::Relaxed) {
        std::process::exit(8);
    }
}

/// Test-only (the genuine audit-committed/deletes-uncommitted
/// reclamation crash seam, the review corrective F4's real-kill
/// evidence): when armed, the reclamation hard-exits AFTER the
/// audit revision is durably installed and read back verified and
/// BEFORE any Phase B deletion — the exact restart boundary (exit
/// 9, distinct from the after-SK seam's 8 and the mid-unit seam's
/// 10). A process death here leaves the audit on the chain and the
/// range intact: the re-run's pre-scan recognizes the installed
/// audit and resumes to completion. Engine code never arms this;
/// the static is process-local, so only the child that armed it
/// dies. COMPILE-TIME ISOLATED (the RMD-03 corrective, the T2-B
/// pattern): the seam exists ONLY under the crash-test-seams
/// feature — the production build carries neither the arm nor the
/// process-exit behavior (the CI's feature-disabled artifact check
/// enforces the absence).
#[cfg(feature = "crash-test-seams")]
#[doc(hidden)]
pub static ARM_RECLAIM_AFTER_AUDIT: AtomicBool = AtomicBool::new(false);

/// The after-audit seam's exit point (see [`ARM_RECLAIM_AFTER_AUDIT`]).
#[cfg(feature = "crash-test-seams")]
fn reclaim_after_audit_seam() {
    if ARM_RECLAIM_AFTER_AUDIT.load(Ordering::Relaxed) {
        std::process::exit(9);
    }
}

/// Test-only (the genuine medium-committed/journal-retirement-
/// uncommitted reclamation crash seam, the review corrective R1's
/// real-kill evidence): when armed, the reclamation hard-exits AFTER
/// the canonical medium's manifest deletes complete and BEFORE the
/// audited stale journal generations retire — every indexed record
/// and object is gone while the manifest is NOT complete (the
/// journal files and their sidecar locks remain), the exact
/// post-medium window the whole-manifest completion probe closes
/// (exit 12, distinct from the after-audit seam's 9, the mid-unit
/// seam's 10, and the last-unit seam's 11). Engine code never arms
/// this; the static is process-local, so only the child that armed
/// it dies. COMPILE-TIME ISOLATED (the RMD-03 corrective, the T2-B
/// pattern): the seam exists ONLY under the crash-test-seams
/// feature — the production build carries neither the arm nor the
/// process-exit behavior (the CI's feature-disabled artifact check
/// enforces the absence).
#[cfg(feature = "crash-test-seams")]
#[doc(hidden)]
pub static ARM_RECLAIM_AFTER_MEDIUM: AtomicBool = AtomicBool::new(false);

/// The after-medium seam's exit point (see [`ARM_RECLAIM_AFTER_MEDIUM`]).
#[cfg(feature = "crash-test-seams")]
fn reclaim_after_medium_seam() {
    if ARM_RECLAIM_AFTER_MEDIUM.load(Ordering::Relaxed) {
        std::process::exit(12);
    }
}

/// Test-only (the R4-L1 deterministic fault injection): when armed,
/// the process terminates AFTER the retirement's destructive work
/// (the medium reclamation, the journal retirement, the
/// postconditions) and BEFORE the completion marker's publication —
/// the exact mid-flight historical state (an EARLIER marker's
/// deferred object deleted by THIS retirement, no marker yet for
/// it) the crossing's autonomous recovery must converge through.
/// Engine code never arms this; the static is process-local.
/// COMPILE-TIME ISOLATED (the T2-B corrective): the seam exists
/// ONLY under the crash-test-seams feature — the production build
/// carries neither the arm nor the process-exit behavior (the CI's
/// feature-disabled artifact check enforces the absence).
#[cfg(feature = "crash-test-seams")]
#[doc(hidden)]
pub static ARM_RECLAIM_BEFORE_COMPLETION: AtomicBool = AtomicBool::new(false);

/// The before-completion seam's exit point (see
/// [`ARM_RECLAIM_BEFORE_COMPLETION`]).
#[cfg(feature = "crash-test-seams")]
fn reclaim_before_completion_seam() {
    if ARM_RECLAIM_BEFORE_COMPLETION.load(Ordering::Relaxed) {
        std::process::exit(13);
    }
}

/// Test-only (the review corrective R4's deterministic fault
/// injection): when armed, the post-flip pipeline rebuild fails
/// with a real I/O error — the post-flip failure that must poison
/// the crossing (the pointer names the new journal; the in-memory
/// writer must never continue through the stale one). Engine code
/// never arms this; the static is process-local.
#[doc(hidden)]
pub static ROTATION_SWAP_FAULT: AtomicBool = AtomicBool::new(false);

/// Test-only (the PERSIST-01 deterministic fault injection): when
/// armed with a probe mode, the NEXT post-flip rebind probe at that
/// mode fails ONE-SHOT with a real I/O error — the transient
/// provider failure between the durably established pointer flip and
/// the pipeline replacement that must never return a healthy writer
/// over the retired journal. Mode 1 fails the medium reopen, mode 2
/// the founding-revision discovery, mode 3 the installed-binding
/// read; the seam disarms itself when it fires (the provider
/// "resumes"), so the subsequent refusal of every authoritative
/// operation is the AUTHORITY gate, never the provider's transient
/// failure. Engine code never arms this; the static is
/// process-local.
#[doc(hidden)]
pub static ROTATION_REBIND_PROBE_FAULT: AtomicU8 = AtomicU8::new(0);

/// The rebind seam's one-shot consumption (see
/// [`ROTATION_REBIND_PROBE_FAULT`]): fires only at the armed mode,
/// disarming itself in the act.
fn rebind_probe_fault(mode: u8) -> bool {
    if ROTATION_REBIND_PROBE_FAULT.load(Ordering::SeqCst) == mode {
        ROTATION_REBIND_PROBE_FAULT.store(0, Ordering::SeqCst);
        true
    } else {
        false
    }
}

/// Phase 5 — the staged prepare/install bundle (§5.5.2): PREPARE
/// performs every fallible step and precondition re-validation
/// BEFORE any mutation (nothing is installed if a check fails); then
/// INSTALL is non-fallible by construction — removals and insertions
/// of already-validated values — with the one post-mutation check
/// (the suspension count) being the defensive-failure halt signal.
fn install_deactivation(
    spine: &mut Spine<NpcWorld>,
    director: &mut RegionDirector,
    plan: &DeactivationPlan,
) -> Result<(), TransitionError> {
    let region = plan.region;
    // PREPARE — every fallible check before any mutation.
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
    let class = EventClass::new(region as u16);
    // SIM-04: the staged plan's presence validation probes the
    // warmed class membership by each obligation's canonical
    // `(due, seq)` key — ONE keyed lookup per home (the near/far
    // membership sets, the blocked map's due check) — never the
    // repeated class enumeration the audit names. A miss is the
    // SAME obligation-moved refusal over the SAME semantics: an
    // obligation that left the pending membership between
    // preparation and install (executed, held, or re-homed).
    for obligation in &plan.obligations {
        if !spine.class_membership_pending(class, obligation.due, obligation.id) {
            return Err(TransitionError::InstallIncompatible {
                region,
                detail: "obligation-moved",
            });
        }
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
    // INSTALL — non-fallible by construction (every value
    // pre-validated; the staged suspension's refusal is the
    // defensive halt). SIM-04: the exact-ID suspension runs through
    // the staged keyed form — every requested id and its pending
    // membership validated BEFORE any move (the capture-refusal
    // discipline: a refusal moves NOTHING, where the generic form's
    // short count fired only after a partial move), then one
    // O(log N) keyed extraction per queued id and one keyed map
    // removal per blocked id — the sort-and-rebuild of the whole
    // lanes is gone, and the same halt vocabulary stands.
    let ids = plan.ids();
    let suspended = spine.suspend_ids_staged(&ids).map_err(|_refused| {
        TransitionError::InstallIncompatible {
            region,
            detail: "short-suspension",
        }
    })?;
    // The staged form returns exactly the request's count on
    // success (validation proved every id pending and unique), so
    // this equality can no longer fire — kept as the defensive halt
    // it always was (the staged refusal above is the FIRST line of
    // defense; this is the second, total in every profile).
    if suspended != ids.len() as u32 {
        return Err(TransitionError::InstallIncompatible {
            region,
            detail: "short-suspension",
        });
    }
    // The genuine mid-install crash seam (test-only — see
    // [`ARM_MID_INSTALL_EXIT`]): the spine IS suspended, the ledger
    // NOT yet captured — a process death here leaves the journal's
    // durable intent standing and a partially-installed in-memory
    // state that dies with the process.
    #[cfg(feature = "crash-test-seams")]
    mid_install_seam();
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

/// The located restoration of the latest chain session snapshot (the
/// recovery's input): the spine, the director, and the snapshot's
/// content and revision identities (the C1 covering track's recovery
/// seed).
type LatestSnapshot = (Spine<NpcWorld>, RegionDirector, Hash, Hash);

/// The latest session snapshot on the chain: walk from HEAD through
/// the parents, reading each revision's first content object. The
/// FIRST object recognizable as a session snapshot (the
/// domain-family tag) is the NEWEST authoritative session state: it
/// must restore — a recognizable-but-invalid newest session object
/// fails CLOSED (corruption of the newest authoritative state is
/// never walked past to an older snapshot, which would resurrect
/// stale authoritative state). The founding record carries no
/// content; the walk is bounded by the chain length.
fn latest_snapshot_at<S: MediumSource>(
    source: &S,
) -> Result<Option<LatestSnapshot>, TransitionError> {
    let mut medium = source.open_medium()?;
    latest_snapshot_from(&mut medium)
}

/// (FA-07X) The descent core [`latest_snapshot_at`] walks over an
/// already-opened medium — the flat index path's fail-closed
/// fallback (the walk is the authority: any drift or failed
/// re-verification re-runs exactly the pre-index selection).
fn latest_snapshot_from<M: CanonicalMedium>(
    medium: &mut M,
) -> Result<Option<LatestSnapshot>, TransitionError> {
    let mut cursor = medium.head()?;
    while let Some(id) = cursor {
        let record = medium.read_record(&id)?;
        let Some(hash) = record.content_refs.first() else {
            cursor = record.parent;
            continue;
        };
        let bytes = medium.read_object(hash)?;
        if is_session_object(&bytes) {
            // The snapshot's content identity (for the C1 covering
            // track's recovery seed) and its carrying revision.
            // SLICE-07 (the establish_covering pattern at the 1869
            // site): construct the object ONCE, hash it, and reuse
            // its bytes — the whole-snapshot clone this replaced
            // existed only to feed the hasher while the restore
            // consumed the original. The digest is over the same
            // bytes (bit-identical Hash); the `?` fires at the same
            // point with the same error.
            let object = StoredObject::new(bytes)?;
            let content_hash = object.hash();
            return restore_session(object.bytes())
                .map(|pair| Some((pair.0, pair.1, content_hash, id)))
                .map_err(|_| TransitionError::CorruptSnapshot("newest-snapshot-restore-failed"));
        }
        cursor = record.parent;
    }
    Ok(None)
}
