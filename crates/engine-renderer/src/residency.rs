//! R4 — the bounded single-scene RESIDENCY prototype's mechanism core
//! (owner ruling R4, residency option B): the lots that stay in the
//! composition stay RESIDENT across the replacement cycle, so a
//! returning row RE-BINDS its device textures instead of re-uploading
//! them. The ruling's proof law (verbatim discipline): a single
//! submission does NOT identify retained-byte recopies — the
//! per-IDENTITY byte counters here must show the recopy NOT happening
//! (and when it does happen, counted).
//!
//! ## The mechanism (renderer-side, content-addressed)
//!
//! A renderer constructed with
//! [`ResidencyPreference::ContentAddressed`] carries a per-context
//! `ResidencyState` (pub(crate) — plain span by the public-docs
//! discipline): the upload funnels in the texture module look
//! every uploaded texture's CONTENT identity up before staging a
//! single byte. An identity HIT re-binds the resident device texture
//! (a handle clone, one reference) and copies NOTHING; a miss uploads
//! as before and registers the result. A texture's destroy releases
//! one reference; the LAST reference releasing evicts the entry (the
//! device destroy runs at the texture module's own release site — this
//! module performs NO device calls). A departed lot's bytes leave
//! residency at the old generation's fence-waited retirement, and its
//! return re-uploads (counted) exactly once.
//!
//! The identity is a SHA-256 over the upload content (format raw,
//! base extent, per-level extents, the transferred byte payload) — a
//! CONTENT address, never a storage path: the renderer knows nothing
//! of project storage (the slice-side policy lives in engine-slice;
//! this module is the mechanism). Identical inputs digest identically
//! on every platform (fixed-order arithmetic, libm-free); the digest
//! rides engine-core's hand-rolled SHA-256.
//!
//! ## Readiness invariant (why a hit is always safe)
//!
//! A registered entry is PROVEN-READY by construction: registration
//! happens only after the upload succeeded, and the attach
//! transaction's own ordering (publish strictly after the drain; the
//! quarantine reconciliation gating the NEXT attach at its step 0)
//! makes every entry reachable only after its staging fence signaled.
//! A failed attach's registrations die through the SAME destroy path
//! (the staged resources' release decrements; the entry evicts at
//! zero) — no partial state survives an abort.
//!
//! ## The trace (the ruling's counters)
//!
//! The state is DEVICE-side (on the context); a per-THREAD
//! transparency bookmark ([`trace_snapshot`]) exposes its census to
//! the owning thread's consumer (the battery's counter panels). The
//! bookmark is a diagnostic HANDLE only — the mechanism never reads
//! it. Constraint (documented, enforced by ptr-equality on release):
//! the bookmark holds the LAST-CONSTRUCTED residency-mode context on
//! the thread; a second concurrent residency-mode context on the same
//! thread shadows the first (the prototype's batteries construct
//! sequentially; a future multi-residency consumer adds a keyed slot
//! then, not now — the lightweight-source law).
//!
//! ## The bounded law
//!
//! Every live entry is owned by at least one live scene-resource
//! table (references count live owners; the entry itself holds no
//! reference of its own), so the cache can never exceed the union of
//! the live generations' texture tables — the renderer already
//! carries that bound (one scene per renderer; the old generation
//! reaps inside the replacement). No cap constant, no eviction timer,
//! nothing unbounded: residency is the live composition and nothing
//! else. Mode [`ResidencyPreference::Off`] is today's law verbatim
//! (whole-program replacement; every attach builds its own textures;
//! zero behavioral bytes move for any non-residency renderer).
//!
//! ## The accounting census (the bounded-accounting measure)
//!
//! The mode carries two accounting surfaces beside the per-identity
//! records, both charged at the mechanism's own touch sites and both
//! zero-work under `Off` (no state exists there): the
//! [`LifetimeTotals`] (the panel totals kept O(1) per charge
//! INDEPENDENT of the history length — the per-identity-detail
//! separation; the snapshot's `total_*` fields stay history-derived
//! and the witnesses pin the two equal) and the [`LookupWork`]
//! (the exhaustive-linear-equivalent identity/live census) beside
//! [`HistoryIndexWork`] (the actual sorted-index probes and comparisons). The
//! `history` vector itself is retained per the R4 forensic law
//! unchanged — the census MEASURES its growth; no retention policy
//! moves without its trade being returned and ratified.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use crate::RendererError;
use crate::vulkan::textures::{MipLevel, Texture};

