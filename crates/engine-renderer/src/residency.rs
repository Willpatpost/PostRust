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

/// The prototype's device-side state (one per residency-mode
/// context). `live` orders by first registration — deterministic
/// across identical cycles; `history` records every identity the
/// cycle touched, in first-touch order.
#[derive(Default)]
pub(crate) struct ResidencyState {
    live: Vec<LiveEntry>,
    history: Vec<(TextureIdentity, IdentityCounters)>,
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
}

impl ResidencyState {
    /// The history row for an identity (created on first touch —
    /// first-touch order makes the snapshot deterministic).
    fn counters_mut(&mut self, identity: TextureIdentity) -> &mut IdentityCounters {
        let position = match self.history.iter().position(|(id, _)| *id == identity) {
            Some(position) => position,
            None => {
                self.history.push((identity, IdentityCounters::default()));
                self.history.len() - 1
            }
        };
        &mut self.history[position].1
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
    let miss = {
        let state = state.borrow();
        state.abandoned || !state.live.iter().any(|entry| entry.identity == identity)
    };
    if miss {
        return Ok(None);
    }
    ctx.check_lifecycle_fault(crate::LifecycleFaultSite::ResidencyRebind)?;
    let mut state = state.borrow_mut();
    let adopted = {
        let Some(entry) = state.live.iter_mut().find(|e| e.identity == identity) else {
            // Unreachable on one thread (no device call sits between
            // the probe and this borrow); the defensive arm keeps it
            // total.
            return Ok(None);
        };
        entry.refs += 1;
        let mut clone = entry.texture.clone();
        clone.allocation_bytes = 0;
        clone
    };
    state.counters_mut(identity).adoptions += 1;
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
    let counters = state.counters_mut(identity);
    counters.uploads += 1;
    counters.copied_bytes += staged_bytes;
    counters.resident = true;
    counters.resident_bytes = allocation_bytes;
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
    let Some(state) = ctx.residency_state() else {
        return Release::Raw;
    };
    let mut state = state.borrow_mut();
    if state.abandoned {
        if !state.live.iter().any(|entry| entry.identity == identity) {
            return Release::Raw;
        }
        if state.abandon_released.contains(&identity) {
            return Release::Kept;
        }
        state.abandon_released.push(identity);
        return Release::Evicted;
    }
    let Some(position) = state
        .live
        .iter()
        .position(|entry| entry.identity == identity)
    else {
        return Release::Raw;
    };
    state.live[position].refs = state.live[position].refs.saturating_sub(1);
    if state.live[position].refs > 0 {
        return Release::Kept;
    }
    let allocation_bytes = state.live[position].allocation_bytes;
    let counters = state.counters_mut(identity);
    counters.evictions += 1;
    counters.evicted_bytes += allocation_bytes;
    counters.resident = false;
    counters.resident_bytes = 0;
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
