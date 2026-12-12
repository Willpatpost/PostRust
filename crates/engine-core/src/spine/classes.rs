//! Class and group membership, keyed transitions and index rebuilds.

use super::lane::LaneQueue;
use super::{
    ObligationLocation, ObligationView, Pending, Spine, World, event_view,
    has_unmet_dependencies_with, is_executed_seq_with, note_class_maintenance_event,
    note_indexed_entry_touched, register_waiters_for_unmet_into,
};
use crate::clock::Tick;
use crate::event::{Event, EventClass, EventId, Field};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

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
pub(super) struct ClassMembership {
    pub(super) near: BTreeSet<(Tick, u64)>,
    pub(super) far: BTreeSet<(Tick, u64)>,
    pub(super) blocked: BTreeSet<u64>,
    pub(super) held: BTreeSet<u64>,
}

/// The derived class-locality index (CA-08): class → that class's
/// membership across the lanes, the blocked map, and the held set.
/// The outer map is keyed-lookup only in production code (never
/// iterated), so its ordering cannot reach an observable — the
/// `witness_index` / `remaining_deps` lookup-only discipline.
pub(super) type ClassIndex = BTreeMap<EventClass, ClassMembership>;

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
pub(super) fn class_track_queued(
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
pub(super) fn class_drop_queued(
    index: &mut ClassIndex,
    class: EventClass,
    field: Field,
    due: Tick,
    seq: u64,
) {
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
pub(super) fn class_track_blocked(index: &mut ClassIndex, class: EventClass, seq: u64) {
    note_class_maintenance_event();
    index.entry(class).or_default().blocked.insert(seq);
}

/// Drops one blocked member (the queued-field==lane invariant makes a
/// blocked obligation's field irrelevant here — membership is
/// lane-blind until the release path re-queues it).
pub(super) fn class_drop_blocked(index: &mut ClassIndex, class: EventClass, seq: u64) {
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
pub(super) fn class_track_held(index: &mut ClassIndex, class: EventClass, seq: u64) {
    note_class_maintenance_event();
    index.entry(class).or_default().held.insert(seq);
}

/// Drops one held member.
pub(super) fn class_drop_held(index: &mut ClassIndex, class: EventClass, seq: u64) {
    note_class_maintenance_event();
    let Some(membership) = index.get_mut(&class) else {
        return;
    };
    membership.held.remove(&seq);
    if class_membership_is_empty(membership) {
        index.remove(&class);
    }
}
impl<W: World> Spine<W> {
    pub(super) fn track_transition_group(&mut self, event: &Event) {
        if let Some(key) = W::transition_group(event.class, event.payload) {
            // Adopt keyed queues at admission, outside the transition.
            self.materialize_class_index();
            self.transition_groups
                .entry(key)
                .or_default()
                .insert(event.id.seq);
        }
    }

    pub(super) fn rebuild_transition_groups(&mut self) {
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

    /// Suspend pending members in sequence order. Group membership already
    /// proves uniqueness. A change of home cannot add or remove group IDs,
    /// so lend the set to the transition and return its storage intact.
    pub fn suspend_group(&mut self, group: u64) -> u32 {
        let Some(slot) = self.transition_groups.get_mut(&group) else {
            return 0;
        };
        let members = std::mem::take(slot);
        let mut moved = 0;
        for &seq in &members {
            if !self.held.contains_key(&seq) {
                self.hold_pending(EventId { seq });
                moved += 1;
            }
        }
        *self.transition_groups.get_mut(&group).unwrap() = members;
        self.suspension.suspended_total += u64::from(moved);
        moved
    }

    /// Resume only held members of a world-defined group, in seq order.
    pub fn resume_group(&mut self, group: u64) -> u32 {
        let Some(slot) = self.transition_groups.get_mut(&group) else {
            return 0;
        };
        let members = std::mem::take(slot);
        let moved = self.resume_members(members.iter().copied());
        *self.transition_groups.get_mut(&group).unwrap() = members;
        moved
    }

    // --------------------------- CA-08: the class-keyed indexed forms

    /// Adopt both keyed heaps alongside the class index. The first
    /// indexed operation or grouped admission pays the one-time build.
    /// Restore rebuilds it when grouped obligations are already present.
    pub(super) fn materialize_class_index(&mut self) {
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
                self.remaining_deps.remove(&seq);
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
                *heap = items.into();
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
            let Some(pending) = self.held.remove(&seq) else {
                continue;
            };
            note_indexed_entry_touched();
            self.held_index.remove(&(pending.due, pending.seq));
            let event_class = pending.event.class;
            let event_field = pending.event.field;
            let event_due = pending.due;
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
            // Install the destination first so the last member of a
            // class keeps its existing index storage on a round trip.
            if let Some(index) = self.class_index.as_mut() {
                class_drop_held(index, event_class, seq);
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
                    *heap = items.into();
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
}
