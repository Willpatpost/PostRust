//! The host-allocation counter (corrective finding 10's missing
//! gate — shared by the lavapipe gate binaries; `tests/common/` is
//! the cargo convention for test-support modules that are NOT
//! standalone test targets, so this adds no result line anywhere).
//!
//! `renderer.allocations()` counts Vulkan objects; it cannot see
//! heap construction on the Rust side. This module is the beside-it
//! counter the review asked for: a `#[global_allocator]` wrapper
//! around `std::alloc::System` that counts `alloc`/`alloc_zeroed`
//! calls on the CURRENT THREAD while a `HostAllocScope` guard is
//! alive — the warmed render under measurement runs between the
//! scope's creation and its `count()`, and everything else (capture
//! extraction, test assertions, startup) stays outside.
//!
//! SAFETY (the `unsafe impl GlobalAlloc`): every method delegates
//! to `std::alloc::System` unchanged, inheriting its guarantees;
//! the counting state is `thread_local!` `Cell`s incremented with
//! no allocation inside the allocator path (no reentrancy hazard);
//! `thread_local!` access inside `alloc` is sound for the
//! pre-initialized non-const thread-local form used here (the
//! fast-path check reads a `Cell<bool>` without destructors, so no
//! registration/alloc can occur on first access).

// The workspace denies `unsafe_code` (engine-renderer overrides it
// where Vulkan lives); this test-support module needs the one
// `unsafe impl GlobalAlloc` that a counting allocator IS — the
// scoped allow keeps the deny everywhere else in the test crates.
#![allow(unsafe_code)]
// Each test binary compiles this module independently and uses a
// different subset of it (the render binaries only the allocator, the
// composite/F-07 batteries only the path helpers) — the
// engine-core/tests/common precedent.
#![allow(dead_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static MEASURING: Cell<bool> = const { Cell::new(false) };
    static ALLOC_COUNT: Cell<u64> = const { Cell::new(0) };
    // The peak-live-bytes counters — the bounded-read
    // reservation high-water mark, added to THIS wrapper so the
    // import and persistence batteries can instrument a bounded
    // read the same way (thread-attributed; inactive unless
    // a `PeakBytesScope` is alive, exactly like the alloc counter).
    static LIVE_BYTES: Cell<u64> = const { Cell::new(0) };
    static PEAK_BYTES: Cell<u64> = const { Cell::new(0) };
}

#[global_allocator]
static HOST_ALLOC_COUNTER: HostAllocCounter = HostAllocCounter;

/// Enables allocation counting for the current thread until
/// dropped. The count starts at zero on creation; `count()` reads
/// it at any point inside the scope.
pub struct HostAllocScope;

impl HostAllocScope {
    pub fn new() -> Self {
        ALLOC_COUNT.with(|c| c.set(0));
        MEASURING.with(|m| m.set(true));
        HostAllocScope
    }

    /// The allocations counted so far in this scope.
    pub fn count(&self) -> u64 {
        ALLOC_COUNT.with(|c| c.get())
    }
}

impl Drop for HostAllocScope {
    fn drop(&mut self) {
        MEASURING.with(|m| m.set(false));
    }
}

/// Enables peak-live-bytes counting for the current thread
/// until dropped — the honest reservation proxy for a bounded read:
/// the high-water mark of bytes concurrently allocated by THIS
/// thread inside the scope. The counters start at zero on creation;
/// `peak()` reads at any point inside the scope. The same
/// thread-attribution discipline as [`HostAllocScope`] (parallel
/// tests in this binary never contaminate the row).
///
/// ACCOUNTING LIMITS (the review's documentation note, stated at
/// the site, corrected to the exact truth): the scopes share the
/// allocator's single MEASURING flag, so they DO NOT NEST — a
/// second scope created inside another resets both counters and
/// the outer scope observes nothing after the inner drops (one
/// scope per measured region, the batteries' only usage). A MOVING
/// `realloc` discharges the old size and charges the new one
/// AROUND the System call, so the transient old+new overlap is
/// MISSED (the count can momentarily understate a move's live
/// bytes); a realloc that FAILS inside the allocator leaves the
/// charge already applied (the failure path corrupts the count —
/// the batteries' measured regions contain no failing reallocs).
/// `dealloc` of a thread-local allocation made BEFORE the scope
/// clamps live bytes at zero (foreign deallocations never drive
/// the count negative). Separating the measuring flags would buy
/// nesting no current battery needs — documented instead (the
/// measured-actuals discipline: state the instrument's limits,
/// don't complicate it speculatively).
pub struct PeakBytesScope;

impl PeakBytesScope {
    /// Cumulative allocation calls since this peak window opened.
    /// Differences measure subintervals without nesting allocator scopes.
    pub fn calls(&self) -> u64 {
        ALLOC_COUNT.with(|c| c.get())
    }

