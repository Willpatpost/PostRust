//! The event spine: canonical campaign clock, scheduling with deterministic
//! `(due, seq)` queue priority, cross-class causal dependencies, per-tick
//! budget with the near/far lane policy, the housekeeping allowance that
//! bounds parked-transition and waiter-release work per drain phase (B01),
//! the execution ledger with its opt-in retention policy (A22-core), and
//! the safe processed-through watermark.
//!
//! Stage 3 (`docs/TECH-ARCHITECTURE.md` §2.4, §6; swept 2026-11-28,
//! recoverable at `ba46501`): near and far lanes with
//! the three-phase budget policy — the near reservation is a **guaranteed
//! allocation, not a ceiling**: (1) near-field events execute up to the
//! reservation, (2) far-field events up to the nonreserved capacity, and
//! (3) remaining budget redistributes near-first (reviewer clarification
//! 2026-10-20). The legacy constructors keep `near_reserve == budget`,
//! reproducing the Stage 0 single-lane behavior exactly; the Stage 0
//! fingerprint domain ("engine-core/spine/2") is untouched and stays
//! byte-identical, while the new lane-aware domain ("spine-lanes/1")
//! represents the lane classification and reservation as authoritative
//! state. Regions, LOD levels, and persistence still attach above this
//! core in their stages.
//!
//! The execution-ledger retention policy (A22-core, P2 design §6.2): the
//! ledger is diagnostic history — the identity/dedup authority is the
//! unfinished complement (`seq < next_seq && !unfinished`), never the
//! ledger — so an opt-in [`RetentionPolicy`] bounds the ledger's resident
//! size by firing the existing explicit [`Spine::compact`] at the tick
//! boundary, chunk-bounded per invocation. The default is no policy:
//! exactly today's behavior, byte for byte.
//!
//! # The housekeeping cost model (T08 §2 — the audit's demanded split)
//!
//! With execution budget `B`, the admission caps `D`/`F`/`K`
//! ([`HousekeepingAdmission`]), `n` the pending population, and
//! `hk ≤ 4.5·B + 4F` the whole-tick housekeeping-unit bound (see
//! `housekeeping_cap`'s ceiling paragraph), the ENGINE-bounded work
//! per tick is the closed form
//! `O(B·(F + K·(D + log n)) + hk·D·log n)`:
//!
//! | Work class | Per-unit engine cost | Per-tick count bound |
//! |---|---|---|
//! | Execution (the drain's execute arm) | ledger push (amortized O(1)), `unfinished` word update (expected O(1)), stats | ≤ B |
//! | — its atomic waiter release | one O(1) `try_unblock` per registered waiter | ≤ B·F (registered ⊆ declared) |
//! | — its follow-up admissions | O(D) validation + O(log n) push (cropped at K) | ≤ B·K |
//! | Park (the drain's park arm) | O(D) unmet scan + ≤ D `waiting_on` inserts (O(log n) each) + O(1) hashed counter insert + O(log n) blocked insert | ≤ Σ allowances ≤ 4.5·B |
//! | Heap churn | O(log n) per push/pop | ≤ (B + parks + unblocks) · O(log n) |
//! | Declared-fan-in upkeep | O(1) hashed entry op per site | ≤ B + parks, allocation-free in reserve |
//! | Stale entries | `NotBlocked` charged (the charge identity); the lifecycle keeps the arm unreachable | 0 in admitted graphs |
//! | Compaction (T07) | per firing: chunk-bounded SHA-256 + head bump; amortized ≤ one move per discarded record | policy-bounded |
//! | Class index (CA-08) | O(log n) membership update per transition | ≤ the counts above |
//!
//! The `log n` term is the pending population's heap/B-tree depth —
//! the engine's per-tick work is population-log, never
//! population-linear. The T09 regional-locality finding's queued
//! half is closed by the keyed lane's named extraction — O(m log N)
//! per class-keyed transition without scanning unrelated events
//! once the class index materializes. A world with transition groups
//! adopts keyed queues when the first grouped event enters the spine.
//! Other worlds retain the plain heap until an indexed operation.
//! Predicate queries retain their canonical ordering (IA-02).
//!
//! **The ceiling's precise scope (R3, D-EE-11 — not a universal
//! claim over the CURRENT configuration):** the closed form holds
//! for work admitted under the caps in force at each obligation's
//! admission. Two documented classes of already-admitted work can
//! exceed the CURRENT config's caps, both bounded by the graph's
//! own admitted shape — a finite, deterministic integer recorded in
//! the graph, never an un-bound:
//!
//! 1. **Runtime tightening** ([`Spine::set_admission_bounds`]) binds
//!    FUTURE admissions immediately but never re-bounds obligations
//!    already admitted: their waiter release is bounded by the
//!    admission-time fan-in (re-checking at the transition would
//!    strand waiters — violating the E-10 all-or-nothing release —
//!    or mutate canonical state; the same reasoning that rejects
//!    restore-time enforcement). K tightens at every SUBSEQUENT
//!    execution (follow-ups have no pre-admission).
//! 2. **A restored legacy save** may carry a waiter list above the
//!    restored spine's configured F: restore is fail-closed on
//!    corruption, never on config, so the graph is admitted as-is
//!    and its ONE-TIME legacy release is bounded by the saved
//!    graph's own F-shape.
//!
//! The per-tick bound is therefore stated at the admission-epoch
//! maximum (the loosest caps under which any live obligation was
//! admitted, or the saved graph's own shape), never as a universal
//! configured-work ceiling — "admitted existing graphs can exceed
//! the current caps" is the honest sentence, and the divergence is
//! observable (`dependency_registrations` against
//! [`HousekeepingStats::waiter_visits`]) never silent.
//!
//! **External handler cost — NOT engine-bounded, stated plainly:**
//! handler bodies (`World::execute` runs arbitrary user code inside
//! `execute_now` — the engine bounds its own bookkeeping around the
//! handler, never the handler); the follow-up count a handler
//! ATTEMPTS beyond K (the engine admits ≤ K per execution and crops
//! the rest fail-visibly — the typed `try_*` submission and the
//! [`ExecCtx::follow_up_admissions_remaining`] reservation query
//! make the refusal synchronous at the producer (R3), but the
//! emission effort is the handler's own cost); and driver-side
//! costs (world fingerprinting, enabled diagnostics, the driver's
//! own scheduling and retention-consumer policy).
//!
//! # T08 measurement obligations — MEASURED (D-EE-11, the matrix lane)
//!
//! The four §8 obligations, executed on the pod as inline batteries
//! (`the_sustained_matrix_measures_the_housekeeping_per_execution_ratio`,
//! `the_default_cap_headroom_audit_measures_observed_maxima`,
//! `the_production_scale_composite_pins_the_per_tick_ceiling_at_the_caps`,
//! and
//! `the_declared_vs_registered_gap_measures_the_f_cap_conservatism`);
//! every number a deterministic integer measured at this tree —
//! these rows are what close B01 alongside the landed bounds:
//!
//! 1. **The 1.5× `[ASSUMPTION]` re-pin: CONFIRMED from measured
//!    actuals** (see `housekeeping_cap`): the worst healthy
//!    per-tick housekeeping-per-execution ratio across the sustained
//!    matrix is 2048/2049 ≈ 1.00 (the aligned production herd's
//!    drain tick); the saturated 50%-declarer mix holds 0.99 at
//!    budget saturation; the E-8 sustained shape 0.00; the
//!    adversarial 600-herd at budget 100 trips at 6.0 — the cutoff
//!    by design. 1.5× retains ≥ 50% headroom over the worst healthy
//!    ratio; no correction needed; the multiple re-pinned in place.
//! 2. **The default-cap headroom audit**: observed maxima across the
//!    production matrix cells D=2 / F=2048 / K=1 (workspace fixture
//!    census 3/2048/3) — headroom 21×/2×/341×. F is the tightest
//!    (exactly 2× over the lanes herd fixture, deliberate — that
//!    fixture is the landed B01 semantics' conscious pin);
//!    recommendation: keep the defaults (provisional and
//!    configurable per the owner's conditions, the typed refusals
//!    and crop counters surfacing any production overflow loudly).
//! 3. **The composite per-tick actual at production scale**: the
//!    adversarial composite at the DEFAULT caps (B=200, four
//!    max-fan-in herds whose declarers carry all four prerequisites
//!    — three decrement phases and one unblock phase, one full-F
//!    atomic release per drain phase in ONE tick, plus the parking
//!    storm, the 2000-emission follow-up emitter at K, and the
//!    64-dep declarer at D) pins the worst tick at exactly
//!    16384 = 4F against the 17284 = 4.5·B + 4F ceiling (94.8%) —
//!    the closed form verified empirically at scale.
//! 4. **The declared-vs-registered gap**: the F cap's conservatism
//!    measured at the alignment corners — the staggered corner
//!    consumes 100 declarations of F budget for ZERO registered
//!    waiters (100% conservative), the aligned corner is exact
//!    (declared == registered), and the 50/50 production mix
//!    consumes 2:1 (the release walks half the budgeted fan-in; at
//!    F=100 the 101st declaration refuses while at most 50 park).
//!    The gap is the mix's staggered fraction — bounded, observable
//!    through `dependency_registrations` against the map, and
//!    nowhere near tight at the defaults (production fan-in ≤ 8 vs
//!    F=4096); no registered-count cap warranted (the §3.1
//!    park-time livelock rejection stands).

mod ordered;
use ordered::PlainLane;
mod unfinished;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasher, Hasher};
use std::num::{NonZeroU32, NonZeroU64};
use unfinished::Unfinished;

use crate::clock::Tick;
use crate::diag::{Diagnostics, Level};
use crate::event::{
    Event, EventClass, EventId, EventSpec, ExecutionRecord, Field, Schedule, ScheduleKind,
};
use crate::fingerprint::Fingerprinter;
use crate::sha256::{Sha256, digest};
use crate::wire::{
    Decoder, Encoder, MAX_BYTE_LEN, MAX_COLLECTION_COUNT, MAX_TAG_LEN, SAVE_DOMAIN, SAVE_DOMAIN_V2,
    SAVE_FORMAT_VERSION, SAVE_FORMAT_VERSION_V2, SPINE_DOMAIN, SPINE_HISTORY_DOMAIN, SaveError,
    SaveWorld,
};

/// Game-side event handler. Implemented by the application, never by the
/// engine — game policy stays outside reusable engine mechanisms by
/// *placement*, whatever form it takes (code, data, configuration, or a
/// future scripting layer) (`docs/TECH-ARCHITECTURE.md` §1 P5, review
/// correction 4; swept 2026-11-28, recoverable at `ba46501`).
pub trait World {
    /// Optional secondary key for suspending part of a class without
    /// changing event identity. It must depend only on these wire fields.
    fn transition_group(_class: EventClass, _payload: u64) -> Option<u64>
    where
        Self: Sized,
    {
        None
    }

    /// Executes one event. Follow-ups are scheduled through `ctx`; the
    /// handler never reaches into the spine directly.
    fn execute(&mut self, event: &Event, ctx: &mut ExecCtx);

    /// Feeds canonical logical state into `fp`. Order-stable by contract:
    /// nothing derived from unordered iteration may reach a fingerprint.
    fn fingerprint(&self, fp: &mut Fingerprinter);
}

/// The typed admission outcome of one follow-up submission (T08's K
/// cap, the R3 contract): what the admission bound did with the
/// handler's emission — the SYNCHRONOUS producer-facing signal that
/// publishes at emission, inside `World::execute`, beside (never
/// replacing) the after-the-drain telemetry
/// ([`HousekeepingStats::follow_ups_cropped`] + the Error-level
/// diagnostic, both published by `execute_now` after the handler
/// returns).
///
/// [`Admitted`](Self::Admitted) — the submission is buffered and
/// will be scheduled atomically with the executing event (the E-10
/// discipline). [`BeyondAdmissionCap`](Self::BeyondAdmissionCap) —
/// the submission lay beyond K: NOT buffered, NOT scheduled,
/// counted and logged fail-visibly — and now ALSO refused typed at
/// the producer, so a handler whose follow-ups are mandatory
/// consequence-bearing gameplay events learns the refusal IN HAND
/// and decides (retain the work in world state and re-emit from a
/// later execution through the pump pattern, restructure the
/// emission, or raise the cap through [`Spine::set_admission_bounds`]).
/// A diagnostic counter is not a substitute for the producer
/// knowing: the owner's rule — mandatory consequence-bearing
/// gameplay events are never discarded for a performance budget —
/// splits at the placement boundary the architecture draws (game
/// policy stays outside engine mechanisms): the ENGINE's half is to
/// never discard without telling the producer synchronously (this
/// type) and to make the budget admission-time-known
/// ([`ExecCtx::follow_up_admissions_remaining`]); what the handler
/// then does with a refusal is game policy.
///
/// NOT `#[must_use]` deliberately: the legacy `()`-returning
/// [`ExecCtx::follow_up`]/[`ExecCtx::schedule_at`]/
/// [`ExecCtx::follow_up_in_field`] keep their exact T08 semantics
/// for every existing caller (the crop still counted fail-visibly,
/// the telemetry unchanged), and handlers opt into the typed
/// contract through the `try_*` mirrors.
///
/// THE PARKED OWNER DECISION (recorded here, nothing decided per
/// the standing rule): whether the ENGINE itself must preserve
/// over-K mandatory emissions — **deterministic deferral**, the
/// excess re-queued for a later tick with ordering guarantees.
/// Rejected for this landing: the deferral queue is new canonical
/// state (it must ride the wire, breaking save byte-identity — or
/// the excess is scheduled immediately under a later due, which is
/// admission, un-bounding the ≤ B·K per-tick ceiling), and it
/// changes gameplay-visible consequence timing (a mandatory
/// consequence landing ticks after its cause) — an owner-level
/// gameplay semantics decision. RE-OPEN CONDITION: an owner ruling
/// that engine-side preservation is required for a real handler
/// class that cannot restructure under K; until then the
/// transactional pattern (the reservation query + this typed
/// refusal + world-state retention and re-emission) loses nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowUpAdmission {
    /// The submission is buffered and will be scheduled atomically
    /// with the executing event.
    Admitted,
    /// The submission lay beyond the K admission bound
    /// ([`HousekeepingAdmission::max_follow_ups`]): not buffered,
    /// not scheduled, counted in
    /// [`HousekeepingStats::follow_ups_cropped`] and logged — and
    /// refused typed here, at the producer, synchronously.
    BeyondAdmissionCap {
        /// The configured cap K the submission exceeded.
        cap: u32,
    },
}

/// Handler context: what an executing event may observe and enqueue.
pub struct ExecCtx<'a> {
    executed_tick: Tick,
    /// The complement-of-unfinished executed-membership view: the
    /// unfinished-id index plus the allocation frontier. Identical
    /// semantics to the replaced per-identity executed set (the E3
    /// selection — see [`Spine::is_executed`]).
    unfinished: &'a Unfinished,
    next_seq: u64,
    /// Lane of the currently executing event: handler follow-ups inherit
    /// their cause's lane (Stage 3 decision — chained work stays in its
    /// lane; an explicit override API is deferred until a use case
    /// exists).
    field: Field,
    follow_ups: Vec<EventSpec>,
    /// The K admission bound's remaining slots for this execution
    /// (T08 §4.3): initialized to
    /// [`HousekeepingAdmission::max_follow_ups`] at `ExecCtx`
    /// construction (the single construction site lives in
    /// `Spine::execute_now`), decremented per buffered follow-up.
    /// The slots are reserved BEFORE the handler runs — the
    /// transactional contract (R3) publishes them through
    /// [`Self::follow_up_admissions_remaining`] so the handler's
    /// admission budget is known before it mutates world state.
    admissions_remaining: u32,
    /// The configured K this execution's admissions were budgeted
    /// from (carried so the typed refusal can name its cap — see
    /// [`FollowUpAdmission::BeyondAdmissionCap`]).
    admission_cap: u32,
    /// Follow-up emissions cropped at emission by the K bound —
    /// beyond the cap the emission is not buffered, not scheduled,
    /// and counted; `execute_now` publishes the total into
    /// [`HousekeepingStats::follow_ups_cropped`] after the drain
    /// (never silent: the counter plus an `Error`-level diagnostic
    /// line). Cropping at EMISSION also bounds the scratch buffer's
    /// steady-state element capacity at K.
    crops: u32,
}

impl<'a> ExecCtx<'a> {
    /// The tick at which the current event is actually executing.
    pub fn executed_tick(&self) -> Tick {
        self.executed_tick
    }

    pub fn is_executed(&self, id: EventId) -> bool {
        id.seq < self.next_seq && !self.unfinished.contains(&id.seq)
    }

    /// The transactional reservation query (R3, D-EE-11): the number
    /// of further follow-up submissions THIS execution will admit
    /// under the K bound — the per-execution slots, reserved at
    /// `ExecCtx` construction before the handler runs, published
    /// here so the handler's contract is admission-time-known: a
    /// handler about to apply a world mutation with N mandatory
    /// consequences can check the budget first, apply-and-emit what
    /// fits, and retain the remainder in its own state for a later
    /// execution's fresh budget (the pump pattern) — the engine
    /// never discards a submission without telling the producer,
    /// and the producer never mutates blind to its budget. Pure,
    /// allocation-free, deterministic (a function of (K, emissions
    /// so far) — never wall-clock).
    pub fn follow_up_admissions_remaining(&self) -> u32 {
        self.admissions_remaining
    }

    /// The K admission gate (T08 §4.3, the R3 typed form): one slot
    /// per buffered follow-up; beyond the cap the submission is NOT
    /// buffered, NOT scheduled, counted — and refused TYPED at the
    /// producer, synchronously, at emission ([`FollowUpAdmission`])
    /// — a config outcome deliberately distinct from the
    /// dependency-shape refusals (`invalid_dropped`, a fingerprinted
    /// Stats class): a crop is the admission policy speaking,
    /// fail-visible through the typed refusal AND the counter AND
    /// the `Error`-level diagnostic.
    fn admit(&mut self, spec: EventSpec) -> FollowUpAdmission {
        if self.admissions_remaining == 0 {
            self.crops += 1;
            return FollowUpAdmission::BeyondAdmissionCap {
                cap: self.admission_cap,
            };
        }
        self.admissions_remaining -= 1;
        self.follow_ups.push(spec);
        FollowUpAdmission::Admitted
    }

    /// Schedules an execution-relative follow-up: due = executed_tick +
    /// `delay`. Anchors to *actual* execution, not to the event's intended
    /// time — an overdue cause shifts its effects honestly instead of
    /// stacking impossible deadlines (`docs/TECH-ARCHITECTURE.md` §3.2;
    /// swept 2026-11-28, recoverable at `ba46501`).
    /// Beyond the K admission bound
    /// ([`HousekeepingAdmission::max_follow_ups`]) the emission is
    /// cropped at emission — never silently (see `Self::admit`).
    pub fn follow_up(
        &mut self,
        delay: u64,
        class: EventClass,
        payload: u64,
        depends_on: Vec<EventId>,
    ) {
        let _ = self.try_follow_up(delay, class, payload, depends_on);
    }

    /// The typed mirror of [`Self::follow_up`] (R3, D-EE-11): the
    /// submission beyond K refuses typed at the producer —
    /// [`FollowUpAdmission::BeyondAdmissionCap`] names the cap in
    /// hand, inside the handler, at emission; the admitted
    /// submission behaves exactly like the legacy form. See
    /// [`FollowUpAdmission`] for the contract and the parked
    /// owner decision.
    pub fn try_follow_up(
        &mut self,
        delay: u64,
        class: EventClass,
        payload: u64,
        depends_on: Vec<EventId>,
    ) -> FollowUpAdmission {
        self.admit(EventSpec {
            class,
            schedule: Schedule::ExecutionRelative {
                origin: self.executed_tick,
                delay,
            },
            payload,
            field: self.field,
            depends_on,
        })
    }

    /// Schedules at a fixed logical time. `tick` may lie in the past — a
    /// late arrival; the spine records it and the safe watermark can
    /// retreat. Beyond the K admission bound the emission is cropped
    /// at emission (see `Self::admit`).
    pub fn schedule_at(
        &mut self,
        tick: Tick,
        class: EventClass,
        payload: u64,
        depends_on: Vec<EventId>,
    ) {
        let _ = self.try_schedule_at(tick, class, payload, depends_on);
    }

    /// The typed mirror of [`Self::schedule_at`] (R3, D-EE-11): the
    /// submission beyond K refuses typed at the producer (see
    /// [`Self::try_follow_up`] and [`FollowUpAdmission`]).
    pub fn try_schedule_at(
        &mut self,
        tick: Tick,
        class: EventClass,
        payload: u64,
        depends_on: Vec<EventId>,
    ) -> FollowUpAdmission {
        self.admit(EventSpec {
            class,
            schedule: Schedule::AtLogicalTime { due: tick },
            payload,
            field: self.field,
            depends_on,
        })
    }

    /// Schedules an execution-relative follow-up in an **explicit lane**
    /// — the Stage 3 "deferred until a use case exists" override, whose
    /// use case is Stage 4's dynamic near/far classification: the
    /// workload classifies each *new* follow-up under the region's
    /// current policy, while live obligations keep their creation-time
    /// lane (reclassified only through the explicit transition
    /// operation, [`Spine::reclassify_matching`]). Identity,
    /// dependencies, and accounting are identical to [`Self::follow_up`].
    /// Beyond the K admission bound the emission is cropped at
    /// emission (see `Self::admit`).
    pub fn follow_up_in_field(
        &mut self,
        field: Field,
        delay: u64,
        class: EventClass,
        payload: u64,
        depends_on: Vec<EventId>,
    ) {
        let _ = self.try_follow_up_in_field(field, delay, class, payload, depends_on);
    }

    /// The typed mirror of [`Self::follow_up_in_field`] (R3,
    /// D-EE-11): the submission beyond K refuses typed at the
    /// producer (see [`Self::try_follow_up`] and
    /// [`FollowUpAdmission`]).
    pub fn try_follow_up_in_field(
        &mut self,
        field: Field,
        delay: u64,
        class: EventClass,
        payload: u64,
        depends_on: Vec<EventId>,
    ) -> FollowUpAdmission {
        self.admit(EventSpec {
            class,
            schedule: Schedule::ExecutionRelative {
                origin: self.executed_tick,
                delay,
            },
            payload,
            field,
            depends_on,
        })
    }

    fn drain(&mut self) -> Vec<EventSpec> {
        std::mem::take(&mut self.follow_ups)
    }
}

/// Rejection reasons for a scheduling request. Rejections are returned to
/// the caller (or, for handler follow-ups, reported through diagnostics and
/// stats) — never silently dropped (E-10 discipline). The two admission
/// refusals (T08) are CONFIG outcomes, surfaced typed at the producer so
/// the driver can raise the cap ([`Spine::set_admission_bounds`]) or
/// restructure its graph instead of the engine silently absorbing
/// unbounded housekeeping work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleError {
    /// A dependency references an event that was never scheduled. Because
    /// dependencies must reference already-scheduled or already-executed
    /// events, this rule also makes dependency cycles structurally
    /// impossible (review correction 2).
    UnknownDependency(EventId),
    /// The event's dependency-declaration length exceeds the admission
    /// bound D ([`HousekeepingAdmission::max_dependencies`]) — the raw
    /// `depends_on` length, checked before the identity is allocated so a
    /// refused spec leaves zero trace (no seq consumed, no queue push, no
    /// counter moves). The raw length bounds the unique fan-out (the
    /// registration pass dedups repeated ids later), so one park's
    /// registration work is bounded `O(D·log n)` — a closed form, never a
    /// hope (T08 §3.1).
    DependencyFanOutExceeded {
        /// The raw declaration length the schedule call observed.
        observed: usize,
        /// The configured cap D.
        cap: u32,
    },
    /// Scheduling this event would push a prerequisite's declared-dependent
    /// count above the admission bound F
    /// ([`HousekeepingAdmission::max_declared_dependents`]). The count is
    /// the number of UNFINISHED events declaring the prerequisite —
    /// declarations on executed prerequisites are free (the declarer
    /// executes directly and never parks) — maintained through the
    /// derived, wire-invisible `declared_fan_in` map, so the atomic
    /// waiter release an execution performs is bounded by exactly this
    /// count (registered waiters ⊆ declared dependents, T08 §3.1's
    /// load-bearing proof: the E-10 all-or-nothing release stays atomic,
    /// bounded rather than suspended). Checked before the identity is
    /// allocated; a refused spec leaves zero trace.
    PrerequisiteFanInExceeded {
        /// The prerequisite whose declared-dependent count would exceed
        /// the cap.
        prerequisite: EventId,
        /// The count the schedule call would have produced
        /// (`declared + 1`).
        observed: u32,
        /// The configured cap F.
        cap: u32,
    },
}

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
/// class — like [`LaneTotals`] and [`SuspensionStats`]: never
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

/// The CA-07 landing's name for [`ConsequenceFreedom`] (deprecated
/// for one release per the T07 design's §6 migration): every
/// external caller and test call site compiles unchanged through
/// the alias while the docs stop calling the token an
/// "acknowledgment."
#[deprecated(
    since = "0.1.0",
    note = "renamed: ConsequenceFreedom — the two-class eligibility model (T07); construct \
            through ConsequenceFreedom::permanently_free, or arm the per-consumer frontier \
            through Spine::arm_retention_frontier"
)]
pub type ConsequenceEligibility = ConsequenceFreedom;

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
enum RetentionEligibility {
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

/// Typed refusals of the held-reconstruction replacement set
/// ([`Spine::try_reconstruct_held`]; the direct
/// [`Spine::reconstruct_held`] surfaces the same conflicts loudly).
/// The reconstruction is a REPLACEMENT — the matching chains are
/// removed, the given events installed as held under their own
/// identities — so a refusal is always about the replacement set's
/// identities, and it is always fail-closed and PRE-MUTATION: the
/// spine is left exactly as the call found it. The divergence class
/// a refusal closes (IA-06): an unchecked install of a conflicting
/// identity gives one identity two simultaneous obligations and
/// manufactures a save the restore gates refuse as
/// `Duplicate { section: "spine-save/identities", .. }` — the audit
/// record lives in the commit that landed the validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconstructionError {
    /// The replacement set repeats an identity: the second install
    /// would silently overwrite the first in the held map (keyed by
    /// seq) — a partial install the conservation accounting cannot
    /// represent, since the scheduled statistic counts both inserts.
    DuplicateReplacement { id: EventId },
    /// The identity still belongs to a SURVIVING obligation — one the
    /// removal predicate did not match, in either lane, the blocked
    /// set, or the held set. Installing it would give one identity
    /// two simultaneous obligations; the save's identity-uniqueness
    /// gate would refuse the resulting spine at restore.
    SurvivingIdentity { id: EventId },
}

/// Spine counters. All fields are logical state and fingerprinted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub scheduled: u64,
    pub executed: u64,
    /// Events scheduled with a due already behind the clock.
    pub late_arrivals: u64,
    /// Executions with `executed_tick > intended_due`.
    pub late_executions: u64,
    /// Due events moved to the blocked set (unmet dependencies).
    pub blocked_transitions: u64,
    /// Handler follow-ups rejected at schedule time — reported, never silent.
    pub invalid_dropped: u64,
    /// Ticks that ended with the budget fully consumed and due work
    /// remaining in the queue.
    pub budget_exhausted_ticks: u64,
}

/// The scheduler-housekeeping admission bounds (T08 — Option A, bound
/// admission before mutations): three caps, every check BEFORE any graph
/// mutation, giving the whole tick a closed-form engine-work ceiling
/// `O(B·(F + K·(D + log n)) + hk·D·log n)` with `hk ≤ 4.5·B + 4F`.
///
/// * **D** ([`Self::max_dependencies`]) — the per-event RAW
///   dependency-declaration length, refused in [`Spine::schedule`] beside
///   the unknown-dependency validation, before the seq is allocated. The
///   raw length bounds the unique fan-out (registration dedups repeated
///   ids), so one park's registration work is `O(D·log n)`.
/// * **F** ([`Self::max_declared_dependents`]) — the per-prerequisite
///   count of UNFINISHED declarers, refused through the derived
///   wire-invisible `declared_fan_in` map. The load-bearing consequence:
///   registered waiters ⊆ declared dependents ≤ F at every stable
///   boundary, so the E-10 all-or-nothing release an execution performs
///   is **bounded, not suspended** (the CA-03 recorded contract,
///   preserved verbatim).
/// * **K** ([`Self::max_follow_ups`]) — the per-execution follow-up
///   admission count, cropped at `ExecCtx` EMISSION (beyond the cap the
///   emission is not buffered, not scheduled, and counted in
///   [`HousekeepingStats::follow_ups_cropped`]) — never silent, and
///   bounding the scratch buffer's steady-state element capacity at K.
///   The R3 contract on top of the crop: the typed `try_*` submission
///   refuses beyond-K at the producer synchronously
///   ([`FollowUpAdmission`]) and the reservation query
///   ([`ExecCtx::follow_up_admissions_remaining`]) makes the budget
///   admission-time-known — the engine never discards a submission
///   without telling its producer; what the handler does with the
///   refusal is game policy.
///
/// CONFIGURATION, never logical state — the retention-policy tradition:
/// set through the additive [`Spine::set_admission_bounds`] (no
/// constructor churn), never fingerprinted, never serialized. A restored
/// spine resumes at the DEFAULTS and the driver re-configures — the
/// documented retention-policy precedent: a world saved under non-default
/// bounds and restored without re-configuring behaves under the defaults
/// afterward; the divergence is observable in world content (which
/// declarations get admitted), never in spine fingerprints, because
/// config was never fingerprinted.
///
/// The ceiling this type buys is scoped, not universal (R3, D-EE-11 —
/// see the module's cost-model section for the precise statement): it
/// holds for work admitted under the caps in force at admission.
/// Runtime tightening never re-bounds already-admitted obligations
/// (their release bounded by the admission-time shape), and a restored
/// legacy save may carry a waiter list above the restored config's F
/// (its one-time release bounded by the saved graph's own F-shape). No
/// universal configured-work ceiling is claimed while admitted existing
/// graphs can exceed the current caps.
///
/// Default justification (measured-actual discipline, T08 §4.1; the
/// headroom AUDITED by the D-EE-11 matrix lane — §8 obligation 2):
/// every
/// workspace fixture's observed maximum sits comfortably under each
/// default — the largest declared fan-in is 2048 (the lanes.rs
/// 2100/2050 herd), the largest dependency list 3 raw entries, the
/// largest per-execution follow-up count 3 — so D=64/F=4096/K=1024
/// leave 2-500× headroom over every battery while keeping the
/// ceiling
/// closed-form. Within-cap graphs behave bit-for-bit as before: the
/// caps are refusals at admission, not deferrals in the drain, so no
/// canonical order, no event id, no held/blocked/unfinished
/// semantic, no wire byte, and no allocation pin moves. MEASURED
/// (the audit battery
/// `the_default_cap_headroom_audit_measures_observed_maxima`, this
/// tree): across the production-representative matrix cells the
/// observed maxima are D=2 (the staggered mix's two-dependency
/// diamonds; workspace worst 3 raw — 21× headroom), F=2048 (the
/// aligned lanes herd — the TIGHTEST at exactly 2× headroom,
/// deliberate: that fixture is the landed B01 semantics' conscious
/// pin and must stay within-cap; the production mixes measure fan-in
/// ≤ 8 — 512×), and K=1 per execution (the sustained shape's one
/// per wake; workspace worst 3 — 341×), with zero refusals and zero
/// crops on every production cell. RECOMMENDATION (reported, not
/// changed — the defaults stay provisional per the owner's
/// conditions, configurable, never silently moved): keep all three;
/// if a production world ever concentrates more than 4096 declared
/// dependents on one prerequisite or emits more than 1024 follow-ups
/// per execution, the typed refusals and
/// [`HousekeepingStats::follow_ups_cropped`] surface it loudly and
/// [`Spine::set_admission_bounds`] is the driver's lever. Whether
/// production worlds prefer tighter caps with visible refusals
/// remains driver policy the observability (refusal counts, crop
/// counts, backlog slope) makes conscious.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HousekeepingAdmission {
    /// The per-event dependency-declaration cap D (raw `depends_on`
    /// length).
    pub max_dependencies: NonZeroU32,
    /// The per-prerequisite declared-dependent cap F.
    pub max_declared_dependents: NonZeroU32,
    /// The per-execution follow-up admission cap K.
    pub max_follow_ups: NonZeroU32,
}