/// The attach-time RESIDENCY preference a renderer is constructed
/// with (the [`RenderConfig`](crate::RenderConfig) knob):
/// [`ResidencyPreference::Off`] is
/// the landed law — whole-program replacement, every attach uploads
/// its own textures — and [`ResidencyPreference::ContentAddressed`] arms the R4 prototype:
/// uploaded textures register by CONTENT identity and identical
/// content re-binds instead of re-uploading across replacements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResidencyPreference {
    /// The landed whole-program law (the default — every existing
    /// renderer and attach, unchanged).
    #[default]
    Off,
    /// The R4 bounded single-scene prototype: content-addressed
    /// re-bind across replacements within one renderer.
    ContentAddressed,
}

/// A texture's CONTENT identity — the SHA-256 over its resolved
/// upload content (format raw, base extent, per-level extents, the
/// transferred bytes). Two assets with the same identity agree on
/// every byte the device would receive, so the resident device
/// texture is bindable for either; the digest never carries a
/// storage path (the renderer stays a mechanism).
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextureIdentity([u8; 32]);

impl TextureIdentity {
    /// The digest's raw bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The digest as 64 lowercase hex digits (the panel form).
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl fmt::Debug for TextureIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TextureIdentity({})", self.hex())
    }
}

impl fmt::Display for TextureIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex())
    }
}

/// The fixed-order content digest: the tag domain, the format's raw
/// i32, the base extent, the per-level extents and the payload — every
/// field stated explicitly, no hashing of derivative values, identical
/// inputs digest identically on every platform.
fn content_digest(
    format_raw: i32,
    base_width: u32,
    base_height: u32,
    levels: &[(u32, u32)],
    content: &[u8],
) -> TextureIdentity {
    let mut input = Vec::with_capacity(64 + levels.len() * 8 + content.len());
    input.extend_from_slice(b"R4RID1");
    input.extend_from_slice(&format_raw.to_le_bytes());
    input.extend_from_slice(&base_width.to_le_bytes());
    input.extend_from_slice(&base_height.to_le_bytes());
    input.extend_from_slice(&(levels.len() as u32).to_le_bytes());
    for &(w, h) in levels {
        input.extend_from_slice(&w.to_le_bytes());
        input.extend_from_slice(&h.to_le_bytes());
    }
    input.extend_from_slice(content);
    TextureIdentity(engine_core::sha256::digest(&input))
}

/// The single-level identity (the tight-packed texel payload).
pub(crate) fn identity_single_level(
    format_raw: i32,
    width: u32,
    height: u32,
    texels: &[u8],
) -> TextureIdentity {
    content_digest(format_raw, width, height, &[(width, height)], texels)
}

/// The mip-chain identity (the packed level payloads in level order —
/// the chain the upload funnels stage).
pub(crate) fn identity_chain(format_raw: i32, chain: &[MipLevel]) -> TextureIdentity {
    let Some(base) = chain.first() else {
        // An empty chain never stages (the funnels refuse it before
        // any identity is formed); the digest stays TOTAL and
        // deterministic so a caller that ever reaches here with an
        // empty chain still gets a stable value instead of a panic.
        return content_digest(format_raw, 0, 0, &[], &[]);
    };
    let levels: Vec<(u32, u32)> = chain
        .iter()
        .map(|mip| (mip.extent.width, mip.extent.height))
        .collect();
    let mut content = Vec::new();
    for mip in chain {
        content.extend_from_slice(&mip.texels);
    }
    content_digest(
        format_raw,
        base.extent.width,
        base.extent.height,
        &levels,
        &content,
    )
}

// ---- the state (context-held) ----

/// One LIVE residency entry: the device texture, its reference count
/// (one per live owner — a scene-resource table holding the binding),
/// and the image's own allocation bytes (the eviction ledger's slice).
struct LiveEntry {
    identity: TextureIdentity,
    texture: Texture,
    refs: u32,
    allocation_bytes: u64,
}

