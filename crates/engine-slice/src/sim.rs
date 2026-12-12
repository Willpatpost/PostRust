//! Stage 3 fixed-timestep simulation driver — application-level policy
//! (Stage 3 authorization §1). Monotonic real time decides **when**
//! simulation ticks are due; logical state ever sees only fixed ticks:
//! wall-clock timestamps never reach authoritative calculations. Render
//! cadence stays fully independent of simulation cadence.

use std::num::NonZeroU64;
use std::time::Duration;

use engine_core::spine::{ConsequenceFreedom, RetentionPolicy};
use engine_core::{PresenceSample, Spine, Tick};

use crate::math::ExactWindowStats;
use crate::npc::{NpcConfig, NpcWorld, install_initial_schedules};
use crate::region::{PresenceScenario, RegionConfig, RegionDirector};

/// The per-tick history window (E12): each history retains the most
/// recent 600 samples — the bound the Vec+drain form held. The ring
/// form overwrites in place (no per-tick shift); the statistics are
/// identical to the existing nearest-rank definition (pinned by the
/// differential tests).
pub const TICK_HISTORY_WINDOW: usize = 600;

/// Default simulation tick rate for the Stage 3 NPC scheduling
/// demonstration: 10 Hz. This is a *demo default, not an engine-wide
/// rate* (reviewer clarification 2) — E-10's synchrony results inform
/// event-budget sizing, not the universal simulation frequency, and
/// future latency-sensitive systems (physics, player movement, combat)
/// will choose their own rates. Configurable in [`SimConfig`].
pub const DEFAULT_TICK_RATE_HZ: u32 = 10;

/// Default per-tick budget: sized to the workload's sustainable average
/// with cluster headroom (E-10: budgets are sized to cluster peaks, not
/// average rates). With 1,000 NPCs at period 6: near demand ≈ 42/tick
/// (250 near-region NPCs) against a 60 reservation, far demand ≈ 125
/// against 140 nonreserved — sustainable, with the seeded jitter
/// spreading synchrony clusters.
pub const DEFAULT_BUDGET: u32 = 200;
/// Default near-lane reservation at the default budget. For reduced
/// budgets the default scales proportionally — see
/// [`SimConfig::effective_near_reserve`] — so a smaller budget never
/// degenerates into a near-only lane split (corrective finding C).
pub const DEFAULT_NEAR_RESERVE: u32 = 60;

/// The execution-history requirement, chosen AT COMPOSITION (SIM-03,
/// the project-review simulation audit): the audit measured the
/// default NPC driver retaining every execution for the window's
/// whole lifetime (14,923 records at 100 ticks, 45,717 at 300,
/// 91,856 at 600 — 2.8 MiB of initialized ledger entries in one
/// simulated minute, linear forever). The fix is this choice: a live
/// world owned for a whole session arms the engine's EXISTING
/// bounded retention cadence; a short reference run keeps full
/// history (the digest-pinned `--sim` reports, the measurement
/// harnesses, the determinism batteries — the default).
///
/// The arming is the A22-core/T07 Class-1 capability
/// ([`ConsequenceFreedom::permanently_free`]): the composition's
/// consumer inventory (see `tests/history_retention.rs`) holds that
/// once the exit summary reads the compact-aware fingerprint
/// domains, NOTHING in the `SimDriver` composition reads a verbatim
/// execution record — the engine's own authority structures
/// (`next_seq`, the `unfinished` complement, the
/// `max_executed_due`/`processed_through` indexes) carry everything
/// the gameplay and the overlay need, and the world's handlers fold
/// their state themselves. A composition that DOES still read an
/// execution record (a consequence lane, an evidence collector)
/// must instead arm the per-consumer frontier
/// (`Spine::arm_retention_frontier`) and acknowledge only completed
/// work — never this class.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HistoryRequirement {
    /// Full retention: every execution record for the driver's whole
    /// lifetime — the DEFAULT (the no-silent-default rule: a spine
    /// constructed without a policy never auto-compacts). Short
    /// reference runs and any verbatim-record consumer use this.
    #[default]
    Full,
    /// Bounded retention through the engine's existing policy: the
    /// spine arms [`RetentionPolicy`] at construction, and the
    /// tick-boundary cadence summarizes execution records past the
    /// verbatim tail window into the authenticated SHA-256 prefix
    /// summary (the `spine-history/2` representation; the
    /// compact-aware fingerprint domains read it).
    Bounded {
        /// The guaranteed verbatim tail window, in records.
        retain: NonZeroU64,
        /// The per-invocation compaction chunk (the SHA-256 work
        /// bound and the hysteresis band above `retain`).
        chunk: NonZeroU64,
    },
}

impl HistoryRequirement {
    /// The live world's bounded policy, derived from the per-tick
    /// execution budget (SIM-03): the verbatim tail window and the
    /// compaction chunk are both `max(budget, 4,096)` — never below
    /// the P2 design's chunk guidance (the ≤ 4,096 SHA-256 work
    /// bound) and never below the budget (the resident bound's
    /// configuration rule: `chunk` must at least match the sustained
    /// per-tick execution count, which the budget bounds), so the
    /// documented resident bound `retain + chunk` is
    /// `2 × max(budget, 4,096)` records — 8,192 records ≈ 256 KiB at
    /// the default 200 budget, against the unbounded ~5.5 M records
    /// (≈ 176 MiB) an hour at 10 Hz would otherwise retain.
    pub fn live_world(budget: u32) -> Self {
        let window = u64::from(budget.max(1)).max(4_096);
        HistoryRequirement::Bounded {
            retain: NonZeroU64::new(window).expect("the window is positive by construction"),
            chunk: NonZeroU64::new(window).expect("the window is positive by construction"),
        }
    }

