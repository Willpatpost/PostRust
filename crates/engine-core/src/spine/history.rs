//! Execution ledger, compaction authorization and retention policy.

use super::codec::record_wire_bytes;
use super::{Spine, World};
use crate::diag::Level;
use crate::event::{EventId, ExecutionRecord};
use crate::sha256::{Sha256, digest};
use crate::wire::SPINE_HISTORY_DOMAIN;
use std::collections::BTreeMap;
use std::num::NonZeroU64;

/// The spine's execution-history representation (PP-B2, the ratified
/// v1.8 §5.6.1 `HistoryKind`). `Full` retains every
/// [`ExecutionRecord`]; `Compacted` replaced the first
/// `summarized_records` records with the authenticated SHA-256 prefix
/// summary — a derivation witness that authenticates *what was
/// discarded*, never a reconstruction of it — and retains the tail
/// verbatim. The Spine's logical state (scheduling, conservation,
/// watermarks, every fingerprint on `Full` instances) is identical
/// under both representations; only per-record history retention
/// differs. Discarded records are never reconstructible: the
/// full-history APIs surface their unavailability loudly, and the
/// safe accessors ([`Spine::ledger_retained`],
/// [`Spine::try_ledger_full`], the `try_*` fingerprint variants)
/// report it without crashing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryKind {
    Full,
    Compacted {
        /// Records below the compaction cut, summarized into the
        /// prefix summary (cumulative across repeated compactions).
        summarized_records: u64,
        /// The retained tail's record count (always the live ledger
        /// length).
        retained_records: u64,
        /// The authenticated SHA-256 prefix-summary chain over the
        /// summarized records' canonical bytes, seeded from the
        /// spine-history domain tag and chained across repeated
        /// compactions.
        prefix_summary: [u8; 32],
    },
}

/// Typed refusals of the explicit compaction operation
/// ([`Spine::compact`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionError {
    /// The requested retained window covers the whole ledger —
    /// nothing would be summarized, and a compaction that summarizes
    /// nothing is not a compaction (the `spine-history/2` form
    /// requires `summarized_records >= 1`, keeping the full and
    /// compacted forms honestly disjoint).
    NothingToSummarize { ledger_len: u64, retain: u64 },
    /// The requested retained window exceeds the ledger length — the
    /// explicit operation takes an exact window, never a clamped one.
    RetainExceedsLedger { ledger_len: u64, retain: u64 },
    /// The cut would summarize PAST the held consumer frontier (R2,
    /// D-EE-11's safe-compaction-vs-administrative split): a frontier
    /// is armed and the requested window's post-cut
    /// `summarized_records` would exceed the MINIMUM registered
    /// consumer acknowledgment — records a registered consumer has
    /// not released would be summarized away by the ORDINARY explicit
    /// path. `Spine::compact` is safe by default; the consciously
    /// authorized administrative cut is
    /// [`Spine::compact_authorized`] with
    /// [`AdministrativeCompaction`]. An armed frontier with ZERO
    /// registered consumers holds everything (the empty-frontier
    /// fail-closed rule, mirrored from the cadence: `min(∅)` is a
    /// refusal, never a permission — `frontier_through` then reports
    /// the standing cut and `consumers` reports `0`).
    ConsumerFrontierHolds {
        /// The live tail's record count at the refused call.
        ledger_len: u64,
        /// The requested retained window.
        retain: u64,
        /// The standing summarized prefix the cut would extend.
        summarized_records: u64,
        /// The frontier: the minimum registered consumer
        /// acknowledgment in global executed ordinals (the standing
        /// cut itself when no consumer is registered).
        frontier_through: u64,
        /// The registered consumer count (zero is the empty-frontier
        /// hold).
        consumers: usize,
    },
}

/// The explicit administrative authorization to compact PAST a held
/// consumer frontier (R2, D-EE-11: "distinguish safe compaction from
/// explicitly authorized administrative operations"). The ORDINARY
/// [`Spine::compact`] refuses a window that would summarize past the
/// minimum registered consumer acknowledgment
/// ([`CompactionError::ConsumerFrontierHolds`]); this value —
/// constructible only through the named, loud
/// [`AdministrativeCompaction::explicit_override`] — is the driver's
/// conscious escape hatch, the operator authority the T07 landing
/// documented prose-only. Constructing it is the assertion that the
/// administrative cut is INTENDED to override every registered
/// consumer's standing acknowledgment (the frontier accounting stays
/// coherent fail-closed afterwards: the releasable clamp saturates at
/// zero until each consumer's acknowledgment catches up past the new
/// standing cut).
///
/// The honest limit, stated in the type (the
/// [`ConsequenceFreedom`] precedent): Rust cannot prove intent; the
/// value is still an assertion. What the split changes is that the
/// override is SCOPED to a named, greppable call shape —
/// `compact_authorized(.., AdministrativeCompaction::explicit_override())`
/// — instead of the ordinary `compact` silently performing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdministrativeCompaction {
    /// Construction is the authorization; the field keeps the value
    /// opaque (there is nothing to read — the call shape is the
    /// proof).
    _authorized: (),
}

impl AdministrativeCompaction {
    /// Constructs the administrative override authorization: by
    /// constructing this value the driver asserts the cut PAST the
    /// consumer frontier is an explicitly authorized administrative
    /// operation, not an ordinary safe compaction (see the type doc).
    pub const fn explicit_override() -> Self {
        AdministrativeCompaction { _authorized: () }
    }
}