/// The live-table linear walk in its counted form: the hit position
/// (if any) and the entries EXAMINED — the scan stops at the hit, so
/// the step count is the position it stopped at, plus one. Every
/// live-table touch of the mechanism rides this helper, keeping the
/// [`LookupWork`] census exact.
fn live_scan(state: &ResidencyState, identity: TextureIdentity) -> (Option<usize>, u64) {
    let mut steps = 0u64;
    for (position, entry) in state.live.iter().enumerate() {
        steps += 1;
        if entry.identity == identity {
            return (Some(position), steps);
        }
    }
    (None, steps)
}

/// The CUMULATIVE per-identity counters (the ruling's proof panel) —
/// history survives entry removal, so an identity's whole cycle
/// (upload, adopt, evict, re-upload) reads as ONE record.
#[derive(Default)]
struct IdentityCounters {
    uploads: u64,
    copied_bytes: u64,
    adoptions: u64,
    evictions: u64,
    evicted_bytes: u64,
    resident: bool,
    resident_bytes: u64,
}

/// The LIFETIME totals, kept per state (never per identity): every
/// charge updates one fixed row, so the totals read O(1) regardless
/// of how long `history` has grown. This is the separation of the
/// lifetime totals from the per-identity DETAIL — the totals stand on
/// their own, the `history` records stay the forensic panel they
/// refine, and the battery witnesses the snapshot's history-derived
/// `total_*` fields equal these counters at every sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LifetimeTotals {
    /// Device uploads staged over the whole run.
    pub uploads: u64,
    /// Bytes staged for copy across those uploads.
    pub copied_bytes: u64,
    /// Re-binds of resident textures over the whole run.
    pub adoptions: u64,
    /// Last-reference releases over the whole run.
    pub evictions: u64,
    /// Bytes released across those evictions.
    pub evicted_bytes: u64,
}

/// The exhaustive-linear-equivalent lookup-work census. The identity
/// fields retain the old first-touch walk's charges (a hit examines
/// `position + 1` rows; a create-miss examines all prior rows), while
/// the live fields count the adopt/release/abandon walks. The sorted
/// index's actual probes and comparisons are reported separately in
/// [`HistoryIndexWork`], so the two scalability shapes remain comparable.
/// Charged only on the residency path (mode `Off` holds no state).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LookupWork {
    /// Exhaustive-equivalent identity-table charges (one per `counters` charge).
    pub identity_scans: u64,
    /// Rows that the former linear walk would have examined.
    pub identity_steps: u64,
    /// Live-table scans performed (adopt probe/hit, release, abandon).
    pub live_scans: u64,
    /// Entries examined across those live scans.
    pub live_steps: u64,
}

/// The deterministic sorted-history index's actual work. `probes` counts
/// one lookup per history charge; `comparisons` counts the binary-search
/// iterations. The older [`LookupWork`] identity fields remain the
/// exhaustive-linear-equivalent census so the two shapes can be compared
/// without rewriting their established meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HistoryIndexWork {
    pub probes: u64,
    pub comparisons: u64,
}

/// The prototype's device-side state (one per residency-mode
/// context). `live` orders by first registration — deterministic
/// across identical cycles; `history` records every identity the
/// cycle touched, in first-touch order. `totals` and `lookup` are
/// the accounting census (see the module's accounting section).
#[derive(Default)]
pub(crate) struct ResidencyState {
    live: Vec<LiveEntry>,
    history: Vec<(TextureIdentity, IdentityCounters)>,
    /// Sorted identity → first-touch position index. History only grows,
    /// so positions remain stable; the vector preserves forensic order.
    history_index: Vec<(TextureIdentity, usize)>,
    index_work: HistoryIndexWork,
    totals: LifetimeTotals,
    lookup: LookupWork,
    abandoned: bool,
    /// The teardown dedup set (ABANDON arm only): the frozen corner
    /// destroy loop walks EVERY table entry — an identity's original
    /// AND its re-bind clones — and the handles are SHARED; under
    /// abandon (no reference bookkeeping) exactly ONE slot's destroy
    /// may carry the device release, and this set is the "already
    /// released" ledger. Bounded by the live identities; lives only
    /// through the teardown.
    abandon_released: Vec<TextureIdentity>,
}

/// The destroy half's decision ([`release`]): the cache consumed the
/// release (`kept` — still referenced, or `evicted` — the entry is
/// gone and the texture module's release site runs the device
/// destroys), or the RAW path owns the release exactly as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Release {
    Raw,
    Kept,
    Evicted,
}