    /// The engine policy this requirement arms, when bounded.
    pub fn policy(&self) -> Option<RetentionPolicy> {
        match *self {
            HistoryRequirement::Full => None,
            HistoryRequirement::Bounded { retain, chunk } => {
                Some(RetentionPolicy::new(retain, chunk))
            }
        }
    }
}

/// Simulation driver configuration — policy values, all configurable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimConfig {
    pub tick_rate_hz: u32,
    pub budget: u32,
    /// Near-lane reservation request. `None` (the default) selects the
    /// documented default, which scales down proportionally when the
    /// budget is reduced (preserving the 60/200 near share); an
    /// explicit value is honored as given, clamped to the budget.
    pub near_reserve: Option<u32>,
    /// Per-frame catch-up bound: keeps the frame loop responsive during
    /// stalls. Due-but-unexecuted ticks stay accrued in the accumulator
    /// and are reported as outstanding — never silently discarded
    /// (Stage 3 §1); they drain when capacity allows.
    pub max_catchup_per_frame: u32,
    /// The execution-history requirement (SIM-03) — chosen by the
    /// COMPOSITION, default [`HistoryRequirement::Full`] (the
    /// no-silent-default rule and every pinned short-run digest).
    /// The graphical live world sets
    /// [`HistoryRequirement::live_world`] at construction.
    pub history: HistoryRequirement,
}

impl Default for SimConfig {
    fn default() -> Self {
        SimConfig {
            tick_rate_hz: DEFAULT_TICK_RATE_HZ,
            budget: DEFAULT_BUDGET,
            near_reserve: None,
            max_catchup_per_frame: 8,
            history: HistoryRequirement::default(),
        }
    }
}

impl SimConfig {
    /// The near reservation actually in force. An explicit request is
    /// clamped to the budget (the requester's choice); the default is
    /// `min(DEFAULT_NEAR_RESERVE, budget × 60/200)` — exactly 60 at the
    /// default budget, and a reduced budget keeps the documented near
    /// share instead of clamping the default to the whole budget
    /// (which would leave the far lane with no guaranteed capacity —
    /// corrective finding C).
    pub fn effective_near_reserve(&self) -> u32 {
        match self.near_reserve {
            Some(explicit) => explicit.min(self.budget.max(1)),
            None => {
                ((u64::from(self.budget) * u64::from(DEFAULT_NEAR_RESERVE)
                    / u64::from(DEFAULT_BUDGET))
                .min(u64::from(DEFAULT_NEAR_RESERVE))
                .max(1)) as u32
            }
        }
    }

    /// Effective near reservation with provenance, for run reports —
    /// the effective configuration must be visible (corrective
    /// finding C).
    pub fn near_reserve_description(&self) -> String {
        match self.near_reserve {
            Some(explicit) => format!("{} (explicit)", explicit.min(self.budget.max(1))),
            None if self.effective_near_reserve() == DEFAULT_NEAR_RESERVE => {
                format!("{DEFAULT_NEAR_RESERVE} (default)")
            }
            None => format!(
                "{} (default, scaled from {} for budget {})",
                self.effective_near_reserve(),
                DEFAULT_NEAR_RESERVE,
                self.budget
            ),
        }
    }
}

/// One advance step's outcome (observational reporting for §1 and §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimStep {
    pub executed_ticks: u32,
    /// Due ticks accrued but not yet executed — a retained obligation
    /// that drains when catch-up capacity allows. u64 (SIM-01, the
    /// project-review simulation audit): exact across the whole
    /// tick-rate range — a u32 narrowing would wrap exactly 2³² due
    /// ticks to zero and stall the clock.
    pub outstanding_ticks: u64,
    pub campaign_tick: Tick,
    /// True when the requested elapsed time exceeded the remaining
    /// supported time domain ([`FixedStepClock::MAX_TOTAL_ADVANCE_NS`](MAX_TOTAL_ADVANCE_NS))
    /// and was clamped to the boundary — reported, never silent (the
    /// player driver's R4b discipline, `engine-core` `DriveStep`).
    pub domain_clamped: bool,
}

/// The maximum accepted tick rate (SIM-01): 1 GHz, the last rate whose
/// nanosecond period is representable (≥ 1 ns). A public rate above
/// this bound is clamped here — exactly the player driver's
/// `engine-core::player::MAX_TICK_HZ` guard — so a public `u32` rate
/// can never construct a zero period (1,000,000,001 Hz divided the
/// period to zero and the next accounting division panicked).
pub const MAX_TICK_HZ: u32 = 1_000_000_000;

/// The minimum accepted tick rate (SIM-01): a zero rate is accepted as
/// 1 Hz — the historical `.max(1)` behavior, preserved.
pub const MIN_TICK_HZ: u32 = 1;

/// The supported elapsed-time domain (SIM-01): total accepted
/// advancement is bounded to `u64::MAX` nanoseconds, so the wide due
/// counts stay exactly representable in the public u64 accounting —
/// an advance beyond the remaining domain is clamped to the boundary
/// and REPORTED (`SimStep::domain_clamped`), never silently discarded.
pub const MAX_TOTAL_ADVANCE_NS: u128 = u64::MAX as u128;

