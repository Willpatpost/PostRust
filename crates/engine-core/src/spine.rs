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
//! Other worlds retain the plain lane until an indexed operation.
//! [`Spine::prepare_ordered_lane`] can order its initial contents once
//! outside the tick. Arbitrary arrivals still have a heap fallback.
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

mod classes;
mod codec;
mod fingerprints;
mod history;
mod lane;
mod ordered;
mod suspension;
mod unfinished;

use crate::clock::Tick;
use crate::diag::{Diagnostics, Level};
use crate::event::{Event, EventClass, EventId, EventSpec, ExecutionRecord, Field, Schedule};
use crate::fingerprint::Fingerprinter;
use classes::{
    ClassIndex, class_drop_blocked, class_drop_queued, class_track_blocked, class_track_held,
    class_track_queued,
};
pub use history::{
    AdministrativeCompaction, CompactionError, ConsequenceFreedom, HistoryKind, RetentionAckError,
    RetentionConsumerId, RetentionPolicy, RetentionRegisterError, RetentionStats,
};
use history::{CompactedHistory, RetentionEligibility};
use lane::LaneQueue;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasher, Hasher};
use std::num::NonZeroU32;
use unfinished::Unfinished;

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

    /// Observational housekeeping-work counters (never fingerprinted,
    /// never serialized; see [`HousekeepingStats`] — the CA-03
    /// class-separate publication of the drain's bookkeeping).
    pub fn housekeeping_stats(&self) -> HousekeepingStats {
        self.housekeeping_stats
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

#[cfg(test)]
mod tests;