/// The execution-ledger retention policy (A22-core, P2 design §6.2 —
/// the L7 lane, extended by T07's two-class eligibility model): the
/// configurable cadence that bounds the ledger's resident size by
/// firing the EXISTING explicit compaction
/// ([`Spine::compact`]) — no second compaction mechanism, no second
/// summary domain. The policy is OPT-IN configuration with no
/// default: a spine constructed without one never auto-compacts,
/// keeping today's exact behavior (the no-silent-default rule — the
/// application opts in explicitly, and opting in now CARRIES the
/// eligibility decision [`Spine::compact`]'s own doc delegates to
/// the driver — the T07 two-class model: a world that is
/// PERMANENTLY consequence-free (no application consumer of
/// execution-history records exists or will ever exist) arms the
/// cadence through [`Spine::set_retention_policy`] with the
/// [`ConsequenceFreedom`] world-class capability, while a
/// consequence-bearing world arms it through
/// [`Spine::arm_retention_frontier`] and the cadence cuts only up
/// to the minimum consumer acknowledgment, never on standing
/// configuration — the engine policy bounds RAM, the driver proves
/// when consequence lanes tolerate a prefix cut, and the proof is
/// required at every reconfiguration, never standing configuration
/// alone; a driver that wants the bound declared without the proof
/// uses [`Spine::set_retention_bound`] and the checkpoint's
/// refusal and lag are observable instead of the cut).
///
/// **The evidence/history split (the contract this policy polices):**
/// executed-membership, exactly-once, conservation, and the
/// watermarks hang off `next_seq`, the `unfinished` complement,
/// `waiting_on`, and the incrementally maintained
/// [`Spine::max_executed_due`] index — never off the ledger. The
/// ledger is diagnostic history: audit trail, the late-accounting
/// source, and the compaction digest's input. The policy therefore
/// sheds only history (each discarded record authenticated into the
/// SHA-256 prefix chain), and the authority is structurally
/// untouched by every cut.
///
/// **The cadence (when it fires):** at the tick boundary — the one
/// checkpoint site, at the end of [`Spine::run_tick`] after every
/// drain phase has completed, never mid-drain — when
/// `ledger_retained().len() > retain + chunk`. The `+ chunk` term is
/// the hysteresis band: the policy tolerates the ledger floating up
/// to `retain + chunk` records before firing, so every firing has a
/// full chunk of work and per-record compaction churn never happens.
///
/// **The chunk bound (what one invocation costs):** each firing
/// summarizes `min(excess, chunk)` records — at the threshold gate
/// exactly `chunk` — so one invocation's SHA-256 work is bounded by
/// `chunk` records hashed BY CONSTRUCTION (the design's ≤ 4,096
/// guidance), and a pre-existing backlog (a restored ledger, a long
/// quiet period) drains at one chunk per tick: bounded per tick,
/// observable in [`Spine::retention_stats`], like every other
/// budget.
///
/// **The resident bound (the active-RAM target):** with the
/// checkpoint running every tick, the retained ledger holds at most
/// [`Self::resident_bound_records`] records at every tick boundary
/// PROVIDED `chunk` is at least the sustained per-tick execution
/// count (the per-tick execution budget bounds that): each tick
/// adds at most `budget` records and each firing removes a full
/// chunk. A `chunk` below the sustained rate still bounds every
/// INVOCATION, but the ledger nets upward — the configuration rule
/// is part of the contract, and [`Spine::retention_stats`] makes the
/// misconfiguration observable. Resident bytes ≈ records ×
/// `size_of::<ExecutionRecord>()` (the ~40 B in-memory stride vs
/// the 31 B wire record — the design's §9-measurement placeholder).
///
/// `retain` is the guaranteed verbatim tail window: choose
/// `retain ≥ budget` when late-accounting consumers need the
/// current tick's records verbatim — the current tick's appends
/// always precede the boundary checkpoint, so a `retain ≥ budget`
/// window always contains them.
///
/// Configuration, never logical state: not fingerprinted, not
/// serialized — a restored spine resumes with NO policy until the
/// driver re-configures, while the compaction the policy already
/// performed persists in the `spine-history/2` save form exactly as
/// an explicit compaction would.
///
/// **WHY the runtime policy is not persisted separately from the
/// canonical world bytes (CA-07's documented why-not):** a
/// spine-side persistence channel would have to ride either the
/// canonical save (making save bytes depend on non-logical
/// configuration — the same logical state would encode
/// differently with and without a policy, breaking the
/// byte-identity discipline every digest pin enforces) or a
/// sidecar (which the engine cannot authenticate into the
/// rotation anchor's evidence without a new trust surface — the
/// on-disk-index rejection's reasoning). Decisively: persisting
/// the eligibility ACKNOWLEDGMENT would let a restored process
/// resume cutting history its consequence consumers never
/// re-vouched for — exactly the hazard this policy's
/// acknowledgment requirement exists to close. The driver that
/// wants continuity re-applies its policy at its own
/// configuration boundary after restore (the pinned
/// restore → reconfigure → next-compact equivalence makes that
/// lossless), and the cuts already performed ride the wire as
/// `spine-history/2` state either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    /// The guaranteed verbatim tail window, in records — the policy
    /// never compacts below it.
    retain: NonZeroU64,
    /// The per-invocation compaction chunk: the maximum records one
    /// firing summarizes (the SHA-256 work bound) and the hysteresis
    /// band above `retain` the ledger may float through before a
    /// firing.
    chunk: NonZeroU64,
}

impl RetentionPolicy {
    /// The policy with the given verbatim tail window and
    /// per-invocation chunk (both non-zero by type: a zero retain
    /// window or a zero chunk is not a policy but a degenerate
    /// compaction loop).
    pub const fn new(retain: NonZeroU64, chunk: NonZeroU64) -> Self {
        RetentionPolicy { retain, chunk }
    }

    /// The guaranteed verbatim tail window, in records.
    pub const fn retain(&self) -> NonZeroU64 {
        self.retain
    }

    /// The per-invocation chunk (records summarized per firing, the
    /// SHA-256 work bound).
    pub const fn chunk(&self) -> NonZeroU64 {
        self.chunk
    }

    /// The documented resident bound: the most retained records the
    /// ledger holds at any tick boundary when `chunk` is at least
    /// the sustained per-tick execution count (see the type doc).
    pub const fn resident_bound_records(&self) -> u64 {
        self.retain.get().saturating_add(self.chunk.get())
    }
}

/// Observational retention counters (the A22-core observability
/// class — like [`super::LaneTotals`] and [`super::SuspensionStats`]: never
/// fingerprinted, never serialized, never affecting scheduling; a
/// restored spine resumes them at defaults). `summarized_total`
/// counts POLICY summarizations only — a manual [`Spine::compact`]
/// moves `history_kind()`'s `summarized_records` without touching
/// these counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RetentionStats {
    /// Policy-driven compaction invocations (at most one per tick —
    /// the cadence's firing count).
    pub compactions: u64,
    /// Cumulative records summarized by policy invocations.
    pub summarized_total: u64,
    /// The most recent invocation's cut (the chunk witness).
    pub last_chunk: u64,
    /// The largest cut any single invocation has performed.
    pub max_chunk: u64,
    /// Ticks at which the checkpoint found the threshold exceeded
    /// but declined to cut for want of firing eligibility — a bound
    /// declared through [`Spine::set_retention_bound`] without an
    /// arming (Class 1 or Class 2), OR a frontier armed with zero
    /// registered consumers (the empty-frontier fail-closed rule:
    /// `min(∅)` is a refusal, never a permission) — the refusal the
    /// lag observer ([`Spine::retention_lag_records`]) makes visible
    /// as the ledger's growth past the bound.
    pub refused_ticks: u64,
    /// Ticks at which the threshold was exceeded with the frontier
    /// (not the arming) the limiter: a registered consumer's
    /// acknowledgment below the policy's cut — the cadence held,
    /// counted, observable (T07's Class 2 backpressure signal; the
    /// arming was present, the consumers had not released).
    pub frontier_hold_ticks: u64,
    /// The most recent threshold-exceeded evaluation's frontier
    /// shortfall: how many records the policy could have cut
    /// (`min(excess, chunk)`) but the consumers had not released —
    /// `min(excess, chunk)` minus the clamped cut actually taken.
    /// Zero when the consumers released everything the policy
    /// wanted; the policy's full want when the frontier holds
    /// everything. Updated only at threshold-exceeded frontier
    /// evaluations (under the threshold the policy wants nothing,
    /// so no frontier shortfall is defined); the value read is the
    /// last such evaluation's.
    pub retention_frontier_lag_records: u64,
}