impl Default for HousekeepingAdmission {
    /// D = 64, F = 4096, K = 1024 (see the type doc's default
    /// justification).
    fn default() -> Self {
        HousekeepingAdmission {
            max_dependencies: NonZeroU32::new(64).expect("64 is non-zero"),
            max_declared_dependents: NonZeroU32::new(4096).expect("4096 is non-zero"),
            max_follow_ups: NonZeroU32::new(1024).expect("1024 is non-zero"),
        }
    }
}

/// Observational per-tick near/far lane report (Stage 3). Not part of the
/// Stage 0 fingerprint schema and not authoritative state — the ledger
/// and queues already represent executions deterministically; this is
/// instrumentation for diagnostics and the overlay, like `Diagnostics`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LaneReport {
    pub near_executed: u32,
    pub far_executed: u32,
    pub near_reserve: u32,
    pub budget: u32,
    /// Due near work remained when the total budget was exhausted.
    pub near_backlogged: bool,
    /// Due far work remained when the total budget was exhausted.
    pub far_backlogged: bool,
    /// A drain phase this tick was stopped by the housekeeping
    /// allowance — not the execution budget — while due work remained
    /// queued in that phase's lane (B01). Recorded at the break: a
    /// later redistribution phase in the same tick may still drain
    /// that work, so this is the bound-fired signal; the end-of-tick
    /// backlog state is `near_backlogged`/`far_backlogged`.
    pub housekeeping_exhausted: bool,
    /// The near lane's queue length at the tick's most recent
    /// EXHAUSTION BREAK — a housekeeping-allowance break (B01, any
    /// drain phase) or the execution-budget break below — an O(1)
    /// snapshot of the backlog that remained, per-tick reset (zero
    /// on a tick with no break). Together with
    /// [`Self::housekeeping_backlog_far`] this publishes the backlog
    /// SLOPE per tick (T08 §5.4) where only the cumulative
    /// [`HousekeepingStats::exhaustion_backlog_peak`] existed before:
    /// a caller sampling the report series sees the queue drain
    /// without hand-sampling `near_pending_count`. Observational
    /// class — never fingerprinted, never serialized (a restored
    /// spine resumes at defaults); an upper bound on the DUE backlog
    /// (exact when every queued event is due, the adversarial
    /// shape).
    pub housekeeping_backlog_near: u64,
    /// The far lane's queue length at the tick's most recent
    /// exhaustion break — the far-lane half of the slope publication
    /// (see [`Self::housekeeping_backlog_near`]).
    pub housekeeping_backlog_far: u64,
}

/// Cumulative lane execution totals (observational, Stage 3): derivable
/// from the ledger, kept separately so diagnostics never touch
/// fingerprinted state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LaneTotals {
    pub near_executed: u64,
    pub far_executed: u64,
    pub near_backlogged_ticks: u64,
    pub far_backlogged_ticks: u64,
    /// Ticks in which any drain phase was stopped by the housekeeping
    /// allowance with due work remaining in that phase's lane (B01).
    /// Observational like every `LaneTotals` field — never
    /// fingerprinted, never serialized, never affecting scheduling.
    pub housekeeping_exhausted_ticks: u64,
}

/// Observational housekeeping-work counters (CA-03/F03 — Q03/B01's
/// bounded-work contract): the drain's bookkeeping, counted by CLASS
/// instead of the one blended `housekeeping` number. The blended
/// number stays the charge model (the allowance's unit — one per
/// park, one per release attempt, per `housekeeping_cap`'s
/// documented granularity); these counters publish what the blend
/// hides, which the audit found the phase could perform more of
/// than the counter suggested:
///
/// * a blocked move registers one DEPENDENCY EDGE per unique unmet
///   dependency but charges one unit per PARK — the fan-out is
///   [`Self::dependency_registrations`], not `parks`;
/// * a parent's synchronous release visits one WAITER LIST ENTRY
///   per registered waiter but charges per attempt, summed only
///   after the whole loop — the atomic overshoot is
///   [`Self::waiter_visits`] against the allowance, never a
///   surprise in the total;
/// * a release attempt either DECREMENTS (the waiter still has
///   unmet dependencies — partial release) or UNBLOCKS (the last
///   dependency resolved, the waiter re-queued) —
///   [`Self::release_decrements`] and [`Self::release_unblocks`];
/// * a release visit that finds the waiter no longer blocked is the
///   defensively-unreachable `NotBlocked` no-op arm — charged as the
///   visit it performed and published as
///   [`Self::release_not_blocked`] (T08 §5.1), so the release
///   accounting is the CLOSED CHARGE IDENTITY
///   `waiter_visits == release_decrements + release_unblocks +
///   release_not_blocked` at every boundary: every visit resolves to
///   exactly one counted outcome, no class uncharged.
///
/// Like every observational class ([`LaneTotals`],
/// [`SuspensionStats`], [`RetentionStats`]): never fingerprinted,
/// never serialized, never affecting scheduling; a restored spine
/// resumes them at defaults. The registration count covers every
/// waiter-edge registration the spine performs — drain parks,
/// restore-time reconstruction, suspension resumption re-parks, and
/// the held-reconstruction rebuild — the same map mutation is the
/// same work wherever it happens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HousekeepingStats {
    /// Blocked moves parked by a drain phase (the pop + unmet scan +
    /// registration class — the unit the allowance charges).
    pub parks: u64,
    /// Dependency edges registered across every registration site
    /// (parks, restore reconstruction, resumption re-parks, held
    /// rebuilds) — the park's real bookkeeping fan-out.
    pub dependency_registrations: u64,
    /// Waiter-list entries visited by synchronous release (the
    /// release loop's true iteration count — the atomic overshoot's
    /// size).
    pub waiter_visits: u64,
    /// Release visits that only decremented the waiter's remaining
    /// count (partial release — the waiter stays blocked).
    pub release_decrements: u64,
    /// Release visits that resolved the waiter's last unmet
    /// dependency and re-queued it.
    pub release_unblocks: u64,
    /// Release visits that found the waiter no longer blocked — the
    /// defensively-unreachable no-op arm (the lifecycle keeps
    /// registrations inside the blocked set; no battery reaches it
    /// through the public API), CHARGED as the visit it performed
    /// since T08 §5.1 and counted here so the identity
    /// `waiter_visits == release_decrements + release_unblocks +
    /// release_not_blocked` closes mechanically. If a future path
    /// ever makes the arm reachable, its charge is already correct.
    pub release_not_blocked: u64,
    /// The worst per-tick blended housekeeping total across all four
    /// drain phases (the quantity the per-phase allowance bounds —
    /// published per tick, not just at exhaustion).
    pub worst_tick_housekeeping: u64,
    /// The worst per-tick dependency-registration total across all
    /// four drain phases (mirroring
    /// [`Self::worst_tick_housekeeping`]): the park fan-out's
    /// per-tick slope — the per-edge truth the one-unit park charge
    /// deliberately does not scale with (B01's granularity, kept;
    /// T08 §5.2 publishes the slope beside it instead).
    pub worst_tick_dependency_registrations: u64,
    /// The worst lane queue length observed at a housekeeping
    /// exhaustion break (an O(1) upper bound on the due backlog
    /// that remained — exact when every queued event is due, the
    /// adversarial shape; the per-tick series a caller samples
    /// through [`Spine::near_pending_count`] /
    /// [`Spine::far_pending_count`] yields the backlog slope).
    pub exhaustion_backlog_peak: u64,
    /// Handler follow-up emissions cropped at `ExecCtx` emission by the
    /// K admission bound ([`HousekeepingAdmission::max_follow_ups`],
    /// T08 §4.3): beyond the cap the emission is not buffered, not
    /// scheduled, and counted here. A CONFIG outcome, deliberately a
    /// distinct class from fingerprinted `Stats::invalid_dropped` (the
    /// dependency-shape refusals a handler could have fixed): a crop
    /// is the admission policy speaking, never silently — this counter
    /// plus the `Error`-level diagnostic line under the `would_log`
    /// guard make it fail-visible.
    pub follow_ups_cropped: u64,
}

/// Observational suspension and reclassification counters (Stage 4
/// diagnostics — like `LaneTotals`, never fingerprinted; the held set
/// itself is the authoritative suspended state).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SuspensionStats {
    /// Total obligations moved into the held set.
    pub suspended_total: u64,
    /// Total obligations returned from the held set.
    pub resumed_total: u64,
    /// Total obligations created directly in the held state
    /// ([`Spine::schedule_held`] — new work targeting dormant regions).
    pub scheduled_held_total: u64,
    /// Total queued/blocked obligations moved between lanes
    /// ([`Spine::reclassify_matching`]).
    pub reclassified_total: u64,
}

/// Where an obligation currently lives (Stage 4 suspension).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObligationLocation {
    Queued,
    Blocked,
    Held,
}

/// Read-only view of one pending or held obligation, for suspension and
/// resumption matching. The spine treats `class` and `payload` as
/// opaque — the mapping between event classes and spatial regions is
/// application policy (Stage 4 reviewer clarification B).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObligationView<'a> {
    pub id: EventId,
    pub due: Tick,
    /// The obligation's FULL schedule form: the collected obligation's
    /// exact semantics — logical-time or execution-relative — must
    /// survive the plan's owned form, so a recovered chain resumes
    /// with its original anchoring, never a flattened due.
    pub schedule: Schedule,
    pub class: EventClass,
    pub payload: u64,
    pub field: Field,
    pub depends_on: &'a [EventId],
    pub location: ObligationLocation,
}

/// Queue entry, ordered by `(due, seq)`. Each dequeue selects the minimum
/// key among currently queued, due events; a causality-blocked event leaves
/// the queue and reenters with its original priority once its dependencies
/// are satisfied, and late arrivals can introduce earlier-due events after
/// later ones have executed — so neither dequeue nor execution order is
/// globally monotonic (see [`EventClass`](crate::EventClass)); the ledger
/// records actual execution.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    due: Tick,
    seq: u64,
    event: Event,
}

impl Pending {
    fn new(event: Event) -> Self {
        let due = event.schedule.due();
        Pending {
            due,
            seq: event.id.seq,
            event,
        }
    }

    fn view(&self, location: ObligationLocation) -> ObligationView<'_> {
        ObligationView {
            id: self.event.id,
            due: self.due,
            schedule: self.event.schedule,
            class: self.event.class,
            payload: self.event.payload,
            field: self.event.field,
            depends_on: &self.event.depends_on,
            location,
        }
    }
}

impl Ord for Pending {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.due, self.seq).cmp(&(other.due, other.seq))
    }
}

impl PartialOrd for Pending {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The stored compacted-history state (see [`HistoryKind`]): the
/// cumulative summarized-record count and the authenticated prefix
/// summary. The retained-record count is always the live ledger
/// length, so it is derived, never stored.
struct CompactedHistory {
    summarized_records: u64,
    prefix_summary: [u8; 32],
}

/// One class's membership across the spine's four obligation homes
/// (CA-08/F08 — the regional scheduler-locality index's value type).
/// The queued sets carry the spine's canonical priority key
/// `(due, seq)` — a `BTreeSet` over it iterates in exactly the order
/// a lane's canonical sort produces; the blocked and held sets carry
/// bare seqs — ascending seq is the canonical visitation order the
/// blocked/held extract passes already guarantee (IA-02). The
/// blocked set is deliberately LANE-BLIND: a blocked obligation's
/// field is its future lane, consulted only when it re-enters a
/// queue, so a reclassify of blocked members changes no membership.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct ClassMembership {
    near: BTreeSet<(Tick, u64)>,
    far: BTreeSet<(Tick, u64)>,
    blocked: BTreeSet<u64>,
    held: BTreeSet<u64>,
}

/// The derived class-locality index (CA-08): class → that class's
/// membership across the lanes, the blocked map, and the held set.
/// The outer map is keyed-lookup only in production code (never
/// iterated), so its ordering cannot reach an observable — the
/// `witness_index` / `remaining_deps` lookup-only discipline.
type ClassIndex = BTreeMap<EventClass, ClassMembership>;

// -- the T09 stage-2 keyed lane (D-EE-11; the design's §4) -----------
//
// The T09 stage-2 census probes (the design's §6 test 1 — the
// debug-tripwire discipline, zero production surface): test-only
// THREAD-LOCAL counters the census battery reads around the
// extraction paths. Every note helper below compiles to an empty
// `#[inline]` body in non-test builds, and the thread-locals
// themselves exist only under `cfg(test)` — no allocation, no API,
// no wire surface. THREAD-LOCAL deliberately (the
// `spine_allocations` thread-attribution precedent): the lib test
// binary runs batteries on parallel threads, and the probes must
// attribute an op sequence's work to the battery that drove it — a
// global counter would race the concurrently-running slope and
// equivalence batteries' keyed operations into the census's exact
// `== m` assertions.
#[cfg(test)]
thread_local! {
    /// The census's "entries touched" measure (exactly m post-stage-2
    /// for the indexed transition; N for the scan forms, the recorded
    /// baseline).
    static T09_INDEXED_ENTRIES_TOUCHED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The keyed lane's element moves (sift swaps and hole fills) —
    /// the heap-rebuild work measure.
    static T09_KEYED_ELEMENT_MOVES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The keyed lane's bulk-rebuild passes (§4.6's heapify + one-pass
    /// positions rebuild).
    static T09_KEYED_REBUILD_PASSES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The class-index maintenance event count — one per membership
    /// mutation (a track/drop on the queued/blocked/held sets), the
    /// update-cost census's per-op measure (the whole of the index's
    /// per-transition update work; the keyed lanes' sift upkeep rides
    /// `T09_KEYED_ELEMENT_MOVES` beside it).
    static T09_CLASS_MAINTENANCE_EVENTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// CORE-03's mechanism witness: one per `min_pending_due`
    /// consultation of the blocked `(due, seq)` index that FOUND an
    /// entry — exactly one per query on a non-empty blocked set, zero
    /// under the pre-index scan arm (the discriminator that bites on
    /// a scan reintroduction even without entry-visit
    /// instrumentation; see `note_watermark_index_consult`).
    static WATERMARK_BLOCKED_INDEX_CONSULTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Records one entry visited by a class-keyed extraction path, a
/// bulk `extract_if` closure, the held map's full collect/view walk,
/// or a held-side indexed member loop (see
/// `T09_INDEXED_ENTRIES_TOUCHED`).
/// Test-only; empty in production builds.
#[inline]
fn note_indexed_entry_touched() {
    #[cfg(test)]
    T09_INDEXED_ENTRIES_TOUCHED.with(|counter| counter.set(counter.get() + 1));
}

/// Records one keyed-lane element move (see
/// `T09_KEYED_ELEMENT_MOVES` — a sift swap or a removal's hole fill).
/// Test-only; empty in production builds.
#[inline]
fn note_keyed_element_move() {
    #[cfg(test)]
    T09_KEYED_ELEMENT_MOVES.with(|counter| counter.set(counter.get() + 1));
}

/// Records one keyed-lane bulk-rebuild pass (see
/// `T09_KEYED_REBUILD_PASSES`). Test-only; empty in production
/// builds.
#[inline]
fn note_keyed_rebuild_pass() {
    #[cfg(test)]
    T09_KEYED_REBUILD_PASSES.with(|counter| counter.set(counter.get() + 1));
}

/// Records one `min_pending_due` consultation of the blocked
/// `(due, seq)` index that found an entry (see
/// `WATERMARK_BLOCKED_INDEX_CONSULTS` — CORE-03's mechanism
/// witness). Test-only; empty in production builds.
#[inline]
fn note_watermark_index_consult() {
    #[cfg(test)]
    WATERMARK_BLOCKED_INDEX_CONSULTS.with(|counter| counter.set(counter.get() + 1));
}

/// Records one class-index membership mutation — one track/drop on
/// the queued/blocked/held member sets, the whole of the index's
/// per-transition update work (see
/// `T09_CLASS_MAINTENANCE_EVENTS`; each such mutation is one O(log)
/// keyed-set operation). Test-only; empty in production builds.
#[inline]
fn note_class_maintenance_event() {
    #[cfg(test)]
    T09_CLASS_MAINTENANCE_EVENTS.with(|counter| counter.set(counter.get() + 1));
}

/// Converts a buffer slot to the positions map's u32 value: the lane
/// buffer is bounded by live queued obligations, and `u32::MAX` slots
/// at ~80 B per `Pending` is ~320 GiB of lane buffer — unreachable on
/// any real machine, so the bound is loud, never silent (the "the
/// scheduled count is bounded" expect precedent).
fn slot_index(slot: usize) -> u32 {
    u32::try_from(slot).expect("the lane buffer fits u32 slots")
}

/// The keyed lane representation (the design's §4.1/§4.2): the SAME
/// contiguous `Vec<Reverse<Pending>>` buffer a std `BinaryHeap` owns,
/// plus a `seq → slot` positions map maintained at every sift swap —
/// O(log N) keyed extraction with no unrelated traversal. The heap
/// invariant over the buffer is the min-heap on `(due, seq)`:
/// EXACTLY the array order `BinaryHeap<Reverse<Pending>>` satisfies
/// (a std max-heap over `Reverse` is a min-heap over `Pending`, and
/// `Ord for Pending` is exactly `(due, seq)`), so a buffer adopted
/// from a std heap's `into_vec` is a valid `IndexedLaneHeap` buffer
/// by construction, and both representations pop the identical
/// canonical order (the keys are unique under dense allocation, so
/// the order is total). Heap-array LAYOUT may differ between the
/// representations — rebuild-invisible, the `restore_queue`
/// argument: every observable derives from the canonical keys, never
/// the layout.
///
/// The positions map is lookup-only — keyed `get`/`insert`/`remove`,
/// never iterated for a decision — so the
/// `RemainingDepsHasherBuilder` hash choice is behavior-invisible by
/// the same recorded argument as `remaining_deps` and
/// `declared_fan_in` (the fingerprint.rs rule). `(due, seq)` is
/// unique per lane under dense seq allocation, so seq alone is a
/// sound lane-local key.
///
/// SAFE RUST entirely (swap loops with map upkeep; no `unsafe`, no
/// new deps) — the sift core's correctness is pinned by the
/// std-differential oracle (seeded random op sequences against a
/// `std::BinaryHeap` reference twin), with the seeded-regression
/// discipline keeping the three defect classes a hand-rolled sift
/// can harbor as permanent mutant cases.
struct IndexedLaneHeap {
    /// A valid min-heap-on-`(due, seq)` array at all times.
    buffer: Vec<Reverse<Pending>>,
    /// seq → the entry's slot in `buffer` — a bijection with the
    /// buffer's seqs, maintained at every sift swap and rebuilt
    /// wholesale by the bulk passes (§4.6's one-pass rule).
    positions: HashMap<u64, u32, RemainingDepsHasherBuilder>,
}

impl IndexedLaneHeap {
    /// The effective heap key — `Ord for Pending` is exactly
    /// `(due, seq)` and the `Reverse` wrapper only flips it for std's
    /// max-heap array; the hand-rolled sifts compare the bare keys,
    /// keeping ONE source of ordering truth (the differential oracle
    /// pins pop-order equality with std).
    fn key(item: &Reverse<Pending>) -> (Tick, u64) {
        (item.0.due, item.0.seq)
    }

    fn len(&self) -> usize {
        self.buffer.len()
    }

    fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    fn peek(&self) -> Option<&Reverse<Pending>> {
        self.buffer.first()
    }

    /// Pushes one entry and sifts it up to its heap place —
    /// `positions` gains the insert, and every sift swap updates the
    /// swapped pair's slots (two map writes per swap, the design's
    /// §4.2 upkeep shape).
    fn push(&mut self, item: Reverse<Pending>) {
        let seq = item.0.seq;
        let slot = self.buffer.len();
        self.buffer.push(item);
        self.positions.insert(seq, slot_index(slot));
        self.sift_up(slot);
    }

    /// Pops the canonical minimum — the classic root removal: the
    /// last entry moves to the root and sifts down (only a downward
    /// violation is possible at the root; no parent exists).
    fn pop(&mut self) -> Option<Reverse<Pending>> {
        let last = self.buffer.len().checked_sub(1)?;
        self.positions.remove(&self.buffer[0].0.seq);
        if last == 0 {
            return Some(self.buffer.pop().expect("len checked above"));
        }
        self.buffer.swap(0, last);
        note_keyed_element_move();
        let item = self.buffer.pop().expect("len checked above");
        self.positions.insert(self.buffer[0].0.seq, slot_index(0));
        self.sift_down(0);
        Some(item)
    }

    /// Removes the entry named by `seq` — O(log N), the keyed
    /// extraction the class transitions ride (§4.4): the slot
    /// resolves through the positions map, the LAST entry fills the
    /// hole, and the replacement sifts DOWN then UP — at most one
    /// direction is violated (the heap holds everywhere except at
    /// the hole, and a replacement smaller than its parent cannot
    /// also exceed a child: the parent was ≤ the replaced entry ≤
    /// its children, so smaller-than-parent implies
    /// smaller-than-children — the mutual exclusivity that makes the
    /// two sequential sifts a complete fix, one always a no-op).
    fn remove_by_seq(&mut self, seq: u64) -> Option<Reverse<Pending>> {
        let slot =
            usize::try_from(*self.positions.get(&seq)?).expect("the positions map holds slots");
        assert!(
            slot < self.buffer.len() && self.buffer[slot].0.seq == seq,
            "the positions map resolves a live member of this lane (seq {seq}) — the \
             maintained-index invariant"
        );
        let last = self.buffer.len() - 1;
        self.positions.remove(&seq);
        if slot == last {
            return Some(self.buffer.pop().expect("len checked above"));
        }
        self.buffer.swap(slot, last);
        note_keyed_element_move();
        let item = self.buffer.pop().expect("len checked above");
        self.positions
            .insert(self.buffer[slot].0.seq, slot_index(slot));
        self.sift_down(slot);
        self.sift_up(slot);
        Some(item)
    }

    /// The read-only keyed accessor (SIM-04): the positions map
    /// resolves the seq to its buffer slot in O(1) — the class
    /// query's canonical gathering reads each member's entry without
    /// visiting any unrelated lane entry. The membership/entry
    /// agreement is the caller's assertion (the same
    /// fail-visible invariant the keyed extraction asserts).
    fn entry_by_seq(&self, seq: u64) -> Option<&Reverse<Pending>> {
        let slot =
            usize::try_from(*self.positions.get(&seq)?).expect("the positions map holds slots");
        let entry = self.buffer.get(slot)?;
        assert!(
            entry.0.seq == seq,
            "the positions map resolves a live member of this lane (seq {seq}) — the \
             maintained-index invariant"
        );
        Some(entry)
    }

    /// Sifts the entry at `slot` up to its heap place, maintaining
    /// `positions` at every swap.
    fn sift_up(&mut self, start: usize) {
        let mut slot = start;
        while slot > 0 {
            let parent = (slot - 1) / 2;
            if Self::key(&self.buffer[slot]) >= Self::key(&self.buffer[parent]) {
                break;
            }
            self.buffer.swap(slot, parent);
            note_keyed_element_move();
            self.positions
                .insert(self.buffer[slot].0.seq, slot_index(slot));
            self.positions
                .insert(self.buffer[parent].0.seq, slot_index(parent));
            slot = parent;
        }
    }

    /// Sifts the entry at `slot` down to its heap place (the pop and
    /// keyed-removal path), maintaining `positions` at every swap.
    /// The SMALLER child is the only one the heap property can be
    /// violated against; promoting it keeps the array a valid heap
    /// when the sift stops.
    fn sift_down(&mut self, start: usize) {
        let mut slot = start;
        loop {
            let left = slot * 2 + 1;
            if left >= self.buffer.len() {
                break;
            }
            let mut child = left;
            if left + 1 < self.buffer.len()
                && Self::key(&self.buffer[left + 1]) < Self::key(&self.buffer[left])
            {
                child = left + 1;
            }
            if Self::key(&self.buffer[child]) >= Self::key(&self.buffer[slot]) {
                break;
            }
            self.buffer.swap(slot, child);
            note_keyed_element_move();
            self.positions
                .insert(self.buffer[slot].0.seq, slot_index(slot));
            self.positions
                .insert(self.buffer[child].0.seq, slot_index(child));
            slot = child;
        }
    }

    /// Adopts an existing heap-array buffer (a `Plain` lane's
    /// `into_vec` — already a valid min-heap array under the keyed
    /// invariant) and builds the positions map in ONE O(N) pass with
    /// no sifts (§4.3 — the adoption instant): the map reserves for
    /// the current population plus the `POSITIONS_RESERVE` floor, one
    /// allocation outside every measured window; beyond the
    /// reservation the map grows amortized (push-doubling), never on
    /// the pinned scenario's path — a never-materializing spine
    /// never allocates it at all.
    fn adopt_buffer(buffer: Vec<Reverse<Pending>>) -> Self {
        let mut positions = HashMap::with_capacity_and_hasher(
            buffer.len().max(POSITIONS_RESERVE),
            RemainingDepsHasherBuilder,
        );
        for (slot, item) in buffer.iter().enumerate() {
            positions.insert(item.0.seq, slot_index(slot));
        }
        IndexedLaneHeap { buffer, positions }
    }

    /// Rebuilds from a bulk pass's retained buffer — §4.6's
    /// bulk-predicate rule: heapify in O(N) WITHOUT map upkeep (a
    /// map-free sift — the classic bottom-up build), then rebuild
    /// `positions` in one O(N) pass folded into the same rebuild.
    /// Never per-entry upkeep during the pass; the added O(N) sits
    /// inside the pass's existing O(N log N) (the canonical sort
    /// dominates), constant-class and measured.
    fn rebuild_from_buffer(&mut self, items: Vec<Reverse<Pending>>) {
        note_keyed_rebuild_pass();
        self.buffer = items;
        for start in (0..self.buffer.len() / 2).rev() {
            sift_down_no_map(&mut self.buffer, start);
        }
        self.positions.clear();
        for (slot, item) in self.buffer.iter().enumerate() {
            self.positions.insert(item.0.seq, slot_index(slot));
        }
    }
}

/// A map-free sift-down for the bulk rebuild's heapify (§4.6): the
/// same comparisons and swaps as [`IndexedLaneHeap::sift_down`]
/// without the positions upkeep — the map is rebuilt wholesale in
/// the pass that follows, so per-swap upkeep during heapify would be
/// wasted work (the positions rebuild is one flat walk).
fn sift_down_no_map(buffer: &mut [Reverse<Pending>], start: usize) {
    let mut slot = start;
    loop {
        let left = slot * 2 + 1;
        if left >= buffer.len() {
            break;
        }
        let mut child = left;
        if left + 1 < buffer.len()
            && IndexedLaneHeap::key(&buffer[left + 1]) < IndexedLaneHeap::key(&buffer[left])
        {
            child = left + 1;
        }
        if IndexedLaneHeap::key(&buffer[child]) >= IndexedLaneHeap::key(&buffer[slot]) {
            break;
        }
        buffer.swap(slot, child);
        note_keyed_element_move();
        slot = child;
    }
}

/// Both lanes start as a standard binary heap. Building the class index
/// adopts the same contiguous buffer plus a sequence-to-slot map. This
/// one-way change allows a transition to extract m named obligations
/// in O(m log N) without scanning unrelated queue members.
enum LaneQueue {
    Plain(PlainLane),
    /// The indexed arm, adopted at the index-materialization instant.
    Keyed(IndexedLaneHeap),
}

impl Default for LaneQueue {
    fn default() -> Self {
        LaneQueue::Plain(PlainLane::default())
    }
}

impl LaneQueue {
    /// The plain lane supplies a heap-ordered buffer even if an ordered
    /// run was active. Adopting twice must never discard a live queue.
    fn adopt_keyed(&mut self) {
        if let Self::Plain(plain) = self {
            let items = std::mem::take(plain).into_vec();
            *self = Self::Keyed(IndexedLaneHeap::adopt_buffer(items));
        }
    }

    fn push(&mut self, item: Reverse<Pending>) {
        match self {
            LaneQueue::Plain(heap) => heap.push(item),
            LaneQueue::Keyed(keyed) => keyed.push(item),
        }
    }

    fn pop(&mut self) -> Option<Reverse<Pending>> {
        match self {
            LaneQueue::Plain(heap) => heap.pop(),
            LaneQueue::Keyed(keyed) => keyed.pop(),
        }
    }

    fn peek(&self) -> Option<&Reverse<Pending>> {
        match self {
            LaneQueue::Plain(heap) => heap.peek(),
            LaneQueue::Keyed(keyed) => keyed.peek(),
        }
    }

    fn len(&self) -> usize {
        match self {
            LaneQueue::Plain(heap) => heap.len(),
            LaneQueue::Keyed(keyed) => keyed.len(),
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            LaneQueue::Plain(heap) => heap.is_empty(),
            LaneQueue::Keyed(keyed) => keyed.is_empty(),
        }
    }

    /// Read-only iteration over the lane's entries in heap-array
    /// order — UNSPECIFIED, exactly std's contract; every consumer
    /// that needs order sorts canonically first (the
    /// rebuild-invisibility discipline: save, the fingerprints, and
    /// `collect_matching` all sort by `(due, seq)`).
    fn iter(&self) -> LaneQueueIter<'_> {
        LaneQueueIter {
            inner: match self {
                LaneQueue::Plain(heap) => LaneQueueIterInner::Plain(heap.iter()),
                LaneQueue::Keyed(keyed) => LaneQueueIterInner::Keyed(keyed.buffer.iter()),
            },
        }
    }

    /// Take all entries for a bulk transition. Merge a split run if
    /// present. Keyed lanes retain the positions table for the rebuild.
    fn take_buffer(&mut self) -> Vec<Reverse<Pending>> {
        match self {
            LaneQueue::Plain(heap) => std::mem::take(heap).into_vec(),
            LaneQueue::Keyed(keyed) => std::mem::take(&mut keyed.buffer),
        }
    }

    /// Restore the queue representation after a bulk transition.
    fn rebuild_from(&mut self, items: Vec<Reverse<Pending>>) {
        match self {
            LaneQueue::Plain(heap) => *heap = PlainLane::from(items),
            LaneQueue::Keyed(keyed) => keyed.rebuild_from_buffer(items),
        }
    }

    /// Read-only keyed membership (SIM-04): whether the lane holds
    /// the seq. The Keyed arm is one O(1) positions probe — FLAT in
    /// the lane population; the Plain arm is the linear scan
    /// (`heap.iter()`), unreachable from every indexed caller (the
    /// adoption invariant: an index-bearing spine's lanes are
    /// `Keyed`) but kept TOTAL per the enum's never-unreachable-
    /// panic discipline — the answer is correct on both arms.
    fn contains_seq(&self, seq: u64) -> bool {
        match self {
            LaneQueue::Plain(heap) => heap.iter().any(|Reverse(pending)| pending.seq == seq),
            LaneQueue::Keyed(keyed) => keyed.positions.contains_key(&seq),
        }
    }

    /// Read-only keyed accessor (SIM-04): the entry the seq names, or
    /// `None` when the lane does not hold it. The same two-arm shape
    /// as [`Self::contains_seq`] (the Plain arm's linear find is the
    /// total fallback, unreachable post-adoption).
    fn entry_by_seq(&self, seq: u64) -> Option<&Reverse<Pending>> {
        match self {
            LaneQueue::Plain(heap) => heap.iter().find(|Reverse(pending)| pending.seq == seq),
            LaneQueue::Keyed(keyed) => keyed.entry_by_seq(seq),
        }
    }

    /// The keyed extraction's dispatch (SIM-04): removes and returns
    /// the entry the seq names. The Keyed arm is the O(log N) named
    /// removal (sift in place — no unrelated entry is visited); the
    /// Plain arm is the total fallback's drain/retain/re-heapify
    /// (O(N), unreachable from every indexed caller — the staged
    /// exact-ID suspension materializes first, and materialization
    /// adopts `Keyed`).
    fn remove_member_by_seq(&mut self, seq: u64) -> Option<Reverse<Pending>> {
        match self {
            LaneQueue::Plain(heap) => {
                let mut items = std::mem::take(heap).into_vec();
                let Some(position) = items.iter().position(|Reverse(pending)| pending.seq == seq)
                else {
                    // Not here: restore the drained buffer unchanged
                    // (the multiset is the lane's whole observable).
                    *heap = PlainLane::from(items);
                    return None;
                };
                let removed = items.swap_remove(position);
                note_keyed_rebuild_pass();
                *heap = PlainLane::from(items);
                Some(removed)
            }
            LaneQueue::Keyed(keyed) => keyed.remove_by_seq(seq),
        }
    }
}

