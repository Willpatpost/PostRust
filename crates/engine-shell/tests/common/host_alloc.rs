//! Counts Rust allocations and requested bytes on the measuring thread.
//! Const-initialized, destructor-free cells keep the allocator hook allocation-free.
//!
//! SINGLE-SCOPE CONTRACT (SHELL-26, nov29audit): scopes must not
//! NEST — `Drop` clears MEASURING unconditionally, so an inner scope
//! that ends while an outer scope still counts silences the outer
//! one's counting for the rest of its window (a depth counter is
//! the documented follow-up if a real nested consumer ever appears;
//! none exists — lightweight source, no speculative generality).
//! SEQUENTIAL scopes are fine, including the shadowing shape the
//! audio tests use (`let scope = HostAllocScope::new();` three
//! times in one test): each `new` re-arms MEASURING and resets the
//! totals, the shadowed bindings drop only at the test's end where
//! the extra clears are no-ops, and every measurement reads the
//! innermost live scope.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static MEASURING: Cell<bool> = const { Cell::new(false) };
    static TOTALS: Cell<(u64, usize)> = const { Cell::new((0, 0)) };
}

#[global_allocator]
static HOST_ALLOC_COUNTER: HostAllocCounter = HostAllocCounter;

pub struct HostAllocScope;

impl HostAllocScope {
    pub fn new() -> Self {
        TOTALS.set((0, 0));
        MEASURING.set(true);
        Self
    }

    pub fn totals(&self) -> (u64, usize) {
        TOTALS.get()
    }
}

impl Drop for HostAllocScope {
    fn drop(&mut self) {
        MEASURING.set(false);
    }
}

fn record(bytes: usize) {
    if MEASURING.get() {
        let (count, total_bytes) = TOTALS.get();
        TOTALS.set((count.wrapping_add(1), total_bytes.wrapping_add(bytes)));
    }
}

struct HostAllocCounter;

#[allow(unsafe_code)]
// SAFETY: every method passes its arguments unchanged to System. The counting
// hook only updates thread-local cells and cannot re-enter the allocator.
unsafe impl GlobalAlloc for HostAllocCounter {
    // SAFETY: forwarded unchanged to System (see the impl header).
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: forwarded unchanged.
        unsafe { System.alloc(layout) }
    }

    // SAFETY: forwarded unchanged to System (see the impl header).
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: forwarded unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }

    // SAFETY: forwarded unchanged to System (see the impl header).
    unsafe fn realloc(&self, ptr: *mut u8, old_layout: Layout, new_size: usize) -> *mut u8 {
        record(new_size);
        // SAFETY: forwarded unchanged.
        unsafe { System.realloc(ptr, old_layout, new_size) }
    }

    // SAFETY: forwarded unchanged to System (see the impl header).
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwarded unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }
}