/// The composition boundary's consequence-freedom capability (T07,
/// CA-07/F07 — Q05's eligibility half, the design's Class 1):
/// constructing this value asserts the WORLD CLASS — no application
/// consumer of execution-history records exists or will ever exist
/// in this composition (no late accounting over the verbatim tail,
/// no audit consumer, no history API use — the world's handlers
/// execute, the spine's own authority structures carry everything
/// the engine needs, and history is diagnostic only). For such a
/// world the eligible prefix is EVERYTHING EXECUTED — the frontier
/// is the whole ledger — and [`RetentionPolicy`]'s `retain` window
/// is a diagnostic-preference window, not a safety window.
///
/// **The honest limit, stated in the type:** Rust cannot prove a
/// negative about future callers; the capability is still an
/// assertion. What the two-class model changes is that the
/// assertion is now SCOPED to a world class with an unbounded
/// frontier — it no longer impersonates evidence about consumer
/// state. The register of evidence (which compositions asserted
/// it) is the commit history and the audit trail, not the type
/// system. Where the driver can discharge the proof structurally it
/// should prefer the frontier class
/// ([`Spine::arm_retention_frontier`]) even for consequence-free
/// worlds; this class exists for the genuinely static case
/// (deterministic simulations, benchmarks, the spine's own test
/// fixtures).
///
/// The capability is REQUIRED at every (re)configuration of the
/// retention policy through [`Spine::set_retention_policy`] — the
/// cadence never fires on standing configuration alone, and a
/// restored spine (whose configuration restore clears, an
/// intentional contract) must re-assert it before the next compact.
/// A driver that wants the RAM bound declared without the world
/// class assertion uses [`Spine::set_retention_bound`]: the
/// checkpoint then REFUSES to cut and the refusal and lag are
/// observable ([`RetentionStats::refused_ticks`],
/// [`Spine::retention_lag_records`]) — never a silent default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsequenceFreedom {
    /// Construction is the assertion; the field keeps the value
    /// opaque (there is nothing to read — the words are the proof).
    _asserted: (),
}

impl ConsequenceFreedom {
    /// Constructs the world-class capability: by constructing this
    /// value the composition boundary asserts its world is
    /// PERMANENTLY consequence-free (see the type doc — the eligible
    /// prefix is unbounded by construction of the application, not
    /// by evidence gathered at runtime).
    pub const fn permanently_free() -> Self {
        ConsequenceFreedom { _asserted: () }
    }

    /// The historical constructor name (CA-07's landing), kept for
    /// one release so every existing call site compiles unchanged —
    /// the token was never an "acknowledgment" of consumer state,
    /// and the rename says so; use
    /// [`ConsequenceFreedom::permanently_free`].
    #[deprecated(
        since = "0.1.0",
        note = "renamed: ConsequenceFreedom::permanently_free — the token asserts the \
                consequence-free WORLD CLASS, not an acknowledgment of consumer state (T07)"
    )]
    pub const fn acknowledged() -> Self {
        ConsequenceFreedom::permanently_free()
    }
}

/// A named retention consumer (T07's Class 2 — the consequence-bearing
/// world's eligible-prefix frontier): a small stable identity the
/// driver assigns to each application lane that reads execution
/// history. The id keys the consumer's monotone acknowledgment in
/// [`Spine::arm_retention_frontier`]'s registry; the frontier value
/// the cadence consults is the MINIMUM over every registered
/// consumer's acknowledgment, so a consumer is exactly as binding as
/// its id being registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RetentionConsumerId(&'static str);

impl RetentionConsumerId {
    /// The consumer identity for a stable name (the driver's own
    /// naming; two consumers are distinct iff their names are).
    pub const fn new(name: &'static str) -> Self {
        RetentionConsumerId(name)
    }

    /// The stable name the id was constructed from.
    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

/// Typed refusals of [`Spine::acknowledge_retention_through`] (the
/// frontier's monotonicity, enforced — never assumed): a consumer's
/// acknowledgment only ever advances, and only consumers the driver
/// registered exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetentionAckError {
    /// No consumer is registered under this id — the acknowledgment
    /// registry is explicit ([`Spine::register_retention_consumer`]),
    /// and an ack for an unknown name is a driver wiring error, never
    /// a silent registration.
    UnknownConsumer { id: RetentionConsumerId },
    /// The attempted acknowledgment REGRESSES below the consumer's
    /// standing acknowledgment (monotonicity is a rule, not an
    /// assumption: a consumer that re-derives its durable read point
    /// must never move it backwards).
    Regression {
        id: RetentionConsumerId,
        /// The consumer's standing acknowledgment (the high-water the
        /// attempted value would have to reach).
        acknowledged_through: u64,
        /// The regressing value the call attempted.
        attempted_through: u64,
    },
    /// The attempted acknowledgment names ordinals BEYOND the
    /// executed-ordinal space's extent (`summarized_records` + the
    /// retained tail — the count identity `summarized + retained ==
    /// executed`): records that were never executed cannot have been
    /// durably processed by anyone, so an ack past the extent is a
    /// caller bug (a mis-derived ordinal, a wrong spine, an
    /// off-by-lifetime confusion), REFUSED typed and fail-visible —
    /// never silently clamped (R2, D-EE-11: the register rule sets
    /// the initial ack's floor; the executed extent is its ceiling;
    /// beyond-history acks were never in the contract). The refusal
    /// keeps the frontier from vouching for records that do not
    /// exist.
    BeyondExecutedHistory {
        id: RetentionConsumerId,
        /// The executed-ordinal space's extent (the largest ordinal
        /// any consumer could have durably processed).
        executed_through: u64,
        /// The beyond-history value the call attempted.
        attempted_through: u64,
    },
}

/// Typed refusals of [`Spine::register_retention_consumer`] (the
/// register rule, made mechanical — the join-time confrontation the
/// T07 design's §8 honest limit requires): registering onto a
/// compacted spine vouches for the STANDING cut, because the
/// already-summarized prefix is unrecoverable by design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetentionRegisterError {
    /// The consumer's durable read point (`vouches_through`) sits
    /// below the standing summarized prefix: the records it still
    /// needs were already summarized — unrecoverable, impossible to
    /// serve (they were impossible to serve before the frontier
    /// existed too; the register rule forces that impossibility to
    /// be confronted at JOIN time, never discovered at read time).
    /// The driver must handle this refusal; the engine cannot make
    /// history reconstructible.
    NeedsSummarizedRecords {
        id: RetentionConsumerId,
        /// The standing cut (records already summarized — the minimum
        /// a joining consumer must be able to vouch for).
        summarized_records: u64,
        /// The joining consumer's offered durable read point.
        consumer_read_point: u64,
    },
    /// A consumer is already registered under this id: registration
    /// is a join, and silently overwriting a live consumer's
    /// acknowledgment (or silently ignoring the re-registration) is
    /// exactly the class of unnoticed driver bug the typed-refusal
    /// discipline exists to surface. Advance an existing consumer
    /// through [`Spine::acknowledge_retention_through`].
    AlreadyRegistered {
        id: RetentionConsumerId,
        /// The registered consumer's standing acknowledgment.
        acknowledged_through: u64,
    },
    /// No frontier is armed: the consumer registry belongs to
    /// [`Spine::arm_retention_frontier`]'s mode, and registering
    /// onto a spine armed with the Class-1 capability (or with only
    /// a declared bound, or nothing) is a wiring mistake surfaced
    /// typed — never a silent registry entry the checkpoint would
    /// ignore.
    FrontierNotArmed { id: RetentionConsumerId },
    /// The offered durable read point (`vouches_through`) names
    /// ordinals BEYOND the executed-ordinal space's extent
    /// (`summarized_records` + the retained tail): a consumer cannot
    /// have durably processed records that were never executed, so a
    /// join-time vouch past the extent is the same caller bug
    /// [`RetentionAckError::BeyondExecutedHistory`] refuses at ack
    /// time — confronted at JOIN time, fail-visible, never clamped
    /// (the register rule's floor is the standing cut; its ceiling
    /// is the executed extent).
    BeyondExecutedHistory {
        id: RetentionConsumerId,
        /// The executed-ordinal space's extent.
        executed_through: u64,
        /// The beyond-history read point the registration offered.
        offered_read_point: u64,
    },
}