/// The read-only lane iterator (see [`LaneQueue::iter`]): one enum
/// wrapper so both arms yield `&Reverse<Pending>` — allocation-free,
/// matching `BinaryHeap::iter`'s shape at every call site.
struct LaneQueueIter<'a> {
    inner: LaneQueueIterInner<'a>,
}

/// The iterator arms (std's heap iterator and the keyed buffer's
/// slice iterator — both yield heap-array order, both unspecified).
enum LaneQueueIterInner<'a> {
    Plain(ordered::Iter<'a>),
    Keyed(std::slice::Iter<'a, Reverse<Pending>>),
}

impl<'a> Iterator for LaneQueueIter<'a> {
    type Item = &'a Reverse<Pending>;

    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.inner {
            LaneQueueIterInner::Plain(iter) => iter.next(),
            LaneQueueIterInner::Keyed(iter) => iter.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.inner {
            LaneQueueIterInner::Plain(iter) => iter.size_hint(),
            LaneQueueIterInner::Keyed(iter) => iter.size_hint(),
        }
    }
}

/// The event spine.
pub struct Spine<W: World> {
    clock: Tick,
    next_seq: u64,
    /// The near queue switches to keyed extraction with the class index.
    near_queue: LaneQueue,
    /// The far lane's queue (see `near_queue`).
    far_queue: LaneQueue,
    /// Due events waiting on unmet dependencies, keyed by seq.
    blocked: BTreeMap<u64, Event>,
    /// Incrementally maintained `(due, seq)` index over the blocked
    /// set — updated at every site the map gains or loses an entry
    /// (the drain's park, the release unblock, the suspend arms'
    /// extraction, the resume re-park, the held-reconstruction
    /// removal, and the restore rebuild), so the watermark's blocked
    /// contribution is O(log n), never a map walk (CORE-03 — the
    /// exact cost argument `max_executed_due` was made O(1) and
    /// `held_index` O(log n) for; the blocked arm was the per-frame
    /// query's last full scan). Derived state, the `held_index`
    /// discipline: the blocked map is canonical, the index a pure
    /// function of it (rebuild-equals-maintained, pinned by the
    /// watermark differential battery), never serialized, never
    /// fingerprinted, rebuilt from the map at restore. The key is
    /// stable by construction — a blocked obligation's due never
    /// mutates (suspension and resume are identity-preserving, a
    /// reclassify touches only the lane field) — so no site ever
    /// rewrites an entry in place, and equal-due ties are harmless:
    /// the watermark reads only the minimum due VALUE, which the
    /// `(due, seq)` lexicographic order attains exactly as the
    /// replaced scan's value fold did. B-tree nodes are the
    /// `held_index` node class of structural cost on the park path —
    /// ONE root node at the spine's first park (the
    /// `spine_allocations` cold window's measured +1 event / +192 B;
    /// std's B-tree retains the emptied root, so steady-state
    /// park/release cycles allocate nothing and the warm pin is
    /// untouched).
    blocked_index: BTreeSet<(Tick, u64)>,
    /// dependency seq -> dependent seqs currently registered on it.
    waiting_on: BTreeMap<u64, Vec<u64>>,
    /// Derived remaining-dependency counts over BLOCKED events only
    /// (B01, P2 design §3.3(2)): seq → the number of UNIQUE unmet
    /// dependencies at park time, decremented once per executed
    /// prerequisite, so the release path's unblock decision is O(1)
    /// instead of a full dependency-list revalidation. Lifecycle
    /// follows `blocked` exactly: park creates the entry through the
    /// same registration pass that dedups repeated dependency ids,
    /// the completing release consumes it, suspension of a blocked
    /// event drops it alongside its `waiting_on` registrations,
    /// resume and the held-reconstruction rebuild recount through the
    /// normal path, and restore rebuilds it from canonical state.
    /// DERIVED — never serialized, never fingerprinted, rebuilt on
    /// load (the `held_index` precedent).
    ///
    /// REPRESENTATION (the one deliberate deviation from the design
    /// sketch's `BTreeMap`): a lookup-only `HashMap` over a cheap
    /// FNV-1a hasher, pre-reserved at construction. A `BTreeMap`
    /// allocates its root node at the FIRST park, which would move
    /// the spine's pinned main-path allocation counts
    /// (tests/spine_allocations.rs) for every spine that ever parks;
    /// the pre-reserved hash map keeps THIS map's every
    /// park/release/unblock operation allocation-free in steady
    /// state, the same property the reused handler scratch bought.
    /// (The `blocked_index` B-tree beside it is the one deliberate
    /// park-side structural allocator — an ordered index has no
    /// pre-reservable std form — measured into the pins at the
    /// CORE-03 landing as the `held_index` node class: one root node
    /// at the spine's first park, cold-window-only, steady state
    /// untouched.) The map is never
    /// iterated by production code — keyed `get`, `insert`, `remove`,
    /// and a key-only `retain` — so unordered iteration can never
    /// reach an observable (the `fingerprint.rs` rule; the L5 static
    /// grid's lookup-only hash map is the precedent, hasher
    /// included).
    remaining_deps: HashMap<u64, u32, RemainingDepsHasherBuilder>,
    /// The unfinished-id index — every identity currently holding an
    /// obligation (queued, blocked, or held). Under the ratified
    /// dense-allocation invariant (`known == [0, next_seq)` exactly,
    /// allocation is cancellation-free) executed-membership is the
    /// COMPLEMENT: a seq is executed iff `seq < next_seq` and not in
    /// this index. The index is bounded by live work, never by
    /// lifetime executions — the v1.8 §5.6 erratum E3 selection,
    /// which replaces the per-identity `known`/`executed` membership
    /// sets (one entry per ever-allocated id — lifetime-growing)
    /// with a bounds check plus this index. Representation-internal
    /// and fingerprint-invisible: no Stage 0–4 domain hashed either
    /// set, so every historical pin is mechanically preserved.
    unfinished: Unfinished,
    ledger: Vec<ExecutionRecord>,
    /// The logical head of the execution ledger (T07 §7's Option 4 —
    /// the tail-shifting drain replacement): `[..head]` is the
    /// physically present but already-summarized DEAD prefix,
    /// `[head..]` the live tail every public view exposes.
    /// INVARIANT: `head > 0` implies `compacted.is_some()` — the
    /// dead prefix exists only after a compaction and a `Full` spine
    /// always has `head == 0`, so the full-form save, `ledger()`,
    /// the full-history fingerprints, and `try_ledger_full` never
    /// observe a dead prefix; restore always rebuilds tight
    /// (`head == 0`). The cut path bumps `head` — zero bytes moved,
    /// zero allocations — and an amortized compact
    /// (`Vec::drain(..head)`, still allocation-free, capacity
    /// retained) fires when `head` reaches the live tail's size (the
    /// classic amortization: each record is physically moved at most
    /// once per discard batch, total moves ≤ total discarded records
    /// over any prefix of the run), with physical residency
    /// documented at worst `2 × live` at the trigger — never data
    /// discarded to hit it. Representation-internal, never
    /// fingerprinted, never serialized: the wire encodes the live
    /// tail only, so a live spine with a dead prefix and its
    /// restored tight image encode IDENTICAL bytes.
    head: usize,
    /// The compacted-history state; `None` is `HistoryKind::Full`.
    /// The retained-record count is always the live ledger length
    /// (execution appends to the tail), so only the cumulative
    /// summarized count and the authenticated prefix summary are
    /// stored.
    compacted: Option<CompactedHistory>,
    /// Incrementally maintained maximum intended-due among executed
    /// events — updated at the single ledger-append site, so
    /// `max_executed_due()` is O(1) instead of a scan over the
    /// ever-growing execution history (the graphical overlay queries it
    /// and `processed_through()` every frame — Stage 4
    /// final-verification finding). Derived state, value-identical to
    /// the ledger scan; the ledger stays canonical and neither is
    /// fingerprinted (the `held_index` precedent).
    max_executed_index: Option<Tick>,
    world: W,
    budget: u32,
    /// Guaranteed near-lane capacity per tick — never a ceiling; leftover
    /// budget redistributes near-first (§2.4 three-phase policy).
    near_reserve: u32,
    stats: Stats,
    diag: Diagnostics,
    last_report: LaneReport,
    lane_totals: LaneTotals,
    /// Stage 4 suspended obligations, keyed by seq (canonical order —
    /// the authoritative held state). Identity-preserving: records keep
    /// their original `(due, seq)`, lane, schedule, payload, and
    /// dependencies; `stats.scheduled` is never decremented (suspension
    /// changes an obligation's location, not the fact it was scheduled).
    held: BTreeMap<u64, Pending>,
    /// Incrementally maintained `(due, seq)` index over the held set —
    /// updated only at suspension/resumption, so the watermark's held
    /// contribution is O(log n) and dormant cost never scales with the
    /// number of held obligations per tick (Stage 4 reviewer
    /// constraint). Derived state; the held map is canonical.
    held_index: BTreeSet<(Tick, u64)>,
    suspension: SuspensionStats,
    /// The configured execution-ledger retention policy (A22-core):
    /// `None` — the default — never auto-compacts (today's exact
    /// behavior, byte for byte); `Some` declares the bound the
    /// checkpoint enforces — and, with the eligibility
    /// acknowledgment present (CA-07), FIRES the chunked compaction
    /// at the tick boundary (see [`RetentionPolicy`]). Configuration,
    /// never logical state: not fingerprinted, not serialized — a
    /// restored spine resumes with no policy until the driver
    /// re-configures.
    retention: Option<RetentionPolicy>,
    /// The eligibility arming the retention cadence (T07's two-class
    /// model — see [`RetentionEligibility`]): the
    /// permanently-consequence-free world capability (Class 1,
    /// [`ConsequenceFreedom`]) or the per-consumer eligible-prefix
    /// frontier (Class 2, [`Spine::arm_retention_frontier`]). A
    /// policy may be declared WITHOUT it (the refusal arm — the
    /// checkpoint declines to cut, the lag exposed), and the arming
    /// must accompany every (re)configuration that wants firing.
    /// Same configuration class as `retention`: never fingerprinted,
    /// never serialized, cleared at restore — a restored spine
    /// arrives with no eligibility AND no consumer registry, so it
    /// can never resume cutting on a vouch a prior process made.
    retention_eligibility: Option<RetentionEligibility>,
    /// Observational retention counters (the [`RetentionStats`] doc
    /// — the `LaneTotals`/`SuspensionStats` never-fingerprinted,
    /// never-serialized class).
    retention_stats: RetentionStats,
    /// Observational housekeeping-work counters (the
    /// [`HousekeepingStats`] doc — the same never-fingerprinted,
    /// never-serialized class; the CA-03 class-separate publication
    /// of the drain's bookkeeping).
    housekeeping_stats: HousekeepingStats,
    /// The at-break lane queue lengths feeding
    /// [`LaneReport::housekeeping_backlog_near`] /
    /// [`LaneReport::housekeeping_backlog_far`] (T08 §5.4): reset at
    /// the top of every `run_tick`, written at each exhaustion break
    /// the tick passes through (a drain phase's housekeeping break or
    /// the end-of-tick budget break — the most recent break's
    /// snapshot wins), read once at report assembly. Observational
    /// scratch in the never-fingerprinted, never-serialized class;
    /// zero on a tick with no break.
    backlog_at_break_near: u64,
    backlog_at_break_far: u64,
    /// Reusable handler follow-up buffer — taken per execution, drained
    /// into `schedule`, and returned with its capacity retained (the
    /// F-02 caller-held-scratch discipline applied to the spine's
    /// execution loop: collecting handler follow-ups costs no
    /// allocation in steady state). Representation-internal and
    /// fingerprint-invisible — the same class of state as
    /// `max_executed_index`.
    scratch_follow_ups: Vec<EventSpec>,
    /// Derived membership across both queues, blocked and held events.
    /// Materialized on demand or at admission of the first grouped event.
    /// Neither index changes the event class or the wire representation.
    class_index: Option<ClassIndex>,
    // Derived from all live obligations. A held event stays in its
    // group until execution, including when its dependencies change.
    transition_groups: BTreeMap<u64, BTreeSet<u64>>,
    /// The derived declared-fan-in counts (T08 §4.2): prerequisite
    /// seq → the number of UNFINISHED events whose `depends_on`
    /// declares it. INVARIANT at every stable boundary:
    /// `declared_fan_in[P]` equals that count for every unfinished
    /// P; entries for executed P do not exist (removed at P's
    /// execution); a prerequisite with zero unfinished declarers has
    /// no entry. The F admission check consults it (point lookup
    /// only) and the four maintenance sites keep it:
    /// `schedule`/`schedule_held` (+1 per unique dep whose target is
    /// unfinished — the held arm is REQUIRED by the
    /// registered-⊆-declared proof, since a held declarer is
    /// unfinished and parks on resume), `execute_now` (remove the
    /// executed event's OWN entry, beside the `unfinished.remove`
    /// and before the handler runs so follow-ups declaring their
    /// just-executing producer skip the check), the held
    /// reconstruction's recount, and `restore`'s rebuild pass.
    ///
    /// THE UPKEEP PROOF (why no decrement site exists): a declarer W
    /// of P can leave `unfinished` only by executing, and W executes
    /// only when every dependency is met — P included — so P's entry
    /// was already removed at P's execution; while P's entry exists,
    /// the count of its declarers never changes. Suspension is
    /// invariant by construction (a held declarer stays unfinished;
    /// resume re-parks through the normal path) — fewer maintenance
    /// sites than `waiting_on` itself.
    ///
    /// DERIVED, never serialized, never fingerprinted, rebuilt at
    /// restore through the canonical-spec pass (the
    /// `remaining_deps` precedent — wire-invisible by construction);
    /// never iterated for any decision (point lookups, inserts, and
    /// removes only — so no deterministic-iteration requirement).
    /// REPRESENTATION: a lookup-only `HashMap` over the
    /// `RemainingDepsHasherBuilder`, PRE-RESERVED at construction
    /// (`DECLARED_FAN_IN_RESERVE`) — the allocation-pin discipline:
    /// the reservation moves the structural cost outside every
    /// measured window and the steady-state ops are
    /// allocation-free within reserve.
    declared_fan_in: HashMap<u64, u32, RemainingDepsHasherBuilder>,
    /// The scheduler-housekeeping admission bounds (T08 — see
    /// [`HousekeepingAdmission`]). Configuration, never logical
    /// state: not fingerprinted, not serialized — a restored spine
    /// resumes at the defaults and the driver re-configures through
    /// [`Spine::set_admission_bounds`] (the retention-policy
    /// precedent).
    admission: HousekeepingAdmission,
}

/// Registers a freshly blocked event on every unmet dependency and
/// returns the number of registrations performed — exactly the
/// event's count of UNIQUE unmet dependencies: repeated dependency
/// IDs encounter the same last entry (so they register, and count,
/// once), and a waiter's registrations exist only while it is
/// blocked (suspension and removal drop them with the blocked
/// entry), so every distinct unmet dependency registers exactly
/// once. The return value seeds the derived remaining-dependency
/// count (B01): decremented once per executed prerequisite, it
/// reaches zero exactly when the last unmet dependency resolves.
fn register_waiters_for_unmet_into(
    waiting_on: &mut BTreeMap<u64, Vec<u64>>,
    dependent: u64,
    event: &Event,
    is_executed: impl Fn(u64) -> bool,
) -> u32 {
    let mut registered = 0;
    for id in &event.depends_on {
        if is_executed(id.seq) {
            continue;
        }
        let waiters = waiting_on.entry(id.seq).or_default();
        if waiters.last() != Some(&dependent) {
            waiters.push(dependent);
            registered += 1;
        }
    }
    registered
}

/// Executed-membership by seq over split borrows — the free-function
/// form of [`Spine::is_executed_seq`] (the E3 complement
/// representation: an allocated identity is executed iff below the
/// frontier and not unfinished), so the split-borrow bulk-partition
/// passes (the A08a suspension/resume arms) can evaluate dependencies
/// while a map or queue iterator holds another field. The method
/// delegates here — one source of truth for the membership
/// expression, the `register_waiters_for_unmet_into` precedent.
fn is_executed_seq_with(unfinished: &Unfinished, next_seq: u64, seq: u64) -> bool {
    seq < next_seq && !unfinished.contains(&seq)
}

/// Whether `event` still has unexecuted dependencies over split
/// borrows — the free-function form of
/// [`Spine::has_unmet_dependencies`], for the same in-place passes.
fn has_unmet_dependencies_with(unfinished: &Unfinished, next_seq: u64, event: &Event) -> bool {
    event
        .depends_on
        .iter()
        .any(|id| !is_executed_seq_with(unfinished, next_seq, id.seq))
}

/// Visits each UNIQUE dependency id in `deps` exactly once, in
/// first-occurrence order — the in-place O(len²) dedup scan the
/// admission checks use (T08 §3.1): bounded by the D cap itself
/// (raw length ≤ D), allocation-free by construction, so the
/// checks run inside the allocation-pinned scheduling path without
/// moving a pin. Repeated ids encounter the earlier occurrence's
/// scan and are skipped — the same consecutively-deduplicated
/// declaration order the registration pass and the canonical
/// release order rest on.
fn for_each_unique_dep(deps: &[EventId], visit: impl FnMut(EventId)) {
    let mut visit = visit;
    for (index, dep) in deps.iter().enumerate() {
        if deps[..index].contains(dep) {
            continue;
        }
        visit(*dep);
    }
}

/// Rebuilds the derived declared-fan-in counts from canonical state
/// (T08 §4.2 — the `remaining_deps` rebuild's shape, over EVERY
/// unfinished obligation's spec this time: the count spans queued,
/// blocked, AND held declarers): for each unique dependency whose
/// target is unfinished, one count. The maintained map equals this
/// pure function at every stable boundary (the
/// rebuild-equals-maintained invariant the revalidation helper
/// pins); the held reconstruction's replacement path and `restore`
/// both refresh through this pass.
fn rebuild_declared_fan_in<'a>(
    map: &mut HashMap<u64, u32, RemainingDepsHasherBuilder>,
    events: impl Iterator<Item = &'a Event>,
    unfinished: &Unfinished,
    next_seq: u64,
) {
    map.clear();
    for event in events {
        for_each_unique_dep(&event.depends_on, |dep| {
            if !is_executed_seq_with(unfinished, next_seq, dep.seq) {
                *map.entry(dep.seq).or_insert(0) += 1;
            }
        });
    }
}

// -- the class-locality index's maintenance helpers (CA-08) ----------
//
// Free functions over the index alone (the
// `register_waiters_for_unmet_into` split-borrow precedent): every
// obligation-mutation site calls one of these behind a
// `if let Some(index) = &mut self.class_index` gate, so an
// unmaterialized spine — the generic scheduling main path — executes
// one `None` check and nothing else. Each helper is O(log) in the
// class's own membership; none allocates beyond the B-tree node a
// genuinely new member needs (the `witness_index` price).

/// Whether a class's membership has emptied in every home — the
/// signal to drop the outer entry, keeping the index bounded by
/// classes with LIVE members, never by classes ever seen.
fn class_membership_is_empty(membership: &ClassMembership) -> bool {
    membership.near.is_empty()
        && membership.far.is_empty()
        && membership.blocked.is_empty()
        && membership.held.is_empty()
}

/// Records one queued member under its lane's canonical
/// `(due, seq)` key.
fn class_track_queued(
    index: &mut ClassIndex,
    class: EventClass,
    field: Field,
    due: Tick,
    seq: u64,
) {
    note_class_maintenance_event();
    let membership = index.entry(class).or_default();
    match field {
        Field::Near => {
            membership.near.insert((due, seq));
        }
        Field::Far => {
            membership.far.insert((due, seq));
        }
    }
}

/// Drops one queued member; the outer entry leaves with the class's
/// last member anywhere.
fn class_drop_queued(index: &mut ClassIndex, class: EventClass, field: Field, due: Tick, seq: u64) {
    note_class_maintenance_event();
    let Some(membership) = index.get_mut(&class) else {
        return;
    };
    match field {
        Field::Near => {
            membership.near.remove(&(due, seq));
        }
        Field::Far => {
            membership.far.remove(&(due, seq));
        }
    }
    if class_membership_is_empty(membership) {
        index.remove(&class);
    }
}

/// Records one blocked member (ascending-seq canonical order comes
/// from the set itself).
fn class_track_blocked(index: &mut ClassIndex, class: EventClass, seq: u64) {
    note_class_maintenance_event();
    index.entry(class).or_default().blocked.insert(seq);
}

/// Drops one blocked member (the queued-field==lane invariant makes a
/// blocked obligation's field irrelevant here — membership is
/// lane-blind until the release path re-queues it).
fn class_drop_blocked(index: &mut ClassIndex, class: EventClass, seq: u64) {
    note_class_maintenance_event();
    let Some(membership) = index.get_mut(&class) else {
        return;
    };
    membership.blocked.remove(&seq);
    if class_membership_is_empty(membership) {
        index.remove(&class);
    }
}

/// Records one held member.
fn class_track_held(index: &mut ClassIndex, class: EventClass, seq: u64) {
    note_class_maintenance_event();
    index.entry(class).or_default().held.insert(seq);
}

/// Drops one held member.
fn class_drop_held(index: &mut ClassIndex, class: EventClass, seq: u64) {
    note_class_maintenance_event();
    let Some(membership) = index.get_mut(&class) else {
        return;
    };
    membership.held.remove(&seq);
    if class_membership_is_empty(membership) {
        index.remove(&class);
    }
}

/// The constructor-time reservation for the derived
/// remaining-dependency counts: enough entries that a spine whose
/// steady blocked set fits inside it never allocates on the park or
/// release path (the allocation-pin discipline — the pin's own
/// module doc names index nodes as pinned structural costs; this
/// reservation moves that structural cost to construction, outside
/// every measured window). `[ASSUMPTION]` — a measurement
/// placeholder in the `PERCEPTION_BUDGETS` tradition: the §9
/// sustained matrix and adversarial graphs measure the real steady
/// blocked-set sizes; beyond the reservation the map simply grows
/// (amortized, never on the pinned scenario's path).
const REMAINING_DEPS_RESERVE: usize = 16;

/// The constructor-time reservation for the derived declared-fan-in
/// counts (T08 §3.1.1 — the `REMAINING_DEPS_RESERVE` precedent):
/// enough entries that the `spine_allocations` pin scenario — whose
/// window opens INSIDE `run_wave` after spine construction and
/// touches exactly two distinct unfinished prerequisites (the
/// two-dependency blocked event's early and late dependencies) —
/// never allocates on the admission-check or upkeep path. Beyond the
/// reservation the map grows amortized, never on the pinned
/// scenario's path; the steady-state entry ops are allocation-free
/// within reserve, the `RemainingDepsHasherBuilder` reuse.
const DECLARED_FAN_IN_RESERVE: usize = 16;

/// The reservation floor for the keyed lane's positions map (T09
/// stage 2, the design's §4.1 — the `DECLARED_FAN_IN_RESERVE`
/// precedent): the adoption pass reserves for the CURRENT live
/// population (one exact-capacity allocation at the
/// materialization instant, outside every measured window), with
/// this floor covering the empty-lane adoption; beyond the
/// reservation the map grows amortized (push-doubling), never on the
/// pinned scenario's path — a never-materializing spine never
/// allocates it at all (the by-construction pin). `[ASSUMPTION]` in
/// the `PERCEPTION_BUDGETS` tradition only for the FLOOR's value;
/// the population-sized reservation at adoption is exact by
/// construction.
const POSITIONS_RESERVE: usize = 16;

/// A trivially-cheap deterministic hasher for the derived
/// remaining-dependency counts (FNV-1a over the key bytes — the L5
/// static grid's `CellHasher` precedent). The map is lookup-only —
/// never iterated by production code — so the hash choice is
/// behavior-invisible by construction; it exists purely to keep
/// per-key lookups cheap (SipHash's DoS resistance buys nothing over
/// engine-authored integer keys).
#[derive(Clone, Default)]
struct RemainingDepsHasher(u64);

impl RemainingDepsHasher {
    /// The FNV-1a offset basis.
    const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    /// The FNV-1a prime.
    const PRIME: u64 = 0x0000_0100_0000_01b3;
}

impl Hasher for RemainingDepsHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            // FNV-1a is DEFINED over wrapping arithmetic (the prime
            // multiply intentionally exceeds u64).
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(Self::PRIME);
        }
    }
}

/// Builds [`RemainingDepsHasher`]s (see its docs for why the default
/// hasher is replaced).
#[derive(Clone, Default)]
struct RemainingDepsHasherBuilder;

impl BuildHasher for RemainingDepsHasherBuilder {
    type Hasher = RemainingDepsHasher;

    fn build_hasher(&self) -> RemainingDepsHasher {
        RemainingDepsHasher(RemainingDepsHasher::BASIS)
    }
}

/// The per-drain-phase housekeeping allowance: one and a half times
/// the phase's execution allowance, in u64 (overflow-free for any
/// u32 cap; `housekeeping_cap(0) == 0` keeps zero-cap phases the
/// exact no-ops they are today).
///
/// WHAT IT BOUNDS (B01, P2 design §3.3(1)): the per-tick work that
/// is housekeeping rather than execution — each causality-blocked
/// park (the pop + unmet scan + waiter registration) and each waiter
/// release attempt costs one unit. NOT charged: the heap peek, the
/// pop of an event that executes (that is the execution's own cost,
/// accounted by the execution cap), and handler follow-up
/// scheduling (part of the executed event's consequence — deferring
/// it would reassign `next_seq` and change observable order, so it
/// stays atomic with the execution). One unit per park and one per
/// release attempt — the successful unblock's queue push folded
/// into its attempt — is the granularity the design's own
/// healthy-ratio derivation dictates: charging the push separately
/// would put the healthy dependency-graph ratio at two units per
/// event, above any `budget + budget/2` allowance, while the folded
/// model keeps it at roughly one.
///
/// WHY ONE AND A HALF TIMES (the default's justification,
/// MEASUREMENT-PINNED — T08 §8 obligation 1, re-pinned by the
/// D-EE-11 matrix lane from measured actuals under the placeholder
/// protocol): the E-8 healthy sustained shape amortizes to
/// roughly one housekeeping unit per event against an execution
/// budget the events saturate (D_base 154 → 200 at budget 200), so
/// `cap + cap/2` gives 50% headroom — a healthy tick never trips the
/// bound, which is precisely the no-behavior-change property the
/// lane's acceptance demands (sustained-matrix cells identical),
/// while the adversarial shapes the lane targets (thundering herds
/// on one prerequisite, mass due-blocked parking storms) exceed any
/// proportional allowance by design and are cut off at it.
/// MEASURED (the sustained matrix + adversarial graphs, the battery
/// `the_sustained_matrix_measures_the_housekeeping_per_execution_ratio`,
/// this tree): the worst healthy per-tick housekeeping-per-execution
/// ratio across the matrix is 2048/2049 ≈ 1.00 (the aligned
/// 2048-herd cell at budget 2100 — 2048 release visits against 2049
/// executions in the drain tick; its park tick's 2048 units sit at
/// 0.65 of the same phase's 3150 allowance); the saturated
/// 50%-declarer production mix holds 198/200 = 0.99 every steady
/// tick at budget 200 with zero exhaustion ticks; the staggered
/// fan-in mix's worst tick is 16/18 ≈ 0.89 with steady 32/46 ≈ 0.70;
/// the E-8 self-feeding sustained shape measures 0.00; and the
/// adversarial 600-herd at budget 100 trips at 600/100 = 6.0 — the
/// cutoff working as designed, never a healthy shape. Every healthy
/// cell ran with ZERO housekeeping-exhaustion ticks. The multiple
/// STAYS 1.5×: it retains ≥ 50% headroom over the worst measured
/// healthy ratio (1.00), and no measured healthy shape needed more.
/// (Was `[ASSUMPTION]` — a placeholder in the `PERCEPTION_BUDGETS`
/// tradition — until this measurement; the re-pin protocol's numbers
/// live in the battery and here.)
///
/// The bound lives INSIDE `drain_due` (not in `run_tick`), so the
/// three-phase near/far reservation arithmetic is untouched: each
/// phase's housekeeping allowance is proportional to its execution
/// allowance, preserving near/far fairness by construction.
///
/// THE WHOLE-TICK CEILING (T08 §5.3, the analysis the audit
/// demanded): `run_tick` runs four drain phases — near guaranteed
/// (`near_reserve`), far guaranteed (`budget − near_reserve`), and
/// the two redistribution phases against the remaining budget — and
/// each computes this allowance fresh, so the whole-tick sum of
/// phase caps is at most `3·budget` (the guaranteed phases sum to
/// `budget`, the two extras to at most `2·budget` more) and the
/// blended whole-tick housekeeping is bounded by `4.5·budget + 4F`:
/// the per-phase caps contribute `1.5 × 3·budget`, and the `+4F` is
/// the per-phase TERMINAL OVERSHOOT — one execution's atomic waiter
/// release may push a phase past its cap by at most F units (the
/// admission bound on the prerequisite's declared dependents; the
/// bound gates the next iteration, never the release itself — the
/// E-10 all-or-nothing contract). `worst_tick_housekeeping`
/// therefore measures a quantity that is actually bounded, and —
/// with the T08 admission caps — every charged unit bounds
/// closed-form engine work (a park bounds `O(D·log n)`
/// registration work, a release visit is one O(1) `try_unblock`, a
/// follow-up admission is `O(D)` validation).
///
/// VERSION NOTE (the conscious, recorded strengthening): the
/// allowance's NUMBER and GRANULARITY are unchanged — one unit per
/// park, one per release attempt, the 1.5× multiple, per-phase
/// allowances — what changed (T08) is the unit's MEANING: before the
/// admission caps a unit's underlying work was unbounded in the
/// graph (a park could register unbounded edges; a release could
/// walk an unbounded waiter list), so the allowance bounded only a
/// count, never the work. The caps bound admission before any
/// mutation, making each unit's work closed-form without moving a
/// single counter at the defaults. The 1.5× multiple itself remains
/// `[ASSUMPTION]` (see above).
fn housekeeping_cap(cap: u32) -> u64 {
    u64::from(cap) + u64::from(cap) / 2
}

