//! Canonical fingerprint domains and full-history guards.

use super::{Pending, Spine, World, field_byte};
use crate::event::{Event, Field, Schedule, ScheduleKind};
use crate::fingerprint::Fingerprinter;

impl<W: World> Spine<W> {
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