/// One identity's census row (the panel line the battery asserts).
#[derive(Debug, Clone)]
pub struct ResidencyRecord {
    /// The content identity.
    pub identity: TextureIdentity,
    /// Device uploads staged for this identity (the recopy count —
    /// the ruling's law: retained rows read ZERO growth here).
    pub uploads: u64,
    /// Bytes staged for copy across those uploads.
    pub copied_bytes: u64,
    /// Re-binds of the resident texture (a hit; no bytes copied).
    pub adoptions: u64,
    /// Times the identity's last reference released (bytes left).
    pub evictions: u64,
    /// Bytes released across those evictions.
    pub evicted_bytes: u64,
    /// Whether the identity is resident RIGHT NOW.
    pub resident: bool,
    /// The resident image's allocation bytes (0 when not resident).
    pub resident_bytes: u64,
}

/// The census SNAPSHOT (a deterministic copy of the state's data
/// half — never carries device handles).
#[derive(Debug, Clone)]
pub struct ResidencySnapshot {
    /// Every identity the cycle touched, first-touch order.
    pub records: Vec<ResidencyRecord>,
    /// The live entry count (the identity table's live size).
    pub live_identities: usize,
    /// Panel totals (the sums of the records).
    pub total_uploads: u64,
    pub total_copied_bytes: u64,
    pub total_adoptions: u64,
    pub total_evictions: u64,
    pub total_evicted_bytes: u64,
    /// The lifetime totals as charged (O(1) per charge, independent
    /// of the history length — the per-identity-detail separation;
    /// equals the sums above by construction, witnessed).
    pub lifetime_totals: LifetimeTotals,
    /// The exhaustive-linear-equivalent identity/live census, retained
    /// beside the actual sorted-index work for comparison.
    pub lookup_work: LookupWork,
    /// Actual work of the sorted history index, separate from the
    /// exhaustive-linear-equivalent [`LookupWork`] identity fields.
    pub index_work: HistoryIndexWork,
}

impl ResidencyState {
    /// Find an identity in the sorted index, returning its first-touch
    /// position or the sorted insertion point. One probe is charged per
    /// lookup and one comparison per binary-search iteration.
    fn history_position(&mut self, identity: TextureIdentity) -> Result<usize, usize> {
        self.index_work.probes += 1;
        let mut low = 0;
        let mut high = self.history_index.len();
        while low < high {
            self.index_work.comparisons += 1;
            let middle = low + (high - low) / 2;
            match self.history_index[middle].0.cmp(&identity) {
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Equal => {
                    return Ok(self.history_index[middle].1);
                }
                std::cmp::Ordering::Greater => high = middle,
            }
        }
        Err(low)
    }

    /// The history row for an identity (created on first touch —
    /// first-touch order makes the snapshot deterministic). The legacy
    /// identity-scan fields retain their exhaustive-linear-equivalent
    /// charges; `index_work` separately records the actual sorted search.
    fn counters_mut(&mut self, identity: TextureIdentity) -> &mut IdentityCounters {
        let position = match self.history_position(identity) {
            Ok(position) => {
                self.lookup.identity_scans += 1;
                self.lookup.identity_steps += (position + 1) as u64;
                position
            }
            Err(at) => {
                self.lookup.identity_scans += 1;
                self.lookup.identity_steps += self.history.len() as u64;
                self.history.push((identity, IdentityCounters::default()));
                let position = self.history.len() - 1;
                self.history_index.insert(at, (identity, position));
                position
            }
        };
        &mut self.history[position].1
    }

    /// The one upload charge: the identity's row AND the lifetime
    /// totals, from ONE touch (the totals never re-read `history`).
    /// Mirrors the previous inline charge exactly — same values,
    /// same first-touch order.
    fn charge_upload(
        &mut self,
        identity: TextureIdentity,
        allocation_bytes: u64,
        staged_bytes: u64,
    ) {
        let counters = self.counters_mut(identity);
        counters.uploads += 1;
        counters.copied_bytes += staged_bytes;
        counters.resident = true;
        counters.resident_bytes = allocation_bytes;
        self.totals.uploads += 1;
        self.totals.copied_bytes += staged_bytes;
    }

    /// The one re-bind charge (row + lifetime totals, one touch).
    fn charge_adoption(&mut self, identity: TextureIdentity) {
        self.counters_mut(identity).adoptions += 1;
        self.totals.adoptions += 1;
    }