/// The fixed-step time/debt contract (SIM-01, the project-review
/// simulation audit) — the single owner of the accepted tick rate,
/// the elapsed-time domain, the retained tick debt, and the per-call
/// bounded grant. Published for the frame-grouping (S3) and
/// presentation-snapshot (S7) consumers: every due-tick decision is
/// made in the WIDE type (u128 accumulator arithmetic, u64 public
/// counts) and the per-call grant is capped BEFORE the u32 conversion,
/// so exactly 2³² due ticks can never wrap to zero executed and zero
/// outstanding. Mirrors the player driver's guarded accumulator
/// (`engine-core` `player.rs` R4b) while keeping the NPC and player
/// rates fully separate.
#[derive(Debug, Clone)]
pub struct FixedStepClock {
    /// The nanosecond period of one logical tick — always ≥ 1 ns
    /// (the rate clamp in [`Self::new`] guarantees it).
    period_ns: u128,
    /// The per-call execution bound (the catch-up cap, as configured —
    /// a zero cap legitimately retains all debt as outstanding).
    max_grant: u32,
    /// Retained due-but-unexecuted time (the debt), always < one
    /// period beyond the integral outstanding count.
    accumulator_ns: u128,
    /// Total elapsed time accepted via advancement, bounded to
    /// [`MAX_TOTAL_ADVANCE_NS`] — timing state only, never
    /// fingerprinted (authorization §3).
    total_advanced_ns: u128,
    /// Ticks executed via the headless path (no elapsed-time accrual).
    headless_ticks: u64,
}

/// One advancement's grant decision: the wide due count at the
/// boundary, the bounded per-call grant, and the explicit
/// domain-exhaustion report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockAdvance {
    /// Ticks due at this boundary, before any settlement — wide, so
    /// the executed/outstanding split below is exact at every rate.
    pub due: u64,
    /// The bounded per-call grant: `due` capped by the configured
    /// catch-up bound — capped in the WIDE type before the u32
    /// conversion, so the grant is always exact.
    pub granted: u32,
    /// True when the requested elapsed time exceeded the remaining
    /// supported time domain and was clamped to the boundary.
    pub domain_clamped: bool,
}

/// The headless execution outcome (SIM-01): the full requested width,
/// or an explicit refusal made BEFORE any accounting — a request that
/// would exceed the u64 tick-accounting domain is never silently
/// narrowed to zero executed ticks while its due total is charged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadlessRun {
    /// Every requested tick executed and accounted.
    Completed,
    /// The request exceeded the supported tick domain — refused
    /// before any accounting (nothing executed, nothing charged).
    RefusedDomainExhausted,
}

impl FixedStepClock {
    /// Constructs the clock, clamping the rate into
    /// [`MIN_TICK_HZ`]..=[`MAX_TICK_HZ`] (the period's
    /// representability guard — both `SimDriver` constructors route
    /// through here, SIM-01's both-constructors boundary).
    pub fn new(tick_rate_hz: u32, max_grant_per_call: u32) -> Self {
        let rate = tick_rate_hz.clamp(MIN_TICK_HZ, MAX_TICK_HZ);
        FixedStepClock {
            period_ns: u128::from(1_000_000_000u64) / u128::from(rate),
            max_grant: max_grant_per_call,
            accumulator_ns: 0,
            total_advanced_ns: 0,
            headless_ticks: 0,
        }
    }

    /// The nanosecond period of one logical tick (always ≥ 1 ns).
    pub fn period_ns(&self) -> u128 {
        self.period_ns
    }

    /// Accrued due-but-unexecuted ticks right now — the retained
    /// obligation, wide (SIM-01): exact at every rate, never a
    /// wrapped u32.
    pub fn outstanding(&self) -> u64 {
        (self.accumulator_ns / self.period_ns) as u64
    }

    /// Ticks due from every source: elapsed-time advancement
    /// (executed or outstanding) plus headless execution. Saturating
    /// only beyond the documented domain (u64::MAX ticks — never
    /// wraps; the player driver's precedent).
    pub fn ticks_due_total(&self) -> u64 {
        ((self.total_advanced_ns / self.period_ns) as u64).saturating_add(self.headless_ticks)
    }

    /// Ticks executed via the headless path.
    pub fn headless_ticks(&self) -> u64 {
        self.headless_ticks
    }

    /// Accepts elapsed time and derives the bounded grant. The due
    /// count is computed in the wide type and the grant is capped in
    /// the wide type BEFORE the u32 conversion (SIM-01: the audit's
    /// exact counterexample — 2³² due ticks at the 1 GHz bound —
    /// executes the catch-up share and retains the remainder as a
    /// reported obligation instead of wrapping both to zero).
    /// Elapsed time beyond the remaining supported domain is clamped
    /// to the boundary and reported via `domain_clamped`.
    pub fn advance_ns(&mut self, elapsed_ns: u128) -> ClockAdvance {
        let remaining_domain = MAX_TOTAL_ADVANCE_NS - self.total_advanced_ns;
        let granted_time = elapsed_ns.min(remaining_domain);
        let domain_clamped = granted_time < elapsed_ns;
        self.total_advanced_ns += granted_time;
        self.accumulator_ns += granted_time;
        let due = (self.accumulator_ns / self.period_ns) as u64;
        let granted = u128::from(due).min(u128::from(self.max_grant)) as u32;
        ClockAdvance {
            due,
            granted,
            domain_clamped,
        }
    }

    /// Charges `ticks` executed ticks against the retained debt — the
    /// infallible batch settlement (the executor ran every granted
    /// tick).
    pub fn settle(&mut self, ticks: u32) {
        self.accumulator_ns -= u128::from(ticks) * self.period_ns;
    }

    /// Charges ONE executed tick against the retained debt — the
    /// fallible executor's commit-boundary settlement (SIM-01): the
    /// tick's `session.tick` returned Ok, the clock advanced, so the
    /// debt is charged exactly once at that boundary; a later failure
    /// in the same batch can never leave the committed tick in the
    /// clock AND in the accrued debt.
    pub fn settle_one(&mut self) {
        self.settle(1);
    }