/// The retention cadence's eligibility mode (T07's two-class model —
/// private configuration state, the same never-fingerprinted,
/// never-serialized class as the [`RetentionPolicy`] field itself):
/// the permanently-consequence-free capability (Class 1) or the
/// per-consumer eligible-prefix frontier (Class 2). `None` is the
/// refusal arm ([`Spine::set_retention_bound`]). The frontier never
/// rides the wire: a restored spine arrives with no eligibility and
/// no consumer registry, so a restored process can never resume
/// cutting on a vouch a prior process made and this one did not
/// re-make (the CA-07 hazard, closed at the representation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RetentionEligibility {
    /// Class 1 — the permanently consequence-free world capability:
    /// the eligible prefix is unbounded, the cadence cut consults no
    /// consumer.
    Freedom(ConsequenceFreedom),
    /// Class 2 — the per-consumer monotone eligible-prefix frontier:
    /// each registered consumer's acknowledgment (a global executed
    /// ordinal — record *n* is the *n*-th execution of the spine's
    /// lifetime, the ordinal space `summarized_records` already
    /// counts on the wire), the cadence cut clamped to
    /// `min(excess, chunk, eligible − summarized)`. `BTreeMap` for
    /// deterministic iteration in the observability report.
    Frontier {
        consumers: BTreeMap<RetentionConsumerId, u64>,
    },
}

/// The stored compacted-history state (see [`HistoryKind`]): the
/// cumulative summarized-record count and the authenticated prefix
/// summary. The retained-record count is always the live ledger
/// length, so it is derived, never stored.
pub(super) struct CompactedHistory {
    pub(super) summarized_records: u64,
    pub(super) prefix_summary: [u8; 32],
}

impl<W: World> Spine<W> {
    /// The full execution history — **full-history API** (the v1.8
    /// §5.6.1 contract): keeps its exact historical meaning on every
    /// instance and never silently returns a retained tail. On a
    /// compacted instance the full history is not retained, so
    /// calling this is a documented contract violation surfaced
    /// LOUDLY — a panic naming the safe accessors — never a silently
    /// misleading value. Production code uses [`Self::history_kind`],
    /// [`Self::ledger_retained`], or [`Self::try_ledger_full`].
    pub fn ledger(&self) -> &[ExecutionRecord] {
        self.require_full_history("ledger()", "ledger_retained() / try_ledger_full()");
        &self.ledger
    }

    /// The spine's execution-history representation (the capability
    /// check every history-touching call site should consult first).
    pub fn history_kind(&self) -> HistoryKind {
        match &self.compacted {
            None => HistoryKind::Full,
            Some(compacted) => HistoryKind::Compacted {
                summarized_records: compacted.summarized_records,
                retained_records: (self.ledger.len() - self.head) as u64,
                prefix_summary: compacted.prefix_summary,
            },
        }
    }

    /// The retained execution records — the full ledger on a `Full`
    /// instance, the verbatim tail on a `Compacted` one (the
    /// explicitly named safe accessor; identical to [`Self::ledger`]
    /// on `Full`). The tail is the live view `&[head..]` — a dead
    /// prefix (T07 §7) is pure physical slack, never logical, never
    /// observable through this or any other public accessor.
    pub fn ledger_retained(&self) -> &[ExecutionRecord] {
        &self.ledger[self.head..]
    }

    /// The safe full-history request: `Some` on `Full`, `None` on
    /// `Compacted` — reports unavailability, never crashes, never
    /// fabricates.
    pub fn try_ledger_full(&self) -> Option<&[ExecutionRecord]> {
        if self.compacted.is_some() {
            None
        } else {
            Some(&self.ledger)
        }
    }

    /// The loud full-history guard (the fail-visible contract — see
    /// [`Self::ledger`]).
    pub(super) fn require_full_history(&self, api: &'static str, remedy: &'static str) {
        if self.compacted.is_some() {
            panic!(
                "{api} requires the full execution history, which this compacted spine does \
                 not retain (history_kind() is Compacted) — use {remedy}, or the try_* \
                 fingerprint variants for the fingerprint domains; calling a full-history \
                 API on a compacted instance is a documented contract violation surfaced \
                 loudly, never a silently misleading value"
            );
        }
    }

    // ------------------------------------------------------------ compaction

    /// The explicit, versioned history compaction (PP-B2 — the
    /// ratified v1.8 §5.6 / D-PP-3): summarizes the first
    /// `ledger.len() - retain` execution records into the
    /// authenticated SHA-256 prefix summary and retains the last
    /// `retain` records verbatim. The logical state — scheduling,
    /// conservation, watermarks, every active structure — is
    /// untouched; only per-record history retention changes, and the
    /// spine's subsequent saves take the `spine-history/2` form.
    ///
    /// **THE AUTHENTICATED PREFIX SUMMARY**: a running SHA-256 chain
    /// over the discarded records' canonical wire bytes — the first
    /// compaction seeds from the spine-history domain tag, a repeated
    /// compaction chains from the prior summary, so successive
    /// compactions authenticate end-to-end and two independent
    /// compactions of the same history produce identical summaries.
    /// The summary is a derivation witness: it authenticates *what*
    /// was discarded; it never reconstructs it.
    ///
    /// **THE ELIGIBILITY DISCIPLINE**: this method is the spine-side
    /// mechanism — any prefix cut of a live ledger is structurally
    /// valid (the retained tail satisfies every load gate). The
    /// ratified eligibility conditions (which identities' consequence
    /// lane state may be summarized — the B4 extension) are the
    /// application compaction driver's to verify before calling this;
    /// compaction is an explicit operation, never a silent default.
    /// The CALL is the driver's acknowledgment (each invocation an
    /// explicit, between-ticks decision); the policy cadence — the
    /// automatic path — carries its own eligibility requirement (the
    /// T07 two-class model: [`ConsequenceFreedom`] or the frontier,
    /// CA-07).
    ///
    /// **THE CONSUMER-FRONTIER GATE (R2, D-EE-11's
    /// safe-vs-administrative split)**: when a frontier is armed
    /// ([`Self::arm_retention_frontier`]), this ORDINARY path is
    /// SAFE by default — it refuses, typed
    /// ([`CompactionError::ConsumerFrontierHolds`]), any window whose
    /// post-cut `summarized_records` would exceed the MINIMUM
    /// registered consumer acknowledgment, and an armed frontier
    /// with zero registered consumers holds everything (the
    /// empty-frontier fail-closed rule, mirrored from the cadence).
    /// The explicitly authorized administrative cut PAST a held
    /// frontier is its own loud, named call shape:
    /// [`Self::compact_authorized`] with
    /// [`AdministrativeCompaction::explicit_override`]. The gate is
    /// vacuous with no frontier armed (the Class-1 capability or no
    /// eligibility at all — the driver's B4 verification governs, as
    /// before), so compositions that never arm a frontier see
    /// exactly the pre-R2 behavior; a composition that arms a
    /// frontier AND uses an external compaction driver (the
    /// `crossing.rs` session, whose own eligibility is separate by
    /// design — the T07 design §8's flagged non-unification) must
    /// keep the two coherent itself.
    ///
    /// **THE LOGICAL HEAD (T07 §7's Option 4 — the drain
    /// replacement)**: the prefix is hashed first (read-only, the
    /// same chain bytes as ever), then the cut becomes a `head` bump
    /// — the summarized prefix stays physically present as the DEAD
    /// prefix `[..head]` while every public view exposes the live
    /// tail `[head..]`, so the cut itself moves ZERO bytes and
    /// allocates nothing. An amortized compact
    /// (`Vec::drain(..head)` — still allocation-free, the high-water
    /// capacity RETAINED, as with the pre-T07 drain shape) fires
    /// when `head` reaches the live tail's size: the classic
    /// amortization bounding total record moves by total discarded
    /// records over any prefix of the run (each record is physically
    /// moved at most once per discard batch), at the documented
    /// worst-case physical residency of `2 × live` — never data
    /// discarded to hit it. Wire identity: the `spine-history/2`
    /// section encodes the live tail only, so a live spine with a
    /// dead prefix and its restored tight image encode IDENTICAL
    /// bytes (pinned by the dead-prefix round-trip test).
    pub fn compact(&mut self, retain: u64) -> Result<HistoryKind, CompactionError> {
        if let Some(refusal) = self.compaction_window_refusal(retain) {
            return Err(refusal);
        }
        if let Some(refusal) = self.consumer_frontier_refusal(retain) {
            return Err(refusal);
        }
        self.compact_window(retain)
    }