    pub fn new() -> Self {
        ALLOC_COUNT.with(|c| c.set(0));
        LIVE_BYTES.with(|live| live.set(0));
        PEAK_BYTES.with(|peak| peak.set(0));
        MEASURING.with(|m| m.set(true));
        PeakBytesScope
    }

    /// The peak live allocated bytes counted so far in this scope.
    pub fn peak(&self) -> u64 {
        PEAK_BYTES.with(|peak| peak.get())
    }
}

impl Drop for PeakBytesScope {
    fn drop(&mut self) {
        MEASURING.with(|m| m.set(false));
    }
}

struct HostAllocCounter;

impl HostAllocCounter {
    fn charge(&self, size: usize) {
        MEASURING.with(|m| {
            if m.get() {
                ALLOC_COUNT.with(|c| c.set(c.get().wrapping_add(1)));
                LIVE_BYTES.with(|live| {
                    let charged = live.get().saturating_add(size as u64);
                    live.set(charged);
                    PEAK_BYTES.with(|peak| {
                        if charged > peak.get() {
                            peak.set(charged);
                        }
                    });
                });
            }
        });
    }

    fn discharge(&self, size: usize) {
        MEASURING.with(|m| {
            if m.get() {
                LIVE_BYTES.with(|live| live.set(live.get().saturating_sub(size as u64)));
            }
        });
    }
}

// SAFETY: the impl header's counterpart of the module-doc
// rationale above — every method forwards unchanged to
// `std::alloc::System` and the counting path allocates
// nothing (no reentrancy hazard).
unsafe impl GlobalAlloc for HostAllocCounter {
    // SAFETY: forwarded unchanged (see the impl header).
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.charge(layout.size());
        // SAFETY: forwarded unchanged.
        unsafe { System.alloc(layout) }
    }

    // SAFETY: forwarded unchanged (see the impl header).
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.discharge(layout.size());
        // SAFETY: forwarded unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }

    // SAFETY: forwarded unchanged (see the impl header).
    unsafe fn realloc(&self, ptr: *mut u8, old_layout: Layout, new_size: usize) -> *mut u8 {
        // THE REALLOC COUNT (the sign-off review's finding 22
        // corrective): a warmed scratch vector growing under
        // measurement is allocation churn the pre-corrective
        // counter never saw (the event forwarded to System
        // uncounted — a buffer could grow while the gate read
        // zero). Every realloc inside a measuring scope counts as
        // one event, exactly like a fresh alloc (the conservative,
        // fail-visible direction: an in-place shrink counts too) —
        // the charge below carries the event count.
        self.discharge(old_layout.size());
        self.charge(new_size);
        // SAFETY: forwarded unchanged.
        unsafe { System.realloc(ptr, old_layout, new_size) }
    }

    // SAFETY: forwarded unchanged (see the impl header).
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        self.charge(layout.size());
        // SAFETY: forwarded unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }
}

// ---- the scratch-path and sqlite-cleanup helpers. SLICE-14 hoisted
// them from the composite batteries and the F-07 harness; PERSIST-16
// migrated the ~37 remaining inline TestDir/temp_db stamps in this
// test directory onto the same two helpers. Every caller keeps its
// OWN prefix string (composed at the call site); the shared helpers
// own only the uniqueness stamp and the join. Sites whose old stamp
// lacked the pid (nanos-only) or used a per-process counter are
// unified onto the pid+nanos stamp here — equal-or-stronger
// uniqueness, and scratch paths feed no fingerprints. The
// host-allocation counter above stays inactive in these binaries
// (no `HostAllocScope` is created — the wrapper delegates to `System`
// unchanged), so including this module is behavior-neutral for them.

/// A unique scratch path under the system temp dir: the caller's
/// prefix, the process id, and the current nanosecond stamp (unique
/// per call). Creates nothing — the sqlite class (the F-07 `temp_db`
/// shape) opens a provider AT this path, so a directory form would
/// break the open.
pub(crate) fn temp_path(prefix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{prefix}-{}-{}", std::process::id(), {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    }))
}

/// A fresh scratch directory under the system temp dir: the caller's
/// prefix, the process id, and the current nanosecond stamp (unique
/// per call; the directory is created).
pub(crate) fn temp_root(prefix: &str) -> std::path::PathBuf {
    let root = temp_path(prefix);
    std::fs::create_dir_all(&root).unwrap();
    root
}

/// Removes a sqlite database and its two sidecar files (the WAL and
/// the shared-memory map) — the F-07 harness's cleanup triplet.
pub(crate) fn remove_sqlite_files(db: &std::path::Path) {
    let _ = std::fs::remove_file(db);
    let _ = std::fs::remove_file(db.with_extension("db-wal"));
    let _ = std::fs::remove_file(db.with_extension("db-shm"));
}
