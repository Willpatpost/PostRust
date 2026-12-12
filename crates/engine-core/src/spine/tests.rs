//! Shared test worlds and slow oracles for the spine batteries.
use super::codec::{record_wire_bytes, write_record_entry};
use super::lane::{IndexedLaneHeap, slot_index};
use super::*;
use crate::event::ScheduleKind;
use crate::wire::{Decoder, Encoder, SaveError, SaveWorld};
use std::collections::BinaryHeap;
use std::num::NonZeroU64;

/// The prefix-summary chain's per-record bytes are the save
/// encoding's per-record bytes — pinned exactly, so the summary
/// hashes what the wire format specifies.
#[test]
fn record_wire_bytes_matches_the_save_encoding() {
    let record = ExecutionRecord {
        id: EventId { seq: 42 },
        class: EventClass::new(7),
        field: Field::Far,
        intended_due: Tick(5),
        executed_tick: Tick(9),
        schedule_kind: ScheduleKind::ExecutionRelative,
        late: true,
    };
    let mut enc = Encoder::new();
    write_record_entry(&mut enc, &record);
    assert_eq!(enc.into_bytes(), record_wire_bytes(&record));
}

mod admission;
mod classes;
mod dependencies;
mod frontier;
mod heap;
mod locality;
mod matrix;
mod retention;
mod transitions;

/// A minimal deterministic world: the bulk-partition tests never
/// execute an event, so the handler is empty and the fingerprint
/// is a constant tag (the module's world never contributes state
/// differences).
struct NoopWorld;

impl World for NoopWorld {
    fn execute(&mut self, _event: &Event, _ctx: &mut ExecCtx) {}
    fn fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str("engine-core/spine/bulk-partition-tests/1");
    }
}

/// A save-round-trip-capable no-op world: the IA-02 tests compare a
/// LIVE spine against a save→restored copy of the same spine, so the
/// world section must round-trip (an empty encoding — this world
/// never contributes state differences).
struct SaveableNoopWorld;

impl World for SaveableNoopWorld {
    fn execute(&mut self, _event: &Event, _ctx: &mut ExecCtx) {}
    fn fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str("engine-core/spine/ia02-tests/1");
    }
}

impl SaveWorld for SaveableNoopWorld {
    const SAVE_DOMAIN: &'static str = "engine-core/spine/ia02-world/1";

    fn save(&self, _enc: &mut Encoder) {}

    fn restore(_dec: &mut Decoder) -> Result<Self, SaveError> {
        Ok(SaveableNoopWorld)
    }
}

/// A logical-time spec with an explicit class, lane, and payload —
/// the suspension battery's fixture shape, local to this module.
fn spec(class: u16, field: Field, due: u64, payload: u64) -> EventSpec {
    EventSpec::new(
        EventClass::new(class),
        Schedule::AtLogicalTime { due: Tick(due) },
        payload,
    )
    .in_field(field)
}

/// A world whose handler records executed payloads — the
/// accounting fixtures' execution-order witness (the NoopWorld
/// shape cannot observe order).
struct RecordingWorld {
    executed: Vec<u64>,
}

impl World for RecordingWorld {
    fn execute(&mut self, event: &Event, _ctx: &mut ExecCtx) {
        self.executed.push(event.payload);
    }
    fn fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str("engine-core/spine/b01-tests/1");
        for payload in &self.executed {
            fp.write_u64(*payload);
        }
    }
}

/// A logical-time spec with dependencies — the accounting
/// fixtures' fixture shape.
fn dep_spec(class: u16, field: Field, due: u64, payload: u64, deps: Vec<EventId>) -> EventSpec {
    EventSpec::new(
        EventClass::new(class),
        Schedule::AtLogicalTime { due: Tick(due) },
        payload,
    )
    .in_field(field)
    .with_dependencies(deps)
}

/// THE EQUIVALENCE ORACLE: the derived remaining-dependency counts
/// equal the full-list revalidation's answer for every blocked
/// event, and the counter map's lifecycle is exactly the blocked
/// map's — the property that makes `try_unblock`'s O(1) check
/// interchangeable with the O(deps) scan it replaced, at every
/// stable point the fixtures below pause at.
fn remaining_counts_match_full_revalidation<W: World>(spine: &Spine<W>) {
    assert_eq!(
        spine.remaining_deps.len(),
        spine.blocked.len(),
        "the derived counts live exactly on the blocked set"
    );
    for (seq, event) in &spine.blocked {
        let count = spine
            .remaining_deps
            .get(seq)
            .unwrap_or_else(|| panic!("blocked event {seq} has no derived remaining count"));
        assert_eq!(
            *count,
            unique_unmet_deps(spine, event),
            "the derived remaining count for {seq} must equal the full-list revalidation"
        );
    }
}

/// The number of UNIQUE unmet dependencies of `event` — the
/// full-list revalidation's answer, computed independently of the
/// spine's derived counter (the equivalence checker's oracle).
fn unique_unmet_deps<W: World>(spine: &Spine<W>, event: &Event) -> u32 {
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    let mut count = 0;
    for dep in &event.depends_on {
        if !spine.is_executed_seq(dep.seq) && seen.insert(dep.seq) {
            count += 1;
        }
    }
    count
}

