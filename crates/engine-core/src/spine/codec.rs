//! Canonical save sections, validation and reconstruction from wire data.

use super::history::{CompactedHistory, RetentionStats};
use super::lane::LaneQueue;
use super::unfinished::Unfinished;
use super::{
    DECLARED_FAN_IN_RESERVE, HousekeepingAdmission, HousekeepingStats, LaneReport, LaneTotals,
    Pending, REMAINING_DEPS_RESERVE, RemainingDepsHasherBuilder, Spine, Stats, SuspensionStats,
    field_byte, rebuild_declared_fan_in,
};
use crate::clock::Tick;
use crate::diag::Diagnostics;
use crate::event::{Event, EventClass, EventId, ExecutionRecord, Field, Schedule, ScheduleKind};
use crate::wire::{
    Decoder, Encoder, MAX_BYTE_LEN, MAX_COLLECTION_COUNT, MAX_TAG_LEN, SAVE_DOMAIN, SAVE_DOMAIN_V2,
    SAVE_FORMAT_VERSION, SAVE_FORMAT_VERSION_V2, SPINE_DOMAIN, SPINE_HISTORY_DOMAIN, SaveError,
    SaveWorld,
};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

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

pub(super) fn write_record_entry(enc: &mut Encoder, record: &ExecutionRecord) {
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
pub(super) fn record_wire_bytes(record: &ExecutionRecord) -> [u8; 31] {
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
