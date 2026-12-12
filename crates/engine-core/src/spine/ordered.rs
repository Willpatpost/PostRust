//! A plain lane always accepts arbitrary deadlines. A caller with a
//! periodic workload can turn the existing heap buffer into an ordered
//! run. Only monotone arrivals with room in the ring join that run.
//! The heap handles all other arrivals, including old dependency releases.

use super::Pending;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque, binary_heap, vec_deque};

type Item = Reverse<Pending>;
pub(super) type Iter<'a> = std::iter::Chain<binary_heap::Iter<'a, Item>, vec_deque::Iter<'a, Item>>;

#[derive(Default)]
pub(super) struct PlainLane {
    heap: BinaryHeap<Item>,
    run: VecDeque<Item>,
}

impl PlainLane {
    pub(super) fn prepare_ordered(&mut self) {
        if self.run.capacity() != 0 || self.heap.is_empty() {
            return;
        }
        // BinaryHeap sorts Reverse keys latest-first. Reuse its allocation
        // and keep the earliest deadline at the front of the ring.
        let mut items = std::mem::take(&mut self.heap).into_sorted_vec();
        items.reverse();
        self.run = items.into();
    }

    pub(super) fn push(&mut self, item: Item) {
        if self.run.len() < self.run.capacity() && self.run.back().is_none_or(|tail| tail >= &item)
        {
            self.run.push_back(item);
        } else {
            self.heap.push(item);
        }
    }

    fn run_first(&self) -> bool {
        self.run
            .front()
            .is_some_and(|head| self.heap.peek().is_none_or(|top| head > top))
    }

    pub(super) fn peek(&self) -> Option<&Item> {
        if self.run_first() {
            self.run.front()
        } else {
            self.heap.peek()
        }
    }
    pub(super) fn pop(&mut self) -> Option<Item> {
        if self.run_first() {
            self.run.pop_front()
        } else {
            self.heap.pop()
        }
    }
    pub(super) fn len(&self) -> usize {
        self.heap.len() + self.run.len()
    }
    pub(super) fn is_empty(&self) -> bool {
        self.heap.is_empty() && self.run.is_empty()
    }
    pub(super) fn iter(&self) -> Iter<'_> {
        self.heap.iter().chain(self.run.iter())
    }

    // Bulk transitions consume the optimization. Merge once in linear
    // time and restore heap order before adoption by the indexed lane.
    pub(super) fn into_vec(self) -> Vec<Item> {
        if self.run.is_empty() {
            return self.heap.into_vec();
        }
        let mut items = Vec::from(self.run);
        if !self.heap.is_empty() {
            items.extend(self.heap.into_vec());
            items = BinaryHeap::from(items).into_vec();
        }
        items
    }
}
impl From<Vec<Item>> for PlainLane {
    fn from(items: Vec<Item>) -> Self {
        Self {
            heap: items.into(),
            run: VecDeque::new(),
        }
    }
}