    /// The one eviction charge (row + lifetime totals, one touch).
    fn charge_eviction(&mut self, identity: TextureIdentity, allocation_bytes: u64) {
        let counters = self.counters_mut(identity);
        counters.evictions += 1;
        counters.evicted_bytes += allocation_bytes;
        counters.resident = false;
        counters.resident_bytes = 0;
        self.totals.evictions += 1;
        self.totals.evicted_bytes += allocation_bytes;
    }

    /// Teardown marker (set BEFORE any destroy runs): the destroy
    /// path switches to the abandon-release ledger (one device
    /// destroy per shared identity — see [`release`]); the loss-
    /// abandon/teardown semantics own the handles from here.
    pub(crate) fn abandon(&mut self) {
        self.abandoned = true;
    }

    /// The residency table's live device-memory total (the mode-ON
    /// census's source): every live entry IS one unique resident
    /// device image, so the sum is the exact resident byte count —
    /// the corner table's per-entry sum would double-count an
    /// identity's original and its re-bind clones (the clones carry
    /// zero allocation bytes BY DESIGN — they add no device memory).
    pub(crate) fn live_allocation_bytes(&self) -> u64 {
        self.live.iter().map(|entry| entry.allocation_bytes).sum()
    }

    /// The data-half snapshot (deterministic; the device handles never
    /// leave the context).
    fn snapshot(&self) -> ResidencySnapshot {
        let mut snapshot = ResidencySnapshot {
            records: Vec::new(),
            live_identities: self.live.len(),
            total_uploads: 0,
            total_copied_bytes: 0,
            total_adoptions: 0,
            total_evictions: 0,
            total_evicted_bytes: 0,
            lifetime_totals: self.totals,
            lookup_work: self.lookup,
            index_work: self.index_work,
        };
        for (identity, counters) in &self.history {
            snapshot.records.push(ResidencyRecord {
                identity: *identity,
                uploads: counters.uploads,
                copied_bytes: counters.copied_bytes,
                adoptions: counters.adoptions,
                evictions: counters.evictions,
                evicted_bytes: counters.evicted_bytes,
                resident: counters.resident,
                resident_bytes: counters.resident_bytes,
            });
            snapshot.total_uploads += counters.uploads;
            snapshot.total_copied_bytes += counters.copied_bytes;
            snapshot.total_adoptions += counters.adoptions;
            snapshot.total_evictions += counters.evictions;
            snapshot.total_evicted_bytes += counters.evicted_bytes;
        }
        snapshot
    }
}

/// The re-bind probe for one upload funnel entry: `Ok(None)` is the
/// miss (and the mode-off / abandoned arm — the caller uploads as
/// before); `Ok(Some(texture))` is the HIT — the resident handle
/// clone, one reference taken, NOTHING staged; `Err` is the injected
/// [`LifecycleFaultSite::ResidencyRebind`](crate::LifecycleFaultSite::ResidencyRebind)
/// refusal (the forced-failure case: the fault fires BEFORE any
/// reference is taken, so a failing re-bind leaves the state exactly
/// as it was and the attach aborts through the transaction's own
/// rollback — the previous scene stays usable, byte for byte).
///
/// The clone's `allocation_bytes` reads ZERO on purpose: the census
/// sums the scene table's per-entry bytes, and a re-bind adds NO
/// device memory — the bytes stay counted exactly once, at the owning
/// upload's entry (the eviction ledger carries the real figure on its
/// own entry copy).
pub(crate) fn adopt(
    ctx: &crate::vulkan::VulkanContext,
    identity: TextureIdentity,
) -> Result<Option<Texture>, RendererError> {
    let Some(state) = ctx.residency_state() else {
        return Ok(None);
    };
    let (miss, probe_steps) = {
        let state = state.borrow();
        let (hit, steps) = live_scan(&state, identity);
        (state.abandoned || hit.is_none(), steps)
    };
    if miss {
        let mut state = state.borrow_mut();
        state.lookup.live_scans += 1;
        state.lookup.live_steps += probe_steps;
        return Ok(None);
    }
    ctx.check_lifecycle_fault(crate::LifecycleFaultSite::ResidencyRebind)?;
    let mut state = state.borrow_mut();
    state.lookup.live_scans += 1;
    state.lookup.live_steps += probe_steps;
    let adopted = {
        let (hit, steps) = live_scan(&state, identity);
        state.lookup.live_scans += 1;
        state.lookup.live_steps += steps;
        let Some(position) = hit else {
            // Unreachable on one thread (no device call sits between
            // the probe and this borrow); the defensive arm keeps it
            // total.
            return Ok(None);
        };
        let entry = &mut state.live[position];
        entry.refs += 1;
        let mut clone = entry.texture.clone();
        clone.allocation_bytes = 0;
        clone
    };
    state.charge_adoption(identity);
    Ok(Some(adopted))
}