    /// Charges ONE headless-executed tick — the fallible executor's
    /// commit-boundary headless accounting (each successfully advanced
    /// headless tick counts exactly once).
    pub fn charge_headless_tick(&mut self) {
        self.headless_ticks = self.headless_ticks.saturating_add(1);
    }

    /// True when a headless request of `ticks` fits the remaining u64
    /// tick-accounting domain — the BEFORE-accounting refusal check
    /// (SIM-01: out-of-domain input is refused before it is charged).
    pub fn headless_request_fits(&self, ticks: u64) -> bool {
        ((self.total_advanced_ns / self.period_ns) as u64)
            .checked_add(self.headless_ticks)
            .and_then(|due| due.checked_add(ticks))
            .is_some()
    }

    /// Executes the full requested headless width through `step` in
    /// u32-bounded chunks — the infallible seam (SIM-01): the request
    /// is either consumed in full (chunk sums to exactly `ticks`) or
    /// refused BEFORE any accounting. The accounting is charged up
    /// front only because this seam's executor cannot fail; the
    /// fallible persisted driver instead charges each tick at its
    /// commit boundary ([`Self::settle_one`] /
    /// [`Self::charge_headless_tick`]).
    pub fn run_headless_steps<F>(&mut self, ticks: u64, mut step: F) -> HeadlessRun
    where
        F: FnMut(u32),
    {
        if !self.headless_request_fits(ticks) {
            return HeadlessRun::RefusedDomainExhausted;
        }
        self.headless_ticks = self.headless_ticks.saturating_add(ticks);
        let mut remaining = ticks;
        while remaining > 0 {
            let chunk = remaining.min(u64::from(u32::MAX)) as u32;
            step(chunk);
            remaining -= u64::from(chunk);
        }
        HeadlessRun::Completed
    }
}

/// Fixed-timestep driver over the NPC spine.
pub struct SimDriver {
    spine: Spine<NpcWorld>,
    config: SimConfig,
    /// The time/debt contract (SIM-01) — owns the accepted rate, the
    /// elapsed-time domain, the retained debt, the per-call bounded
    /// grant, and the headless accounting.
    clock: FixedStepClock,
    /// Bounded history of per-tick execution durations in milliseconds
    /// — one entry per logical tick, including ticks inside catch-up
    /// batches (corrective finding D). Observational only, never
    /// fingerprinted. E12: a fixed-capacity ring (the most recent
    /// [`TICK_HISTORY_WINDOW`] samples, overwritten in place — no
    /// per-tick shift; percentiles from ONE cached sorted copy,
    /// identical to the previous clone-and-sort definition).
    tick_ms_history: ExactWindowStats,
    /// Bounded history of per-tick tick-boundary durations in
    /// milliseconds — the scripted-presence sampling plus
    /// RegionDirector application (transition processing) that precedes
    /// spine execution, timed SEPARATELY so spine-only timing is never
    /// presented as RegionDirector overhead (Stage 4 final-review
    /// finding B). One entry per logical tick (0.0 when no director
    /// exists — the true empty-boundary cost). Observational only,
    /// never fingerprinted. E12: the same fixed-capacity ring form.
    director_ms_history: ExactWindowStats,
    /// Stage 4 region director — absent in the Stage 3 baseline
    /// configuration, so every historical fingerprint is preserved
    /// mechanically when no director exists.
    director: Option<RegionDirector>,
    /// The presence the next tick boundary consumes — explicit
    /// simulation input (the graphical loop feeds the camera; headless
    /// scenarios feed scripted samples); never wall-clock.
    presence: Vec<PresenceSample>,
    /// Stage 4 scripted presence (Batch 2 corrective finding B): when
    /// set, every completed logical tick samples the scenario at THAT
    /// tick's index before the director applies — transition history is
    /// a function of logical time, so frame cadence cannot change it.
    /// Camera presence (graphical) stays frame-sampled: a live external
    /// input, genuinely cadence-dependent, with no cross-cadence
    /// equivalence claim.
    presence_scenario: Option<PresenceScenario>,
}

impl SimDriver {
    pub fn new(npc_config: NpcConfig, config: SimConfig) -> Self {
        let mut spine = Spine::with_reservation(
            NpcWorld::new(npc_config.clone()),
            config.budget,
            config.effective_near_reserve(),
        );
        install_initial_schedules(&mut spine, &npc_config);
        arm_history(&mut spine, config.history);
        SimDriver {
            spine,
            clock: FixedStepClock::new(config.tick_rate_hz, config.max_catchup_per_frame),
            config,
            tick_ms_history: ExactWindowStats::with_capacity(TICK_HISTORY_WINDOW),
            director_ms_history: ExactWindowStats::with_capacity(TICK_HISTORY_WINDOW),
            director: None,
            presence: Vec::new(),
            presence_scenario: None,
        }
    }

    /// Stage 4: constructs the driver with a RegionDirector. Forces the
    /// region-LOD handler path, installs the schedules, and only then
    /// applies the initial presence — so distant regions demote (their
    /// obligations suspend straight into the held set with
    /// checkpointed references) before any tick runs.
    pub fn with_regions(
        mut npc_config: NpcConfig,
        config: SimConfig,
        region_config: RegionConfig,
        initial_presence: &[PresenceSample],
    ) -> Result<Self, String> {
        npc_config.region_lods_enabled = true;
        let mut spine = Spine::with_reservation(
            NpcWorld::new(npc_config.clone()),
            config.budget,
            config.effective_near_reserve(),
        );
        install_initial_schedules(&mut spine, &npc_config);
        let mut director = RegionDirector::new(region_config)
            .map_err(|error| format!("region config: {error:?}"))?;
        director.apply(&mut spine, initial_presence);
        // SIM-03: the composition's history requirement is armed
        // BEFORE the first tick — the regions arm is a live world
        // exactly like the plain one (the graphical session owns it
        // for the window's whole lifetime).
        arm_history(&mut spine, config.history);
        Ok(SimDriver {
            spine,
            clock: FixedStepClock::new(config.tick_rate_hz, config.max_catchup_per_frame),
            config,
            tick_ms_history: ExactWindowStats::with_capacity(TICK_HISTORY_WINDOW),
            director_ms_history: ExactWindowStats::with_capacity(TICK_HISTORY_WINDOW),
            director: Some(director),
            presence: initial_presence.to_vec(),
            presence_scenario: None,
        })
    }