/// One waiter-release attempt's class (CA-03 — the release
/// accounting, counted separately from the blended charge): the
/// charge model stays ONE housekeeping unit per `Decrement` and per
/// `Unblocked` (B01's granularity, unchanged — the class split is
/// observability, never a behavior change).
enum ReleaseAttempt {
    /// The waiter is not currently blocked — a defensive no-op,
    /// charged as the visit it performed (T08 §5.1: every visit
    /// class charges exactly one unit, keeping
    /// `waiter_visits == decrements + unblocks + not_blocked` the
    /// closed charge identity).
    NotBlocked,
    /// The waiter's remaining-count decremented: still blocked
    /// (partial release), or the lifecycle-unreachable
    /// counter-consumed-without-waiter branch (charged as the
    /// attempt it performed).
    Decrement,
    /// The waiter's last unmet dependency resolved: re-queued.
    Unblocked,
}

/// One drain phase's outcome: the executions performed (the phase's
/// consumption of the tick's execution budget), the blended
/// housekeeping total the phase charged (parks + release attempts —
/// published per tick through [`HousekeepingStats`]'s
/// `worst_tick_housekeeping`), and whether the housekeeping
/// allowance — not the execution cap — stopped the drain while due
/// work remained queued in the phase's lane (B01's
/// observable-exhaustion signal, recorded at the break).
struct DrainOutcome {
    executed: u32,
    housekeeping: u64,
    housekeeping_exhausted: bool,
}

impl<W: World> Spine<W> {
    fn track_transition_group(&mut self, event: &Event) {
        if let Some(key) = W::transition_group(event.class, event.payload) {
            // Adopt keyed queues at admission, outside the transition.
            self.materialize_class_index();
            self.transition_groups
                .entry(key)
                .or_default()
                .insert(event.id.seq);
        }
    }

    fn rebuild_transition_groups(&mut self) {
        self.transition_groups.clear();
        for event in self
            .near_queue
            .iter()
            .chain(self.far_queue.iter())
            .map(|Reverse(pending)| &pending.event)
            .chain(self.blocked.values())
            .chain(self.held.values().map(|pending| &pending.event))
        {
            if let Some(key) = W::transition_group(event.class, event.payload) {
                self.transition_groups
                    .entry(key)
                    .or_default()
                    .insert(event.id.seq);
            }
        }
        if !self.transition_groups.is_empty() {
            self.materialize_class_index();
        }
    }

    /// Suspend only pending members of a world-defined group, in seq order.
    pub fn suspend_group(&mut self, group: u64) -> u32 {
        let Some(members) = self.transition_groups.get(&group) else {
            return 0;
        };
        let ids: Vec<_> = members
            .iter()
            .filter(|seq| !self.held.contains_key(seq))
            .map(|&seq| EventId { seq })
            .collect();
        self.suspend_ids_staged(&ids)
            .expect("group membership is unique and live")
    }

    /// Resume only held members of a world-defined group, in seq order.
    pub fn resume_group(&mut self, group: u64) -> u32 {
        let Some(members) = self.transition_groups.get(&group) else {
            return 0;
        };
        let ids: Vec<_> = members
            .iter()
            .copied()
            .filter(|seq| self.held.contains_key(seq))
            .collect();
        self.resume_members(ids)
    }

    pub fn new(world: W, budget: u32) -> Self {
        Self::with_diagnostics(world, budget, Diagnostics::new(Level::Off))
    }

    pub fn with_diagnostics(world: W, budget: u32, diag: Diagnostics) -> Self {
        Self::with_reservation_and_diagnostics(world, budget, budget, diag)
    }

    /// Stage 3 near/far lanes: `near_reserve` is the guaranteed near-lane
    /// capacity per tick, clamped to the total budget. The legacy
    /// constructors keep `near_reserve == budget`, which reproduces the
    /// Stage 0 single-lane behavior exactly.
    pub fn with_reservation(world: W, budget: u32, near_reserve: u32) -> Self {
        Self::with_reservation_and_diagnostics(
            world,
            budget,
            near_reserve,
            Diagnostics::new(Level::Off),
        )
    }

    pub fn with_reservation_and_diagnostics(
        world: W,
        budget: u32,
        near_reserve: u32,
        diag: Diagnostics,
    ) -> Self {
        let budget = budget.max(1);
        Spine {
            clock: Tick::ZERO,
            next_seq: 0,
            // Keyed lanes are adopted together with the class index.
            near_queue: LaneQueue::default(),
            far_queue: LaneQueue::default(),
            blocked: BTreeMap::new(),
            blocked_index: BTreeSet::new(),
            waiting_on: BTreeMap::new(),
            remaining_deps: HashMap::with_capacity_and_hasher(
                REMAINING_DEPS_RESERVE,
                RemainingDepsHasherBuilder,
            ),
            unfinished: Unfinished::default(),
            ledger: Vec::new(),
            head: 0,
            compacted: None,
            max_executed_index: None,
            world,
            budget,
            near_reserve: near_reserve.min(budget),
            stats: Stats::default(),
            diag,
            last_report: LaneReport::default(),
            lane_totals: LaneTotals::default(),
            held: BTreeMap::new(),
            held_index: BTreeSet::new(),
            suspension: SuspensionStats::default(),
            retention: None,
            retention_eligibility: None,
            retention_stats: RetentionStats::default(),
            housekeeping_stats: HousekeepingStats::default(),
            backlog_at_break_near: 0,
            backlog_at_break_far: 0,
            scratch_follow_ups: Vec::new(),
            class_index: None,
            transition_groups: BTreeMap::new(),
            declared_fan_in: HashMap::with_capacity_and_hasher(
                DECLARED_FAN_IN_RESERVE,
                RemainingDepsHasherBuilder,
            ),
            admission: HousekeepingAdmission::default(),
        }
    }

    // ------------------------------------------------------------- queries

    pub fn clock(&self) -> Tick {
        self.clock
    }

    pub fn budget(&self) -> u32 {
        self.budget
    }

    /// Guaranteed near-lane capacity per tick (Stage 3).
    pub fn near_reserve(&self) -> u32 {
        self.near_reserve
    }

    /// Preallocate for a known run without changing scheduling or retention.
    /// Records are additional execution records kept before the next trim.
    /// IDs are new obligations issued in the window. Both are capacity
    /// hints, never limits on what the simulation may do.
    pub fn try_reserve_execution_window(
        &mut self,
        records: usize,
        new_ids: usize,
    ) -> Result<(), std::collections::TryReserveError> {
        self.ledger.try_reserve_exact(records)?;
        self.unfinished.reserve_ids(new_ids)
    }

    /// Prepare an already populated lane for mostly chronological follow-ups.
    /// This optional O(n log n) setup reuses the current queue allocation.
    /// Late or out-of-order arrivals retain their normal priority via the heap.
    /// Indexed and empty lanes are unchanged. Bulk transitions and restore
    /// discard this hint without changing any event or its execution order.
    pub fn prepare_ordered_lane(&mut self, field: Field) {
        let queue = match field {
            Field::Near => &mut self.near_queue,
            Field::Far => &mut self.far_queue,
        };
        if let LaneQueue::Plain(plain) = queue {
            plain.prepare_ordered();
        }
    }

    /// Events waiting in the near lane (due or not yet due).
    pub fn near_pending_count(&self) -> usize {
        self.near_queue.len()
    }

    /// Events waiting in the far lane (due or not yet due).
    pub fn far_pending_count(&self) -> usize {
        self.far_queue.len()
    }

    /// Observational per-tick lane report (Stage 3 diagnostics).
    pub fn lane_report(&self) -> LaneReport {
        self.last_report
    }

    /// Cumulative lane execution totals (observational, Stage 3).
    pub fn lane_totals(&self) -> LaneTotals {
        self.lane_totals
    }