    /// The explicitly authorized ADMINISTRATIVE compaction — the
    /// override of the consumer-frontier gate [`Self::compact`] now
    /// enforces (R2, D-EE-11: "distinguish safe compaction from
    /// explicitly authorized administrative operations"). The window
    /// semantics are exactly [`Self::compact`]'s (the same typed
    /// window refusals, the same authenticated prefix summary, the
    /// same logical-head cut and wire bytes); the ONLY difference is
    /// that a held consumer frontier does not refuse the call — the
    /// [`AdministrativeCompaction`] value IS the driver's conscious,
    /// named assertion that cutting past every registered consumer's
    /// standing acknowledgment is intended.
    ///
    /// After an authorized cut PAST a consumer's acknowledgment, the
    /// frontier accounting stays coherent fail-closed (the cadence's
    /// releasable clamp saturates at zero) until the consumer's
    /// acknowledgment catches up past the new `summarized_records`;
    /// an ack still below the standing cut is accepted (progress
    /// toward catching up) as long as it does not regress below the
    /// consumer's own prior value. This was the T07 landing's
    /// documented manual-operator authority; R2 makes it typed — the
    /// ordinary [`Self::compact`] refused, the override named.
    pub fn compact_authorized(
        &mut self,
        retain: u64,
        _authorization: AdministrativeCompaction,
    ) -> Result<HistoryKind, CompactionError> {
        self.compact_window(retain)
    }

    /// The explicit window's typed refusals (the degenerate-window
    /// class shared by both explicit paths — safe and administrative
    /// — and mirrored read-only by the `crossing.rs`
    /// `compact_session` phase-0 preflight, whose failure-atomicity
    /// contract depends on these being the whole window-refusal set).
    fn compaction_window_refusal(&self, retain: u64) -> Option<CompactionError> {
        let ledger_len = (self.ledger.len() - self.head) as u64;
        if retain > ledger_len {
            return Some(CompactionError::RetainExceedsLedger { ledger_len, retain });
        }
        if ledger_len - retain == 0 {
            return Some(CompactionError::NothingToSummarize { ledger_len, retain });
        }
        None
    }

    /// The consumer-frontier gate of the ORDINARY
    /// [`Spine::compact`]: `Some(refusal)` when a frontier is armed
    /// and the window's post-cut `summarized_records` would exceed
    /// the minimum registered acknowledgment — the safe-by-default
    /// rule of R2/D-EE-11. An armed-but-empty registry holds
    /// everything (`min(∅)` is a refusal, never a permission — the
    /// cadence's empty-frontier rule mirrored here: `frontier_through`
    /// reports the standing cut, `consumers` reports zero). Vacuous
    /// with the Class-1 capability or no eligibility armed (the
    /// driver's own B4 verification governs those compositions).
    fn consumer_frontier_refusal(&self, retain: u64) -> Option<CompactionError> {
        let RetentionEligibility::Frontier { consumers } = self.retention_eligibility.as_ref()?
        else {
            return None;
        };
        let summarized = self.standing_summarized_records();
        let frontier_through = consumers.values().copied().min().unwrap_or(summarized);
        let ledger_len = (self.ledger.len() - self.head) as u64;
        let would_summarize_through = summarized + (ledger_len - retain);
        (would_summarize_through > frontier_through).then(|| {
            let consumers = consumers.len();
            CompactionError::ConsumerFrontierHolds {
                ledger_len,
                retain,
                summarized_records: summarized,
                frontier_through,
                consumers,
            }
        })
    }

    /// The explicit window's mechanism (both public paths' shared
    /// body — the window refusals were decided by the caller).
    fn compact_window(&mut self, retain: u64) -> Result<HistoryKind, CompactionError> {
        let ledger_len = (self.ledger.len() - self.head) as u64;
        if retain > ledger_len {
            return Err(CompactionError::RetainExceedsLedger { ledger_len, retain });
        }
        let cut = ledger_len - retain;
        if cut == 0 {
            return Err(CompactionError::NothingToSummarize { ledger_len, retain });
        }
        let mut chain = match &self.compacted {
            Some(prior) => prior.prefix_summary,
            None => digest(SPINE_HISTORY_DOMAIN.as_bytes()),
        };
        for record in &self.ledger[self.head..self.head + cut as usize] {
            let mut hasher = Sha256::new();
            hasher.update(&chain);
            hasher.update(&record_wire_bytes(record));
            chain = hasher.finish();
        }
        // The logical-head bump: the summarized prefix becomes dead
        // physical slack — zero bytes moved, zero allocations, the
        // high-water capacity retained.
        self.head += cut as usize;
        // The amortized compact (the classic front-vs-back
        // amortization): when the dead prefix reaches the live
        // tail's size, one drain bounds the total moves by the total
        // discards — each surviving record is physically moved at
        // most once per discard batch, and the buffer never carries
        // more than `2 × live` records at the trigger.
        if self.head >= self.ledger.len() - self.head {
            self.ledger.drain(..self.head);
            self.head = 0;
        }
        let summarized_records = match &self.compacted {
            Some(prior) => prior.summarized_records + cut,
            None => cut,
        };
        self.compacted = Some(CompactedHistory {
            summarized_records,
            prefix_summary: chain,
        });
        Ok(self.history_kind())
    }

    // ---------------------------------------------------- retention policy

    /// Configures the execution-ledger retention policy (A22-core —
    /// see [`RetentionPolicy`]) with the PERMANENTLY
    /// CONSEQUENCE-FREE world-class capability (T07's Class 1 —
    /// CA-07): the cadence this arms is the consequence-free cut —
    /// the capability is the composition boundary's explicit
    /// assertion that NO application consumer of execution-history
    /// records exists or will ever exist in this composition (the
    /// eligible prefix unbounded by construction of the
    /// application), required at every (re)configuration (a restored
    /// spine re-asserts before its next compact; the cadence never
    /// fires on standing configuration a prior process once vouched
    /// for). Consequence-bearing worlds — any composition whose
    /// lanes read history — arm through
    /// [`Self::arm_retention_frontier`] instead, and the cadence
    /// cuts only up to the minimum consumer acknowledgment. Setting
    /// a policy never changes logical state — the fingerprint
    /// domains and save bytes are untouched by configuration alone;
    /// only a FIRING changes the history representation, through
    /// the same authenticated cut the explicit [`Spine::compact`]
    /// performs.
    pub fn set_retention_policy(
        &mut self,
        policy: RetentionPolicy,
        eligibility: ConsequenceFreedom,
    ) {
        self.retention = Some(policy);
        self.retention_eligibility = Some(RetentionEligibility::Freedom(eligibility));
    }