    /// The region director, when running with regions (Stage 4).
    pub fn director(&self) -> Option<&RegionDirector> {
        self.director.as_ref()
    }

    pub fn director_mut(&mut self) -> Option<&mut RegionDirector> {
        self.director.as_mut()
    }

    /// Sets the presence the next tick boundary consumes. Explicit
    /// simulation input — never wall-clock. This is the FRAME-SAMPLED
    /// path: the graphical loop feeds the camera here once per frame,
    /// and a multi-tick catch-up batch legitimately consumes the same
    /// live sample for each of its ticks (a genuinely cadence-dependent
    /// external input — no cross-cadence equivalence is claimed for
    /// camera presence).
    pub fn set_presence(&mut self, presence: Vec<PresenceSample>) {
        self.presence = presence;
    }

    /// The single-sample form of [`Self::set_presence`] — the common
    /// graphical-loop case (one live camera per frame) reuses the
    /// retained vector's capacity instead of allocating a fresh
    /// one-element `Vec` every frame.
    pub fn set_presence_sample(&mut self, sample: PresenceSample) {
        self.presence.clear();
        self.presence.push(sample);
    }

    /// Sets the scripted presence scenario — the headless deterministic
    /// input (Batch 2 corrective finding B): every completed logical
    /// tick receives the scenario's sample at THAT tick's index, so
    /// multi-tick catch-up batches inside one frame cannot blur
    /// transition history across frame cadences. Requires a region
    /// driver to take effect; without one the scenario is inert
    /// (presence-driven LOD is a Stage 4 region concept).
    pub fn set_presence_scenario(&mut self, scenario: PresenceScenario) {
        self.presence_scenario = Some(scenario);
    }

    /// Schedules a new obligation under the director's policy (Stage 4
    /// reviewer priority B): dormant regions take the held path
    /// directly, so new work targeting them can never execute
    /// unnoticed. Without a director this is a plain schedule.
    pub fn schedule(
        &mut self,
        spec: engine_core::EventSpec,
    ) -> Result<engine_core::EventId, engine_core::ScheduleError> {
        match self.director.as_mut() {
            Some(director) => director.schedule(&mut self.spine, spec),
            None => self.spine.schedule(spec),
        }
    }

    pub fn spine(&self) -> &Spine<NpcWorld> {
        &self.spine
    }

    pub fn spine_mut(&mut self) -> &mut Spine<NpcWorld> {
        &mut self.spine
    }

    pub fn config(&self) -> SimConfig {
        self.config
    }

    /// Accrued due-but-unexecuted ticks right now (retained
    /// obligation) — u64 (SIM-01): exact across the whole tick-rate
    /// range, never a wrapped u32.
    pub fn outstanding_ticks(&self) -> u64 {
        self.clock.outstanding()
    }

    /// The fixed-step time/debt contract (SIM-01) — the published
    /// seam for the frame-grouping (S3) and presentation-snapshot
    /// (S7) consumers: the accepted rate, the elapsed-time domain,
    /// the retained debt, and the bounded per-call grant.
    pub fn clock(&self) -> &FixedStepClock {
        &self.clock
    }

    /// The nanosecond period of one logical tick under the ACCEPTED
    /// (clamped) rate — the demo loops' cap arithmetic uses this
    /// instead of recomputing a period from the raw configured rate
    /// (SIM-01: a rate above 1 GHz recomputed locally would divide to
    /// zero).
    pub fn tick_period_ns(&self) -> u64 {
        self.clock.period_ns() as u64
    }

    /// Advances the simulation by elapsed monotonic time. The elapsed
    /// duration only accrues due ticks — it never enters logical state.
    /// When more ticks are due than the catch-up bound allows, the
    /// remainder stays accrued and is reported as outstanding. The
    /// due count is wide and the grant is capped in the wide type
    /// before its u32 conversion (SIM-01): exactly 2³² due ticks at
    /// the 1 GHz bound grant the catch-up share and retain the rest,
    /// never the u32-wrapped zero/zero stall. Elapsed time beyond the
    /// remaining supported time domain is clamped and reported via
    /// `domain_clamped`.
    pub fn advance(&mut self, elapsed: Duration) -> SimStep {
        let step = self.clock.advance_ns(elapsed.as_nanos());
        self.run_ticks(step.granted);
        // Only executed ticks consume the accumulator: the unexecuted
        // obligation is retained, drains later, and is always reported.
        self.clock.settle(step.granted);
        SimStep {
            executed_ticks: step.granted,
            outstanding_ticks: step.due - u64::from(step.granted),
            campaign_tick: self.spine.clock(),
            domain_clamped: step.domain_clamped,
        }
    }