/// The admission-bounds fixture shorthand (production callers
/// construct the `NonZeroU32`s at their configuration boundary).
fn admission(d: u64, f: u64, k: u64) -> HousekeepingAdmission {
    HousekeepingAdmission {
        max_dependencies: NonZeroU32::new(u32::try_from(d).expect("d fits u32"))
            .expect("d is non-zero"),
        max_declared_dependents: NonZeroU32::new(u32::try_from(f).expect("f fits u32"))
            .expect("f is non-zero"),
        max_follow_ups: NonZeroU32::new(u32::try_from(k).expect("k fits u32"))
            .expect("k is non-zero"),
    }
}

/// THE MAP-INVARIANT ORACLE (T08 §4.2, the
/// `remaining_counts_match_full_revalidation` discipline): the
/// derived `declared_fan_in` map equals the from-scratch
/// re-derivation — for every unfinished prerequisite, the number
/// of unfinished events (queued, blocked, OR held) whose
/// `depends_on` declares it, unique ids counted once — computed
/// here through an independent BTreeMap accumulator, never the
/// production rebuild path.
fn declared_fan_in_matches_revalidation<W: World>(spine: &Spine<W>) {
    let mut expected: BTreeMap<u64, u32> = BTreeMap::new();
    let mut count_declarations = |event: &Event| {
        let mut seen: BTreeSet<u64> = BTreeSet::new();
        for dep in &event.depends_on {
            if !spine.is_executed_seq(dep.seq) && seen.insert(dep.seq) {
                *expected.entry(dep.seq).or_insert(0) += 1;
            }
        }
    };
    for Reverse(pending) in spine.near_queue.iter() {
        count_declarations(&pending.event);
    }
    for Reverse(pending) in spine.far_queue.iter() {
        count_declarations(&pending.event);
    }
    for event in spine.blocked.values() {
        count_declarations(event);
    }
    for pending in spine.held.values() {
        count_declarations(&pending.event);
    }
    assert_eq!(
        spine.declared_fan_in.len(),
        expected.len(),
        "the derived declared-fan-in map lives on exactly the \
         declared unfinished prerequisites"
    );
    for (prerequisite, &declared) in &expected {
        assert_eq!(
            spine.declared_fan_in.get(prerequisite),
            Some(&declared),
            "declared_fan_in[{prerequisite}] must equal the full \
             re-derivation ({declared})"
        );
    }
}

/// The release charge identity (T08 §5.1), asserted at battery
/// boundaries: every waiter visit resolves to exactly one
/// counted outcome.
fn assert_release_charge_identity<W: World>(spine: &Spine<W>) {
    let counters = spine.housekeeping_stats();
    assert_eq!(
        counters.waiter_visits,
        counters.release_decrements + counters.release_unblocks + counters.release_not_blocked,
        "the release charge identity at this boundary"
    );
}

/// A retention policy from plain non-zero integers (the fixtures'
/// shorthand — production callers construct the `NonZeroU64`s at
/// their configuration boundary).
fn policy(retain: u64, chunk: u64) -> RetentionPolicy {
    RetentionPolicy::new(
        NonZeroU64::new(retain).expect("retain is non-zero"),
        NonZeroU64::new(chunk).expect("chunk is non-zero"),
    )
}

/// The sustained-load world (the E-8 sustained shape): a stateless
/// self-feeding handler — every execution schedules exactly one
/// follow-up due the next tick — so a seed batch of `budget` due
/// events saturates the execution budget every tick indefinitely.
/// Saveable with an empty encoding (the world never contributes
/// state differences); the logical witness is the spine's own
/// counters.
struct SustainedWorld;

impl World for SustainedWorld {
    fn execute(&mut self, _event: &Event, ctx: &mut ExecCtx) {
        ctx.follow_up(1, SUSTAINED_CLASS, 7, Vec::new());
    }
    fn fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str("engine-core/spine/a22-sustained/1");
    }
}

impl SaveWorld for SustainedWorld {
    const SAVE_DOMAIN: &'static str = "engine-core/spine/a22-sustained-world/1";

    fn save(&self, _enc: &mut Encoder) {}

    fn restore(_dec: &mut Decoder) -> Result<Self, SaveError> {
        Ok(SustainedWorld)
    }
}

/// The sustained class — the seeds and the self-spawned follow-ups
/// share it (`spec` takes the raw u16).
const SUSTAINED_CLASS: EventClass = EventClass::new(5);

/// A consumer identity for the frontier fixtures (the driver's
/// own naming — stable, small, opaque to the engine).
fn consumer(name: &'static str) -> RetentionConsumerId {
    RetentionConsumerId::new(name)
}

/// The fixture's target class — a foreign tag like any other
/// (the spine treats classes as opaque; the tests only need one
/// stable key the foreign population never uses).
const TARGET_CLASS: EventClass = EventClass::new(7);