    pub fn world(&self) -> &W {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut W {
        &mut self.world
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    pub fn diagnostics(&self) -> &Diagnostics {
        &self.diag
    }

    pub fn diagnostics_mut(&mut self) -> &mut Diagnostics {
        &mut self.diag
    }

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
    fn require_full_history(&self, api: &'static str, remedy: &'static str) {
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

    /// Events waiting in either lane (due or not yet due).
    pub fn pending_count(&self) -> usize {
        self.near_queue.len() + self.far_queue.len()
    }

    /// Due events parked on unmet dependencies.
    pub fn blocked_count(&self) -> usize {
        self.blocked.len()
    }

    /// Suspended (held) obligations — authoritative unfinished work that
    /// cannot execute while suspended (Stage 4).
    pub fn held_count(&self) -> usize {
        self.held.len()
    }

    /// Read-only held-obligation views, in canonical seq order.
    pub fn held_view(&self) -> Vec<ObligationView<'_>> {
        self.held
            .values()
            .map(|pending| {
                note_indexed_entry_touched();
                pending.view(ObligationLocation::Held)
            })
            .collect()
    }

    /// Observational suspension counters (never fingerprinted).
    pub fn suspension_stats(&self) -> SuspensionStats {
        self.suspension
    }

    /// True while any obligation remains unfinished — runnable (queued
    /// or blocked) **or held**. [`Self::run_to_completion`] stops when
    /// no *runnable* work remains; held obligations are unfinished work
    /// that cannot execute while suspended — no runnable work is not no
    /// unfinished work (Stage 4 reviewer clarification C).
    pub fn has_unfinished_work(&self) -> bool {
        self.has_any_work() || !self.held.is_empty()
    }

    pub fn is_executed(&self, id: EventId) -> bool {
        self.is_executed_seq(id.seq)
    }

    /// Executed-membership by seq — the complement of unfinished
    /// under the dense-allocation invariant: an allocated identity is
    /// exactly one of Executed/Queued/Blocked/Held at every stable
    /// boundary, so `seq < next_seq ∧ seq ∉ unfinished` is executed
    /// (the E3 representation; identical semantics to the replaced
    /// per-identity set). Delegates to the free-function form over
    /// split borrows.
    fn is_executed_seq(&self, seq: u64) -> bool {
        is_executed_seq_with(&self.unfinished, self.next_seq, seq)
    }

    /// Maximum intended-due tick among executed events — a raw progress
    /// measure, **not** a completeness claim (review correction 1).
    /// O(1): read from the incrementally maintained index updated at the
    /// ledger-append site (Stage 4 final-verification finding — the
    /// graphical overlay queries this and `processed_through()` every
    /// frame, and a ledger scan would scale per-frame cost with the
    /// total execution history).
    pub fn max_executed_due(&self) -> Option<Tick> {
        self.max_executed_index
    }

    /// Smallest intended due among pending events — queued, blocked, or
    /// held (suspended obligations are authoritative, so suspension can
    /// never let the safe watermark advance past them; Stage 4 reviewer
    /// clarification B). The blocked and held contributions both read
    /// their incrementally maintained `(due, seq)` indexes — O(log n),
    /// never a scan (CORE-03 closed the blocked arm's full-map walk,
    /// the last per-frame scan behind this query; equal-due ties are
    /// value-irrelevant — the index's lexicographic first attains the
    /// same minimum due the scan's fold did).
    pub fn min_pending_due(&self) -> Option<Tick> {
        let mut min = self
            .near_queue
            .peek()
            .map(|item| item.0.due)
            .into_iter()
            .chain(self.far_queue.peek().map(|item| item.0.due))
            .min();
        if let Some((due, _)) = self.blocked_index.first() {
            note_watermark_index_consult();
            min = Some(min.map_or(*due, |m| m.min(*due)));
        }
        if let Some((due, _)) = self.held_index.first() {
            min = Some(min.map_or(*due, |m| m.min(*due)));
        }
        min
    }

    /// Safe processed-through watermark (review correction 1): the largest
    /// tick `T` such that
    ///
    /// 1. `T <= max_executed_due` — completeness is never claimed beyond
    ///    work that has actually run, because a future late arrival may
    ///    still carry an earlier due; and
    /// 2. no pending event — queued, executing, blocked by unresolved
    ///    causal dependencies, **or held (suspended)** — has an intended
    ///    due `<= T`.
    ///
    /// Returns `None` when no such `T` exists: nothing has executed yet, or
    /// a pending event sits at tick 0 (independent audit 2026-10-19, item 1
    /// — the largest safe `T` would have to be negative, so no
    /// non-negative tick is provably complete).
    ///
    /// Computed live from queue state, so it may **retreat** when late
    /// events are scheduled; consumers must re-read, never cache. This is a
    /// **live progress measure, not irreversible finality** — it makes no
    /// permanence claim; durable finality belongs to the Commit Pipeline's
    /// confirmed lane, a separate subsystem. Stage 0 executes
    /// synchronously, so the "executing" state is observable only between
    /// ticks — where this query is meaningful.
    pub fn processed_through(&self) -> Option<Tick> {
        let max_exec = self.max_executed_due()?;
        match self.min_pending_due() {
            Some(min_pending) => {
                let due = min_pending.as_u64();
                if due == 0 {
                    None
                } else {
                    Some(Tick(max_exec.as_u64().min(due - 1)))
                }
            }
            None => Some(max_exec),
        }
    }

    // ---------------------------------------------------------- scheduling

    /// The F admission check's finder (T08 §3.1): the first unique
    /// dependency whose prerequisite's declared-dependent count would
    /// cross the cap — `None` when every declaration is within bounds
    /// (including declarations on executed prerequisites, which have
    /// no map entry and are free by construction). Read-only: the
    /// check runs before any mutation, so a refused spec leaves zero
    /// trace.
    fn over_cap_prerequisite(&self, deps: &[EventId]) -> Option<(EventId, u32)> {
        if deps.is_empty() {
            return None;
        }
        let max_fan_in = self.admission.max_declared_dependents.get();
        let mut over: Option<(EventId, u32)> = None;
        for_each_unique_dep(deps, |dep| {
            if over.is_some() {
                return;
            }
            if let Some(&declared) = self.declared_fan_in.get(&dep.seq) {
                let observed = declared.saturating_add(1);
                if observed > max_fan_in {
                    over = Some((dep, observed));
                }
            }
        });
        over
    }

    /// The shared admission validation (CORE-08, nov29audit — the
    /// block `schedule` and `schedule_held` previously duplicated
    /// verbatim, extracted unchanged): the dense-allocation frontier
    /// check, then the D and F admission bounds, in that fixed
    /// order, all BEFORE any mutation — a refused spec consumes
    /// nothing (no identity minted, no queue push, no counter moves;
    /// the dense `[0, next_seq)` frontier is untouched). Read-only,
    /// so both callers' before-any-mutation contract holds through
    /// the shared path; `schedule_held` REQUIRES the same checks by
    /// the registered-⊆-declared proof (T08): a held declarer is
    /// unfinished and parks on resume, so an admission path that
    /// skipped held declarations would undercount the declared
    /// fan-in and unbound the release the F cap exists to bound.
    fn validate_admission(&self, spec: &EventSpec) -> Result<(), ScheduleError> {
        // Dense allocation issues exactly `[0, next_seq)`, so the
        // frontier bounds check IS the unknown-dependency check (the
        // E3 representation).
        if let Some(unknown) = spec.depends_on.iter().find(|id| id.seq >= self.next_seq) {
            return Err(ScheduleError::UnknownDependency(*unknown));
        }
        // The D admission bound (T08 §3.1): the RAW declaration
        // length, O(1) to check, bounding the unique registration
        // fan-out (raw ≥ unique) — one park's registration work is
        // O(D·log n), a closed form. Before any mutation.
        if spec.depends_on.len() > self.admission.max_dependencies.get() as usize {
            return Err(ScheduleError::DependencyFanOutExceeded {
                observed: spec.depends_on.len(),
                cap: self.admission.max_dependencies.get(),
            });
        }
        // The F admission bound (T08 §3.1), per UNIQUE dependency,
        // before any mutation: the derived map holds an entry exactly
        // while the prerequisite is unfinished, so declarations on
        // executed prerequisites skip the check naturally (the
        // follow-up-on-producer shape is free); the saturating add
        // refuses rather than wrapping on a legacy over-F restore.
        if let Some((prerequisite, observed)) = self.over_cap_prerequisite(&spec.depends_on) {
            return Err(ScheduleError::PrerequisiteFanInExceeded {
                prerequisite,
                observed,
                cap: self.admission.max_declared_dependents.get(),
            });
        }
        Ok(())
    }

    /// Schedules an event. Dependency ids must reference already-scheduled
    /// or already-executed events; unknown ids are rejected immediately
    /// (which also makes dependency cycles structurally impossible).
    ///
    /// **The admission contract (T08, versioned):** a declaration may
    /// also be refused by the housekeeping admission bounds — the
    /// per-event raw dependency length beyond D
    /// ([`HousekeepingAdmission::max_dependencies`], typed
    /// [`ScheduleError::DependencyFanOutExceeded`]), or a
    /// prerequisite's unfinished declared-dependent count beyond F
    /// ([`HousekeepingAdmission::max_declared_dependents`], typed
    /// [`ScheduleError::PrerequisiteFanInExceeded`]). Both refusals
    /// sit BESIDE the unknown-dependency validation — before the seq
    /// is allocated — so a refused spec consumes nothing (no
    /// identity minted, no queue push, no counter moves; the dense
    /// `[0, next_seq)` frontier is untouched). Over-cap graphs move
    /// from "silently admitted, unbounded engine housekeeping work"
    /// to "typed refusal, counted": configure through
    /// [`Self::set_admission_bounds`] (defaults D=64/F=4096/K=1024
    /// leave 2-500× headroom over every workspace fixture's observed
    /// maximum — within-cap graphs behave bit-for-bit as before).
    pub fn schedule(&mut self, spec: EventSpec) -> Result<EventId, ScheduleError> {
        self.validate_admission(&spec)?;
        let seq = self.next_seq;
        self.next_seq += 1;
        let id = EventId { seq };
        let event = Event {
            id,
            class: spec.class,
            field: spec.field,
            schedule: spec.schedule,
            payload: spec.payload,
            depends_on: spec.depends_on,
        };
        let due = event.schedule.due();
        if due < self.clock {
            self.stats.late_arrivals += 1;
            if self.diag.would_log(Level::Warn) {
                self.diag.log(
                    Level::Warn,
                    format!(
                        "late arrival {id}: due {due} behind clock {} — completeness claims above {due} are invalidated",
                        self.clock
                    ),
                );
            }
        }
        // The guard keeps a suppressed record from allocating at all
        // (the would_log contract) — this site runs once per scheduled
        // event in the live game.
        if self.diag.would_log(Level::Trace) {
            self.diag.log(
                Level::Trace,
                format!(
                    "scheduled {id} class {} payload {} due {due} deps {}",
                    event.class,
                    event.payload,
                    event.depends_on.len()
                ),
            );
        }
        self.unfinished.insert(seq);
        self.track_transition_group(&event);
        let pending = Pending::new(event);
        // The declared-fan-in upkeep (T08 §4.2, site 1): +1 per UNIQUE
        // dependency whose target is unfinished — the entry created at
        // the first declaration. The declarer's declarations are fixed
        // here and the count never changes while the prerequisite
        // stays unfinished (the upkeep proof: a declarer can only
        // finish after its prerequisite, whose own execution already
        // removed the entry). Before the pending moves into its lane.
        if !pending.event.depends_on.is_empty() {
            let unfinished = &self.unfinished;
            let next_seq = self.next_seq;
            for_each_unique_dep(&pending.event.depends_on, |dep| {
                if !is_executed_seq_with(unfinished, next_seq, dep.seq) {
                    *self.declared_fan_in.entry(dep.seq).or_insert(0) += 1;
                }
            });
        }
        // The class-locality index follows the insert (CA-08): one
        // O(log) set insert per scheduled event on a spine whose
        // index is live — the whole steady-state price of every
        // class-keyed transition touching only its own members. A
        // `None` index (never materialized) checks and stops.
        if let Some(index) = self.class_index.as_mut() {
            class_track_queued(
                index,
                pending.event.class,
                pending.event.field,
                pending.due,
                pending.seq,
            );
        }
        match pending.event.field {
            Field::Near => self.near_queue.push(Reverse(pending)),
            Field::Far => self.far_queue.push(Reverse(pending)),
        }
        self.stats.scheduled += 1;
        Ok(id)
    }

    /// Schedules an obligation directly into the held (suspended) state
    /// — for new work targeting dormant regions (Stage 4 Batch 2
    /// priority B): it cannot execute while held, so nothing resumes
    /// ordinary processing unnoticed; it resumes with full identity
    /// when its region reactivates, and it is accounted at creation
    /// (both `scheduled` and the held set count it — the conservation
    /// identity holds unchanged). Dependency validation and late-
    /// arrival accounting are identical to [`Self::schedule`].
    pub fn schedule_held(&mut self, spec: EventSpec) -> Result<EventId, ScheduleError> {
        // The shared admission validation (CORE-08, nov29audit: the
        // verbatim-duplicate block extracted) — REQUIRED here by the
        // registered-⊆-declared proof (T08): a held declarer is
        // unfinished and parks on resume, so an admission path that
        // skipped held declarations would undercount the declared
        // fan-in and unbound the release the F cap exists to bound.
        self.validate_admission(&spec)?;
        let seq = self.next_seq;
        self.next_seq += 1;
        let id = EventId { seq };
        let event = Event {
            id,
            class: spec.class,
            field: spec.field,
            schedule: spec.schedule,
            payload: spec.payload,
            depends_on: spec.depends_on,
        };
        let pending = Pending::new(event);
        if pending.due < self.clock {
            self.stats.late_arrivals += 1;
            if self.diag.would_log(Level::Warn) {
                self.diag.log(
                    Level::Warn,
                    format!(
                        "late arrival {id}: due {} behind clock {} — completeness claims above {} are invalidated",
                        pending.due, self.clock, pending.due
                    ),
                );
            }
        }
        self.unfinished.insert(seq);
        self.track_transition_group(&pending.event);
        self.held_index.insert((pending.due, pending.seq));
        // The class-locality index follows the insert (CA-08) — same
        // shape as the queued insert above.
        if let Some(index) = self.class_index.as_mut() {
            class_track_held(index, pending.event.class, seq);
        }
        // The declared-fan-in upkeep (site 1's held arm — a held
        // declarer counts exactly like a queued one; suspension
        // invariance by construction), before the pending moves into
        // the held map.
        if !pending.event.depends_on.is_empty() {
            let unfinished = &self.unfinished;
            let next_seq = self.next_seq;
            for_each_unique_dep(&pending.event.depends_on, |dep| {
                if !is_executed_seq_with(unfinished, next_seq, dep.seq) {
                    *self.declared_fan_in.entry(dep.seq).or_insert(0) += 1;
                }
            });
        }
        self.held.insert(pending.seq, pending);
        self.stats.scheduled += 1;
        self.suspension.scheduled_held_total += 1;
        Ok(id)
    }

    /// Configures the scheduler-housekeeping admission bounds (T08 —
    /// see [`HousekeepingAdmission`]). Configuration, never logical
    /// state: setting the bounds changes no fingerprint, no save
    /// byte, and no statistic — only which FUTURE declarations are
    /// admitted. Tighter caps surface over-cap graphs as typed
    /// [`ScheduleError`] refusals at the producer and over-K
    /// follow-up emissions as counted crops
    /// ([`HousekeepingStats::follow_ups_cropped`]); the defaults
    /// (D=64/F=4096/K=1024) leave headroom over every workspace
    /// fixture's observed maximum. A restored spine resumes at the
    /// defaults regardless of what the saving process had configured
    /// (the retention-policy precedent: the driver re-configures at
    /// its own configuration boundary after restore).
    ///
    /// THE RUNTIME-BOUND BOUNDARY (R3, D-EE-11): tightening the caps
    /// here binds FUTURE work immediately — D and F at the next
    /// [`Self::schedule`] call, K at every subsequent execution's
    /// `ExecCtx` construction — but NEVER re-bounds obligations
    /// already admitted: an admitted herd's waiter release walks its
    /// admission-time fan-in even under a tighter current F. That is
    /// the deliberate shape, not an oversight: re-checking admitted
    /// graphs at the transition would either strand registered
    /// waiters (violating the E-10 all-or-nothing release contract)
    /// or mutate canonical state at a config boundary — the same
    /// reasoning that rejects restore-time cap enforcement. The
    /// already-admitted graph's work stays bounded by its own
    /// admitted shape (a finite, deterministic integer in the graph,
    /// observable through [`HousekeepingStats::waiter_visits`]);
    /// nothing becomes unbounded. The consequence for the ceiling
    /// claim: the per-tick closed form holds at the admission-epoch
    /// maximum, not the current configuration — see the module's
    /// cost-model section. Loosening is the driver's policy call:
    /// future admissions bind at the new caps; admitted obligations
    /// were admitted under caps at or below them.
    pub fn set_admission_bounds(&mut self, bounds: HousekeepingAdmission) {
        self.admission = bounds;
    }

    /// The configured admission bounds (the defaults until
    /// [`Self::set_admission_bounds`] runs).
    pub fn admission_bounds(&self) -> HousekeepingAdmission {
        self.admission
    }

    // ---------------------------------------------------------- suspension

    /// Read-only enumeration of the queued and blocked obligations a
    /// subsequent [`Self::suspend_matching`] with the same predicate
    /// would move — the six-phase protocol's non-destructive
    /// preparation query (the v1.8 proposal §5.5.1: a
    /// `DeactivationPlan` builds from read-only sources only, so
    /// phases 1–2 cost nothing and a pre-durable abort leaves the
    /// pre-transition state intact). No mutation, no accounting
    /// change, no suspension stats; held obligations are excluded —
    /// suspension moves only queued and blocked entries. The result
    /// is canonically ordered by `(due, seq)` — the spine's priority
    /// key — so binary-heap layout never reaches the caller (the same
    /// rebuild-invisibility discipline as the suspension mechanics
    /// themselves).
    pub fn collect_matching(
        &self,
        matches: impl Fn(&ObligationView) -> bool,
    ) -> Vec<ObligationView<'_>> {
        let mut collected = Vec::new();
        for Reverse(pending) in self.near_queue.iter() {
            let view = pending.view(ObligationLocation::Queued);
            if matches(&view) {
                collected.push(view);
            }
        }
        for Reverse(pending) in self.far_queue.iter() {
            let view = pending.view(ObligationLocation::Queued);
            if matches(&view) {
                collected.push(view);
            }
        }
        for event in self.blocked.values() {
            let view = event_view(event, ObligationLocation::Blocked);
            if matches(&view) {
                collected.push(view);
            }
        }
        collected.sort_by_key(|view| (view.due, view.id.seq));
        collected
    }

    /// Suspends matching pending (queued or blocked) obligations into
    /// the held set — **identity-preserving** relocation (Stage 4
    /// reviewer clarification A): each record keeps its original
    /// `EventId`, due, class, schedule, payload, lane, and dependencies;
    /// nothing is re-scheduled, and `stats.scheduled` is never
    /// decremented (clarification B — suspension changes an obligation's
    /// location, not the fact it was scheduled).
    ///
    /// Suspending a *queued* event leaves `waiting_on` registrations
    /// intact, so dependents of the suspended event correctly remain
    /// blocked until it resumes and executes. Suspending a *blocked*
    /// event also removes its `waiting_on` registrations, keeping the
    /// dependency-release path hold-unaware; `resume` re-validates
    /// dependencies through the normal path. Held ids remain valid
    /// dependency targets (`known` is untouched). Already-held matches
    /// are no-ops. The caller's predicate decides what matches — the
    /// spine never assumes event classes mean regions (clarification B).
    /// Suspension happens between ticks; an executing event cannot be
    /// suspended.
    ///
    /// The predicate observes candidates in **canonical `(due, seq)`
    /// order** within each lane (near first, then far), then the
    /// blocked set in ascending-seq order — the canonical-visitation
    /// contract (IA-02): a stateful
    /// `FnMut` closure sees the identical visitation sequence on a
    /// live spine and on a save→restored copy of the same spine, so
    /// its selection can never depend on heap-rebuild layout.
    pub fn suspend_matching(&mut self, mut matches: impl FnMut(&ObligationView) -> bool) -> u32 {
        let mut suspended = 0u32;
        suspended += Self::suspend_from_queue(
            &mut self.near_queue,
            &mut self.held,
            &mut self.held_index,
            &mut self.class_index,
            &mut matches,
        );
        suspended += Self::suspend_from_queue(
            &mut self.far_queue,
            &mut self.held,
            &mut self.held_index,
            &mut self.class_index,
            &mut matches,
        );
        // The blocked arm of the same bulk-partition shape (A08a): one
        // allocation-free in-place pass — `extract_if` yields the
        // removed entries by value in canonical seq order, with no
        // collect-seqs-then-remove temp Vec. The split field borrows
        // are what make the in-place pass possible: the dependency
        // check runs through the free-function helpers (never a
        // whole-spine `&self` method call) while the map iterator
        // holds `blocked`, and the borrow checker proves every
        // touched field disjoint. `unfinished` and `next_seq` are
        // read-only here, so each entry is judged in ascending-seq
        // order against the same fixed view, and every per-entry
        // decision — registration cleanup, `held_index`/`held`
        // insertion — matches the two-phase form.
        let unfinished = &self.unfinished;
        let next_seq = self.next_seq;
        let extracted = self.blocked.extract_if(.., |_, event| {
            note_indexed_entry_touched();
            matches(&event_view(event, ObligationLocation::Blocked))
        });
        for (seq, event) in extracted {
            // Leave the dependency-release path hold-unaware: drop
            // this event's registrations on its unexecuted deps.
            for dep in &event.depends_on {
                if !is_executed_seq_with(unfinished, next_seq, dep.seq)
                    && let Some(waiters) = self.waiting_on.get_mut(&dep.seq)
                {
                    waiters.retain(|&waiter| waiter != seq);
                    if waiters.is_empty() {
                        self.waiting_on.remove(&dep.seq);
                    }
                }
            }
            // The class-locality index follows the move (CA-08):
            // blocked membership leaves, held membership arrives.
            if let Some(index) = self.class_index.as_mut() {
                class_drop_blocked(index, event.class, seq);
                class_track_held(index, event.class, seq);
            }
            let pending = Pending::new(event);
            self.blocked_index.remove(&(pending.due, seq));
            self.held_index.insert((pending.due, pending.seq));
            self.held.insert(pending.seq, pending);
            suspended += 1;
        }
        // The derived remaining-dependency counts follow the blocked
        // map's lifecycle exactly: the suspended entries drop with
        // their `waiting_on` registrations, and the survivors' counts
        // are untouched — suspension executes nothing, so every
        // survivor's unmet-dependency count is exactly what it was.
        // The key-only retain keeps the map's lookup-only discipline
        // (no unordered iteration reaches an observable).
        let blocked = &self.blocked;
        self.remaining_deps
            .retain(|&seq, _| blocked.contains_key(&seq));
        self.suspension.suspended_total += u64::from(suspended);
        suspended
    }

    /// The id-exact batch variant of [`Self::suspend_matching`] (the
    /// v1.8 proposal §5.5.2's staged-install step): suspends exactly
    /// the obligations a previously collected plan names, with all the
    /// identity-preserving mechanics of the predicate form. Ids not
    /// currently queued or blocked (already executed, already held,
    /// or never allocated) are not moved and not counted — the
    /// caller's preparation validated presence against
    /// [`Self::collect_matching`], so a short count is the
    /// staged-commit discipline's defensive-failure signal, never a
    /// silent partial install.
    pub fn suspend_ids(&mut self, ids: &[EventId]) -> u32 {
        let targets: BTreeSet<u64> = ids.iter().map(|id| id.seq).collect();
        self.suspend_matching(|view| targets.contains(&view.id.seq))
    }

    /// The STAGED exact-ID suspension (SIM-04 — the durable
    /// crossing's install step): validates EVERY requested id and
    /// its pending membership BEFORE moving any of them, then
    /// suspends exactly the requested ids through keyed lookups —
    /// the same identity-preserving mechanics, the same held-set
    /// destination, and the same statistics as
    /// [`Self::suspend_ids`]'s generic form (the equivalence is
    /// pinned by the `spine_staged_class_operations` battery across
    /// mixed queued/blocked work, post-plan arrivals, and the
    /// resume leg), with the cost bound the audit names: the move
    /// work is the AFFECTED ids' own — one O(1) positions probe and
    /// one O(log N) keyed extraction per queued id, one keyed map
    /// removal per blocked id — never the lanes' sort-and-rebuild
    /// over the UNRELATED population (`suspend_from_queue`'s
    /// canonical-sort + whole-lane re-heapify is the stateful
    /// predicate's IA-02 contract, which this path does not run —
    /// no public predicate observes the visitation here).
    ///
    /// **The capture-refusal discipline** (fail-visible, nothing
    /// half-moved): `Err` carries the FIRST requested id that
    /// failed validation — an id that is not CURRENTLY queued or
    /// blocked (already executed, already held, or never allocated),
    /// or an id requested more than once — and a refusal has moved
    /// NOTHING: the held set, both lanes, the blocked set, the
    /// derived counts, the statistics, and the canonical bytes all
    /// stand exactly where they stood (the caller's staged-commit
    /// discipline then decides the halt; the generic form's short
    /// count fired only AFTER a partial move — this form refuses
    /// BEFORE any). The validated move is non-fallible by
    /// construction: every id was just proven pending on THIS spine
    /// with no mutation between (single-threaded, one call), so the
    /// keyed lookups resolve.
    ///
    /// The per-id processing order is the input order (the plan's
    /// canonical `(due, seq)`); every destination structure is keyed
    /// (`held`, `held_index`, the membership sets, the registrations),
    /// so the order is layout-only — invisible to every observable
    /// (the same rebuild-invisibility argument as the indexed
    /// class forms).
    pub fn suspend_ids_staged(&mut self, ids: &[EventId]) -> Result<u32, EventId> {
        self.materialize_class_index();
        // VALIDATE ALL FIRST — keyed probes only, no lane traversal:
        // the seen-set is the duplicate guard (each id moves exactly
        // once — the generic form's BTreeSet dedup semantics, made a
        // REFUSAL here so a malformed plan can never half-install).
        let mut seen: BTreeSet<u64> = BTreeSet::new();
        for id in ids {
            if !seen.insert(id.seq)
                || !(self.near_queue.contains_seq(id.seq)
                    || self.far_queue.contains_seq(id.seq)
                    || self.blocked.contains_key(&id.seq))
            {
                return Err(*id);
            }
        }
        // MOVE — nothing can refuse anymore: each id is pending on
        // this spine and unique within the request.
        let unfinished = &self.unfinished;
        let next_seq = self.next_seq;
        let mut suspended = 0u32;
        for id in ids {
            if let Some(Reverse(pending)) = self.near_queue.remove_member_by_seq(id.seq) {
                note_indexed_entry_touched();
                self.held_index.insert((pending.due, pending.seq));
                if let Some(index) = self.class_index.as_mut() {
                    // The pending's own field names its lane (the
                    // queued-field==lane invariant) — the membership
                    // leaves the right set wherever it was queued.
                    class_drop_queued(
                        index,
                        pending.event.class,
                        pending.event.field,
                        pending.due,
                        pending.seq,
                    );
                    class_track_held(index, pending.event.class, pending.seq);
                }
                self.held.insert(pending.seq, pending);
                suspended += 1;
                continue;
            }
            if let Some(Reverse(pending)) = self.far_queue.remove_member_by_seq(id.seq) {
                note_indexed_entry_touched();
                self.held_index.insert((pending.due, pending.seq));
                if let Some(index) = self.class_index.as_mut() {
                    class_drop_queued(
                        index,
                        pending.event.class,
                        pending.event.field,
                        pending.due,
                        pending.seq,
                    );
                    class_track_held(index, pending.event.class, pending.seq);
                }
                self.held.insert(pending.seq, pending);
                suspended += 1;
                continue;
            }
            if let Some(event) = self.blocked.remove(&id.seq) {
                note_indexed_entry_touched();
                // Leave the dependency-release path hold-unaware:
                // drop this event's registrations on its unexecuted
                // deps — EXACTLY the generic blocked arm's cleanup,
                // so the resume leg re-parks identically.
                for dep in &event.depends_on {
                    if !is_executed_seq_with(unfinished, next_seq, dep.seq)
                        && let Some(waiters) = self.waiting_on.get_mut(&dep.seq)
                    {
                        waiters.retain(|&waiter| waiter != id.seq);
                        if waiters.is_empty() {
                            self.waiting_on.remove(&dep.seq);
                        }
                    }
                }
                if let Some(index) = self.class_index.as_mut() {
                    class_drop_blocked(index, event.class, id.seq);
                    class_track_held(index, event.class, id.seq);
                }
                let pending = Pending::new(event);
                self.blocked_index.remove(&(pending.due, id.seq));
                self.held_index.insert((pending.due, pending.seq));
                self.held.insert(pending.seq, pending);
                suspended += 1;
                continue;
            }
            // Unreachable by construction: validation just proved
            // this id pending, and nothing has mutated since — the
            // loud form of the maintained-invariant discipline.
            unreachable!("the staged validation proved #{id} pending — the keyed lookups resolve");
        }
        // The derived remaining-dependency counts follow the blocked
        // map's lifecycle exactly (the generic form's own closing
        // retain — the suspended blocked entries' counts leave with
        // them; every survivor's count is untouched).
        let blocked = &self.blocked;
        self.remaining_deps
            .retain(|&seq, _| blocked.contains_key(&seq));
        self.suspension.suspended_total += u64::from(suspended);
        Ok(suspended)
    }

    /// The recovery's id-exact held reconstruction (the v1.8 §5.5.1
    /// case 6 load path, never a live-mutation scheduling API):
    /// REMOVE every queued, blocked, AND held obligation matching
    /// `matches` — the stale pre-crash chains, superseded by the
    /// journal's plan data — then INSERT `events` as held under
    /// their OWN identities (the dormant region's chains exactly as
    /// the deactivation captured them). The scheduled statistic
    /// adjusts by the replacement delta so the conservation identity
    /// holds. Returns the inserted count.
    ///
    /// The replacement set is VALIDATED before any mutation (IA-06,
    /// the audit's disposition option (a) — validate rather than
    /// restrict the API to a pre-validated plan, so the recovery
    /// callers keep this shape): every replacement identity must be
    /// unique within the set and free of every SURVIVING obligation
    /// (one the predicate did not match). A conflicting set is a
    /// documented contract violation surfaced LOUDLY here — the
    /// `ledger()`/`try_ledger_full` discipline — because proceeding
    /// would give one identity two simultaneous obligations and
    /// manufacture a save the restore gates must refuse as
    /// `Duplicate`; the typed refusal lives on
    /// [`Self::try_reconstruct_held`] for callers that compose the
    /// conflict into their own fail-closed reporting.
    pub fn reconstruct_held(
        &mut self,
        matches: impl FnMut(&ObligationView) -> bool,
        events: Vec<Event>,
    ) -> u32 {
        self.try_reconstruct_held(matches, events).expect(
            "reconstruct_held requires a replacement set whose identities are unique among \
             themselves and free of every surviving obligation — a conflicting set would give \
             one identity two simultaneous obligations and manufacture a save the restore \
             gates refuse as Duplicate; use try_reconstruct_held for the typed refusal \
             (ReconstructionError); an inconsistent reconstruction input is a documented \
             contract violation surfaced loudly, never a silent duplicate install",
        )
    }

    /// The typed-refusal form of [`Self::reconstruct_held`]: identical
    /// replacement semantics, with an inconsistent replacement set
    /// returned as [`ReconstructionError`] instead of surfaced loudly
    /// — fail-closed and PRE-MUTATION, so a refusal leaves the spine
    /// observationally exact (the lanes re-heap from the decision
    /// snapshot's own multiset; `unfinished`, `blocked`, `held`, and
    /// every statistic are untouched) and the spine still saves and
    /// restores cleanly. The failure class a refusal closes (IA-06,
    /// see [`ReconstructionError`]): an unchecked install of a
    /// SURVIVING identity gives one identity two simultaneous
    /// obligations — a save the restore gates must refuse as
    /// `Duplicate`.
    ///
    /// Replacement identities MAY reuse identities the removal just
    /// freed (the crossing's recovery re-installs the journaled
    /// chains under their own ids), and may carry formerly completed
    /// or freshly journaled identities — the documented recovery
    /// semantics; the gate is exactly the uniqueness the save's
    /// identity checks enforce, so an accepted reconstruction can
    /// never manufacture a spine the restore gates must refuse. The
    /// removal predicate observes candidates in the same order the
    /// unvalidated form always visited: each lane ascending
    /// `(due, seq)`, then the blocked and held sets in ascending-seq
    /// order.
    pub fn try_reconstruct_held(
        &mut self,
        mut matches: impl FnMut(&ObligationView) -> bool,
        events: Vec<Event>,
    ) -> Result<u32, ReconstructionError> {
        // The decision snapshot — ONE predicate pass, in the exact
        // order the unvalidated form visited (each lane ascending
        // (due, seq) — a min-heap over unique keys pops canonically —
        // then the blocked and held maps in ascending-seq order), with
        // every structure intact: the lanes are drained into the
        // snapshot, `unfinished` keeps every identity, and a refusal
        // below re-heaps the lanes from the same multiset (heap
        // layout is rebuild-dependent and invisible — the restore
        // path's own argument).
        let (near_retained, near_dropped) =
            Self::partition_queue(&mut self.near_queue, &mut matches);
        let (far_retained, far_dropped) = Self::partition_queue(&mut self.far_queue, &mut matches);
        let blocked_drop: Vec<u64> = self
            .blocked
            .values()
            .filter(|event| matches(&event_view(event, ObligationLocation::Blocked)))
            .map(|event| event.id.seq)
            .collect();
        let held_drop: Vec<u64> = self
            .held
            .values()
            .filter(|pending| matches(&pending.view(ObligationLocation::Held)))
            .map(|pending| pending.seq)
            .collect();

        // The pre-mutation replacement validation (IA-06): the
        // survivors are exactly the non-matching halves — the
        // obligations still holding their identities after the
        // removal — so the replacement set must be unique within
        // itself and disjoint from them.
        let blocked_drop_set: BTreeSet<u64> = blocked_drop.iter().copied().collect();
        let held_drop_set: BTreeSet<u64> = held_drop.iter().copied().collect();
        let mut surviving: BTreeSet<u64> = BTreeSet::new();
        surviving.extend(
            near_retained
                .iter()
                .chain(far_retained.iter())
                .map(|Reverse(pending)| pending.seq),
        );
        surviving.extend(
            self.blocked
                .keys()
                .copied()
                .filter(|seq| !blocked_drop_set.contains(seq)),
        );
        surviving.extend(
            self.held
                .keys()
                .copied()
                .filter(|seq| !held_drop_set.contains(seq)),
        );
        let mut replacement_ids: BTreeSet<u64> = BTreeSet::new();
        let refusal = events.iter().find_map(|event| {
            if surviving.contains(&event.id.seq) {
                Some(ReconstructionError::SurvivingIdentity { id: event.id })
            } else if !replacement_ids.insert(event.id.seq) {
                Some(ReconstructionError::DuplicateReplacement { id: event.id })
            } else {
                None
            }
        });
        if let Some(error) = refusal {
            // Fail-closed, pre-mutation: restore both lanes from the
            // snapshot's multiset — every canonical observable (save
            // bytes, fingerprints, counts) is unchanged.
            Self::restore_queue(&mut self.near_queue, near_retained, near_dropped);
            Self::restore_queue(&mut self.far_queue, far_retained, far_dropped);
            return Err(error);
        }

        // The removal half — applied only after the validation
        // passed, in the order the unvalidated form applied it (the
        // lanes' unfinished removals first, so the blocked cleanup's
        // executed-membership answers are identical).
        let mut removed = 0u64;
        for Reverse(pending) in near_dropped {
            if let Some(index) = self.class_index.as_mut() {
                class_drop_queued(
                    index,
                    pending.event.class,
                    Field::Near,
                    pending.due,
                    pending.seq,
                );
            }
            self.unfinished.remove(&pending.seq);
            removed += 1;
        }
        for Reverse(pending) in far_dropped {
            if let Some(index) = self.class_index.as_mut() {
                class_drop_queued(
                    index,
                    pending.event.class,
                    Field::Far,
                    pending.due,
                    pending.seq,
                );
            }
            self.unfinished.remove(&pending.seq);
            removed += 1;
        }
        self.near_queue.rebuild_from(near_retained);
        self.far_queue.rebuild_from(far_retained);
        for seq in blocked_drop {
            if let Some(event) = self.blocked.remove(&seq) {
                // The watermark's blocked index follows the removal
                // (CORE-03).
                self.blocked_index.remove(&(event.schedule.due(), seq));
                // The suspend path's discipline: leave the
                // dependency-release path unaware of the removal.
                for dep in &event.depends_on {
                    if !self.is_executed_seq(dep.seq)
                        && let Some(waiters) = self.waiting_on.get_mut(&dep.seq)
                    {
                        waiters.retain(|&waiter| waiter != seq);
                        if waiters.is_empty() {
                            self.waiting_on.remove(&dep.seq);
                        }
                    }
                }
                if let Some(index) = self.class_index.as_mut() {
                    class_drop_blocked(index, event.class, seq);
                }
                self.unfinished.remove(&seq);
                removed += 1;
            }
        }
        for seq in held_drop {
            if let Some(pending) = self.held.remove(&seq) {
                if let Some(index) = self.class_index.as_mut() {
                    class_drop_held(index, pending.event.class, seq);
                }
                self.held_index.remove(&(pending.due, pending.seq));
                self.unfinished.remove(&seq);
                removed += 1;
            }
        }
        let mut inserted = 0u32;
        for event in events {
            let pending = Pending::new(event);
            if let Some(index) = self.class_index.as_mut() {
                class_track_held(index, pending.event.class, pending.seq);
            }
            self.held_index.insert((pending.due, pending.seq));
            self.unfinished.insert(pending.seq);
            self.held.insert(pending.seq, pending);
            inserted += 1;
        }
        // Recovery can replace formerly completed identities with held ones.
        // Rebuild the derived reverse index so every surviving blocked event
        // is registered on all dependencies that are now unfinished — and
        // rebuild the derived remaining-dependency counts through the same
        // pass (B01): the removals may have resolved or newly unmet a
        // survivor's dependencies, so every count is recomputed against the
        // current unfinished set, exactly what the release path's O(1)
        // check would consult.
        self.waiting_on.clear();
        self.remaining_deps.clear();
        for event in self.blocked.values() {
            let registered =
                register_waiters_for_unmet_into(&mut self.waiting_on, event.id.seq, event, |seq| {
                    seq < self.next_seq && !self.unfinished.contains(&seq)
                });
            self.housekeeping_stats.dependency_registrations += u64::from(registered);
            self.remaining_deps.insert(event.id.seq, registered);
        }
        // The declared-fan-in recount (T08 §4.2, site 3 — the
        // replacement path): the removals and installs change which
        // unfinished events declare which prerequisites, so every
        // count is recomputed against the current canonical specs —
        // queued, blocked, AND held declarers all count (the count
        // spans every unfinished obligation, where `waiting_on`'s
        // rebuild spans only the blocked set). The
        // rebuild-equals-maintained invariant the revalidation
        // helper pins.
        let unfinished = &self.unfinished;
        let next_seq = self.next_seq;
        rebuild_declared_fan_in(
            &mut self.declared_fan_in,
            self.near_queue
                .iter()
                .map(|Reverse(pending)| &pending.event)
                .chain(self.far_queue.iter().map(|Reverse(pending)| &pending.event))
                .chain(self.blocked.values())
                .chain(self.held.values().map(|pending| &pending.event)),
            unfinished,
            next_seq,
        );
        self.rebuild_transition_groups();
        // The replacement semantics: the conservation identity holds
        // with the scheduled statistic adjusted by the delta.
        self.stats.scheduled = self
            .stats
            .scheduled
            .saturating_sub(removed)
            .checked_add(u64::from(inserted))
            .expect("the scheduled count is bounded");
        Ok(inserted)
    }

    /// Partitions one lane into the reconstruction's decision
    /// snapshot. A split run merges with its overflow heap before
    /// the canonical sort. Other lanes transfer their buffer in O(1).
    /// The sort establishes the order a min-heap over unique keys
    /// pops ascending (the IA-02
    /// canonical-visitation discipline) — and `extract_if` is the
    /// retain-style compaction yielding the matching half by value.
    /// Returns `(retained, dropped)`; NO other structure is touched
    /// (`unfinished` keeps every identity), so the caller applies
    /// the snapshot only after the replacement-set validation passes
    /// and re-heaps both halves on refusal (through
    /// [`Self::restore_queue`], in the lane's own representation —
    /// §4.6's bulk rule: the Keyed arm's positions rebuild is one
    /// O(N) pass folded into the re-heapify).
    fn partition_queue(
        queue: &mut LaneQueue,
        matches: &mut impl FnMut(&ObligationView) -> bool,
    ) -> (Vec<Reverse<Pending>>, Vec<Reverse<Pending>>) {
        let mut items = queue.take_buffer();
        // Canonical visitation for the public predicate (IA-02 — the
        // suspend_from_queue argument): the buffer enters heap order;
        // the predicate must exit it into `(due, seq)` order before
        // any call.
        items.sort_unstable_by_key(|Reverse(pending)| (pending.due, pending.seq));
        let dropped: Vec<Reverse<Pending>> = items
            .extract_if(.., |Reverse(pending)| {
                note_indexed_entry_touched();
                matches(&pending.view(ObligationLocation::Queued))
            })
            .collect();
        (items, dropped)
    }

    /// Re-heaps one lane from the snapshot's halves — the refusal
    /// path's exact restore: the multiset (retained + dropped) is the
    /// lane the snapshot drained, so every canonical observable is
    /// unchanged (heap buffer layout is rebuild-dependent and
    /// invisible — the restore path's own argument; save bytes and
    /// the fingerprints all sort canonically). The rebuild runs in
    /// the lane's own representation: std's `from` on the Plain arm,
    /// heapify + the one-pass positions rebuild on the Keyed arm
    /// (§4.6).
    fn restore_queue(
        queue: &mut LaneQueue,
        mut retained: Vec<Reverse<Pending>>,
        dropped: Vec<Reverse<Pending>>,
    ) {
        retained.extend(dropped);
        queue.rebuild_from(retained);
    }

    /// Returns matching held obligations to pending state with their
    /// original `(due, seq)`, lane, schedule, payload, and dependencies
    /// — identity preserved through the entire suspension. An event
    /// suspended while queued simply re-enters its lane with its
    /// original priority; an event suspended while blocked re-validates
    /// its dependencies — queueing if all have executed, re-entering the
    /// blocked set with fresh `waiting_on` registrations otherwise
    /// (execution statistics are untouched either way). Non-held
    /// matches are no-ops.
    ///
    /// Resumed obligations that became overdue during suspension keep
    /// their original due and record lateness upon actual execution —
    /// clock coherence is a property of the reconstructed state, never
    /// an erasure of historical due times (reviewer clarification C).
    pub fn resume_matching(&mut self, mut matches: impl FnMut(&ObligationView) -> bool) -> u32 {
        // The A08a bulk-partition shape: one allocation-free in-place
        // pass over the held map — `extract_if` yields the removed
        // entries by value in canonical seq order, with no
        // collect-seqs-then-remove temp Vec. The split field borrows
        // (the `register_waiters_for_unmet_into` precedent: the
        // free-function dependency helpers plus direct per-field
        // access, never a whole-spine method call) let the pass
        // update `held_index`, route entries to their lanes, and
        // re-register blocked waiters while the map iterator holds
        // `held` — the borrow checker proves every touched field
        // disjoint. `unfinished` is read-only here (resume never
        // mutates it), so entries are judged in the same
        // ascending-seq order against the same fixed view, and
        // revalidation, registration, and lane routing match the
        // two-phase form.
        let unfinished = &self.unfinished;
        let next_seq = self.next_seq;
        let mut resumed = 0u32;
        let extracted = self.held.extract_if(.., |_, pending| {
            note_indexed_entry_touched();
            matches(&pending.view(ObligationLocation::Held))
        });
        for (seq, pending) in extracted {
            self.held_index.remove(&(pending.due, pending.seq));
            // The class-locality index follows the move (CA-08):
            // held membership leaves; the routing arm decides which
            // set receives it.
            let event_class = pending.event.class;
            let event_field = pending.event.field;
            let event_due = pending.due;
            if let Some(index) = self.class_index.as_mut() {
                class_drop_held(index, event_class, seq);
            }
            if !has_unmet_dependencies_with(unfinished, next_seq, &pending.event) {
                match event_field {
                    Field::Near => self.near_queue.push(Reverse(pending)),
                    Field::Far => self.far_queue.push(Reverse(pending)),
                }
                if let Some(index) = self.class_index.as_mut() {
                    class_track_queued(index, event_class, event_field, event_due, seq);
                }
            } else {
                let remaining = register_waiters_for_unmet_into(
                    &mut self.waiting_on,
                    seq,
                    &pending.event,
                    |dep| dep < next_seq && !unfinished.contains(&dep),
                );
                // Re-parking recounts through the normal path: the
                // count reflects the dependencies unmet NOW (the
                // suspension may have spanned prerequisite
                // executions, and the old count left with the
                // suspension).
                self.housekeeping_stats.dependency_registrations += u64::from(remaining);
                self.remaining_deps.insert(seq, remaining);
                // The re-park: the watermark's blocked index follows
                // the blocked map's re-entry (CORE-03).
                self.blocked_index.insert((pending.due, seq));
                self.blocked.insert(seq, pending.event);
                if let Some(index) = self.class_index.as_mut() {
                    class_track_blocked(index, event_class, seq);
                }
            }
            resumed += 1;
        }
        self.suspension.resumed_total += u64::from(resumed);
        resumed
    }

    /// Bulk-partition one lane, holding matches by value via
    /// `extract_if` and heapifying survivors. A split ordered run
    /// may grow its buffer once to merge overflow. Otherwise the
    /// partition reuses lane storage. Canonical sorting dominates
    /// the O(N log N) pass, including the keyed positions rebuild.
    ///
    /// The taken buffer is **sorted into canonical `(due, seq)` order
    /// before the partition** (IA-02): the public `FnMut` predicate
    /// must observe candidates in canonical order — never the heap's
    /// rebuild-dependent buffer order, which a save→restore rebuilds
    /// differently from live scheduling (a stateful predicate's
    /// selection would otherwise change across restore). The sort is
    /// a transient reordering of the already-owned buffer —
    /// allocation-free (`sort_unstable_by_key` never allocates,
    /// unlike the stable sort's scratch), deterministic because
    /// `(due, seq)` is unique per lane under dense allocation, and
    /// invisible to every other observable: the retained multiset is
    /// unchanged, so pop order, save bytes, and fingerprints — all
    /// derived from the canonical keys — are identical.
    fn suspend_from_queue(
        queue: &mut LaneQueue,
        held: &mut BTreeMap<u64, Pending>,
        held_index: &mut BTreeSet<(Tick, u64)>,
        class_index: &mut Option<ClassIndex>,
        matches: &mut impl FnMut(&ObligationView) -> bool,
    ) -> u32 {
        let mut suspended = 0u32;
        let mut items = queue.take_buffer();
        // Canonical visitation for the public predicate (IA-02): the
        // buffer enters heap order; the predicate must exit it into
        // `(due, seq)` order before any call.
        items.sort_unstable_by_key(|Reverse(pending)| (pending.due, pending.seq));
        let extracted = items.extract_if(.., |Reverse(pending)| {
            note_indexed_entry_touched();
            matches(&pending.view(ObligationLocation::Queued))
        });
        for Reverse(pending) in extracted {
            held_index.insert((pending.due, pending.seq));
            // The class-locality index follows the move (CA-08): the
            // pending's own field names its lane (the
            // queued-field==lane invariant — every push site pushes
            // by the event's field), so the queued membership leaves
            // the right set wherever this bulk pass runs.
            if let Some(index) = class_index {
                class_drop_queued(
                    index,
                    pending.event.class,
                    pending.event.field,
                    pending.due,
                    pending.seq,
                );
                class_track_held(index, pending.event.class, pending.seq);
            }
            held.insert(pending.seq, pending);
            suspended += 1;
        }
        queue.rebuild_from(items);
        suspended
    }

    /// Moves matching queued and blocked obligations to the target lane,
    /// **preserving full identity** — `(due, seq)`, schedule, payload,
    /// and dependencies (Stage 4 Batch 2 priority C: dynamic near/far
    /// classification, so a newly player-proximate region is protected
    /// by the near reservation immediately instead of starving behind
    /// far-lane overload for the remainder of a long event-driven
    /// cadence). The execution ledger records the lane at execution
    /// time, as always. Conservation is untouched — obligations stay
    /// queued/blocked; only their lane changes. Matching events already
    /// in the target lane are left as they are (not counted). Held
    /// obligations are **not** reclassified here: `resume` restores
    /// their original lane, and the caller reclassifies after
    /// resumption if the region's policy changed.
    ///
    /// The predicate observes queued candidates in **canonical
    /// `(due, seq)` order** within each source lane (near first, then
    /// far — the target lane is skipped whole by the source == target
    /// early return), then the blocked set in ascending-seq order —
    /// the same canonical-visitation contract as
    /// [`Self::suspend_matching`] (IA-02): identical visitation, and
    /// therefore identical selection, on a live spine and on a
    /// save→restored copy of the same spine.
    pub fn reclassify_matching(
        &mut self,
        mut matches: impl FnMut(&ObligationView) -> bool,
        field: Field,
    ) -> u32 {
        let mut moved: Vec<Pending> = Vec::new();
        Self::reclassify_queue(
            &mut self.near_queue,
            &mut matches,
            field,
            Field::Near,
            &mut moved,
        );
        Self::reclassify_queue(
            &mut self.far_queue,
            &mut matches,
            field,
            Field::Far,
            &mut moved,
        );
        let mut reclassified = moved.len() as u32;
        for mut pending in moved {
            let source_field = pending.event.field;
            let (due, seq, class) = (pending.due, pending.seq, pending.event.class);
            pending.event.field = field;
            match field {
                Field::Near => self.near_queue.push(Reverse(pending)),
                Field::Far => self.far_queue.push(Reverse(pending)),
            }
            // The class-locality index follows the lane change
            // (CA-08): queued membership moves between the lane sets
            // under the same canonical key. The blocked arm below
            // changes only `field` — the blocked set is lane-blind,
            // so its membership is already correct.
            if let Some(index) = self.class_index.as_mut() {
                class_drop_queued(index, class, source_field, due, seq);
                class_track_queued(index, class, field, due, seq);
            }
        }
        for event in self.blocked.values_mut() {
            if event.field != field && matches(&event_view(event, ObligationLocation::Blocked)) {
                event.field = field;
                reclassified += 1;
            }
        }
        self.suspension.reclassified_total += u64::from(reclassified);
        reclassified
    }

    /// Bulk-partitions one lane for reclassification, collecting
    /// matching obligations into `moved` (the caller re-lanes and
    /// re-pushes them) and heapifying the rest back into the same
    /// buffer — the A08a linear shape (see
    /// [`Self::suspend_from_queue`]): the canonical pre-partition
    /// sort plus O(N) partition and the representation-preserving
    /// re-heapify. A split run has the same merge cost as suspension.
    /// The sort gives the public predicate the canonical `(due, seq)`
    /// visitation (IA-02 — see
    /// [`Self::suspend_from_queue`]); every other
    /// observable derives from the canonical keys, so the retained
    /// multiset's rebuild stays invisible.
    fn reclassify_queue(
        queue: &mut LaneQueue,
        matches: &mut impl FnMut(&ObligationView) -> bool,
        target: Field,
        source: Field,
        moved: &mut Vec<Pending>,
    ) {
        if target == source {
            return;
        }
        let mut items = queue.take_buffer();
        // Canonical visitation for the public predicate (IA-02): the
        // buffer enters heap order; the predicate must exit it into
        // `(due, seq)` order before any call.
        items.sort_unstable_by_key(|Reverse(pending)| (pending.due, pending.seq));
        let extracted = items.extract_if(.., |Reverse(pending)| {
            note_indexed_entry_touched();
            matches(&pending.view(ObligationLocation::Queued))
        });
        for Reverse(pending) in extracted {
            moved.push(pending);
        }
        queue.rebuild_from(items);
    }

    // --------------------------- CA-08: the class-keyed indexed forms

    /// Adopt both keyed heaps alongside the class index. The first
    /// indexed operation or grouped admission pays the one-time build.
    /// Restore rebuilds it when grouped obligations are already present.
    fn materialize_class_index(&mut self) {
        if self.class_index.is_some() {
            return;
        }
        let mut index: ClassIndex = BTreeMap::new();
        for Reverse(pending) in self.near_queue.iter() {
            class_track_queued(
                &mut index,
                pending.event.class,
                Field::Near,
                pending.due,
                pending.seq,
            );
        }
        for Reverse(pending) in self.far_queue.iter() {
            class_track_queued(
                &mut index,
                pending.event.class,
                Field::Far,
                pending.due,
                pending.seq,
            );
        }
        for (seq, event) in &self.blocked {
            class_track_blocked(&mut index, event.class, *seq);
        }
        for (seq, pending) in &self.held {
            class_track_held(&mut index, pending.event.class, *seq);
        }
        self.near_queue.adopt_keyed();
        self.far_queue.adopt_keyed();
        self.class_index = Some(index);
    }

    /// The EXPLICIT PREPARATION BOUNDARY (SIM-04): warms the lazily
    /// maintained class index — and with it the keyed lane
    /// representation — ahead of a caller's class-keyed phases, so
    /// the READ-ONLY forms ([`Self::collect_class`],
    /// [`Self::class_membership_pending`]) serve from the warmed
    /// membership instead of their cold scan fallbacks, and the
    /// mutating staged form ([`Self::suspend_ids_staged`]) never
    /// pays the adoption inside its measured window. Idempotent
    /// and wire-invisible. The first crossing can pay for the build
    /// before its read-only preparation queries. Grouped worlds that
    /// already have a warm index need no further preparation.
    pub fn warm_class_index(&mut self) {
        self.materialize_class_index();
    }

    /// Suspends every queued and blocked obligation of `class` into
    /// the held set — the INDEXED form of
    /// [`Self::suspend_matching`] with the predicate
    /// `|view| view.class == class` (CA-08/F08: the known
    /// region/identity transitions). Answers are IDENTICAL to the
    /// predicate form's: the same entries move with full identity,
    /// the same count returns, the same statistics move — pinned by
    /// the equivalence battery across fixture shapes, save/restore
    /// boundaries included.
    ///
    /// WHY NO SORT (the audit's own distinction — "ordering is
    /// required for the public stateful predicate"): this path runs
    /// no public predicate. The selection is the membership itself —
    /// exactly the predicate form's extension — and every downstream
    /// observable (the moved multiset, the held keys, save bytes,
    /// fingerprints, the returned count) derives from canonical
    /// keys, never from visitation order. A class with no queued
    /// members in a lane costs ONE set lookup (the early exit — the
    /// dormant-region common case). After adoption each queued
    /// member is extracted by name in O(log N).
    pub fn suspend_class(&mut self, class: EventClass) -> u32 {
        self.materialize_class_index();
        // The member sets move OUT with the entries they name
        // (`mem::take` — allocation-free, and the post-transition
        // membership is exactly the emptied set, the held arm
        // re-filling `held` below).
        let mut near_members = BTreeSet::new();
        let mut far_members = BTreeSet::new();
        let mut blocked_members = BTreeSet::new();
        if let Some(membership) = self.class_index.as_mut().and_then(|i| i.get_mut(&class)) {
            near_members = std::mem::take(&mut membership.near);
            far_members = std::mem::take(&mut membership.far);
            blocked_members = std::mem::take(&mut membership.blocked);
        }
        let mut suspended = 0u32;
        suspended += Self::suspend_class_queue(
            &mut self.near_queue,
            &mut self.held,
            &mut self.held_index,
            &mut self.class_index,
            class,
            &mut near_members,
        );
        suspended += Self::suspend_class_queue(
            &mut self.far_queue,
            &mut self.held,
            &mut self.held_index,
            &mut self.class_index,
            class,
            &mut far_members,
        );
        // The blocked arm — the same mechanics as the predicate
        // form's, visited in the same canonical ascending-seq order
        // (the member set iterates it).
        let unfinished = &self.unfinished;
        let next_seq = self.next_seq;
        for seq in blocked_members {
            note_indexed_entry_touched();
            if let Some(event) = self.blocked.remove(&seq) {
                // Leave the dependency-release path hold-unaware: drop
                // this event's registrations on its unexecuted deps.
                for dep in &event.depends_on {
                    if !is_executed_seq_with(unfinished, next_seq, dep.seq)
                        && let Some(waiters) = self.waiting_on.get_mut(&dep.seq)
                    {
                        waiters.retain(|&waiter| waiter != seq);
                        if waiters.is_empty() {
                            self.waiting_on.remove(&dep.seq);
                        }
                    }
                }
                if let Some(index) = self.class_index.as_mut() {
                    class_track_held(index, event.class, seq);
                }
                let pending = Pending::new(event);
                self.blocked_index.remove(&(pending.due, seq));
                self.held_index.insert((pending.due, pending.seq));
                self.held.insert(pending.seq, pending);
                suspended += 1;
            }
        }
        // The derived remaining-dependency counts follow the blocked
        // map's lifecycle exactly, as in the predicate form.
        let blocked = &self.blocked;
        self.remaining_deps
            .retain(|&seq, _| blocked.contains_key(&seq));
        self.suspension.suspended_total += u64::from(suspended);
        suspended
    }

    /// Bulk-partitions one lane by class membership — the indexed
    /// suspend's queue arm (see [`Self::suspend_class`]). The member
    /// set is already TAKEN from the index (the entries it names are
    /// leaving), so this pass performs no index removal — only the
    /// held-side insertions.
    ///
    /// T09 STAGE 2 (the dual representation, §4.4): on a `Keyed` lane
    /// the arm extracts each member BY NAME — `remove_by_seq`,
    /// O(log N) per member, O(m log N) per transition — FLAT in the
    /// unrelated population, no unrelated entry visited at all (the
    /// census's headline: entries touched = exactly m). The `Plain`
    /// arm keeps the pre-adoption scan shape (`into_vec`,
    /// membership-keyed `extract_if`, `BinaryHeap::from`) —
    /// unreachable once the index materializes (adoption precedes
    /// every call through [`Self::materialize_class_index`]) but kept
    /// total: the enum serves both representations at every site,
    /// never an unreachable panic. The extraction ORDER differs
    /// between the arms (buffer order vs the member set's canonical
    /// ascending `(due, seq)`); every downstream structure is keyed
    /// (`held`, `held_index`, the membership sets), so the order is
    /// layout-only — invisible to every observable (the
    /// rebuild-invisibility discipline).
    fn suspend_class_queue(
        queue: &mut LaneQueue,
        held: &mut BTreeMap<u64, Pending>,
        held_index: &mut BTreeSet<(Tick, u64)>,
        class_index: &mut Option<ClassIndex>,
        class: EventClass,
        members: &mut BTreeSet<(Tick, u64)>,
    ) -> u32 {
        if members.is_empty() {
            // The early exit: a class with no queued members in this
            // lane never drains, sorts, or re-heaps it.
            return 0;
        }
        let mut suspended = 0u32;
        match queue {
            LaneQueue::Plain(heap) => {
                let mut items = std::mem::take(heap).into_vec();
                let extracted = items.extract_if(.., |Reverse(pending)| {
                    note_indexed_entry_touched();
                    members.contains(&(pending.due, pending.seq))
                });
                for Reverse(pending) in extracted {
                    held_index.insert((pending.due, pending.seq));
                    if let Some(index) = class_index {
                        class_track_held(index, class, pending.seq);
                    }
                    held.insert(pending.seq, pending);
                    suspended += 1;
                }
                *heap = PlainLane::from(items);
            }
            LaneQueue::Keyed(keyed) => {
                // The keyed extraction: one named removal per member —
                // the taken member set iterates canonical ascending
                // `(due, seq)`, the positions map resolves each slot,
                // and the two-direction sift restores the heap around
                // the hole. The membership-key agreement check is the
                // fail-visible form of the maintained-index invariant
                // (the rebuild-equals-maintained battery pins it; a
                // violation is a bug, never repaired).
                for &(due, seq) in members.iter() {
                    note_indexed_entry_touched();
                    let Reverse(pending) = keyed
                        .remove_by_seq(seq)
                        .expect("the maintained membership names a queued member of this lane");
                    assert_eq!(
                        (pending.due, pending.seq),
                        (due, seq),
                        "the membership key and the lane entry agree (the index is exact)"
                    );
                    held_index.insert((pending.due, pending.seq));
                    if let Some(index) = class_index {
                        class_track_held(index, class, pending.seq);
                    }
                    held.insert(pending.seq, pending);
                    suspended += 1;
                }
            }
        }
        suspended
    }

    /// Returns matching held obligations of `class` to pending state
    /// — the INDEXED form of [`Self::resume_matching`] with the
    /// predicate `|view| view.class == class` (CA-08). Identity,
    /// routing, re-parking, statistics, and the returned count are
    /// IDENTICAL to the predicate form's; the visited order is the
    /// same canonical ascending-seq order (the member set iterates
    /// it), and the held map's keyed removal makes the walk FLAT in
    /// the unrelated held population — O(log + own) per member, no
    /// scan of foreign entries.
    pub fn resume_class(&mut self, class: EventClass) -> u32 {
        self.materialize_class_index();
        let mut held_members = BTreeSet::new();
        if let Some(membership) = self.class_index.as_mut().and_then(|i| i.get_mut(&class)) {
            held_members = std::mem::take(&mut membership.held);
        }
        self.resume_members(held_members)
    }

    fn resume_members(&mut self, held_members: impl IntoIterator<Item = u64>) -> u32 {
        let unfinished = &self.unfinished;
        let next_seq = self.next_seq;
        let mut resumed = 0u32;
        for seq in held_members {
            note_indexed_entry_touched();
            let Some(pending) = self.held.remove(&seq) else {
                continue;
            };
            self.held_index.remove(&(pending.due, pending.seq));
            let event_class = pending.event.class;
            let event_field = pending.event.field;
            let event_due = pending.due;
            if let Some(index) = self.class_index.as_mut() {
                class_drop_held(index, event_class, seq);
            }
            if !has_unmet_dependencies_with(unfinished, next_seq, &pending.event) {
                match event_field {
                    Field::Near => self.near_queue.push(Reverse(pending)),
                    Field::Far => self.far_queue.push(Reverse(pending)),
                }
                if let Some(index) = self.class_index.as_mut() {
                    class_track_queued(index, event_class, event_field, event_due, seq);
                }
            } else {
                let remaining = register_waiters_for_unmet_into(
                    &mut self.waiting_on,
                    seq,
                    &pending.event,
                    |dep| dep < next_seq && !unfinished.contains(&dep),
                );
                self.housekeeping_stats.dependency_registrations += u64::from(remaining);
                self.remaining_deps.insert(seq, remaining);
                // The re-park: the watermark's blocked index follows
                // the blocked map's re-entry (CORE-03).
                self.blocked_index.insert((pending.due, seq));
                self.blocked.insert(seq, pending.event);
                if let Some(index) = self.class_index.as_mut() {
                    class_track_blocked(index, event_class, seq);
                }
            }
            resumed += 1;
        }
        self.suspension.resumed_total += u64::from(resumed);
        resumed
    }

    /// Moves every queued and blocked obligation of `class` to the
    /// target lane — the INDEXED form of [`Self::reclassify_matching`]
    /// with the predicate `|view| view.class == class` (CA-08).
    /// Identity, lane routing, the blocked field change, and the
    /// returned count are IDENTICAL to the predicate form's. The
    /// source-lane partition is the same membership-keyed bulk shape
    /// as [`Self::suspend_class`] (no canonical sort — no public
    /// predicate runs; the same-lane skip and the empty-membership
    /// early exit included).
    pub fn reclassify_class(&mut self, class: EventClass, field: Field) -> u32 {
        self.materialize_class_index();
        let mut moved: Vec<Pending> = Vec::new();
        for source in [Field::Near, Field::Far] {
            if source == field {
                continue;
            }
            let mut members = BTreeSet::new();
            if let Some(membership) = self.class_index.as_mut().and_then(|i| i.get_mut(&class)) {
                members = std::mem::take(match source {
                    Field::Near => &mut membership.near,
                    Field::Far => &mut membership.far,
                });
            }
            if members.is_empty() {
                continue;
            }
            let queue = match source {
                Field::Near => &mut self.near_queue,
                Field::Far => &mut self.far_queue,
            };
            // T09 stage 2 (§4.4): the same two-arm extraction as
            // [`Self::suspend_class_queue`] — the keyed lane removes
            // each member by name (O(m log N), flat in the unrelated
            // population); the pre-adoption Plain lane keeps the
            // membership-keyed buffer partition. The moved Vec's
            // order differs between the arms (canonical ascending
            // `(due, seq)` on the keyed arm, buffer order on the
            // plain arm) — the re-push below is order-insensitive
            // (every structure is keyed), so the difference is
            // layout-only, invisible to every observable.
            match queue {
                LaneQueue::Plain(heap) => {
                    let mut items = std::mem::take(heap).into_vec();
                    let extracted = items.extract_if(.., |Reverse(p)| {
                        note_indexed_entry_touched();
                        members.contains(&(p.due, p.seq))
                    });
                    for Reverse(pending) in extracted {
                        moved.push(pending);
                    }
                    *heap = PlainLane::from(items);
                }
                LaneQueue::Keyed(keyed) => {
                    for &(due, seq) in members.iter() {
                        note_indexed_entry_touched();
                        let Reverse(pending) = keyed
                            .remove_by_seq(seq)
                            .expect("the maintained membership names a queued member of this lane");
                        assert_eq!(
                            (pending.due, pending.seq),
                            (due, seq),
                            "the membership key and the lane entry agree (the index is exact)"
                        );
                        moved.push(pending);
                    }
                }
            }
        }
        let mut reclassified = moved.len() as u32;
        for mut pending in moved {
            let source_field = pending.event.field;
            let (due, seq, event_class) = (pending.due, pending.seq, pending.event.class);
            pending.event.field = field;
            match field {
                Field::Near => self.near_queue.push(Reverse(pending)),
                Field::Far => self.far_queue.push(Reverse(pending)),
            }
            if let Some(index) = self.class_index.as_mut() {
                class_drop_queued(index, event_class, source_field, due, seq);
                class_track_queued(index, event_class, field, due, seq);
            }
        }
        // The blocked arm: the class's blocked members, ascending —
        // the same selection and field change as the predicate form.
        // The member set is taken and RESTORED (blocked membership
        // is unchanged by a lane change), so the pass borrows nothing
        // from the index while mutating `blocked`.
        let mut blocked_members = BTreeSet::new();
        if let Some(membership) = self.class_index.as_mut().and_then(|i| i.get_mut(&class)) {
            blocked_members = std::mem::take(&mut membership.blocked);
        }
        for seq in blocked_members.iter() {
            if let Some(event) = self.blocked.get_mut(seq)
                && event.field != field
            {
                event.field = field;
                reclassified += 1;
            }
        }
        // A lane change alters neither component of the blocked
        // index's `(due, seq)` key (CORE-03's stability argument at
        // the field), so this arm performs no index maintenance at
        // all — the only blocked mutation that leaves both maps
        // exactly where they were, membership included.
        if let Some(membership) = self.class_index.as_mut().and_then(|i| i.get_mut(&class)) {
            membership.blocked = blocked_members;
        }
        self.suspension.reclassified_total += u64::from(reclassified);
        reclassified
    }

    /// Read-only held-obligation views of ONE class, in canonical seq
    /// order — the indexed form of `held_view()` plus a class filter
    /// (CA-08; the region director's deactivation gathering). FLAT in
    /// the unrelated held population once the index is live: the
    /// member seqs resolve through the held map's keyed lookup,
    /// O(log + own) per member. Before materialization the scan form
    /// runs — identical output by the same equivalence battery, so a
    /// cold caller pays the scan exactly once (the deactivation
    /// cadence suspends first, which materializes).
    pub fn held_class_view(&self, class: EventClass) -> Vec<ObligationView<'_>> {
        if let Some(membership) = self
            .class_index
            .as_ref()
            .and_then(|index| index.get(&class))
        {
            return membership
                .held
                .iter()
                .filter_map(|seq| {
                    note_indexed_entry_touched();
                    self.held.get(seq)
                })
                .map(|pending| pending.view(ObligationLocation::Held))
                .collect();
        }
        self.held_view()
            .into_iter()
            .filter(|view| view.class == class)
            .collect()
    }