    /// Arms the consequence-bearing retention frontier (T07's
    /// Class 2): the cadence fires only up to the MINIMUM consumer
    /// acknowledgment, never on standing configuration. The
    /// frontier is IN-MEMORY per-consumer monotone state — named
    /// consumers acknowledge the prefix they can relinquish through
    /// [`Self::register_retention_consumer`] and
    /// [`Self::acknowledge_retention_through`], and the checkpoint's
    /// cut is clamped to `min(excess, chunk, eligible −
    /// summarized)` where `eligible` is the minimum acknowledgment.
    ///
    /// **THE EMPTY-FRONTIER RULE (fail-closed):** arming with ZERO
    /// registered consumers NEVER cuts — `min(∅)` is undefined and
    /// the design defines it as refusal, never as permission. A
    /// driver that arms the frontier and forgets to register its
    /// consumers sees [`RetentionStats::frontier_hold_ticks`] grow,
    /// not cuts; this is deliberate, and the register calls belong
    /// at the same configuration boundary as the arming. Arming is
    /// fresh: any prior eligibility (Class 1 capability or an
    /// earlier frontier's consumer registry) is replaced, and the
    /// new registry starts empty.
    ///
    /// The frontier never rides the wire (the CA-07 why-not,
    /// extended from the boolean token to every consumer ack): on
    /// restore every consumer re-registers and re-establishes its
    /// acknowledgment FROM ITS OWN DURABLE STATE — a restored
    /// process can never resume cutting on a vouch a prior process
    /// made and this one did not re-make. Setting the frontier
    /// never changes logical state; only a FIRING does, through the
    /// same authenticated cut the explicit [`Spine::compact`]
    /// performs.
    pub fn arm_retention_frontier(&mut self, policy: RetentionPolicy) {
        self.retention = Some(policy);
        self.retention_eligibility = Some(RetentionEligibility::Frontier {
            consumers: BTreeMap::new(),
        });
    }

    /// Registers a retention consumer onto the frontier (T07's
    /// Class 2 — the register rule): the consumer joins with
    /// `vouches_through`, its own durable read point in the GLOBAL
    /// EXECUTED ORDINAL space (record *n* is the *n*-th execution of
    /// the spine's lifetime — the same count space
    /// `summarized_records` already rides on the wire, so
    /// acknowledgments survive restore as ordinals even though the
    /// registry itself does not). The register rule: a joining
    /// consumer vouches for the STANDING cut — `vouches_through`
    /// must be at or above the current `summarized_records`, because
    /// the already-summarized prefix is unrecoverable and a consumer
    /// that still needs those records cannot be served (a typed
    /// [`RetentionRegisterError::NeedsSummarizedRecords`] refusal —
    /// the join-time impossibility confronted, never discovered at
    /// read time; the driver must handle it, the engine cannot make
    /// history reconstructible). A fresh consumer on an uncut spine
    /// registers at zero. The offered vouch also has a CEILING (R2):
    /// it must lie within the executed-ordinal space's extent
    /// (`summarized_records` + the retained tail) — a read point
    /// past records that were never executed is a caller bug refused
    /// typed
    /// ([`RetentionRegisterError::BeyondExecutedHistory`]), never
    /// clamped.
    ///
    /// The initial acknowledgment is the offered vouch (the §2.2
    /// sketch's "the current summarized prefix" is the register
    /// rule's FLOOR, not its ceiling: a consumer whose durable state
    /// already absorbed past the standing cut joins at its true
    /// point). An over-ack within the executed extent is the
    /// caller's trust boundary — the engine cannot verify a consumer
    /// read what it vouches (the design's honest limit); an under-ack
    /// merely holds the frontier.
    ///
    /// **THE PARTIAL-REGISTRATION BOUNDARY (R2's census answer)**:
    /// the frontier governs exactly the consumers REGISTERED on it —
    /// the minimum acknowledgment over the registry — and an
    /// application reader the driver does not register is outside
    /// the engine's knowledge entirely: no mechanism in this crate
    /// can see it, and its un-registered consequence lane is the
    /// DRIVER's failure, observable only through the driver's own
    /// discipline (the registry is the driver's census of its
    /// history readers, declared at the same configuration boundary
    /// as the arming; the counters expose the registered set's
    /// needs, never the unregistered world's). A driver uncertain of
    /// its reader census must not arm the frontier and cut on the
    /// partial minimum.
    pub fn register_retention_consumer(
        &mut self,
        id: RetentionConsumerId,
        vouches_through: u64,
    ) -> Result<(), RetentionRegisterError> {
        let summarized = self.standing_summarized_records();
        if vouches_through < summarized {
            return Err(RetentionRegisterError::NeedsSummarizedRecords {
                id,
                summarized_records: summarized,
                consumer_read_point: vouches_through,
            });
        }
        // The register rule's ceiling (R2): the executed-ordinal
        // space's extent — a vouch past records never executed is a
        // caller bug, fail-visible at join time.
        let executed_through = summarized + (self.ledger.len() - self.head) as u64;
        if vouches_through > executed_through {
            return Err(RetentionRegisterError::BeyondExecutedHistory {
                id,
                executed_through,
                offered_read_point: vouches_through,
            });
        }
        let Some(RetentionEligibility::Frontier { consumers }) = &mut self.retention_eligibility
        else {
            // The registry belongs to the frontier mode: registering
            // onto a spine armed with the Class-1 capability (or
            // with only a declared bound) is a wiring mistake
            // surfaced typed — never a silent registry entry the
            // checkpoint would ignore.
            return Err(RetentionRegisterError::FrontierNotArmed { id });
        };
        if let Some(&acknowledged_through) = consumers.get(&id) {
            return Err(RetentionRegisterError::AlreadyRegistered {
                id,
                acknowledged_through,
            });
        }
        consumers.insert(id, vouches_through);
        Ok(())
    }