/// The absent class every "materialize without moving anything"
/// call names (no fixture schedules class `u16::MAX`).
const ABSENT_CLASS: EventClass = EventClass::new(u16::MAX);

/// The generic suspension predicate's visitation record:
/// `(phase, due, seq, class)` with phase 0 = queued-near,
/// 1 = queued-far, 2 = blocked, 3 = held.
type ClassVisit = (u8, u64, u64, u16);

fn visit_phase(view: &ObligationView) -> u8 {
    match (view.location, view.field) {
        (ObligationLocation::Queued, Field::Near) => 0,
        (ObligationLocation::Queued, Field::Far) => 1,
        (ObligationLocation::Blocked, _) => 2,
        (ObligationLocation::Held, _) => 3,
    }
}

/// IA-02's canonicity discipline, restated for the battery: the
/// generic predicate's visits arrive near-first then far, each
/// lane ascending `(due, seq)`, then the blocked set ascending
/// seq — the index's existence (and liveness) must never perturb
/// this order.
fn assert_canonical_class_visitation(visits: &[ClassVisit], context: &str) {
    let mut phase = 0u8;
    let mut last: Option<(u64, u64)> = None;
    for &(visited_phase, due, seq, _) in visits {
        assert!(
            visited_phase >= phase,
            "{context}: phase order near→far→blocked/held violated at ({visited_phase}, {due}, {seq})"
        );
        if visited_phase != phase {
            phase = visited_phase;
            last = None;
        }
        if let Some((last_due, last_seq)) = last {
            let ascending = if phase <= 1 {
                (due, seq) > (last_due, last_seq)
            } else {
                seq > last_seq
            };
            assert!(
                ascending,
                "{context}: phase {phase} visitation not canonical at ({due}, {seq}) after ({last_due}, {last_seq})"
            );
        }
        last = Some((due, seq));
    }
}

/// The keyed-lane consistency oracle: the positions map is a
/// BIJECTION with the buffer — the map holds exactly the buffer's
/// seqs, and every slot's entry resolves back to its own slot.
/// This is the positions map's rebuild-equals-maintained pin in
/// its honest form: literal map EQUALITY across representations
/// is impossible by design (slots are heap-layout-dependent, and
/// layout is rebuild-invisible — §2.2), so the invariant pinned is
/// the one every keyed extraction rides: the map resolves every
/// live member to its own slot.
fn t09_lane_consistent(keyed: &IndexedLaneHeap) -> bool {
    keyed.positions.len() == keyed.buffer.len()
        && keyed
            .buffer
            .iter()
            .enumerate()
            .all(|(slot, item)| keyed.positions.get(&item.0.seq) == Some(&slot_index(slot)))
}

/// The heap-ORDER invariant check: every parent ≤ its children
/// under the `(due, seq)` key — the DIRECT check of the sift core
/// (the answers compare behavior; this compares the invariant the
/// behavior rests on, so a mid-heap corruption that would surface
/// only on a later pop — or self-heal behind one — is caught at
/// its own op, deterministically).
fn t09_heap_order_valid(keyed: &IndexedLaneHeap) -> bool {
    (0..keyed.buffer.len()).all(|slot| {
        let left = slot * 2 + 1;
        let right = left + 1;
        (left >= keyed.buffer.len()
            || IndexedLaneHeap::key(&keyed.buffer[slot])
                <= IndexedLaneHeap::key(&keyed.buffer[left]))
            && (right >= keyed.buffer.len()
                || IndexedLaneHeap::key(&keyed.buffer[slot])
                    <= IndexedLaneHeap::key(&keyed.buffer[right]))
    })
}

/// The panicking form of the consistency oracle (the good replays
/// assert; the mutant replays evaluate — see the regression
/// battery).
fn assert_keyed_lane_consistent(keyed: &IndexedLaneHeap, context: &str) {
    assert!(
        t09_lane_consistent(keyed),
        "{context}: the positions map is a bijection with the buffer ({} entries)",
        keyed.buffer.len()
    );
    assert!(
        t09_heap_order_valid(keyed),
        "{context}: the buffer is a valid min-heap on (due, seq)"
    );
}

/// The lane-representation boundary check (the CA-08 lazy gate's
/// lane form, §4.3): a spine that materialized holds BOTH lanes
/// `Keyed` with bijection-consistent positions; a spine that
/// never made a class-keyed call holds BOTH lanes `Plain` — the
/// literal std path the `spine_allocations` pins ride by
/// construction.
fn assert_lane_representations<W: World>(spine: &Spine<W>, expect_keyed: bool, context: &str) {
    for (label, queue) in [("near", &spine.near_queue), ("far", &spine.far_queue)] {
        match queue {
            LaneQueue::Plain(_) => assert!(
                !expect_keyed,
                "{context}: the {label} lane is Keyed after materialization"
            ),
            LaneQueue::Keyed(keyed) => {
                assert!(
                    expect_keyed,
                    "{context}: the {label} lane stays Plain without a class-keyed call"
                );
                assert_keyed_lane_consistent(keyed, context);
            }
        }
    }
}