    /// The READ-ONLY class query (SIM-04 — the durable crossing's
    /// phase-2 preparation enumeration): every QUEUED and BLOCKED
    /// obligation of `class`, in the spine's canonical `(due, seq)`
    /// order — EXACTLY [`Self::collect_matching`]'s output for the
    /// predicate `|view| view.class == class` (pinned by the
    /// equivalence battery across mixed queued/blocked shapes and
    /// the save/restore boundary), because the plan blob's
    /// obligation order is a frozen canonical form.
    ///
    /// COST (the audit's bound): on a warmed spine the answer comes
    /// from the class's OWN membership — the near and far member
    /// sets iterate their canonical `(due, seq)` order and resolve
    /// each entry through the keyed lane's O(1) positions probe, the
    /// blocked member seqs resolve through the blocked map's keyed
    /// lookup — so the query touches ONLY the class's own members,
    /// never the unrelated population (`collect_matching` scans both
    /// lanes' every entry and every blocked event). A cold spine
    /// runs the scan form ONCE — identical output (the
    /// `held_class_view` fallback precedent); the crossing warms at
    /// its explicit preparation boundary first, so its phases never
    /// pay the fallback.
    pub fn collect_class(&self, class: EventClass) -> Vec<ObligationView<'_>> {
        let Some(index) = self.class_index.as_ref() else {
            // Cold: the scan form once — identical output (the
            // `held_class_view` fallback precedent); the crossing
            // warms at its preparation boundary first.
            return self.collect_matching(|view| view.class == class);
        };
        // Warm and EMPTY: the class owns no pending member anywhere
        // — the empty answer at ONE keyed lookup, never a scan (the
        // dormant-region common case, `suspend_class`'s early-exit
        // discipline).
        let Some(membership) = index.get(&class) else {
            return Vec::new();
        };
        // The adoption invariant (a spine with a materialized index
        // holds Keyed lanes) makes the Plain arms below unreachable;
        // the total fallback keeps the enum's never-panic discipline
        // with identical output if it ever ran.
        if !matches!(self.near_queue, LaneQueue::Keyed(_))
            || !matches!(self.far_queue, LaneQueue::Keyed(_))
        {
            return self.collect_matching(|view| view.class == class);
        }
        let mut collected = Vec::new();
        for &(due, seq) in &membership.near {
            note_indexed_entry_touched();
            let Reverse(pending) = self
                .near_queue
                .entry_by_seq(seq)
                .expect("the maintained membership names a queued member of this lane");
            assert_eq!(
                (pending.due, pending.seq),
                (due, seq),
                "the membership key and the lane entry agree (the index is exact)"
            );
            collected.push(pending.view(ObligationLocation::Queued));
        }
        for &(due, seq) in &membership.far {
            note_indexed_entry_touched();
            let Reverse(pending) = self
                .far_queue
                .entry_by_seq(seq)
                .expect("the maintained membership names a queued member of this lane");
            assert_eq!(
                (pending.due, pending.seq),
                (due, seq),
                "the membership key and the lane entry agree (the index is exact)"
            );
            collected.push(pending.view(ObligationLocation::Queued));
        }
        for &seq in &membership.blocked {
            note_indexed_entry_touched();
            let event = self
                .blocked
                .get(&seq)
                .expect("the maintained membership names a blocked member");
            collected.push(event_view(event, ObligationLocation::Blocked));
        }
        // The same canonical exit `collect_matching` performs: the
        // global `(due, seq)` order across all three sources (the
        // per-set orders are already canonical; the merge is the
        // output's frozen form).
        collected.sort_by_key(|view| (view.due, view.id.seq));
        collected
    }

    /// The staged plan's PRESENCE VALIDATION as one keyed probe
    /// (SIM-04 — the crossing's install re-check): whether the
    /// canonical `(due, seq)` key names a CURRENTLY QUEUED-OR-BLOCKED
    /// member of `class` — the exact membership the generic form's
    /// repeated enumeration built its `present` set from, answered
    /// from the warmed membership sets without enumerating anything
    /// (the near/far sets probe the `(due, seq)` key directly; a
    /// blocked member resolves its due through the blocked map's
    /// keyed lookup, its schedule being immutable while pending).
    /// A held, executed, absent, foreign-class, or wrong-due key
    /// probes false — the obligation-moved refusal's exact trigger.
    /// A cold spine answers through the scan form once (identical
    /// semantics); the crossing warms first.
    pub fn class_membership_pending(&self, class: EventClass, due: Tick, id: EventId) -> bool {
        let seq = id.seq;
        let Some(index) = self.class_index.as_ref() else {
            // Cold: the scan form once — identical semantics.
            return self
                .collect_matching(|view| view.class == class)
                .iter()
                .any(|view| view.id.seq == seq && view.due == due);
        };
        // Warm: ONE keyed lookup per home (an absent class owns no
        // pending member — false, never a scan).
        let Some(membership) = index.get(&class) else {
            return false;
        };
        membership.near.contains(&(due, seq))
            || membership.far.contains(&(due, seq))
            || (membership.blocked.contains(&seq)
                && self
                    .blocked
                    .get(&seq)
                    .is_some_and(|event| event.schedule.due() == due))
    }

    // -------------------------------------------------------------- ticking

    /// Advances one tick and processes due events under the per-tick
    /// budget. The budget is a *mechanism*; the budget *value* is game
    /// policy (P5).
    ///
    /// §2.4 three-phase policy (reviewer clarification 2026-10-20): the
    /// near reservation is a **guaranteed allocation, not a ceiling** —
    /// (1) near-field events execute up to the reservation, (2) far-field
    /// events up to the nonreserved capacity, and (3) remaining budget
    /// redistributes near-first. With the legacy constructors
    /// (`near_reserve == budget`, all events Near by default) the three
    /// phases collapse to the Stage 0 single-queue behavior exactly.
    pub fn run_tick(&mut self) -> Tick {
        self.clock = self.clock.saturating_add(1);
        // The per-tick report scratch resets (T08 §5.4): a tick with
        // no exhaustion break reports zero backlog samples.
        self.backlog_at_break_near = 0;
        self.backlog_at_break_far = 0;
        // The per-tick registration delta's base (T08 §5.2): every
        // registration the four drain phases below perform lands in
        // `dependency_registrations`, so the tick's own total is the
        // delta across them — the worst published beside
        // `worst_tick_housekeeping`.
        let registrations_before = self.housekeeping_stats.dependency_registrations;
        let near_guaranteed = self.drain_due(Field::Near, self.near_reserve);
        let far_guaranteed = self.drain_due(Field::Far, self.budget - self.near_reserve);
        let near_extra = self.drain_due(
            Field::Near,
            self.budget - near_guaranteed.executed - far_guaranteed.executed,
        );
        let far_extra = self.drain_due(
            Field::Far,
            self.budget - near_guaranteed.executed - far_guaranteed.executed - near_extra.executed,
        );
        let near_executed = near_guaranteed.executed + near_extra.executed;
        let far_executed = far_guaranteed.executed + far_extra.executed;
        let executed = near_executed + far_executed;
        // CA-03's worst-per-tick publication: the blended housekeeping
        // total across all four drain phases (parks + release
        // attempts), published at its worst — the quantity the
        // per-phase allowance bounds, now observable without
        // tripping the bound. Observational only (the
        // `HousekeepingStats` class).
        let tick_housekeeping = near_guaranteed.housekeeping
            + far_guaranteed.housekeeping
            + near_extra.housekeeping
            + far_extra.housekeeping;
        self.housekeeping_stats.worst_tick_housekeeping = self
            .housekeeping_stats
            .worst_tick_housekeeping
            .max(tick_housekeeping);
        // The registration slope's per-tick worst (T08 §5.2),
        // mirroring the blended worst above: the edge fan-out the
        // one-unit park charge deliberately does not scale with,
        // published per tick so the slope is observable without
        // tripping anything.
        let tick_registrations =
            self.housekeeping_stats.dependency_registrations - registrations_before;
        self.housekeeping_stats.worst_tick_dependency_registrations = self
            .housekeeping_stats
            .worst_tick_dependency_registrations
            .max(tick_registrations);
        // B01's observable-exhaustion signal, recorded at the break:
        // any phase's drain was stopped by the housekeeping allowance
        // while due work remained queued in that phase's lane. The
        // execution-budget exhaustion below stays its own, untouched
        // class (fingerprinted Stats) — each counter reports its own
        // bound, and a tick may set either, both, or neither.
        let housekeeping_exhausted = near_guaranteed.housekeeping_exhausted
            || far_guaranteed.housekeeping_exhausted
            || near_extra.housekeeping_exhausted
            || far_extra.housekeeping_exhausted;
        if housekeeping_exhausted {
            self.lane_totals.housekeeping_exhausted_ticks += 1;
            if self.diag.would_log(Level::Info) {
                self.diag.log(
                    Level::Info,
                    format!(
                        "housekeeping allowance exhausted at {} with due work remaining",
                        self.clock
                    ),
                );
            }
        }
        let near_backlogged = self.lane_has_due_work(Field::Near);
        let far_backlogged = self.lane_has_due_work(Field::Far);
        if executed >= self.budget && (near_backlogged || far_backlogged) {
            self.stats.budget_exhausted_ticks += 1;
            // The budget break's snapshot (T08 §5.4): the execution
            // budget is an exhaustion break exactly like the
            // housekeeping allowance's — the most recent break's
            // queue lengths are what the tick's report carries, so a
            // budget-bound tick (the fixed-budget drain shape)
            // publishes its backlog slope through the same fields.
            self.backlog_at_break_near = self.near_queue.len() as u64;
            self.backlog_at_break_far = self.far_queue.len() as u64;
            if self.diag.would_log(Level::Info) {
                self.diag.log(
                    Level::Info,
                    format!("budget exhausted at {} with due work remaining", self.clock),
                );
            }
        }
        self.lane_totals.near_executed += u64::from(near_executed);
        self.lane_totals.far_executed += u64::from(far_executed);
        if near_backlogged {
            self.lane_totals.near_backlogged_ticks += 1;
        }
        if far_backlogged {
            self.lane_totals.far_backlogged_ticks += 1;
        }
        self.last_report = LaneReport {
            near_executed,
            far_executed,
            near_reserve: self.near_reserve,
            budget: self.budget,
            near_backlogged,
            far_backlogged,
            housekeeping_exhausted,
            housekeeping_backlog_near: self.backlog_at_break_near,
            housekeeping_backlog_far: self.backlog_at_break_far,
        };
        // The A22-core retention checkpoint: the policy's ONE firing
        // site, at the tick boundary — after every drain phase and the
        // report assembly, so compaction can never interrupt
        // execution, parking, or waiter-release work (never mid-drain
        // by construction; the only other compaction entry point is
        // the public explicit `compact`, which stays the driver's
        // between-ticks tool). With no policy configured the
        // checkpoint is a no-op with zero cost (the allocation-pin
        // discipline).
        self.apply_retention_policy();
        self.clock
    }

    pub fn run_ticks(&mut self, ticks: u64) -> Tick {
        for _ in 0..ticks {
            self.run_tick();
        }
        self.clock
    }

    /// Runs until no *progressible* work remains (the queues are empty —
    /// a blocked obligation whose unmet dependencies all resolve to
    /// held, or to blocked chains beneath held roots, can never execute,
    /// so advancing campaign time would be pointless — Batch 1 review
    /// item C) or `max_ticks` elapse; returns the ticks consumed. Held
    /// obligations are unfinished but not executable, and stopping never
    /// implies all obligations completed — see
    /// [`Self::has_unfinished_work`] (no runnable work ≠ no unfinished
    /// work).
    ///
    /// Termination is guaranteed only for **finite** event graphs: within a
    /// fixed scheduled set, dependency chains are acyclic by construction
    /// and the advancing clock eventually reaches every pending due. A
    /// `World` whose handlers unconditionally spawn follow-ups can keep the
    /// spine busy indefinitely — `max_ticks` is the bound that protects
    /// against that, and remaining work stays observable through
    /// `pending_count`/`blocked_count` rather than being assumed absent.
    pub fn run_to_completion(&mut self, max_ticks: u64) -> u64 {
        let mut used = 0;
        while used < max_ticks && self.has_progressible_work() {
            self.run_tick();
            used += 1;
        }
        used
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

    /// Observational housekeeping-work counters (never fingerprinted,
    /// never serialized; see [`HousekeepingStats`] — the CA-03
    /// class-separate publication of the drain's bookkeeping).
    pub fn housekeeping_stats(&self) -> HousekeepingStats {
        self.housekeeping_stats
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
    fn apply_retention_policy(&mut self) {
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

    // ------------------------------------------------------- fingerprints

    /// Fingerprint of engine-logical state (clock, budget, stats, pending
    /// queue, blocked set, ledger). Excludes diagnostics (observational)
    /// and the world — see [`Self::state_fingerprint`]. **Full-history
    /// API**: hashes the execution ledger, so a compacted instance —
    /// which does not retain it — surfaces the call loudly (see
    /// [`Self::ledger`]); the safe path is [`Self::try_engine_fingerprint`].
    pub fn engine_fingerprint(&self) -> u64 {
        self.require_full_history("engine_fingerprint()", "try_engine_fingerprint()");
        let mut fp = Fingerprinter::new();
        // Schema v2: length-prefixed strings in Fingerprinter::write_str
        // (independent audit 2026-10-19, item 4).
        fp.write_str("engine-core/spine/2");
        fp.write_tick(self.clock);
        fp.write_u64(self.next_seq);
        fp.write_u32(self.budget);
        fp.write_u64(self.stats.scheduled);
        fp.write_u64(self.stats.executed);
        fp.write_u64(self.stats.late_arrivals);
        fp.write_u64(self.stats.late_executions);
        fp.write_u64(self.stats.blocked_transitions);
        fp.write_u64(self.stats.invalid_dropped);
        fp.write_u64(self.stats.budget_exhausted_ticks);

        // Heap iteration order is unspecified — sort canonically first.
        // The two lanes merge into one (due, seq)-sorted view so the
        // Stage 0 schema hashes identical bytes for single-lane states.
        let mut queued: Vec<&Pending> = self
            .near_queue
            .iter()
            .chain(self.far_queue.iter())
            .map(|item| &item.0)
            .collect();
        queued.sort_by_key(|pending| (pending.due, pending.seq));
        fp.write_usize(queued.len());
        for pending in queued {
            fp.write_u64(pending.seq);
            fp.write_u32(u32::from(pending.event.class.0));
            fp.write_u64(pending.event.payload);
            fingerprint_schedule(&mut fp, &pending.event.schedule);
            fingerprint_deps(&mut fp, &pending.event);
        }

        fp.write_usize(self.blocked.len());
        for (seq, event) in &self.blocked {
            fp.write_u64(*seq);
            fp.write_u32(u32::from(event.class.0));
            fp.write_u64(event.payload);
            fingerprint_schedule(&mut fp, &event.schedule);
            fingerprint_deps(&mut fp, event);
        }

        fp.write_usize(self.ledger.len());
        for record in &self.ledger {
            fp.write_u64(record.id.seq);
            fp.write_u32(u32::from(record.class.0));
            fp.write_tick(record.intended_due);
            fp.write_tick(record.executed_tick);
            fp.write_u8(match record.schedule_kind {
                ScheduleKind::AtLogicalTime => 0,
                ScheduleKind::ExecutionRelative => 1,
            });
            fp.write_u8(u8::from(record.late));
        }
        fp.finish()
    }

    /// Fingerprint of engine state plus world state — the full logical
    /// state, in the E-07…E-10 double-run tradition. **Full-history
    /// API** (composes [`Self::engine_fingerprint`]): the safe path on
    /// a compacted instance is [`Self::try_state_fingerprint`].
    pub fn state_fingerprint(&self) -> u64 {
        self.require_full_history("state_fingerprint()", "try_state_fingerprint()");
        let mut fp = Fingerprinter::new();
        fp.write_str("engine-core/state/2");
        fp.write_u64(self.engine_fingerprint());
        self.world.fingerprint(&mut fp);
        fp.finish()
    }

    pub fn engine_fingerprint_hex(&self) -> String {
        format!("{:016x}", self.engine_fingerprint())
    }

    pub fn state_fingerprint_hex(&self) -> String {
        format!("{:016x}", self.state_fingerprint())
    }

    /// Stage 3 lane-aware engine fingerprint (domain
    /// "engine-core/spine-lanes/1"): the authoritative engine state
    /// **including** the near/far lane classification and the reservation.
    /// The Stage 0 domain ("engine-core/spine/2") is deliberately
    /// untouched so its historical fingerprints stay byte-identical;
    /// this domain meaningfully represents the new authoritative state —
    /// different lane configurations or classifications produce
    /// different fingerprints (reviewer clarification 2026-10-20). Like
    /// every fingerprint here, it derives only from logical state:
    /// wall-clock time, rendering cadence, and unordered iteration never
    /// reach it.
    pub fn lane_fingerprint(&self) -> u64 {
        self.require_full_history("lane_fingerprint()", "try_lane_fingerprint()");
        let mut fp = Fingerprinter::new();
        fp.write_str("engine-core/spine-lanes/1");
        fp.write_tick(self.clock);
        fp.write_u64(self.next_seq);
        fp.write_u32(self.budget);
        fp.write_u32(self.near_reserve);
        fp.write_u64(self.stats.scheduled);
        fp.write_u64(self.stats.executed);
        fp.write_u64(self.stats.late_arrivals);
        fp.write_u64(self.stats.late_executions);
        fp.write_u64(self.stats.blocked_transitions);
        fp.write_u64(self.stats.invalid_dropped);
        fp.write_u64(self.stats.budget_exhausted_ticks);

        // Each lane sorts canonically by (due, seq); the section itself
        // encodes the lane, so the classification is authoritative here.
        for (queue, field) in [
            (&self.near_queue, Field::Near),
            (&self.far_queue, Field::Far),
        ] {
            let mut lane: Vec<&Pending> = queue.iter().map(|item| &item.0).collect();
            lane.sort_by_key(|pending| (pending.due, pending.seq));
            fp.write_usize(lane.len());
            for pending in lane {
                fp.write_u64(pending.seq);
                fp.write_u8(field_byte(field));
                fp.write_u32(u32::from(pending.event.class.0));
                fp.write_u64(pending.event.payload);
                fingerprint_schedule(&mut fp, &pending.event.schedule);
                fingerprint_deps(&mut fp, &pending.event);
            }
        }

        fp.write_usize(self.blocked.len());
        for (seq, event) in &self.blocked {
            fp.write_u64(*seq);
            fp.write_u8(field_byte(event.field));
            fp.write_u32(u32::from(event.class.0));
            fp.write_u64(event.payload);
            fingerprint_schedule(&mut fp, &event.schedule);
            fingerprint_deps(&mut fp, event);
        }

        fp.write_usize(self.ledger.len());
        for record in &self.ledger {
            fp.write_u64(record.id.seq);
            fp.write_u8(field_byte(record.field));
            fp.write_u32(u32::from(record.class.0));
            fp.write_tick(record.intended_due);
            fp.write_tick(record.executed_tick);
            fp.write_u8(match record.schedule_kind {
                ScheduleKind::AtLogicalTime => 0,
                ScheduleKind::ExecutionRelative => 1,
            });
            fp.write_u8(u8::from(record.late));
        }
        fp.finish()
    }

    /// Stage 3 lane-aware state fingerprint (domain
    /// "engine-core/state-lanes/1"): the lane fingerprint plus world
    /// state. **Full-history API** (composes
    /// [`Self::lane_fingerprint`]): the safe path on a compacted
    /// instance is [`Self::try_lane_state_fingerprint`].
    pub fn lane_state_fingerprint(&self) -> u64 {
        self.require_full_history("lane_state_fingerprint()", "try_lane_state_fingerprint()");
        let mut fp = Fingerprinter::new();
        fp.write_str("engine-core/state-lanes/1");
        fp.write_u64(self.lane_fingerprint());
        self.world.fingerprint(&mut fp);
        fp.finish()
    }

    pub fn lane_fingerprint_hex(&self) -> String {
        format!("{:016x}", self.lane_fingerprint())
    }

    pub fn lane_state_fingerprint_hex(&self) -> String {
        format!("{:016x}", self.lane_state_fingerprint())
    }

    /// Stage 4 held-state fingerprint (domain "engine-core/spine-held/1"):
    /// the authoritative suspension state, canonically ordered by seq.
    /// The existing domains ("engine-core/spine/2", "spine-lanes/1")
    /// deliberately exclude the held set, so every historical baseline
    /// stays byte-identical when suspension is unused; authoritative
    /// Stage 4 comparisons compose this domain with the lane and world
    /// domains at the application level (the combined fingerprint lives
    /// in `engine-slice`, reviewer clarification C).
    pub fn held_fingerprint(&self) -> u64 {
        let mut fp = Fingerprinter::new();
        fp.write_str("engine-core/spine-held/1");
        fp.write_usize(self.held.len());
        for pending in self.held.values() {
            fp.write_u64(pending.seq);
            fp.write_u8(field_byte(pending.event.field));
            fp.write_u32(u32::from(pending.event.class.0));
            fp.write_u64(pending.event.payload);
            fingerprint_schedule(&mut fp, &pending.event.schedule);
            fingerprint_deps(&mut fp, &pending.event);
        }
        fp.finish()
    }

    pub fn held_fingerprint_hex(&self) -> String {
        format!("{:016x}", self.held_fingerprint())
    }

    // --------------------------------------------- history-safe variants

    /// The safe engine-fingerprint path: `Some` on `Full` (identical
    /// to [`Self::engine_fingerprint`]), `None` on `Compacted` —
    /// reports unavailability, never crashes, never fabricates (the
    /// v1.8 §5.6.1 `try_*` contract).
    pub fn try_engine_fingerprint(&self) -> Option<u64> {
        if self.compacted.is_some() {
            None
        } else {
            Some(self.engine_fingerprint())
        }
    }

    /// The safe lane-fingerprint path (see
    /// [`Self::try_engine_fingerprint`]).
    pub fn try_lane_fingerprint(&self) -> Option<u64> {
        if self.compacted.is_some() {
            None
        } else {
            Some(self.lane_fingerprint())
        }
    }

    /// The safe state-fingerprint path (see
    /// [`Self::try_engine_fingerprint`]).
    pub fn try_state_fingerprint(&self) -> Option<u64> {
        if self.compacted.is_some() {
            None
        } else {
            Some(self.state_fingerprint())
        }
    }

    /// The safe lane-state-fingerprint path (see
    /// [`Self::try_engine_fingerprint`]).
    pub fn try_lane_state_fingerprint(&self) -> Option<u64> {
        if self.compacted.is_some() {
            None
        } else {
            Some(self.lane_state_fingerprint())
        }
    }

    // -------------------------------------------------- compacted domains

    /// The compacted-history fingerprint (domain
    /// "engine-core/spine-compacted/1" — the ratified v1.8 §5.6.1
    /// domain): the domain tag, clock, `next_seq`, budget,
    /// near-reserve, every Stats counter, both lane queues (canonical
    /// `(due, seq)` order, the lane-aware entry encoding), blocked,
    /// held, the prefix-summary bytes, `summarized_records`,
    /// `retained_records`, the retained tail records (the lane-aware
    /// record encoding), and a SHA-256 digest of the unfinished-id
    /// index. **Comparison semantics**: two compacted instances agree
    /// iff the hashed content agrees — the same logical state AND the
    /// same compaction cut; an uncompacted instance and its compacted
    /// image never compare through this domain (their equivalence is
    /// behavioral, established by the twin-continuation protocol).
    /// **Compacted-domain API**: requires the compacted representation
    /// — a `Full` instance surfaces the call loudly (the symmetric
    /// fail-visible discipline).
    pub fn compacted_fingerprint(&self) -> u64 {
        self.require_compacted("compacted_fingerprint()");
        let Some(compacted) = &self.compacted else {
            unreachable!("require_compacted enforced the variant")
        };
        let mut fp = Fingerprinter::new();
        fp.write_str("engine-core/spine-compacted/1");
        fp.write_tick(self.clock);
        fp.write_u64(self.next_seq);
        fp.write_u32(self.budget);
        fp.write_u32(self.near_reserve);
        fp.write_u64(self.stats.scheduled);
        fp.write_u64(self.stats.executed);
        fp.write_u64(self.stats.late_arrivals);
        fp.write_u64(self.stats.late_executions);
        fp.write_u64(self.stats.blocked_transitions);
        fp.write_u64(self.stats.invalid_dropped);
        fp.write_u64(self.stats.budget_exhausted_ticks);
        for (queue, field) in [
            (&self.near_queue, Field::Near),
            (&self.far_queue, Field::Far),
        ] {
            let mut lane: Vec<&Pending> = queue.iter().map(|item| &item.0).collect();
            lane.sort_by_key(|pending| (pending.due, pending.seq));
            fp.write_usize(lane.len());
            for pending in lane {
                fp.write_u64(pending.seq);
                fp.write_u8(field_byte(field));
                fp.write_u32(u32::from(pending.event.class.0));
                fp.write_u64(pending.event.payload);
                fingerprint_schedule(&mut fp, &pending.event.schedule);
                fingerprint_deps(&mut fp, &pending.event);
            }
        }
        fp.write_usize(self.blocked.len());
        for (seq, event) in &self.blocked {
            fp.write_u64(*seq);
            fp.write_u8(field_byte(event.field));
            fp.write_u32(u32::from(event.class.0));
            fp.write_u64(event.payload);
            fingerprint_schedule(&mut fp, &event.schedule);
            fingerprint_deps(&mut fp, event);
        }
        fp.write_usize(self.held.len());
        for pending in self.held.values() {
            fp.write_u64(pending.seq);
            fp.write_u8(field_byte(pending.event.field));
            fp.write_u32(u32::from(pending.event.class.0));
            fp.write_u64(pending.event.payload);
            fingerprint_schedule(&mut fp, &pending.event.schedule);
            fingerprint_deps(&mut fp, &pending.event);
        }
        fp.write_bytes(&compacted.prefix_summary);
        fp.write_u64(compacted.summarized_records);
        // The compacted domains hash the LIVE view (T07 §7): a dead
        // prefix is physical layout, never logical content — the
        // fingerprint is identical under both storage shapes.
        fp.write_usize(self.ledger.len() - self.head);
        for record in &self.ledger[self.head..] {
            fp.write_u64(record.id.seq);
            fp.write_u8(field_byte(record.field));
            fp.write_u32(u32::from(record.class.0));
            fp.write_tick(record.intended_due);
            fp.write_tick(record.executed_tick);
            fp.write_u8(match record.schedule_kind {
                ScheduleKind::AtLogicalTime => 0,
                ScheduleKind::ExecutionRelative => 1,
            });
            fp.write_u8(u8::from(record.late));
        }
        // The unfinished-id digest — SHA-256 over the ascending ids
        // (the complement representation's authoritative membership
        // index, hashed per the v1.8 §5.6.1 domain definition).
        fp.write_bytes(&self.unfinished.digest());
        fp.finish()
    }

    /// The compacted-history state fingerprint (domain
    /// "engine-core/state-compacted/1"): the compacted fingerprint
    /// plus world state.
    pub fn compacted_state_fingerprint(&self) -> u64 {
        self.require_compacted("compacted_state_fingerprint()");
        let mut fp = Fingerprinter::new();
        fp.write_str("engine-core/state-compacted/1");
        fp.write_u64(self.compacted_fingerprint());
        self.world.fingerprint(&mut fp);
        fp.finish()
    }

    pub fn compacted_fingerprint_hex(&self) -> String {
        format!("{:016x}", self.compacted_fingerprint())
    }

    pub fn compacted_state_fingerprint_hex(&self) -> String {
        format!("{:016x}", self.compacted_state_fingerprint())
    }

    /// The loud compacted-domain guard (the symmetric discipline — a
    /// `Full` instance has no compaction cut to compare through).
    fn require_compacted(&self, api: &'static str) {
        if self.compacted.is_none() {
            panic!(
                "{api} compares through the compacted-history domains, which require the \
                 spine-history/2 representation (history_kind() is Full) — compact first via \
                 Spine::compact, or compare Full instances through the existing fingerprint \
                 domains; this call is a documented contract violation surfaced loudly, \
                 never a silently misleading value"
            );
        }
    }

    // ------------------------------------------------------------ internals

    /// Drains due events from one lane, executing up to `cap` and
    /// performing at most `housekeeping_cap(cap)` units of
    /// housekeeping work (B01). Causality-blocked events park without
    /// consuming execution budget (no work was done) and keep their
    /// original `(due, seq)` priority on reentry; each park and each
    /// waiter release attempt costs one housekeeping unit. When the
    /// housekeeping allowance is exhausted with due work remaining,
    /// the drain stops and reports it — the un-drained events STAY
    /// QUEUED with their `(due, seq)` untouched, exactly like
    /// execution-budget exhaustion (late execution on a later tick,
    /// never dropped; each later retry is itself a counted unit, so
    /// the per-tick bound holds by construction). One execution and
    /// its synchronous waiter release (E-10) are atomic and may
    /// overshoot the allowance — the bound gates the next iteration,
    /// never a half-released herd: a waiter whose prerequisite
    /// executed must receive its remaining-count decrement, or the
    /// derived invariant would strand it permanently.
    fn drain_due(&mut self, field: Field, cap: u32) -> DrainOutcome {
        let mut executed = 0;
        let mut housekeeping: u64 = 0;
        let hk_cap = housekeeping_cap(cap);
        while executed < cap && housekeeping < hk_cap {
            let head = match field {
                Field::Near => self.near_queue.peek(),
                Field::Far => self.far_queue.peek(),
            };
            let Some(top) = head else { break };
            if top.0.due > self.clock {
                break;
            }
            let Reverse(pending) = match field {
                Field::Near => self.near_queue.pop(),
                Field::Far => self.far_queue.pop(),
            }
            .expect("queue head was just peeked");
            // The class-locality index follows the pop (CA-08): the
            // entry leaves this lane whichever arm takes it —
            // execution (no membership anywhere) or a park (the
            // blocked set re-registers it below).
            if let Some(index) = self.class_index.as_mut() {
                class_drop_queued(index, pending.event.class, field, pending.due, pending.seq);
            }
            let event = pending.event;
            if !self.has_unmet_dependencies(&event) {
                // The execution's synchronous waiter release is
                // atomic with it (E-10) — the housekeeping units it
                // consumes are accounted here and may overshoot the
                // allowance; the loop bound above gates the next
                // iteration, never the release itself.
                housekeeping += self.execute_now(event);
                executed += 1;
            } else {
                // Due, but causality-blocked: parked, not dropped. Blocked
                // transitions take bookkeeping time outside the execution
                // budget. The parked event caps the safe watermark
                // until its dependencies resolve.
                self.stats.blocked_transitions += 1;
                self.housekeeping_stats.parks += 1;
                if self.diag.would_log(Level::Trace) {
                    self.diag.log(
                        Level::Trace,
                        format!(
                            "blocked {} at {} ({} unmet dependencies)",
                            event.id,
                            self.clock,
                            self.unmet_dependency_count(&event)
                        ),
                    );
                }
                let remaining = self.register_waiters_for_unmet(event.id.seq, &event);
                self.remaining_deps.insert(event.id.seq, remaining);
                let (parked_class, parked_seq) = (event.class, event.id.seq);
                let parked_due = event.schedule.due();
                // The watermark's blocked index follows the park
                // (CORE-03, the `held_index` discipline at the
                // suspension sites).
                self.blocked_index.insert((parked_due, parked_seq));
                self.blocked.insert(event.id.seq, event);
                // The class-locality index follows the park (CA-08).
                if let Some(index) = self.class_index.as_mut() {
                    class_track_blocked(index, parked_class, parked_seq);
                }
                // One blocked park (the pop + unmet scan +
                // registration): one housekeeping unit (B01). The
                // registration fan-out the park performs beyond the
                // one unit is published separately (CA-03 —
                // `HousekeepingStats::dependency_registrations`,
                // counted at the registration site).
                housekeeping += 1;
            }
        }
        // The backlog witness at the exhaustion break (CA-03): the
        // lane's queue length — an O(1) upper bound on the due work
        // that remained when the allowance stopped the drain (exact
        // when every queued event is due, the adversarial shape).
        if executed < cap && housekeeping >= hk_cap && self.lane_has_due_work(field) {
            let queued = match field {
                Field::Near => self.near_queue.len(),
                Field::Far => self.far_queue.len(),
            } as u64;
            self.housekeeping_stats.exhaustion_backlog_peak =
                self.housekeeping_stats.exhaustion_backlog_peak.max(queued);
            // The per-tick report snapshot at the break (T08 §5.4):
            // both lanes' queue lengths, the backlog slope's sample
            // for this tick — the most recent break's snapshot wins
            // (the budget break at the tick's end may overwrite it).
            self.backlog_at_break_near = self.near_queue.len() as u64;
            self.backlog_at_break_far = self.far_queue.len() as u64;
        }
        DrainOutcome {
            executed,
            housekeeping,
            // The exhaustion signal, recorded at the break: the
            // allowance (not the execution cap — `executed < cap`
            // discriminates) stopped the drain while due work
            // remained queued in this phase's lane. A zero-cap phase
            // can never report exhaustion (the loop never runs).
            housekeeping_exhausted: executed < cap
                && housekeeping >= hk_cap
                && self.lane_has_due_work(field),
        }
    }

    fn lane_has_due_work(&self, field: Field) -> bool {
        match field {
            Field::Near => self
                .near_queue
                .peek()
                .is_some_and(|item| item.0.due <= self.clock),
            Field::Far => self
                .far_queue
                .peek()
                .is_some_and(|item| item.0.due <= self.clock),
        }
    }

    fn execute_now(&mut self, event: Event) -> u64 {
        let id = event.id;
        let executed_tick = self.clock;
        let due = event.schedule.due();
        let record = ExecutionRecord {
            id: event.id,
            class: event.class,
            field: event.field,
            intended_due: due,
            executed_tick,
            schedule_kind: event.schedule.kind(),
            late: executed_tick > due,
        };
        // Record execution *before* the handler runs, so follow-ups may
        // declare dependencies on the event currently executing.
        self.ledger.push(record);
        // The derived max-intended-due index (O(1) per execution — the
        // overlay queries it every frame; a ledger scan would scale
        // per-frame cost with total execution history).
        self.max_executed_index = Some(match self.max_executed_index {
            Some(max) if max >= due => max,
            _ => due,
        });
        // The event leaves the unfinished index BEFORE the handler
        // runs, so follow-ups may declare dependencies on the event
        // currently executing (the complement representation's
        // equivalent of the executed-set insert — same sequencing,
        // same semantics).
        self.unfinished.remove(&event.id.seq);
        if let Some(group) = W::transition_group(event.class, event.payload) {
            let ids = self
                .transition_groups
                .get_mut(&group)
                .expect("scheduled group");
            let removed = ids.remove(&event.id.seq);
            debug_assert!(removed);
            if ids.is_empty() {
                self.transition_groups.remove(&group);
            }
        }
        // The declared-fan-in entry dies with the unfinished
        // membership (T08 §4.2, site 2 — the upkeep proof: a
        // declarer of this event can only finish after it, so no
        // decrement site exists; the executed event's OWN entry as a
        // prerequisite key is the only one to remove). Follow-ups
        // declaring on this just-executing producer therefore skip
        // the F check — the declaration is free, exactly the
        // follow-up-on-producer shape the design names.
        self.declared_fan_in.remove(&event.id.seq);
        self.stats.executed += 1;
        if executed_tick > due {
            self.stats.late_executions += 1;
            if self.diag.would_log(Level::Debug) {
                self.diag.log(
                    Level::Debug,
                    format!(
                        "late execution {id}: due {due} executed {executed_tick} ({} ticks late)",
                        executed_tick.as_u64() - due.as_u64()
                    ),
                );
            }
        } else if self.diag.would_log(Level::Trace) {
            // The guard keeps a suppressed record from allocating at all
            // (the would_log contract) — this site runs once per executed
            // event in the live game.
            self.diag
                .log(Level::Trace, format!("executed {id} at {executed_tick}"));
        }

        // The reusable handler follow-up buffer (the scratch field's
        // take/return protocol): seeded from `scratch_follow_ups` and
        // returned below with its capacity retained, so a handler
        // emitting one follow-up per wake (the adversary workload's
        // shape) costs no allocation in steady state.
        let (mut follow_ups, crops) = {
            let unfinished = &self.unfinished;
            let next_seq = self.next_seq;
            let mut ctx = ExecCtx {
                executed_tick,
                unfinished,
                next_seq,
                field: event.field,
                follow_ups: std::mem::take(&mut self.scratch_follow_ups),
                // The K admission bound's per-execution budget (T08
                // §4.3): the slots this execution may admit through
                // `follow_up`/`schedule_at`/`follow_up_in_field`
                // (and their typed `try_*` mirrors), cropped
                // (counted, never silent) beyond it. The slots and
                // the cap are reserved here, BEFORE the handler
                // runs — the transactional contract (R3): the
                // handler's admission budget is admission-time-known
                // through `follow_up_admissions_remaining`.
                admissions_remaining: self.admission.max_follow_ups.get(),
                admission_cap: self.admission.max_follow_ups.get(),
                crops: 0,
            };
            self.world.execute(&event, &mut ctx);
            (ctx.drain(), ctx.crops)
        };
        for spec in follow_ups.drain(..) {
            if let Err(error) = self.schedule(spec) {
                // Handler follow-ups cannot return errors to their
                // producer; rejection is reported through diagnostics and
                // stats — never silently dropped (E-10 discipline).
                self.stats.invalid_dropped += 1;
                if self.diag.would_log(Level::Error) {
                    self.diag.log(
                        Level::Error,
                        format!("dropped invalid follow-up from {id}: {error:?}"),
                    );
                }
            }
        }
        self.scratch_follow_ups = follow_ups;
        // The K crop's publication (T08 §4.3): a config outcome in
        // the observational class, fail-visible — never silent.
        if crops > 0 {
            self.housekeeping_stats.follow_ups_cropped += u64::from(crops);
            if self.diag.would_log(Level::Error) {
                self.diag.log(
                    Level::Error,
                    format!(
                        "cropped {crops} follow-up(s) beyond the admission cap from {id} — \
                         raise the cap through set_admission_bounds or restructure the handler"
                    ),
                );
            }
        }

        // Release dependents that were waiting on this event (E-10:
        // the synchronous waiter release). The whole loop is atomic
        // with this execution — every waiter registered on the event
        // must receive its remaining-count decrement NOW, or the
        // derived invariant would strand it — so the housekeeping
        // units it consumes (one per release attempt, B01) are
        // returned for accounting and may overshoot the drain's
        // allowance; the drain loop's bound gates the NEXT iteration.
        //
        // THE ATOMIC RELEASE/ORDER CONTRACT (CA-03's decided
        // contract, recorded BEFORE any resumable cursor exists): a
        // release is ALL-OR-NOTHING per execution — the loop runs to
        // exhaustion within this call, visiting the waiter list in
        // REGISTRATION order (the `waiting_on` vector's push order,
        // itself the blocked event's `depends_on` declaration order,
        // consecutively deduplicated — deterministic), and no
        // observable state exists between its iterations. A future
        // resumable drain cursor must therefore suspend ONLY at
        // execution boundaries — never inside a release loop — and
        // the class-separate counters
        // (`HousekeepingStats::waiter_visits` against
        // `release_decrements` + `release_unblocks`) are exactly the
        // surface that proves no partial release survives any
        // interruption: visits must equal decrements + unblocks +
        // not-blocked no-ops at every boundary.
        let mut released: u64 = 0;
        if let Some(waiters) = self.waiting_on.remove(&event.id.seq) {
            self.housekeeping_stats.waiter_visits += waiters.len() as u64;
            for waiter in waiters {
                match self.try_unblock(waiter) {
                    ReleaseAttempt::Decrement => {
                        self.housekeeping_stats.release_decrements += 1;
                        released += 1;
                    }
                    ReleaseAttempt::Unblocked => {
                        self.housekeeping_stats.release_unblocks += 1;
                        released += 1;
                    }
                    ReleaseAttempt::NotBlocked => {
                        // Charged as the visit it performed (T08
                        // §5.1): the arm is defensively unreachable
                        // through the public API (the lifecycle
                        // keeps registrations inside the blocked
                        // set), but an uncharged visit class is
                        // exactly the "observations do not bound
                        // work" shape — the charge identity
                        // `waiter_visits == decrements + unblocks +
                        // not_blocked` closes only with this arm
                        // counted.
                        self.housekeeping_stats.release_not_blocked += 1;
                        released += 1;
                    }
                }
            }
        }
        released
    }

    /// Whether `event` still has unexecuted dependencies — the hot-path
    /// emptiness question the drain and unblock paths ask. No
    /// allocation: both callers need only this boolean (plus, for
    /// suppressed diagnostics, a count) — never a collected Vec.
    /// Delegates to the free-function form over
    /// split borrows (the A08a in-place passes share it).
    fn has_unmet_dependencies(&self, event: &Event) -> bool {
        has_unmet_dependencies_with(&self.unfinished, self.next_seq, event)
    }

    /// The number of `event`'s unexecuted dependencies — only for the
    /// diagnostics at the blocked/unblocked sites, under the
    /// `would_log` guard.
    fn unmet_dependency_count(&self, event: &Event) -> usize {
        event
            .depends_on
            .iter()
            .filter(|id| !self.is_executed_seq(id.seq))
            .count()
    }

    /// Registers `dependent` on every currently-unexecuted dependency
    /// of a newly blocked `event` (deduplicated) — the fused unmet filter + waiter
    /// registration the drain, resume, and restore paths
    /// share. Allocation-free. Delegates to the
    /// free-function form over split borrows, and returns the
    /// registration count that seeds the derived remaining-dependency
    /// counter (B01 — see [`register_waiters_for_unmet_into`]). The
    /// registration count is also published observationally (CA-03:
    /// [`HousekeepingStats::dependency_registrations`] — the park's
    /// real bookkeeping fan-out, which the one-unit park charge
    /// does not scale with).
    fn register_waiters_for_unmet(&mut self, dependent: u64, event: &Event) -> u32 {
        let unfinished = &self.unfinished;
        let next_seq = self.next_seq;
        let registered =
            register_waiters_for_unmet_into(&mut self.waiting_on, dependent, event, |seq| {
                seq < next_seq && !unfinished.contains(&seq)
            });
        self.housekeeping_stats.dependency_registrations += u64::from(registered);
        registered
    }

    /// Attempts to release one waiter of a just-executed event,
    /// returning the attempt's class (CA-03: the release accounting
    /// counted separately — the charge model stays one housekeeping
    /// unit per Decrement/Unblocked attempt, B01's granularity with
    /// the successful unblock's queue push folded into its attempt,
    /// the granularity the design's healthy-ratio derivation
    /// dictates). O(1) through the derived remaining-dependency
    /// count: the count of UNIQUE unmet dependencies at park time,
    /// decremented once per executed prerequisite, is zero exactly
    /// when a full-list revalidation of the unmet dependencies would
    /// pass — equivalent by the registration dedup (repeated
    /// dependency ids register, and count, once) and by the
    /// lifecycle rule that a waiter's registrations exist only while
    /// it is blocked and the prerequisite unexecuted.
    fn try_unblock(&mut self, seq: u64) -> ReleaseAttempt {
        let Some(remaining) = self.remaining_deps.get_mut(&seq) else {
            // Not currently blocked — a defensive no-op (the
            // lifecycle keeps waiter lists inside the blocked set).
            return ReleaseAttempt::NotBlocked;
        };
        if *remaining > 1 {
            *remaining -= 1;
            return ReleaseAttempt::Decrement;
        }
        // The completing prerequisite resolves the waiter's last
        // unmet dependency: consume the counter, then unblock. Only
        // the completed prerequisite's waiter list was drained; the
        // zero count proves every other prerequisite's list was
        // consumed by its own execution.
        self.remaining_deps.remove(&seq);
        let Some(event) = self.blocked.remove(&seq) else {
            // The derived counter resolved without a blocked entry —
            // the lifecycle invariant says unreachable; charged as an
            // attempt exactly as before (the counter WAS consumed).
            return ReleaseAttempt::Decrement;
        };
        let due = event.schedule.due();
        // The watermark's blocked index follows the release (CORE-03):
        // the waiter leaves the blocked set for its lane.
        self.blocked_index.remove(&(due, seq));
        if self.diag.would_log(Level::Trace) {
            self.diag
                .log(Level::Trace, format!("unblocked {} (due {due})", event.id));
        }
        // The class-locality index follows the release (CA-08):
        // blocked membership leaves, queued membership arrives under
        // the event's own field (the queued-field==lane invariant).
        if let Some(index) = self.class_index.as_mut() {
            class_drop_blocked(index, event.class, seq);
            class_track_queued(index, event.class, event.field, due, seq);
        }
        match event.field {
            Field::Near => self.near_queue.push(Reverse(Pending::new(event))),
            Field::Far => self.far_queue.push(Reverse(Pending::new(event))),
        }
        ReleaseAttempt::Unblocked
    }

    fn has_any_work(&self) -> bool {
        !self.near_queue.is_empty() || !self.far_queue.is_empty() || !self.blocked.is_empty()
    }

    /// True while work exists that can eventually execute: queued events
    /// — the advancing clock reaches their dues, and executing them
    /// releases blocked dependents. A blocked-only graph whose unmet
    /// dependencies resolve to held obligations can make no progress
    /// (no execution can ever occur), so `run_to_completion` stops
    /// rather than burning its tick budget on motionless time (Batch 1
    /// review item C).
    fn has_progressible_work(&self) -> bool {
        !self.near_queue.is_empty() || !self.far_queue.is_empty()
    }
}

fn event_view(event: &Event, location: ObligationLocation) -> ObligationView<'_> {
    ObligationView {
        id: event.id,
        due: event.schedule.due(),
        schedule: event.schedule,
        class: event.class,
        payload: event.payload,
        field: event.field,
        depends_on: &event.depends_on,
        location,
    }
}

fn field_byte(field: Field) -> u8 {
    match field {
        Field::Near => 0,
        Field::Far => 1,
    }
}

fn fingerprint_schedule(fp: &mut Fingerprinter, schedule: &Schedule) {
    match schedule {
        Schedule::AtLogicalTime { due } => {
            fp.write_u8(0);
            fp.write_tick(*due);
        }
        Schedule::ExecutionRelative { origin, delay } => {
            fp.write_u8(1);
            fp.write_tick(*origin);
            fp.write_u64(*delay);
        }
    }
}

fn fingerprint_deps(fp: &mut Fingerprinter, event: &Event) {
    fp.write_usize(event.depends_on.len());
    for dep in &event.depends_on {
        fp.write_u64(dep.seq);
    }
}

// ------------------------------------------------------------ save/load
//
// Stage 5 Batch 1 (`docs/STAGE5-PERSISTENCE-ARCHITECTURE-PROPOSAL.md`
// §5.1/§5.2; the frozen layout lives in `docs/STAGE5-B1-WIRE-FORMAT.md`
// — both swept 2026-11-28, recoverable at `ba46501`):
// the full-fidelity reference encoding of authoritative spine state,
// fail-closed load-time integrity gates, and derived-state
// reconstruction.
//
// Authoritative on the wire: clock, `next_seq`, budget and reservation,
// every Stats counter, both lane queues (canonical `(due, seq)` order —
// heap layout is rebuild-dependent and invisible), the blocked set (seq
// order), the held set (seq order), and the full execution ledger
// (execution order). Derived — `known` (dense allocation), `executed`
// (the complement of unfinished), `waiting_on`, `held_index`,
// `max_executed_index`, `remaining_deps` (B01's derived
// remaining-dependency counts), class and group membership — is rebuilt from
// those canonical sources through the same code paths the live spine
// uses. Observational — `LaneReport`, `LaneTotals`, `SuspensionStats`,
// `RetentionStats`, `Diagnostics` — is not logical state: a restored
// spine resumes them at defaults, they never affect scheduling,
// accounting, or fingerprints, and the boundary is documented in the
// wire spec. The retention POLICY
// (A22-core) is driver configuration in the same never-serialized class:
// a restored spine resumes with no policy until re-configured, while
// compaction the policy already performed persists in the
// `spine-history/2` save form exactly as an explicit compaction would.

/// Minimum encoded size of one obligation entry (wire-format spec
/// §maxima): seq 8 + class 4 + field 1 + schedule kind 1 + due 8 +
/// payload 8 + dependency count 8.
const ENTRY_MIN_BYTES: u64 = 38;

/// Encoded size of one execution-record entry: seq 8 + class 4 + field
/// 1 + intended due 8 + executed tick 8 + schedule kind 1 + late flag
/// 1.
const RECORD_BYTES: u64 = 31;

/// Encoded size of one dependency identity (a bare seq).
const DEP_BYTES: u64 = 8;

impl<W: SaveWorld> Spine<W> {
    /// Encodes the complete save — header, spine section, world
    /// section — into `enc`, so a save can nest inside larger canonical
    /// streams (the revision objects of later batches). The outer
    /// domain and version select the representation: `sektor7/save/1`
    /// (the full-fidelity reference) for a `Full` history,
    /// `sektor7/save/2` (`spine-history/2`) for a compacted one — the
    /// forms reject one another at load, never silently reinterpreted.
    pub fn save(&self, enc: &mut Encoder) {
        if let Some(compacted) = &self.compacted {
            enc.write_str(SAVE_DOMAIN_V2);
            enc.write_u32(SAVE_FORMAT_VERSION_V2);
            self.save_spine_history_section(enc, compacted);
        } else {
            enc.write_str(SAVE_DOMAIN);
            enc.write_u32(SAVE_FORMAT_VERSION);
            self.save_spine_section(enc);
        }
        let mut world_enc = Encoder::new();
        self.world.save(&mut world_enc);
        enc.write_str(W::SAVE_DOMAIN);
        enc.write_bytes(&world_enc.into_bytes());
    }

    /// The complete save as standalone canonical bytes.
    pub fn save_bytes(&self) -> Vec<u8> {
        let mut enc = Encoder::new();
        self.save(&mut enc);
        enc.into_bytes()
    }

    /// Restores a spine from complete save bytes (fail-closed).
    ///
    /// The outer domain tag selects the representation —
    /// `sektor7/save/1` (full fidelity) or `sektor7/save/2`
    /// (`spine-history/2`) — and the forms reject one another by
    /// domain and version, never silently reinterpreted.
    ///
    /// Every §5.2 integrity gate is enforced with a typed
    /// [`SaveError`]: domain/schema match; the dense-allocation identity
    /// (`scheduled == next_seq`); conservation (`scheduled == executed +
    /// queued + blocked + held`, and its structural form `executed ==
    /// next_seq - unfinished`); the ledger-count identity; identity
    /// uniqueness and frontier bounds; clock coherence; dependency
    /// resolvability against `[0, next_seq)`; coherent blocked state.
    /// The `spine-history/2` form adds the ratified compacted gates:
    /// the count identity (`summarized + retained == executed`); a
    /// non-empty summary; the retained tail's disjointness, clock
    /// coherence, and order; the late-count bound; and the carried
    /// `max_executed_index`'s coherence (present, at-or-above the
    /// tail's maximum, at-or-below the clock). Corrupted input is
    /// rejected, never repaired — no best-effort reconstruction of
    /// unverified history.
    ///
    /// The clock is initialized from the verified save — the one
    /// sanctioned deviation from tick-zero construction, meaningful only
    /// after every gate above has passed (an incoherent save is rejected
    /// rather than time-traveled).
    pub fn restore(bytes: &[u8], diag: Diagnostics) -> Result<Spine<W>, SaveError> {
        let mut dec = Decoder::new(bytes);
        // The representation dispatch: the outer domain tag selects
        // full fidelity or the compacted form; each form's version and
        // spine-section domain are then checked exactly.
        let compacted_form = {
            let observed = dec.read_str(MAX_TAG_LEN, "domain-tag")?;
            match observed {
                SAVE_DOMAIN => false,
                SAVE_DOMAIN_V2 => true,
                other => {
                    return Err(SaveError::Domain {
                        expected: SAVE_DOMAIN,
                        observed: other.to_owned(),
                    });
                }
            }
        };
        let supported = if compacted_form {
            SAVE_FORMAT_VERSION_V2
        } else {
            SAVE_FORMAT_VERSION
        };
        let version = dec.read_u32()?;
        if version != supported {
            return Err(SaveError::Version {
                observed: version,
                supported,
            });
        }
        if compacted_form {
            dec.read_domain(SPINE_HISTORY_DOMAIN)?;
        } else {
            dec.read_domain(SPINE_DOMAIN)?;
        }
        let clock = dec.read_tick()?;
        let next_seq = dec.read_u64()?;
        let budget = dec.read_u32()?;
        let near_reserve = dec.read_u32()?;
        let stats = Stats {
            scheduled: dec.read_u64()?,
            executed: dec.read_u64()?,
            late_arrivals: dec.read_u64()?,
            late_executions: dec.read_u64()?,
            blocked_transitions: dec.read_u64()?,
            invalid_dropped: dec.read_u64()?,
            budget_exhausted_ticks: dec.read_u64()?,
        };

        // Configuration bounds. The live constructors normalize
        // (`budget >= 1`, `near_reserve <= budget`); a save holding
        // unnormalized values is corrupt, not quietly re-normalized.
        if budget == 0 {
            return Err(SaveError::Integrity("spine-save/budget-zero"));
        }
        if near_reserve > budget {
            return Err(SaveError::Integrity("spine-save/reserve-exceeds-budget"));
        }

        let near = read_lane(&mut dec, "spine-save/near", Field::Near)?;
        let far = read_lane(&mut dec, "spine-save/far", Field::Far)?;
        let blocked = read_seq_section(&mut dec, "spine-save/blocked")?;
        let held = read_seq_section(&mut dec, "spine-save/held")?;
        // The history payload: the full ledger, or the compacted
        // form's fields — the carried derived max, the authenticated
        // prefix summary, the cumulative summarized count, and the
        // retained tail in the full form's per-record encoding.
        let payload = if compacted_form {
            let max_executed_index = match dec.read_u8()? {
                0 => None,
                1 => Some(dec.read_tick()?),
                discriminant => {
                    return Err(SaveError::Enum {
                        section: "spine-history/max-present",
                        discriminant: u64::from(discriminant),
                    });
                }
            };
            let summary_bytes = dec.read_bytes(32, "spine-history/summary")?;
            if summary_bytes.len() != 32 {
                return Err(SaveError::Integrity("spine-history/summary-length"));
            }
            let mut prefix_summary = [0u8; 32];
            prefix_summary.copy_from_slice(summary_bytes);
            let summarized_records = dec.read_u64()?;
            let tail = read_ledger_section(&mut dec, "spine-history/tail")?;
            HistoryPayload::Compacted {
                max_executed_index,
                prefix_summary,
                summarized_records,
                tail,
            }
        } else {
            HistoryPayload::Full {
                ledger: read_ledger_section(&mut dec, "spine-save/ledger")?,
            }
        };

        // ---- integrity gates -----------------------------------------

        // Identity uniqueness across every unfinished structure, frontier
        // bounds, and dependency resolvability: dense allocation issues
        // exactly `[0, next_seq)`, so every identity lives below the
        // frontier, appears at most once anywhere, and every dependency
        // references the same range (the live `known` gate).
        let mut unfinished = Unfinished::default();
        for event in near.iter().chain(far.iter()).chain(&blocked).chain(&held) {
            let seq = event.id.seq;
            if seq >= next_seq {
                return Err(SaveError::Integrity("spine-save/frontier"));
            }
            if !unfinished.insert(seq) {
                return Err(SaveError::Duplicate {
                    section: "spine-save/identities",
                    seq,
                });
            }
            for dep in &event.depends_on {
                if dep.seq >= next_seq {
                    return Err(SaveError::Integrity("spine-save/dependency-frontier"));
                }
            }
        }

        // Dense allocation: `scheduled` counts every issued identity.
        if stats.scheduled != next_seq {
            return Err(SaveError::Integrity("spine-save/dense-allocation"));
        }

        // Structural conservation: allocation is dense and
        // cancellation-free, so `executed == next_seq - unfinished`
        // exactly — the derivation the complement rebuild below rests
        // on, and the no-cancellation invariant in one check.
        let unfinished_count =
            u64::try_from(unfinished.len()).expect("counts are bounded by the input length");
        let executed_derived =
            next_seq
                .checked_sub(unfinished_count)
                .ok_or(SaveError::Overflow {
                    section: "spine-save/conservation",
                })?;
        if stats.executed != executed_derived {
            return Err(SaveError::Integrity("spine-save/structural-conservation"));
        }

        // The §5.2 conservation identity in its stated form, each
        // section counted once: `scheduled == executed + queued +
        // blocked + held`. (Algebraically implied by dense allocation
        // plus the structural gate above — kept as the named gate the
        // spec states, with checked arithmetic guarding the sums.)
        let queued =
            u64::try_from(near.len() + far.len()).expect("counts are bounded by the input length");
        let blocked_count =
            u64::try_from(blocked.len()).expect("counts are bounded by the input length");
        let held_count = u64::try_from(held.len()).expect("counts are bounded by the input length");
        let conserved = stats
            .executed
            .checked_add(queued)
            .and_then(|sum| sum.checked_add(blocked_count))
            .and_then(|sum| sum.checked_add(held_count))
            .ok_or(SaveError::Overflow {
                section: "spine-save/conservation",
            })?;
        if stats.scheduled != conserved {
            return Err(SaveError::Integrity("spine-save/conservation"));
        }

        // The history payload's own gates. The per-record checks are
        // shared between the forms — frontier bounds, disjointness
        // from unfinished work, per-record clock coherence with the
        // encoded lateness flag, and chronological order — applied to
        // whichever records the form retains.
        let (ledger, compacted, max_carried) = match payload {
            HistoryPayload::Full { ledger } => {
                if stats.executed != ledger.len() as u64 {
                    return Err(SaveError::Integrity("spine-save/ledger-count"));
                }
                check_record_section(&ledger, &unfinished, next_seq, clock)?;
                // The authoritative ledger reconciles the statistic
                // exactly: the live spine increments
                // `late_executions` precisely when it appends a
                // record carrying the lateness flag, so the two
                // counts can never legitimately disagree.
                if stats.late_executions != count_late(&ledger) {
                    return Err(SaveError::Integrity("spine-save/late-execution-count"));
                }
                (ledger, None, None)
            }
            HistoryPayload::Compacted {
                max_executed_index,
                prefix_summary,
                summarized_records,
                tail,
            } => {
                // An explicit compaction summarizes at least one
                // record — the full and compacted forms stay honestly
                // disjoint.
                if summarized_records == 0 {
                    return Err(SaveError::Integrity("spine-history/empty-summary"));
                }
                // The compacted count identity.
                let retained =
                    u64::try_from(tail.len()).expect("counts are bounded by the input length");
                let counted =
                    summarized_records
                        .checked_add(retained)
                        .ok_or(SaveError::Overflow {
                            section: "spine-history/count-identity",
                        })?;
                if counted != stats.executed {
                    return Err(SaveError::Integrity("spine-history/count-identity"));
                }
                check_record_section(&tail, &unfinished, next_seq, clock)?;
                // The late-count bound (equality is the full form's
                // gate — the summarized records may include late
                // ones, so the retained tail's late count is a lower
                // bound on the statistic).
                if stats.late_executions < count_late(&tail) {
                    return Err(SaveError::Integrity("spine-history/late-count-bound"));
                }
                // The carried max: required (a compacted history
                // executed at least one record), at-or-above the
                // retained tail's maximum intended due, at-or-below
                // the clock.
                let Some(max) = max_executed_index else {
                    return Err(SaveError::Integrity("spine-history/max-required"));
                };
                if let Some(tail_max) = tail.iter().map(|record| record.intended_due).max()
                    && tail_max > max
                {
                    return Err(SaveError::Integrity("spine-history/max-below-tail"));
                }
                if max > clock {
                    return Err(SaveError::Integrity("spine-history/max-clock-coherence"));
                }
                (
                    tail,
                    Some(CompactedHistory {
                        summarized_records,
                        prefix_summary,
                    }),
                    max_executed_index,
                )
            }
        };

        // Counter bounds, each structurally implied by live behavior:
        // late executions are counted per executed event, late arrivals
        // per scheduled event, blocked transitions at most once per
        // obligation, and a tick is budget-exhausted at most once.
        if stats.late_executions > stats.executed
            || stats.late_arrivals > stats.scheduled
            || stats.blocked_transitions > stats.scheduled
            || stats.budget_exhausted_ticks > clock.as_u64()
        {
            return Err(SaveError::Integrity("spine-save/counter-bounds"));
        }

        // ---- world section -------------------------------------------

        dec.read_domain(W::SAVE_DOMAIN)?;
        let world_bytes = dec.read_bytes(MAX_BYTE_LEN, "spine-save/world")?;
        let mut world_dec = Decoder::new(world_bytes);
        let world = W::restore(&mut world_dec)?;
        world_dec.finish()?;
        dec.finish()?;

        // ---- derived-state reconstruction -----------------------------

        // `known` is the dense allocation range (a bounds check);
        // `executed` is the complement of unfinished — both exact by
        // the gates above, so the unfinished index the gates built IS
        // the live membership structure (the E3 representation: no
        // per-identity sets are materialized, so a restored spine's
        // memory scales with live work, never with lifetime
        // executions).

        let mut spine = Spine {
            clock,
            next_seq,
            // Load plain heaps first, then rebuild any grouped memberships.
            near_queue: LaneQueue::default(),
            far_queue: LaneQueue::default(),
            blocked: BTreeMap::new(),
            // Wire-invisible (the `held_index` discipline): the
            // blocked (due, seq) index rebuilds below, from the
            // canonical map the blocked section just rebuilt.
            blocked_index: BTreeSet::new(),
            waiting_on: BTreeMap::new(),
            remaining_deps: HashMap::with_capacity_and_hasher(
                REMAINING_DEPS_RESERVE,
                RemainingDepsHasherBuilder,
            ),
            unfinished,
            ledger,
            // The logical head always rebuilds tight (T07 §7): the
            // wire encodes the live tail only, so a restored spine
            // carries no dead prefix.
            head: 0,
            compacted,
            max_executed_index: None,
            world,
            budget,
            near_reserve,
            stats,
            diag,
            last_report: LaneReport::default(),
            lane_totals: LaneTotals::default(),
            held: BTreeMap::new(),
            held_index: BTreeSet::new(),
            suspension: SuspensionStats::default(),
            retention: None,
            retention_eligibility: None,
            retention_stats: RetentionStats::default(),
            housekeeping_stats: HousekeepingStats::default(),
            backlog_at_break_near: 0,
            backlog_at_break_far: 0,
            scratch_follow_ups: Vec::new(),
            // Both indexes are derived from the canonical obligations.
            class_index: None,
            transition_groups: BTreeMap::new(),
            // The derived declared-fan-in counts rebuild below, from
            // the canonical specs of every unfinished obligation (the
            // `remaining_deps` rebuild's precedent) — wire-invisible
            // by construction, and pre-reserved so the rebuild itself
            // allocates no more than the entry count needs.
            declared_fan_in: HashMap::with_capacity_and_hasher(
                DECLARED_FAN_IN_RESERVE,
                RemainingDepsHasherBuilder,
            ),
            // The admission bounds reset to the defaults (the
            // retention-policy precedent: configuration never rides
            // the wire; the driver re-configures after restore).
            admission: HousekeepingAdmission::default(),
        };

        // Queues: heap layout is rebuild-order-dependent and invisible —
        // every observable behavior (pop order, fingerprints) derives
        // from the canonical `(due, seq)` keys (the
        // `suspend_from_queue` argument).
        for event in near {
            spine.near_queue.push(Reverse(Pending::new(event)));
        }
        for event in far {
            spine.far_queue.push(Reverse(Pending::new(event)));
        }

        // Blocked obligations and their waiter registrations, through
        // the live code paths (`has_unmet_dependencies` against the
        // rebuilt executed set, `register_waiters_for_unmet` with its
        // dedup) — identical structures by construction, including
        // the derived remaining-dependency counts (B01): each entry
        // is the registration pass's unique-unmet count, the same
        // integer the live park path would have computed, so the
        // restored spine's release path decrements from the identical
        // starting point. A blocked
        // obligation without unmet dependencies is not a live state
        // (the release path would have returned it to its queue):
        // rejected, not repaired. Waiter-vec order may differ from the
        // original registration history; it is behaviorally invisible
        // (queues are `(due, seq)`-keyed and no fingerprint hashes
        // `waiting_on`) — proven so by the continuation-invisibility
        // tests.
        for event in blocked {
            let seq = event.id.seq;
            if !spine.has_unmet_dependencies(&event) {
                return Err(SaveError::Integrity(
                    "spine-save/blocked-without-unmet-deps",
                ));
            }
            let remaining = spine.register_waiters_for_unmet(seq, &event);
            spine.remaining_deps.insert(seq, remaining);
            // The derived (due, seq) index rebuilds with the map (the
            // `held_index` rebuild directly below — wire-invisible).
            spine.blocked_index.insert((event.schedule.due(), seq));
            spine.blocked.insert(seq, event);
        }

        // Held obligations and the incrementally maintained
        // `(due, seq)` index.
        for event in held {
            let pending = Pending::new(event);
            spine.held_index.insert((pending.due, pending.seq));
            spine.held.insert(pending.seq, pending);
        }

        // The derived declared-fan-in counts (T08 §4.2, site 4):
        // rebuilt from the canonical specs of every unfinished
        // obligation — queued, blocked, and held — the same pure
        // function the live admission path maintains (the
        // `remaining_deps` precedent). Restore is fail-closed on
        // corruption, never on config: the rebuild is faithful to
        // canonical state and does NOT enforce the caps (a pre-cap
        // save with a >F waiter list is admitted as-is; its legacy
        // atomic release performs once, bounded by the saved graph's
        // actual fan-in — the documented restore contract).
        let unfinished = &spine.unfinished;
        let next_seq = spine.next_seq;
        rebuild_declared_fan_in(
            &mut spine.declared_fan_in,
            spine
                .near_queue
                .iter()
                .map(|Reverse(pending)| &pending.event)
                .chain(
                    spine
                        .far_queue
                        .iter()
                        .map(|Reverse(pending)| &pending.event),
                )
                .chain(spine.blocked.values())
                .chain(spine.held.values().map(|pending| &pending.event)),
            unfinished,
            next_seq,
        );

        spine.rebuild_transition_groups();
        // The derived max-intended-due index: recomputed from the
        // canonical ledger on the full path (value-identical to the
        // incrementally maintained index by construction); carried
        // from the compacted save on the spine-history/2 path (the
        // pre-cut records are summarized — the writer-computed value,
        // gated above against the retained tail and the clock).
        spine.max_executed_index = match max_carried {
            Some(carried) => Some(carried),
            None => spine.ledger.iter().map(|record| record.intended_due).max(),
        };

        Ok(spine)
    }

    fn save_spine_section(&self, enc: &mut Encoder) {
        enc.write_str(SPINE_DOMAIN);
        enc.write_tick(self.clock);
        enc.write_u64(self.next_seq);
        enc.write_u32(self.budget);
        enc.write_u32(self.near_reserve);
        enc.write_u64(self.stats.scheduled);
        enc.write_u64(self.stats.executed);
        enc.write_u64(self.stats.late_arrivals);
        enc.write_u64(self.stats.late_executions);
        enc.write_u64(self.stats.blocked_transitions);
        enc.write_u64(self.stats.invalid_dropped);
        enc.write_u64(self.stats.budget_exhausted_ticks);
        for queue in [&self.near_queue, &self.far_queue] {
            // Canonical `(due, seq)` order — heap layout is
            // rebuild-dependent and never observable.
            let mut lane: Vec<&Pending> = queue.iter().map(|item| &item.0).collect();
            lane.sort_by_key(|pending| (pending.due, pending.seq));
            enc.write_count(lane.len());
            for pending in lane {
                write_event_entry(enc, &pending.event);
            }
        }
        enc.write_count(self.blocked.len());
        for event in self.blocked.values() {
            write_event_entry(enc, event);
        }
        enc.write_count(self.held.len());
        for pending in self.held.values() {
            write_event_entry(enc, &pending.event);
        }
        enc.write_count(self.ledger.len());
        for record in &self.ledger {
            write_record_entry(enc, record);
        }
    }

    /// The compacted spine section (`spine-history/2`): the
    /// authoritative active state in the full section's exact encoding
    /// (clock through held), then the compacted-history fields — the
    /// CARRIED derived max (the pre-cut records are summarized, so the
    /// load cannot derive it from the tail alone), the authenticated
    /// prefix summary, the cumulative summarized count, and the
    /// retained tail in the full form's per-record encoding.
    fn save_spine_history_section(&self, enc: &mut Encoder, compacted: &CompactedHistory) {
        enc.write_str(SPINE_HISTORY_DOMAIN);
        enc.write_tick(self.clock);
        enc.write_u64(self.next_seq);
        enc.write_u32(self.budget);
        enc.write_u32(self.near_reserve);
        enc.write_u64(self.stats.scheduled);
        enc.write_u64(self.stats.executed);
        enc.write_u64(self.stats.late_arrivals);
        enc.write_u64(self.stats.late_executions);
        enc.write_u64(self.stats.blocked_transitions);
        enc.write_u64(self.stats.invalid_dropped);
        enc.write_u64(self.stats.budget_exhausted_ticks);
        for queue in [&self.near_queue, &self.far_queue] {
            // Canonical `(due, seq)` order — heap layout is
            // rebuild-dependent and never observable.
            let mut lane: Vec<&Pending> = queue.iter().map(|item| &item.0).collect();
            lane.sort_by_key(|pending| (pending.due, pending.seq));
            enc.write_count(lane.len());
            for pending in lane {
                write_event_entry(enc, &pending.event);
            }
        }
        enc.write_count(self.blocked.len());
        for event in self.blocked.values() {
            write_event_entry(enc, event);
        }
        enc.write_count(self.held.len());
        for pending in self.held.values() {
            write_event_entry(enc, &pending.event);
        }
        enc.write_u8(u8::from(self.max_executed_index.is_some()));
        if let Some(max) = self.max_executed_index {
            enc.write_tick(max);
        }
        enc.write_bytes(&compacted.prefix_summary);
        enc.write_u64(compacted.summarized_records);
        // The v2 section encodes the LIVE tail only (T07 §7): the
        // dead prefix is pure physical slack, never serialized — a
        // live spine with a dead prefix and its restored tight image
        // encode identical bytes.
        enc.write_count(self.ledger.len() - self.head);
        for record in &self.ledger[self.head..] {
            write_record_entry(enc, record);
        }
    }
}

fn write_event_entry(enc: &mut Encoder, event: &Event) {
    enc.write_u64(event.id.seq);
    enc.write_u32(u32::from(event.class.0));
    enc.write_u8(field_byte(event.field));
    match event.schedule {
        Schedule::AtLogicalTime { due } => {
            enc.write_u8(0);
            enc.write_tick(due);
        }
        Schedule::ExecutionRelative { origin, delay } => {
            enc.write_u8(1);
            enc.write_tick(origin);
            enc.write_u64(delay);
        }
    }
    enc.write_u64(event.payload);
    enc.write_count(event.depends_on.len());
    for dep in &event.depends_on {
        enc.write_u64(dep.seq);
    }
}

fn write_record_entry(enc: &mut Encoder, record: &ExecutionRecord) {
    enc.write_u64(record.id.seq);
    enc.write_u32(u32::from(record.class.0));
    enc.write_u8(field_byte(record.field));
    enc.write_tick(record.intended_due);
    enc.write_tick(record.executed_tick);
    enc.write_u8(match record.schedule_kind {
        ScheduleKind::AtLogicalTime => 0,
        ScheduleKind::ExecutionRelative => 1,
    });
    enc.write_u8(u8::from(record.late));
}

fn read_event_entry(dec: &mut Decoder, section: &'static str) -> Result<Event, SaveError> {
    let seq = dec.read_u64()?;
    let wide_class = dec.read_u32()?;
    let class = u16::try_from(wide_class).map_err(|_| SaveError::Limit {
        section,
        kind: "class",
        value: u64::from(wide_class),
        max: u64::from(u16::MAX),
    })?;
    let field = read_field(dec, section)?;
    let schedule = read_schedule(dec, section)?;
    let payload = dec.read_u64()?;
    let dep_count = dec.read_count(MAX_COLLECTION_COUNT, section, "dependency-count")?;
    if dep_count > dec.remaining() as u64 / DEP_BYTES {
        return Err(SaveError::Limit {
            section,
            kind: "dependency-count",
            value: dep_count,
            max: dec.remaining() as u64 / DEP_BYTES,
        });
    }
    let mut depends_on = Vec::with_capacity(dep_count as usize);
    for _ in 0..dep_count {
        depends_on.push(EventId {
            seq: dec.read_u64()?,
        });
    }
    Ok(Event {
        id: EventId { seq },
        class: EventClass::new(class),
        schedule,
        payload,
        field,
        depends_on,
    })
}

fn read_field(dec: &mut Decoder, section: &'static str) -> Result<Field, SaveError> {
    match dec.read_u8()? {
        0 => Ok(Field::Near),
        1 => Ok(Field::Far),
        discriminant => Err(SaveError::Enum {
            section,
            discriminant: u64::from(discriminant),
        }),
    }
}

fn read_schedule(dec: &mut Decoder, section: &'static str) -> Result<Schedule, SaveError> {
    match dec.read_u8()? {
        0 => Ok(Schedule::AtLogicalTime {
            due: dec.read_tick()?,
        }),
        1 => Ok(Schedule::ExecutionRelative {
            origin: dec.read_tick()?,
            delay: dec.read_u64()?,
        }),
        discriminant => Err(SaveError::Enum {
            section,
            discriminant: u64::from(discriminant),
        }),
    }
}

fn read_schedule_kind(dec: &mut Decoder, section: &'static str) -> Result<ScheduleKind, SaveError> {
    match dec.read_u8()? {
        0 => Ok(ScheduleKind::AtLogicalTime),
        1 => Ok(ScheduleKind::ExecutionRelative),
        discriminant => Err(SaveError::Enum {
            section,
            discriminant: u64::from(discriminant),
        }),
    }
}

fn read_late(dec: &mut Decoder, section: &'static str) -> Result<bool, SaveError> {
    match dec.read_u8()? {
        0 => Ok(false),
        1 => Ok(true),
        discriminant => Err(SaveError::Enum {
            section,
            discriminant: u64::from(discriminant),
        }),
    }
}

/// Reads a lane section: entries in canonical `(due, seq)` order with
/// unique identities and the lane's own field on every entry — the
/// live spine routes each obligation to the queue matching its field,
/// so a serialized disagreement is not a live state and is rejected,
/// never silently re-laned. Duplicates or disorder are integrity
/// failures, never repaired.
fn read_lane(
    dec: &mut Decoder,
    section: &'static str,
    lane: Field,
) -> Result<Vec<Event>, SaveError> {
    let count = dec.read_count(MAX_COLLECTION_COUNT, section, "entry-count")?;
    if count > dec.remaining() as u64 / ENTRY_MIN_BYTES {
        return Err(SaveError::Limit {
            section,
            kind: "entry-count",
            value: count,
            max: dec.remaining() as u64 / ENTRY_MIN_BYTES,
        });
    }
    let mut events = Vec::with_capacity(count as usize);
    let mut seen = BTreeSet::new();
    let mut prev: Option<(u64, u64)> = None;
    for _ in 0..count {
        let event = read_event_entry(dec, section)?;
        if event.field != lane {
            return Err(SaveError::Integrity("spine-save/lane-field-coherence"));
        }
        let key = (event.schedule.due().as_u64(), event.id.seq);
        if let Some(prior) = prev
            && key <= prior
        {
            return Err(SaveError::Order { section });
        }
        if !seen.insert(event.id.seq) {
            return Err(SaveError::Duplicate {
                section,
                seq: event.id.seq,
            });
        }
        prev = Some(key);
        events.push(event);
    }
    Ok(events)
}

/// Reads a seq-ordered section (blocked or held): strictly ascending
/// identities — the BTreeMap canonical order.
fn read_seq_section(dec: &mut Decoder, section: &'static str) -> Result<Vec<Event>, SaveError> {
    let count = dec.read_count(MAX_COLLECTION_COUNT, section, "entry-count")?;
    if count > dec.remaining() as u64 / ENTRY_MIN_BYTES {
        return Err(SaveError::Limit {
            section,
            kind: "entry-count",
            value: count,
            max: dec.remaining() as u64 / ENTRY_MIN_BYTES,
        });
    }
    let mut events = Vec::with_capacity(count as usize);
    let mut prev_seq: Option<u64> = None;
    for _ in 0..count {
        let event = read_event_entry(dec, section)?;
        if let Some(prior) = prev_seq {
            if event.id.seq == prior {
                return Err(SaveError::Duplicate {
                    section,
                    seq: prior,
                });
            }
            if event.id.seq < prior {
                return Err(SaveError::Order { section });
            }
        }
        prev_seq = Some(event.id.seq);
        events.push(event);
    }
    Ok(events)
}

/// Reads a ledger-form section (the full ledger, or the compacted
/// form's retained tail): the authoritative execution order (append
/// order), with unique identities.
fn read_ledger_section(
    dec: &mut Decoder,
    section: &'static str,
) -> Result<Vec<ExecutionRecord>, SaveError> {
    let count = dec.read_count(MAX_COLLECTION_COUNT, section, "entry-count")?;
    if count > dec.remaining() as u64 / RECORD_BYTES {
        return Err(SaveError::Limit {
            section,
            kind: "entry-count",
            value: count,
            max: dec.remaining() as u64 / RECORD_BYTES,
        });
    }
    let mut records = Vec::with_capacity(count as usize);
    let mut seen = BTreeSet::new();
    for _ in 0..count {
        let seq = dec.read_u64()?;
        let wide_class = dec.read_u32()?;
        let class = u16::try_from(wide_class).map_err(|_| SaveError::Limit {
            section,
            kind: "class",
            value: u64::from(wide_class),
            max: u64::from(u16::MAX),
        })?;
        let field = read_field(dec, section)?;
        let intended_due = dec.read_tick()?;
        let executed_tick = dec.read_tick()?;
        let schedule_kind = read_schedule_kind(dec, section)?;
        let late = read_late(dec, section)?;
        if !seen.insert(seq) {
            return Err(SaveError::Duplicate { section, seq });
        }
        records.push(ExecutionRecord {
            id: EventId { seq },
            class: EventClass::new(class),
            field,
            intended_due,
            executed_tick,
            schedule_kind,
            late,
        });
    }
    Ok(records)
}

/// The history payload [`Spine::restore`] read: the full ledger, or
/// the compacted form's fields.
enum HistoryPayload {
    Full {
        ledger: Vec<ExecutionRecord>,
    },
    Compacted {
        max_executed_index: Option<Tick>,
        prefix_summary: [u8; 32],
        summarized_records: u64,
        tail: Vec<ExecutionRecord>,
    },
}

/// The per-record ledger checks shared by both history forms:
/// frontier bounds, disjointness from unfinished work, per-record
/// clock coherence with the encoded lateness flag, and chronological
/// order (live execution appends within nondecreasing campaign ticks
/// — one clock advance per tick, every execution of that tick at it —
/// so a regressing `executed_tick` is not a live state).
fn check_record_section(
    records: &[ExecutionRecord],
    unfinished: &Unfinished,
    next_seq: u64,
    clock: Tick,
) -> Result<(), SaveError> {
    let mut prev_executed_tick: Option<u64> = None;
    for record in records {
        let seq = record.id.seq;
        if seq >= next_seq {
            return Err(SaveError::Integrity("spine-save/frontier"));
        }
        if unfinished.contains(&seq) {
            return Err(SaveError::Integrity(
                "spine-save/ledger-overlaps-unfinished",
            ));
        }
        if record.intended_due > record.executed_tick
            || record.executed_tick > clock
            || record.late != (record.executed_tick > record.intended_due)
        {
            return Err(SaveError::Integrity("spine-save/clock-coherence"));
        }
        if let Some(prior) = prev_executed_tick
            && record.executed_tick.as_u64() < prior
        {
            return Err(SaveError::Integrity("spine-save/ledger-order"));
        }
        prev_executed_tick = Some(record.executed_tick.as_u64());
    }
    Ok(())
}

fn count_late(records: &[ExecutionRecord]) -> u64 {
    u64::try_from(records.iter().filter(|record| record.late).count())
        .expect("counts are bounded by the input length")
}

/// The fixed-width canonical record bytes — the exact 31 bytes
/// [`write_record_entry`] emits (pinned equal by test) — hashed into
/// the authenticated prefix-summary chain. Fixed-width by
/// construction: seq 8 + class 4 + field 1 + intended due 8 +
/// executed tick 8 + schedule kind 1 + late flag 1.
fn record_wire_bytes(record: &ExecutionRecord) -> [u8; 31] {
    let mut bytes = [0u8; 31];
    bytes[0..8].copy_from_slice(&record.id.seq.to_le_bytes());
    bytes[8..12].copy_from_slice(&u32::from(record.class.0).to_le_bytes());
    bytes[12] = field_byte(record.field);
    bytes[13..21].copy_from_slice(&record.intended_due.as_u64().to_le_bytes());
    bytes[21..29].copy_from_slice(&record.executed_tick.as_u64().to_le_bytes());
    bytes[29] = match record.schedule_kind {
        ScheduleKind::AtLogicalTime => 0,
        ScheduleKind::ExecutionRelative => 1,
    };
    bytes[30] = u8::from(record.late);
    bytes
}

#[cfg(test)]
mod tests;
