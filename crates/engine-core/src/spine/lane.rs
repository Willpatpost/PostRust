//! Heap ordering, keyed extraction and ordered-lane adoption.

use super::ordered::{self, PlainLane};
use super::{
    Pending, RemainingDepsHasherBuilder, note_keyed_element_move, note_keyed_rebuild_pass,
};
use crate::clock::Tick;
use std::cmp::Reverse;
use std::collections::HashMap;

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

/// Converts a buffer slot to the positions map's u32 value: the lane
/// buffer is bounded by live queued obligations, and `u32::MAX` slots
/// at ~80 B per `Pending` is ~320 GiB of lane buffer — unreachable on
/// any real machine, so the bound is loud, never silent (the "the
/// scheduled count is bounded" expect precedent).
pub(super) fn slot_index(slot: usize) -> u32 {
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
pub(super) struct IndexedLaneHeap {
    /// A valid min-heap-on-`(due, seq)` array at all times.
    pub(super) buffer: Vec<Reverse<Pending>>,
    /// seq → the entry's slot in `buffer` — a bijection with the
    /// buffer's seqs, maintained at every sift swap and rebuilt
    /// wholesale by the bulk passes (§4.6's one-pass rule).
    pub(super) positions: HashMap<u64, u32, RemainingDepsHasherBuilder>,
}

impl IndexedLaneHeap {
    /// The effective heap key — `Ord for Pending` is exactly
    /// `(due, seq)` and the `Reverse` wrapper only flips it for std's
    /// max-heap array; the hand-rolled sifts compare the bare keys,
    /// keeping ONE source of ordering truth (the differential oracle
    /// pins pop-order equality with std).
    pub(super) fn key(item: &Reverse<Pending>) -> (Tick, u64) {
        (item.0.due, item.0.seq)
    }

    pub(super) fn len(&self) -> usize {
        self.buffer.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    pub(super) fn peek(&self) -> Option<&Reverse<Pending>> {
        self.buffer.first()
    }

    /// Pushes one entry and sifts it up to its heap place —
    /// `positions` gains the insert, and every sift swap updates the
    /// swapped pair's slots (two map writes per swap, the design's
    /// §4.2 upkeep shape).
    pub(super) fn push(&mut self, item: Reverse<Pending>) {
        let seq = item.0.seq;
        let slot = self.buffer.len();
        self.buffer.push(item);
        self.positions.insert(seq, slot_index(slot));
        self.sift_up(slot);
    }

    /// Pops the canonical minimum — the classic root removal: the
    /// last entry moves to the root and sifts down (only a downward
    /// violation is possible at the root; no parent exists).
    pub(super) fn pop(&mut self) -> Option<Reverse<Pending>> {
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
    pub(super) fn remove_by_seq(&mut self, seq: u64) -> Option<Reverse<Pending>> {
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
    pub(super) fn entry_by_seq(&self, seq: u64) -> Option<&Reverse<Pending>> {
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
    pub(super) fn sift_up(&mut self, start: usize) {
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
    pub(super) fn sift_down(&mut self, start: usize) {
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
    pub(super) fn adopt_buffer(buffer: Vec<Reverse<Pending>>) -> Self {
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
    pub(super) fn rebuild_from_buffer(&mut self, items: Vec<Reverse<Pending>>) {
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
pub(super) enum LaneQueue {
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
    pub(super) fn adopt_keyed(&mut self) {
        if let Self::Plain(plain) = self {
            let items = std::mem::take(plain).into_vec();
            *self = Self::Keyed(IndexedLaneHeap::adopt_buffer(items));
        }
    }

    pub(super) fn push(&mut self, item: Reverse<Pending>) {
        match self {
            LaneQueue::Plain(heap) => heap.push(item),
            LaneQueue::Keyed(keyed) => keyed.push(item),
        }
    }

    pub(super) fn pop(&mut self) -> Option<Reverse<Pending>> {
        match self {
            LaneQueue::Plain(heap) => heap.pop(),
            LaneQueue::Keyed(keyed) => keyed.pop(),
        }
    }

    pub(super) fn peek(&self) -> Option<&Reverse<Pending>> {
        match self {
            LaneQueue::Plain(heap) => heap.peek(),
            LaneQueue::Keyed(keyed) => keyed.peek(),
        }
    }

    pub(super) fn len(&self) -> usize {
        match self {
            LaneQueue::Plain(heap) => heap.len(),
            LaneQueue::Keyed(keyed) => keyed.len(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        match self {
            LaneQueue::Plain(heap) => heap.is_empty(),
            LaneQueue::Keyed(keyed) => keyed.is_empty(),
        }
    }

    /// Read-only iteration in unspecified storage order. Every consumer
    /// that needs order sorts canonically first (the
    /// rebuild-invisibility discipline: save, the fingerprints, and
    /// `collect_matching` all sort by `(due, seq)`).
    pub(super) fn iter(&self) -> LaneQueueIter<'_> {
        LaneQueueIter {
            inner: match self {
                LaneQueue::Plain(heap) => LaneQueueIterInner::Plain(heap.iter()),
                LaneQueue::Keyed(keyed) => LaneQueueIterInner::Keyed(keyed.buffer.iter()),
            },
        }
    }

    /// Take all entries for a bulk transition. Merge a split run if
    /// present. Keyed lanes retain the positions table for the rebuild.
    pub(super) fn take_buffer(&mut self) -> Vec<Reverse<Pending>> {
        match self {
            LaneQueue::Plain(heap) => std::mem::take(heap).into_vec(),
            LaneQueue::Keyed(keyed) => std::mem::take(&mut keyed.buffer),
        }
    }

    /// Restore the queue representation after a bulk transition.
    pub(super) fn rebuild_from(&mut self, items: Vec<Reverse<Pending>>) {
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
    pub(super) fn contains_seq(&self, seq: u64) -> bool {
        match self {
            LaneQueue::Plain(heap) => heap.iter().any(|Reverse(pending)| pending.seq == seq),
            LaneQueue::Keyed(keyed) => keyed.positions.contains_key(&seq),
        }
    }

    /// Read-only keyed accessor (SIM-04): the entry the seq names, or
    /// `None` when the lane does not hold it. The same two-arm shape
    /// as [`Self::contains_seq`] (the Plain arm's linear find is the
    /// total fallback, unreachable post-adoption).
    pub(super) fn entry_by_seq(&self, seq: u64) -> Option<&Reverse<Pending>> {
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
    pub(super) fn remove_member_by_seq(&mut self, seq: u64) -> Option<Reverse<Pending>> {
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
pub(super) struct LaneQueueIter<'a> {
    inner: LaneQueueIterInner<'a>,
}

/// The plain lane chains its heap and optional ordered run. The keyed
/// lane visits its buffer directly. Neither promises priority order.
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