    /// Advances a registered consumer's acknowledgment through
    /// global executed ordinal `through` (the first `through`
    /// execution records of the lifetime are releasable by this
    /// consumer's vouch). MONOTONE and fail-closed: a regressing
    /// value is a typed [`RetentionAckError::Regression`] refusal
    /// (monotonicity is enforced, never assumed), an unknown
    /// consumer a typed [`RetentionAckError::UnknownConsumer`]
    /// refusal (the registry is explicit), and — R2's ceiling — a
    /// value beyond the executed-ordinal space's extent
    /// (`summarized_records` + the retained tail) is a typed
    /// [`RetentionAckError::BeyondExecutedHistory`] refusal: an ack
    /// for records that were never executed is a caller bug the
    /// engine fails visible, never clamps (the frontier must never
    /// vouch for records that do not exist). A consumer acknowledging
    /// only what it has DURABLY processed holds the frontier through
    /// every unknown/indeterminate commit — the engine never
    /// resolves an unknown into an ack (the persist side's
    /// settled-transaction watermark rule).
    ///
    /// **THE TRUST BOUNDARY (R2's answer on authenticated progress —
    /// the T07 design §8 re-confirmed)**: within the executed extent
    /// the ack is still a caller assertion — named, monotone,
    /// per-consumer, observable, never persisted, but not
    /// cryptographically proven against what the consumer read. The
    /// cheap strengthening was considered and is RECORDED here, not
    /// implemented: the ack carrying `(ordinal, digest)` — the tail
    /// hash the consumer absorbed, the frontier storing the pair. It
    /// was deferred in the design (§8: "adds a per-ack O(live) hash
    /// with no enforcement against a lying consumer") and that
    /// reasoning still holds: a caller that mis-reports its ordinal
    /// can mis-report its digest just as cheaply (both are values the
    /// same caller computes), so the pair authenticates byte-ACCESS,
    /// not durable ABSORPTION — it cannot close the lying-consumer
    /// gap the trust boundary names, while costing a per-ack O(live)
    /// hash and a per-consumer digest store. The engine's own
    /// authenticated prefix-summary chain could anchor such a pair (a
    /// content-bound ack would carry the chain value at its ordinal),
    /// but the engine retains only the latest link, so verification
    /// would need either a per-ordinal digest store (heavy machinery,
    /// explicitly out) or trust in the pair anyway (no gain). The
    /// honest claim stands: no standing assertion, no fabricated
    /// proof, every cut min-vouched, every refusal observable — not
    /// "consumers cannot lie." Re-open only with evidence of a real
    /// mis-ack class the ordinal ceiling does not catch.
    ///
    /// After an explicitly authorized [`Spine::compact_authorized`]
    /// cut PAST a consumer's acknowledgment (the administrative
    /// override — the frontier polices the automatic path AND the
    /// ordinary explicit [`Spine::compact`]), the consumer's vouch
    /// sits below the standing cut: the frontier accounting stays
    /// coherent fail-closed (the clamp saturates at zero) until the
    /// consumer's acknowledgment catches up past the new
    /// `summarized_records`; an ack still below the standing cut is
    /// accepted (progress toward catching up) as long as it does
    /// not regress below the consumer's own prior value.
    pub fn acknowledge_retention_through(
        &mut self,
        id: RetentionConsumerId,
        through: u64,
    ) -> Result<(), RetentionAckError> {
        // Computed before the registry borrow: the executed-ordinal
        // space's extent — the summarized prefix plus the retained
        // tail (the count identity `summarized + retained ==
        // executed`).
        let executed_through =
            self.standing_summarized_records() + (self.ledger.len() - self.head) as u64;
        let Some(RetentionEligibility::Frontier { consumers }) = &mut self.retention_eligibility
        else {
            return Err(RetentionAckError::UnknownConsumer { id });
        };
        let Some(acknowledged) = consumers.get_mut(&id) else {
            return Err(RetentionAckError::UnknownConsumer { id });
        };
        if through < *acknowledged {
            return Err(RetentionAckError::Regression {
                id,
                acknowledged_through: *acknowledged,
                attempted_through: through,
            });
        }
        // The ack ceiling (R2): an ack for ordinals that were never
        // executed is a caller bug, fail-visible.
        if through > executed_through {
            return Err(RetentionAckError::BeyondExecutedHistory {
                id,
                executed_through,
                attempted_through: through,
            });
        }
        *acknowledged = through;
        Ok(())
    }

    /// The per-consumer frontier lag (T07's observability surface):
    /// the consumer's distance behind the LEADING registered
    /// acknowledgment — which consumer is the gate, by name.
    /// `None` when the id is not registered (or no frontier is
    /// armed); zero when this consumer IS the leader. The lagging
    /// consumer's owner sees the ledger's growth as its own
    /// conscious decision ([`RetentionStats::refused_ticks`] and
    /// [`RetentionStats::frontier_hold_ticks`] count the held
    /// ticks; this accessor names the holder).
    pub fn retention_consumer_lag(&self, id: RetentionConsumerId) -> Option<u64> {
        let RetentionEligibility::Frontier { consumers } = self.retention_eligibility.as_ref()?
        else {
            return None;
        };
        let leading = consumers.values().copied().max()?;
        let own = *consumers.get(&id)?;
        Some(leading - own)
    }

    /// Converts an execution identity to its GLOBAL EXECUTED
    /// ORDINAL (the acknowledgment space): `Some(n)` where the
    /// record is the *n*-th execution of the spine's lifetime and
    /// sits in the RETAINED tail; `None` when the identity is not
    /// in the retained tail (not yet executed, or already
    /// summarized — the summarized prefix cannot be mapped back,
    /// by design). A driver-cadence convenience: O(live) scan of
    /// the verbatim tail, never in the tick loop; consumers that
    /// count what they read never need it.
    pub fn retention_ordinal_of(&self, id: EventId) -> Option<u64> {
        let summarized = self.standing_summarized_records();
        let ordinal = self.ledger[self.head..]
            .iter()
            .position(|record| record.id.seq == id.seq)? as u64;
        Some(summarized + ordinal + 1)
    }

    /// The standing summarized prefix (the register rule's floor):
    /// zero on a `Full` spine, the compacted history's cumulative
    /// `summarized_records` otherwise.
    fn standing_summarized_records(&self) -> u64 {
        self.compacted
            .as_ref()
            .map(|compacted| compacted.summarized_records)
            .unwrap_or(0)
    }

    /// Declares the retention bound WITHOUT any eligibility
    /// (CA-07's refusal arm): the checkpoint observes the threshold
    /// but REFUSES to cut — the refusal counted in
    /// [`RetentionStats::refused_ticks`], the ledger's growth past
    /// the bound exposed by [`Self::retention_lag_records`]. This is
    /// the state for a driver that knows its RAM bound but has not
    /// (or no longer) proven eligibility: never a silent default,
    /// never a cut on unproven standing. Arming afterwards is a
    /// fresh [`Self::set_retention_policy`] (Class 1) or
    /// [`Self::arm_retention_frontier`] (Class 2) call — the bound
    /// and the proof together.
    pub fn set_retention_bound(&mut self, policy: RetentionPolicy) {
        self.retention = Some(policy);
        // A bound change re-opens the eligibility question: a prior
        // arming vouched for cutting under the old bound's cadence,
        // so it does not survive the reconfiguration — the Class-1
        // capability is dropped AND the frontier's consumer registry
        // with it (a fresh arming re-registers; the register rule
        // re-derives every vouch from the consumers' own durable
        // state).
        self.retention_eligibility = None;
    }

    /// Removes the policy — the explicit opt-out. Future ticks never
    /// auto-compact; an already-compacted history STAYS compacted
    /// (compaction is not reversible — the discarded records are never
    /// reconstructible), and the observational counters freeze at
    /// their last values.
    pub fn clear_retention_policy(&mut self) {
        self.retention = None;
        self.retention_eligibility = None;
    }

    /// The configured policy, if any. Never serialized: a restored
    /// spine reports `None` until the driver re-configures.
    pub fn retention_policy(&self) -> Option<RetentionPolicy> {
        self.retention
    }

    /// Whether the configured policy's cadence is ARMED — armed with
    /// SOME eligibility (T07's two-class model): the Class-1
    /// [`ConsequenceFreedom`] capability, OR a frontier with at
    /// least one registered consumer (an armed-but-unregistered
    /// frontier reports `false` — the empty-frontier fail-closed
    /// rule; its threshold crossings are counted as refusals, never
    /// cut). A declared-but-unarmed policy (see
    /// [`Self::set_retention_bound`]) refuses instead, observably.
    pub fn retention_armed(&self) -> bool {
        match &self.retention_eligibility {
            Some(RetentionEligibility::Freedom(_)) => true,
            Some(RetentionEligibility::Frontier { consumers }) => !consumers.is_empty(),
            None => false,
        }
    }

    /// How far the retained ledger sits ABOVE the configured
    /// policy's resident bound (CA-07's lag observer): zero at or
    /// under the bound; the growth past it otherwise — the
    /// hysteresis band's normal float, a misconfigured chunk below
    /// the sustained rate's drift, or an unarmed policy's refused
    /// accumulation (with [`RetentionStats::refused_ticks`], the
    /// refusal made visible instead of silent). Zero with no policy
    /// configured (no bound is declared, so no lag is defined).
    pub fn retention_lag_records(&self) -> u64 {
        match self.retention {
            Some(policy) => ((self.ledger.len() - self.head) as u64)
                .saturating_sub(policy.resident_bound_records()),
            None => 0,
        }
    }