    /// Runs exactly `ticks` fixed ticks — the headless deterministic
    /// path (same spine logic; no real-time input at all). The full
    /// u64 width is consumed in u32-bounded chunks through the
    /// clock's seam, or the request is refused BEFORE any accounting
    /// when it would exceed the supported tick domain (SIM-01: the
    /// old `ticks as u32` narrowing executed zero ticks while
    /// accounting the whole request — 2³² requested, clock zero).
    pub fn run_headless(&mut self, ticks: u64) -> HeadlessRun {
        // Disjoint field borrows: the clock owns the accounting while
        // the per-tick body owns the spine, director, presence, and
        // histories.
        let SimDriver {
            clock,
            spine,
            director,
            presence,
            presence_scenario,
            tick_ms_history,
            director_ms_history,
            ..
        } = self;
        clock.run_headless_steps(ticks, |chunk| {
            for _ in 0..chunk {
                Self::tick_once(
                    spine,
                    director,
                    presence,
                    presence_scenario.as_ref(),
                    tick_ms_history,
                    director_ms_history,
                );
            }
        })
    }

    /// Ticks due since start, from every source: elapsed-time
    /// advancement (executed + outstanding retained obligation) plus
    /// headless execution. `campaign tick + outstanding ==
    /// ticks_due_total()` is the no-discard accounting invariant
    /// (corrective finding A): every tick due from advanced time is
    /// either executed or outstanding, never silently dropped.
    pub fn ticks_due_total(&self) -> u64 {
        self.clock.ticks_due_total()
    }

    fn run_ticks(&mut self, ticks: u32) {
        for _ in 0..ticks {
            Self::tick_once(
                &mut self.spine,
                &mut self.director,
                &mut self.presence,
                self.presence_scenario.as_ref(),
                &mut self.tick_ms_history,
                &mut self.director_ms_history,
            );
        }
    }

    /// One logical tick's full body — the shared per-tick work of the
    /// elapsed-time grant path and the headless chunked path (SIM-01's
    /// refactor: identical behavior, byte-identical logical state).
    ///
    /// Per-tick instrumentation (corrective finding D): each history
    /// entry is one logical tick, so the percentiles represent real
    /// tick costs including catch-up batches — not batch averages.
    /// Stage 4 final-review finding B: the tick-boundary work
    /// (scripted-presence sampling + RegionDirector application) is
    /// timed separately from spine execution and reported under its
    /// own label — spine tick timing is never presented as
    /// RegionDirector overhead. E12: the histories are fixed-capacity
    /// rings — the push overwrites the oldest sample in place once
    /// full (the legacy form shifted the whole retained tail on every
    /// tick); the statistics are unchanged.
    fn tick_once(
        spine: &mut Spine<NpcWorld>,
        director: &mut Option<RegionDirector>,
        presence: &mut Vec<PresenceSample>,
        presence_scenario: Option<&PresenceScenario>,
        tick_ms_history: &mut ExactWindowStats,
        director_ms_history: &mut ExactWindowStats,
    ) {
        // Batch 2 corrective finding B: scripted presence is a
        // function of the LOGICAL tick — each completed tick
        // consumes the sample at its own index, so multi-tick
        // catch-up batches inside one frame cannot blur transition
        // history across cadences. Camera presence (set per frame
        // by the graphical loop) is a live external input and stays
        // frame-sampled by design.
        let boundary_start = std::time::Instant::now();
        if let (Some(scenario), Some(centers)) = (
            presence_scenario,
            director.as_ref().map(|director| director.config().centers),
        ) {
            // The retained-capacity single-sample form (the batch-2
            // review's P2: no fresh Vec per applicable scripted
            // tick — the same reuse as set_presence_sample).
            let sample = scenario.sample_at(spine.clock().as_u64(), &centers);
            presence.clear();
            presence.push(sample);
        }
        // Stage 4 tick-boundary transitions: the director reshapes
        // the queues from the current presence BEFORE the tick.
        // Absent a director this path is identical to the previous
        // behavior — no director, no per-tick work, so every
        // baseline is preserved mechanically.
        if let Some(director) = director.as_mut() {
            director.apply(spine, presence);
        }
        let director_ms = boundary_start.elapsed().as_secs_f64() * 1000.0;
        let start = std::time::Instant::now();
        spine.run_tick();
        let tick_ms = start.elapsed().as_secs_f64() * 1000.0;
        tick_ms_history.push(tick_ms);
        director_ms_history.push(director_ms);
    }

    /// Observational per-tick SPINE EXECUTION duration percentiles
    /// (milliseconds) — the timed `run_tick` call only. The
    /// tick-boundary work (scripted-presence sampling +
    /// RegionDirector application) is reported separately by
    /// [`Self::director_ms_percentile`]; neither is ever presented as
    /// the other (Stage 4 final-review finding B). E12: computed from
    /// the ring's ONE cached sorted copy — identical to the previous
    /// clone-and-sort definition over the same 600-sample window
    /// (pinned by the differential tests), one sort per new sample
    /// instead of one per call.
    pub fn tick_ms_percentile(&self, quantile: f64) -> f64 {
        self.tick_ms_history.percentile(quantile)
    }

    pub fn tick_sample_count(&self) -> usize {
        self.tick_ms_history.len()
    }

    /// Observational per-tick TICK-BOUNDARY duration percentiles
    /// (milliseconds): scripted-presence sampling plus RegionDirector
    /// application (transition processing) — the work that precedes
    /// spine execution. 0.0 throughout when no director exists.
    /// Reported under its own label, never as spine execution time
    /// (Stage 4 final-review finding B). E12: the same cached-ring
    /// form as [`Self::tick_ms_percentile`].
    pub fn director_ms_percentile(&self, quantile: f64) -> f64 {
        self.director_ms_history.percentile(quantile)
    }
}

