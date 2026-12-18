// ------------------------------------------- the allocation counters
// (the HostAllocScope/spatial_query_allocations discipline,
// mirrored for the lib test binary: a forwarding global
// allocator that counts events and bytes on the CURRENT thread
// while a window is open. `#[cfg(test)]`-scoped, so the shipped
// library and the integration batteries keep the default
// allocator; the thread attribution keeps the counts true amid
// the binary's other tests; the double-run equality test proves
// the sequence deterministic.)

// This thread's window state (const-init thread-locals:
// allocation-free to read, no destructors, no lazy machinery).
thread_local! {
    static IN_WINDOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WINDOW_EVENTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static WINDOW_BYTES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static WINDOW_LIVE: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
    static WINDOW_PEAK: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

fn count_measured(size: usize) {
    IN_WINDOW.with(|measured| {
        if measured.get() {
            WINDOW_EVENTS.with(|events| events.set(events.get() + 1));
            WINDOW_BYTES.with(|bytes| bytes.set(bytes.get() + size as u64));
            // The live-bytes watermark (signed: a free of memory
            // allocated before the window opens deflates the count,
            // never below truth; the watermark itself only rises).
            WINDOW_LIVE.with(|live| {
                let now = live.get() + size as i64;
                live.set(now);
                WINDOW_PEAK.with(|peak| {
                    if now > peak.get() {
                        peak.set(now);
                    }
                });
            });
        }
    });
}

fn release_measured(size: usize) {
    IN_WINDOW.with(|measured| {
        if measured.get() {
            WINDOW_LIVE.with(|live| live.set(live.get() - size as i64));
        }
    });
}

/// Forwarding allocator that only counts allocation events and
/// the requested byte sizes on the measuring thread (the
/// `tests/common/mod.rs` + `spatial_query_allocations.rs`
/// twins).
///
/// SAFETY EXCEPTION (the unsafe-with-proofs policy, the
/// established test-allocator precedent): the allowance is
/// scoped to this impl so the rest of the module keeps the
/// workspace's `unsafe_code = "deny"` restriction.
#[allow(unsafe_code)]
// SAFETY: every method forwards its arguments unchanged to the
// system allocator (which satisfies the global allocator
// contract), adding only thread-local Cell increments that
// cannot reenter allocation.
unsafe impl std::alloc::GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        count_measured(layout.size());
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        count_measured(layout.size());
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        count_measured(new_size);
        release_measured(layout.size());
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        release_measured(layout.size());
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
}

struct CountingAllocator;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// One measured window: runs `reps` repetitions of `run` on THIS
/// thread and returns `(allocation events, allocation bytes,
/// total ms)`. Everything the repetitions touch is built by the
/// caller BEFORE the window opens — every counted allocation is
/// repetition-side. The closure's return value is discarded
/// (the resolve arms return their `HitResolution`; only the
/// window's counts and timing are observed).
pub(crate) fn measure<T>(reps: u32, mut run: impl FnMut() -> T) -> (u64, u64, f64) {
    WINDOW_EVENTS.with(|events| events.set(0));
    WINDOW_BYTES.with(|bytes| bytes.set(0));
    IN_WINDOW.with(|measured| measured.set(true));
    let start = std::time::Instant::now();
    for _ in 0..reps {
        run();
    }
    let elapsed = start.elapsed().as_secs_f64();
    IN_WINDOW.with(|measured| measured.set(false));
    (
        WINDOW_EVENTS.with(|events| events.get()),
        WINDOW_BYTES.with(|bytes| bytes.get()),
        elapsed * 1e3,
    )
}

/// One measured window for the PEAK-ALLOCATION form (the item-7
/// one-handle fix's matrix arm): runs `probe` ONCE on this thread
/// and returns its value together with the window's PEAK LIVE
/// BYTES — the high-water mark of bytes allocated-and-not-yet-
/// freed during the window. The thread attribution keeps the mark
/// true amid the binary's other tests (their allocations run on
/// other threads); a free of pre-window memory can only deflate
/// the live count, never inflate the mark, so the watermark bounds
/// exactly what the probe itself allocated at its peak. Growth by
/// `realloc` counts the new block before releasing the old one, so
/// an alloc-copy-free transient raises the mark conservatively (a
/// ceiling witness wants the upper bound).
pub(crate) fn measure_peak<T>(probe: impl FnOnce() -> T) -> (T, i64) {
    WINDOW_LIVE.with(|live| live.set(0));
    WINDOW_PEAK.with(|peak| peak.set(0));
    IN_WINDOW.with(|measured| measured.set(true));
    let value = probe();
    IN_WINDOW.with(|measured| measured.set(false));
    (value, WINDOW_PEAK.with(|peak| peak.get()))
}