/// The registration half: the miss path's success — the identity lands
/// on the texture (its destroy's currency), the live entry takes ONE
/// reference (the uploading owner's), and the counters take the
/// upload charge and the staged-byte charge (a later eviction counts
/// the release; the bytes staged are exactly what the device
/// received).
pub(crate) fn record_upload(
    ctx: &crate::vulkan::VulkanContext,
    identity: TextureIdentity,
    texture: &mut Texture,
    staged_bytes: u64,
) {
    texture.identity = Some(identity);
    let Some(state) = ctx.residency_state() else {
        return;
    };
    let mut state = state.borrow_mut();
    if state.abandoned {
        return;
    }
    let allocation_bytes = texture.allocation_bytes;
    state.live.push(LiveEntry {
        identity,
        texture: texture.clone(),
        refs: 1,
        allocation_bytes,
    });
    state.charge_upload(identity, allocation_bytes, staged_bytes);
}

/// The cheap mode gate for the upload funnels: `false` on every
/// Off-renderer (the landed law runs with ZERO added work — no
/// identity computation, no state probe beyond this check).
pub(crate) fn active(ctx: &crate::vulkan::VulkanContext) -> bool {
    ctx.residency_state().is_some()
}

/// The destroy half: one reference released for a resident identity.
/// Always safe to call (mode off / unknown identity all resolve to
/// [`Release::Raw`] — the landed behavior); the eviction arm's DEVICE
/// destroys run at the caller's release site (this module performs no
/// device calls).
///
/// The ABANDON arm (teardown / loss-abandon) is the dedup case: the
/// frozen corner destroy walks every table entry — an identity's
/// original AND its re-bind clones share the SAME handles — so the
/// reference bookkeeping (skipped under abandon) cannot be the guard;
/// the abandon-release ledger is: the FIRST slot to release an
/// identity carries its single device destroy, every further slot of
/// that identity is skipped. Identities outside the live table (and
/// every identity-less texture — the Off renderers') resolve to Raw
/// verbatim.
pub(crate) fn release(ctx: &crate::vulkan::VulkanContext, texture: &Texture) -> Release {
    let Some(identity) = texture.identity else {
        return Release::Raw;
    };
    release_identity(ctx, identity)
}

/// Release one identity's owner reference without choosing a raw
/// device destroy. The staging quarantine uses this when it owns the
/// raw handles; the texture module's ordinary destroy path retains the
/// same decision and performs the raw release when this returns Raw or
/// Evicted.
pub(crate) fn release_identity(
    ctx: &crate::vulkan::VulkanContext,
    identity: TextureIdentity,
) -> Release {
    let Some(state) = ctx.residency_state() else {
        return Release::Raw;
    };
    let mut state = state.borrow_mut();
    if state.abandoned {
        let (hit, steps) = live_scan(&state, identity);
        state.lookup.live_scans += 1;
        state.lookup.live_steps += steps;
        if hit.is_none() {
            return Release::Raw;
        }
        // The dedup ledger is live-bounded too — its walk rides the
        // same census axis.
        let mut ledger_steps = 0u64;
        let mut already_released = false;
        for seen in state.abandon_released.iter() {
            ledger_steps += 1;
            if *seen == identity {
                already_released = true;
                break;
            }
        }
        state.lookup.live_scans += 1;
        state.lookup.live_steps += ledger_steps;
        if already_released {
            return Release::Kept;
        }
        state.abandon_released.push(identity);
        return Release::Evicted;
    }
    let (position, steps) = live_scan(&state, identity);
    state.lookup.live_scans += 1;
    state.lookup.live_steps += steps;
    let Some(position) = position else {
        return Release::Raw;
    };
    state.live[position].refs = state.live[position].refs.saturating_sub(1);
    if state.live[position].refs > 0 {
        return Release::Kept;
    }
    let allocation_bytes = state.live[position].allocation_bytes;
    state.charge_eviction(identity, allocation_bytes);
    state.live.remove(position);
    Release::Evicted
}