/// Arms the spine's execution-ledger retention for the composition's
/// chosen history requirement (SIM-03) — the shared construction
/// step of both `SimDriver` constructors. The arming is the T07
/// Class-1 capability: the composition constructing a
/// [`HistoryRequirement::Bounded`] driver asserts, through its
/// consumer inventory, that no verbatim execution record is read in
/// that composition (the exit summary reads the compact-aware
/// fingerprint domains; the per-frame overlay reads only the O(1)
/// authority indexes). `Full` — the default — arms nothing, keeping
/// the short reference runs' exact historical behavior (every
/// pinned digest).
fn arm_history(spine: &mut Spine<NpcWorld>, history: HistoryRequirement) {
    if let Some(policy) = history.policy() {
        spine.set_retention_policy(policy, ConsequenceFreedom::permanently_free());
    }
}

/// The graphical exit summary's Stage 4 state comparison, made
/// representation-aware (SIM-03): on a `Full` spine it is
/// BYTE-IDENTICAL to [`crate::region::stage4_state_fingerprint_hex`]
/// (the authoritative `engine-slice/stage4-state/1` domain, its
/// value and pins unchanged); on a compacted spine it is the
/// VERSIONED compacted equivalent (domain
/// `engine-slice/stage4-state-compacted/1`) — the existing
/// compacted-state fingerprint composed with the same held, spatial,
/// and region pieces, through the existing [`Fingerprinter`](engine_core::Fingerprinter). No new
/// hash and no change to any existing domain: a compacted spine
/// simply cannot compare through the full-history lane domains (the
/// fail-visible contract), so the summary follows the representation
/// the live world's bounded policy produced. Two equivalent worlds —
/// one bounded, one full-history — agree through the twin-continuation
/// protocol: compacting the full-history control to the same cut
/// yields the identical value (pinned by the history_retention
/// battery's differential oracle).
pub fn stage4_state_fingerprint_history_aware_hex(
    spine: &Spine<NpcWorld>,
    director: &RegionDirector,
) -> String {
    match spine.history_kind() {
        engine_core::HistoryKind::Full => {
            crate::region::stage4_state_fingerprint_hex(spine, director)
        }
        engine_core::HistoryKind::Compacted { .. } => {
            let mut fp = engine_core::fingerprint::Fingerprinter::new();
            fp.write_str("engine-slice/stage4-state-compacted/1");
            fp.write_u64(spine.compacted_state_fingerprint());
            fp.write_u64(spine.held_fingerprint());
            spine.world().spatial_fingerprint(&mut fp);
            director.region_fingerprint(&mut fp);
            fp.finish_hex()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both rate guards (SIM-01): a zero rate is accepted as 1 Hz
    /// (the historical `.max(1)`), and a rate above 1 GHz clamps to
    /// the last representable period — 1,000,000,001 Hz used to
    /// divide the period to zero and panic the first accounting
    /// division.
    #[test]
    fn the_rate_clamp_guards_the_period() {
        assert_eq!(FixedStepClock::new(0, 8).period_ns(), 1_000_000_000);
        assert_eq!(FixedStepClock::new(1, 8).period_ns(), 1_000_000_000);
        assert_eq!(
            FixedStepClock::new(1_000_000_000, 8).period_ns(),
            1,
            "1 GHz is the last representable period"
        );
        assert_eq!(
            FixedStepClock::new(1_000_000_001, 8).period_ns(),
            1,
            "an out-of-domain public rate clamps — never a zero period"
        );
        assert_eq!(FixedStepClock::new(u32::MAX, 8).period_ns(), 1);
    }

    /// The audit's exact boundary (SIM-01): at the 1 GHz period,
    /// advancing exactly 2³² nanoseconds computes exactly 2³² due
    /// ticks — the grant is the catch-up share, the remainder is
    /// retained and reported, and settlement leaves the invariant
    /// exact. The pre-fix u32 cast wrapped both to zero.
    #[test]
    fn two_to_32_due_ticks_grant_and_retain_exactly() {
        let mut clock = FixedStepClock::new(1_000_000_000, 8);
        let step = clock.advance_ns(1 << 32);
        assert_eq!(step.due, 1 << 32, "the wide due count is exact");
        assert_eq!(step.granted, 8, "the catch-up bound grants its share");
        assert!(!step.domain_clamped);
        clock.settle(step.granted);
        assert_eq!(clock.outstanding(), (1u64 << 32) - 8);
        assert_eq!(clock.ticks_due_total(), 1 << 32);
        // A zero-duration grant still drains the retained debt.
        let step = clock.advance_ns(0);
        assert_eq!(step.due, (1u64 << 32) - 8);
        assert_eq!(step.granted, 8);
    }

    /// The elapsed-time domain (SIM-01): advancement beyond the
    /// remaining supported domain is clamped to the boundary and
    /// REPORTED, never silently discarded.
    #[test]
    fn the_elapsed_time_domain_clamps_and_reports() {
        let mut clock = FixedStepClock::new(1, 8); // 1 Hz, period 1e9
        let step = clock.advance_ns(MAX_TOTAL_ADVANCE_NS + 7);
        assert!(
            step.domain_clamped,
            "the overflow past the domain is reported"
        );
        // The domain boundary is u64::MAX NANOSECONDS — at the 1 Hz
        // period that is u64::MAX / 1e9 due ticks (the domain bounds
        // accepted elapsed time, not the tick count; the tick-count
        // bound is exercised at the 1 GHz period below).
        let boundary_due = (MAX_TOTAL_ADVANCE_NS / 1_000_000_000u128) as u64;
        assert_eq!(step.due, boundary_due, "the boundary itself is exact");
        // The exhausted domain: every further advance reports the
        // clamp and grants nothing new.
        let step = clock.advance_ns(1);
        assert!(step.domain_clamped);
        assert_eq!(step.due, boundary_due);
    }

    /// The 2³² headless accounting with a chunk-counting executor
    /// (SIM-01): the full requested width is consumed — the chunks
    /// sum to exactly 2³² — and the accounting invariant holds. The
    /// pre-fix `ticks as u32` narrowing executed zero ticks while
    /// charging the whole request.
    #[test]
    fn headless_two_to_32_consumes_the_full_width_via_chunks() {
        let mut clock = FixedStepClock::new(10, 8);
        let mut executed: u64 = 0;
        let mut chunks = 0;
        let run = clock.run_headless_steps(1 << 32, |chunk| {
            executed += u64::from(chunk);
            chunks += 1;
        });
        assert_eq!(run, HeadlessRun::Completed);
        assert_eq!(
            executed,
            1u64 << 32,
            "the fake executor consumed every tick"
        );
        assert!(chunks > 1, "the width is chunked, never narrowed");
        assert_eq!(clock.headless_ticks(), 1 << 32);
        assert_eq!(clock.ticks_due_total(), 1 << 32);
        assert_eq!(clock.outstanding(), 0);
    }

    /// The out-of-domain headless refusal (SIM-01): a request that
    /// would exceed the u64 tick-accounting domain is refused BEFORE
    /// any accounting — nothing executed, nothing charged.
    #[test]
    fn an_out_of_domain_headless_request_is_refused_before_accounting() {
        let mut clock = FixedStepClock::new(1_000_000_000, 8);
        // Fill the time domain: u64::MAX nanoseconds at the 1 ns
        // period is exactly u64::MAX due ticks.
        let step = clock.advance_ns(MAX_TOTAL_ADVANCE_NS);
        assert_eq!(step.due, u64::MAX);
        let mut executed = 0;
        let run = clock.run_headless_steps(1, |chunk| executed += u64::from(chunk));
        assert_eq!(
            run,
            HeadlessRun::RefusedDomainExhausted,
            "one more tick would overflow the accounting domain"
        );
        assert_eq!(executed, 0, "nothing executed");
        assert_eq!(clock.headless_ticks(), 0, "nothing accounted");
        assert_eq!(clock.ticks_due_total(), u64::MAX);
    }

    /// The per-commit settlement (SIM-01): charging one tick at a
    /// time leaves the retained debt exactly `due − committed` — the
    /// fallible persisted driver's double-charge guard.
    #[test]
    fn per_commit_settlement_charges_each_tick_once() {
        let mut clock = FixedStepClock::new(10, 8);
        let period = clock.period_ns();
        let step = clock.advance_ns(5 * period); // exactly 5 due
        assert_eq!(step.due, 5);
        for committed in 1..=5u64 {
            clock.settle_one();
            assert_eq!(clock.outstanding(), 5 - committed);
            assert_eq!(clock.ticks_due_total(), 5);
        }
        // Charging beyond the debt is impossible through the grant
        // path; the headless commit counter is separate and exact.
        clock.charge_headless_tick();
        assert_eq!(clock.headless_ticks(), 1);
        assert_eq!(clock.ticks_due_total(), 6);
    }

    /// E12 at the wired driver — the differential oracle over the
    /// driver's OWN per-tick histories: [`SimDriver::tick_ms_percentile`]
    /// and [`SimDriver::director_ms_percentile`] must stay IDENTICAL
    /// to the existing nearest-rank definition
    /// ([`crate::math::percentile`], the clone-and-sort oracle)
    /// computed over the same retained window — pinned on the EMPTY
    /// window (the legacy 0.0 form), a PARTIAL window, and a WRAPPED
    /// window (more ticks than the 600-sample bound, so the ring has
    /// overwritten its oldest entries).
    #[test]
    fn driver_tick_percentiles_match_the_nearest_rank_definition() {
        let mut driver = SimDriver::new(NpcConfig::default(), SimConfig::default());
        // The empty window: 0.0 at every quantile — the legacy form.
        for quantile in [0.5f64, 0.95, 1.0] {
            assert_eq!(
                driver.tick_ms_percentile(quantile).to_bits(),
                0.0f64.to_bits()
            );
            assert_eq!(
                driver.director_ms_percentile(quantile).to_bits(),
                0.0f64.to_bits()
            );
        }
        assert_eq!(driver.tick_sample_count(), 0);
        // A partial window: 7 ticks, both histories below the bound.
        driver.run_headless(7);
        let tick_window = driver.tick_ms_history.samples_in_arrival_order();
        let director_window = driver.director_ms_history.samples_in_arrival_order();
        assert_eq!(tick_window.len(), 7);
        assert_eq!(director_window.len(), 7);
        for quantile in [0.5f64, 0.95, 1.0] {
            assert_eq!(
                driver.tick_ms_percentile(quantile).to_bits(),
                crate::math::percentile(&tick_window, quantile).to_bits(),
                "partial window, q={quantile}"
            );
            assert_eq!(
                driver.director_ms_percentile(quantile).to_bits(),
                crate::math::percentile(&director_window, quantile).to_bits(),
                "partial window, q={quantile}"
            );
        }
        // A WRAPPED window: 707 total ticks over the 600-sample bound.
        driver.run_headless(700);
        assert_eq!(driver.tick_sample_count(), 600, "the bound holds exactly");
        let tick_window = driver.tick_ms_history.samples_in_arrival_order();
        let director_window = driver.director_ms_history.samples_in_arrival_order();
        assert_eq!(tick_window.len(), 600);
        assert_eq!(director_window.len(), 600);
        for quantile in [0.25f64, 0.5, 0.95, 0.99, 1.0] {
            assert_eq!(
                driver.tick_ms_percentile(quantile).to_bits(),
                crate::math::percentile(&tick_window, quantile).to_bits(),
                "wrapped window, q={quantile}"
            );
            assert_eq!(
                driver.director_ms_percentile(quantile).to_bits(),
                crate::math::percentile(&director_window, quantile).to_bits(),
                "wrapped window, q={quantile}"
            );
        }
    }
}
