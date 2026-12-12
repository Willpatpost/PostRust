//! Canonical predicate visits, staged suspension and held reconstruction.

use super::classes::{
    ClassIndex, class_drop_blocked, class_drop_held, class_drop_queued, class_track_blocked,
    class_track_held, class_track_queued,
};
use super::lane::LaneQueue;
use super::{
    ObligationLocation, ObligationView, Pending, ReconstructionError, Spine, World, event_view,
    has_unmet_dependencies_with, is_executed_seq_with, note_indexed_entry_touched,
    rebuild_declared_fan_in, register_waiters_for_unmet_into,
};
use crate::clock::Tick;
use crate::event::{Event, EventId, Field};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

impl<W: World> Spine<W> {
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
}