// ---- the per-thread transparency bookmark ----

thread_local! {
    static TRACE: RefCell<Option<Rc<RefCell<ResidencyState>>>> = const { RefCell::new(None) };
}

/// Registers the thread's bookmark (the residency-mode context's
/// construction; last-constructed wins — the documented constraint).
pub(crate) fn register_trace(state: &Rc<RefCell<ResidencyState>>) {
    TRACE.with(|cell| *cell.borrow_mut() = Some(state.clone()));
}

/// Releases the bookmark IF it is this context's (ptr equality — a
/// shadowed registration is never unregistered by the older context).
pub(crate) fn unregister_trace(state: &Rc<RefCell<ResidencyState>>) {
    TRACE.with(|cell| {
        let current = cell.borrow().clone();
        if current.as_ref().is_some_and(|s| Rc::ptr_eq(s, state)) {
            *cell.borrow_mut() = None;
        }
    });
}

/// The thread's residency census snapshot (the R4 panel's read door).
/// `None` when this thread holds no residency-mode context — the
/// diagnostic handle, never the mechanism's state.
pub fn trace_snapshot() -> Option<ResidencySnapshot> {
    TRACE.with(|cell| cell.borrow().clone().map(|state| state.borrow().snapshot()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(byte: u8) -> TextureIdentity {
        identity_single_level(1, 1, 1, &[byte])
    }

    /// B-iii (the separation): the O(1) lifetime totals equal the
    /// history-derived panel totals at every sample of a mixed
    /// upload/adopt/evict cycle — the two accounting surfaces cannot
    /// drift while the mechanism charges one site.
    #[test]
    fn lifetime_totals_equal_the_history_derived_panel_totals() {
        let mut state = ResidencyState::default();
        let fixed: Vec<TextureIdentity> = (0..12u8).map(id).collect();
        for identity in &fixed {
            state.charge_upload(*identity, 1024, 1024);
        }
        let mut departed: Vec<TextureIdentity> = Vec::new();
        for cycle in 0..29u16 {
            for identity in &fixed {
                state.charge_adoption(*identity);
            }
            let novel = id(128 + cycle as u8);
            state.charge_upload(novel, 2048, 2048);
            if let Some(old) = departed.last() {
                state.charge_eviction(*old, 2048);
            }
            departed.push(novel);
        }
        let snapshot = state.snapshot();
        let derived = LifetimeTotals {
            uploads: snapshot.total_uploads,
            copied_bytes: snapshot.total_copied_bytes,
            adoptions: snapshot.total_adoptions,
            evictions: snapshot.total_evictions,
            evicted_bytes: snapshot.total_evicted_bytes,
        };
        assert_eq!(snapshot.lifetime_totals, derived);
        assert_eq!(snapshot.lifetime_totals.uploads, 12 + 29);
        assert_eq!(snapshot.lifetime_totals.adoptions, 12 * 29);
        assert_eq!(snapshot.lifetime_totals.evictions, 28);
    }

    /// B-ii (the lookup-work slope, exact currency): the NOVEL
    /// replacement cycle — the owner's long-session shape (fixed
    /// live content, one novel identity per replacement) — charges
    /// the history walk the closed form below: constant re-touches
    /// of the resident head PLUS one create-miss and one
    /// recent-tail hit per replacement, both proportional to the
    /// history length. The per-replacement charge therefore GROWS
    /// with history (cumulative steps are quadratic) while the live
    /// set stays fixed — the CPU history cost the owner's finding
    /// names, measured in deterministic units.
    #[test]
    fn novel_identity_cycle_lookup_work_grows_with_history() {
        const FIXED: usize = 12;
        let mut state = ResidencyState::default();
        let fixed: Vec<TextureIdentity> = (0..FIXED as u8).map(id).collect();
        for identity in &fixed {
            state.charge_upload(*identity, 0, 0);
        }
        let head_steps = state.lookup.identity_steps;
        assert_eq!(
            head_steps,
            (0..FIXED as u64).sum::<u64>(),
            "create-miss walk"
        );

        let mut last_novel: Option<TextureIdentity> = None;
        let mut per_cycle: Vec<u64> = Vec::new();
        let mut previous = head_steps;
        for cycle in 0..64u16 {
            for identity in &fixed {
                state.charge_adoption(*identity);
            }
            let novel = id(128 + cycle as u8);
            state.charge_upload(novel, 0, 0);
            if let Some(old) = last_novel {
                state.charge_eviction(old, 0);
            }
            last_novel = Some(novel);
            let steps = state.lookup.identity_steps;
            per_cycle.push(steps - previous);
            previous = steps;
        }
        // The closed form (derived, not recorded): create-miss at
        // history length FIXED + cycle, tail hit at FIXED + cycle
        // (from the second cycle), plus the constant head walk.
        let head_per_cycle: u64 = (1..=FIXED as u64).sum();
        let expected: Vec<u64> = (0..64u64)
            .map(|k| {
                head_per_cycle + (FIXED as u64 + k) + if k == 0 { 0 } else { FIXED as u64 + k }
            })
            .collect();
        assert_eq!(per_cycle, expected, "exact per-cycle step charges");
        // The slope statement: the last cycle examines more history
        // than the first by the growth the quadratic term predicts
        // (and the LIVE side stays untouched by this path — no live
        // walk rides the charge helpers).
        assert!(
            per_cycle[63] > per_cycle[0] * 2,
            "per-replacement lookup work grows with history: {:?} -> {:?}",
            per_cycle[0],
            per_cycle[63]
        );
        assert_eq!(state.lookup.live_scans, 0);
        assert_eq!(
            state.history.len(),
            FIXED + 64,
            "history grows one row per novel"
        );
        assert_eq!(state.index_work.probes, state.lookup.identity_scans);
        assert!(
            state.index_work.comparisons < state.lookup.identity_steps,
            "the sorted index does less work than the exhaustive-linear-equivalent walk"
        );
        assert_eq!(state.history_index.len(), state.history.len());
        assert!(
            state
                .history_index
                .windows(2)
                .all(|pair| pair[0].0 < pair[1].0)
        );
        assert_eq!(state.snapshot().index_work, state.index_work);
    }

    /// The contrast cell (the bounded shape): a SWAP between two
    /// already-known identities charges the SAME per-touch walk
    /// forever — history stays at the touched set, lookup work is
    /// linear in touches (flat per replacement). Novel content, not
    /// replacement itself, is what moves the history census.
    #[test]
    fn bounded_identity_cycle_keeps_history_flat() {
        let a = id(1);
        let b = id(2);
        let mut state = ResidencyState::default();
        state.charge_upload(a, 0, 0);
        state.charge_upload(b, 0, 0);
        for _ in 0..200 {
            state.charge_adoption(a);
            state.charge_adoption(b);
        }
        assert_eq!(state.history.len(), 2);
        // a sits at position 0, b at position 1: every touch costs
        // 1 and 2 steps — exactly linear, no growth term. (The
        // uploads cost 0 and 1: create-misses examine the rows
        // present before the push.)
        assert_eq!(state.lookup.identity_steps, 1 + 200 * 3);
        let first_100 = state.lookup.identity_steps;
        for _ in 0..100 {
            state.charge_adoption(a);
            state.charge_adoption(b);
        }
        assert_eq!(
            state.lookup.identity_steps - first_100,
            (first_100 - 1) / 2,
            "the next 100 cycles cost exactly what the last 100 cost"
        );
    }

    /// The determinism pillar: identical charge sequences produce
    /// byte-identical snapshots (records, totals, AND the census) —
    /// the census rides the mechanism's deterministic order, never a
    /// clock or a hash seed.
    #[test]
    fn identical_cycles_count_identically() {
        let run = || {
            let mut state = ResidencyState::default();
            let ids: Vec<TextureIdentity> = (0..6u8).map(id).collect();
            for round in 0..5 {
                for (position, identity) in ids.iter().enumerate() {
                    if round == 0 {
                        state.charge_upload(*identity, position as u64, position as u64);
                    } else {
                        state.charge_adoption(*identity);
                    }
                }
                state.charge_eviction(ids[3], 3);
                state.charge_upload(ids[3], 3, 3);
            }
            state.snapshot()
        };
        assert_eq!(format!("{:?}", run()), format!("{:?}", run()));
    }
}