    /// Observational retention counters (never fingerprinted, never
    /// serialized; see [`RetentionStats`]).
    pub fn retention_stats(&self) -> RetentionStats {
        self.retention_stats
    }

    /// THE POLICY CHECKPOINT (A22-core): the cadence's one firing
    /// site, called at the END of [`Self::run_tick`] — every drain
    /// phase has completed and the lane report is assembled, so
    /// compaction can never interrupt execution, parking, or waiter
    /// release. Fires when the retained ledger exceeds
    /// `retain + chunk` (the hysteresis band), summarizing
    /// `min(excess, chunk)` records through the existing compaction —
    /// at the gate exactly one chunk — and records the invocation in
    /// the observational counters. A no-op with no policy configured.
    ///
    /// **THE ELIGIBILITY GATE (CA-07, T07's two-class model):**
    /// firing additionally requires an ARMED eligibility. The
    /// Class-1 capability ([`Self::set_retention_policy`]) leaves the
    /// cut at `min(excess, chunk)` — the world class asserts the
    /// eligible prefix is unbounded. The frontier
    /// ([`Self::arm_retention_frontier`]) CLAMPS the cut to
    /// `min(excess, chunk, eligible − summarized)` where `eligible`
    /// is the minimum registered consumer acknowledgment: a fully
    /// held frontier (or an armed-but-empty one — the empty-frontier
    /// fail-closed rule) refuses exactly like an unarmed policy —
    /// counted in [`RetentionStats::refused_ticks`] AND
    /// [`RetentionStats::frontier_hold_ticks`], the shortfall
    /// exposed in [`RetentionStats::retention_frontier_lag_records`]
    /// and per consumer in [`Self::retention_consumer_lag`] — never
    /// a silent skip, never a discard to keep RAM under a target.
    /// A declared-but-unarmed policy (see [`Self::set_retention_bound`])
    /// REFUSES here when the threshold is exceeded: the cut is never
    /// made on unproven standing, and the lag is never silent.
    ///
    /// The cut is a valid compaction window BY CONSTRUCTION: the gate
    /// guarantees `excess ≥ chunk ≥ 1`, the frontier clamp only ever
    /// lowers the cut, and the firing additionally requires
    /// `cut ≥ 1`, so the window retains ≥ `retain` ≥ 1 records and
    /// summarizes ≥ 1 — neither typed refusal of [`Self::compact`]
    /// is reachable; the `expect` documents the invariant, it never
    /// fires.
    pub(super) fn apply_retention_policy(&mut self) {
        let Some(policy) = self.retention else {
            return;
        };
        let ledger_len = (self.ledger.len() - self.head) as u64;
        let threshold = policy.resident_bound_records();
        if ledger_len <= threshold {
            return;
        }
        // The cut the POLICY would take at this tick, absent any
        // consumer frontier (the excess above the verbatim window,
        // chunk-bounded) — the frontier can only veto or clamp it,
        // never widen it.
        let policy_cut = (ledger_len - policy.retain.get()).min(policy.chunk.get());
        match &self.retention_eligibility {
            None => {
                self.retention_stats.refused_ticks += 1;
                if self.diag.would_log(Level::Info) {
                    self.diag.log(
                        Level::Info,
                        format!(
                            "retention threshold exceeded at {} (retained {ledger_len} > bound \
                             {threshold}) without eligibility — refusing to cut; lag {} records",
                            self.clock,
                            ledger_len - threshold
                        ),
                    );
                }
            }
            Some(RetentionEligibility::Freedom(_)) => {
                self.fire_retention(ledger_len, policy_cut);
            }
            Some(RetentionEligibility::Frontier { consumers }) => {
                // The frontier value: the minimum registered
                // acknowledgment, in global executed ordinals; the
                // releasable pool is what sits above the standing
                // summarized prefix. An empty registry is the
                // empty-frontier fail-closed rule (min(∅) is a
                // refusal, never a permission).
                let summarized = self.standing_summarized_records();
                let eligible = consumers.values().copied().min();
                let releasable = eligible.map_or(0, |ack| ack.saturating_sub(summarized));
                // The frontier lag: how many records the policy
                // could have cut but the consumers have not
                // released (zero when the frontier released the
                // policy's full want; the policy's full want when
                // the frontier holds everything).
                self.retention_stats.retention_frontier_lag_records =
                    policy_cut.saturating_sub(releasable);
                let cut = policy_cut.min(releasable);
                if cut == 0 {
                    self.retention_stats.refused_ticks += 1;
                    self.retention_stats.frontier_hold_ticks += 1;
                    if self.diag.would_log(Level::Info) {
                        let held_by = match eligible {
                            None => "no consumer registered".to_string(),
                            Some(min_ack) => format!(
                                "{} consumer(s) holding at eligible ordinal {min_ack}",
                                consumers.len()
                            ),
                        };
                        self.diag.log(
                            Level::Info,
                            format!(
                                "retention threshold exceeded at {} (retained {ledger_len} > \
                                 bound {threshold}) with the frontier held ({held_by}; \
                                 summarized {summarized}, releasable {releasable}, policy want \
                                 {policy_cut}) — refusing to cut; frontier lag {} records",
                                self.clock, self.retention_stats.retention_frontier_lag_records
                            ),
                        );
                    }
                } else {
                    self.fire_retention(ledger_len, cut);
                }
            }
        }
    }

    /// Fires one policy compaction of `cut` records (the invocation
    /// the eligibility gate admitted — Class 1 unclamped, Class 2
    /// clamped to the frontier): the shared firing tail of
    /// [`Self::apply_retention_policy`]'s two armed arms, routed
    /// through the ORDINARY [`Self::compact`] (one compaction
    /// authority — the frontier gate included; the cadence's cut is
    /// frontier-clamped by construction, so the gate's refusal is as
    /// unreachable here as the window refusals). The cut is a valid
    /// compaction window by the caller's construction
    /// (`1 ≤ cut ≤ excess = ledger_len − retain`, so the window
    /// retains ≥ `retain` ≥ 1 records and summarizes ≥ 1).
    fn fire_retention(&mut self, ledger_len: u64, cut: u64) {
        let retained = ledger_len - cut;
        self.compact(retained).expect(
            "the retention policy's cut is a valid compaction window by construction: the \
             threshold gate guarantees excess ≥ chunk ≥ 1, the frontier clamp only ever \
             lowers it, and the firing requires cut ≥ 1, so the window retains ≥ retain ≥ 1 \
             records and summarizes ≥ 1; the consumer-frontier gate equally cannot refuse — \
             the Frontier arm fires only cut ≤ releasable = min-ack − summarized, so the \
             post-cut summarized prefix never exceeds the minimum acknowledgment (and the \
             Freedom arm carries no frontier to hold) — neither typed refusal of \
             Spine::compact is reachable",
        );
        self.retention_stats.compactions += 1;
        self.retention_stats.summarized_total += cut;
        self.retention_stats.last_chunk = cut;
        self.retention_stats.max_chunk = self.retention_stats.max_chunk.max(cut);
        if self.diag.would_log(Level::Info) {
            self.diag.log(
                Level::Info,
                format!(
                    "retention policy compacted {cut} records at {} (retained {retained}, \
                     cumulative summarized {})",
                    self.clock, self.retention_stats.summarized_total
                ),
            );
        }
    }
}
